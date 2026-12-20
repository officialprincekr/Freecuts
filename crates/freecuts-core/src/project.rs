//! Project file: `.fctsproj` = zipped, versioned JSON with schema migrations.

use crate::error::DomainError;
use crate::model::Timeline;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

/// Current on-disk schema version. Bump on breaking changes and add a migration.
pub const CURRENT_SCHEMA: u32 = 1;

const PROJECT_ENTRY: &str = "project.json";

/// Root document stored inside a `.fctsproj` archive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    pub timeline: Timeline,
}

impl Project {
    pub fn new(name: impl Into<String>, timeline: Timeline) -> Self {
        Project { schema_version: CURRENT_SCHEMA, name: name.into(), timeline }
    }

    pub fn to_json(&self) -> Result<String, DomainError> {
        serde_json::to_string_pretty(self)
            .map_err(|e| DomainError::InvalidTime { msg: format!("serialize project: {e}") })
    }

    pub fn from_json(json: &str) -> Result<Self, DomainError> {
        let mut value: serde_json::Value = serde_json::from_str(json)
            .map_err(|e| DomainError::InvalidTime { msg: format!("parse project: {e}") })?;
        migrate(&mut value)?;
        serde_json::from_value(value)
            .map_err(|e| DomainError::InvalidTime { msg: format!("decode project: {e}") })
    }

    /// Writes a zipped `.fctsproj`. Caller is responsible for atomic replace
    /// (write to a temp path, then rename).
    pub fn save(&self, path: &Path) -> Result<(), DomainError> {
        let file = File::create(path)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("create {path:?}: {e}") })?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(PROJECT_ENTRY, options)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("zip start: {e}") })?;
        zip.write_all(self.to_json()?.as_bytes())
            .map_err(|e| DomainError::OutOfBounds { msg: format!("zip write: {e}") })?;
        zip.finish().map_err(|e| DomainError::OutOfBounds { msg: format!("zip finish: {e}") })?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, DomainError> {
        let file = File::open(path)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("open {path:?}: {e}") })?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| DomainError::InvalidTime { msg: format!("not a project archive: {e}") })?;
        let mut entry = archive
            .by_name(PROJECT_ENTRY)
            .map_err(|_| DomainError::InvalidTime { msg: "missing project.json".into() })?;
        let mut json = String::new();
        entry
            .read_to_string(&mut json)
            .map_err(|e| DomainError::InvalidTime { msg: format!("read project: {e}") })?;
        Self::from_json(&json)
    }
}

/// Applies schema migrations in place up to [`CURRENT_SCHEMA`].
fn migrate(value: &mut serde_json::Value) -> Result<(), DomainError> {
    let version = value
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .ok_or(DomainError::InvalidTime { msg: "project has no schema_version".into() })?
        as u32;
    if version > CURRENT_SCHEMA {
        return Err(DomainError::FormatMismatch {
            clip: format!(
                "project schema v{version} is newer than this build supports (v{CURRENT_SCHEMA})"
            ),
        });
    }
    // Migration chain: v0 -> v1 (future migrations append here).
    // v1 is the first released schema, so nothing to do yet.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::History;
    use crate::commands::InsertClipCmd;
    use crate::model::TrackKind;
    use crate::time::{Fps, Frame};

    fn sample_project() -> Project {
        let mut tl = Timeline::new(Fps::FPS_29_97);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "intro", Frame(0), Frame(90))), &mut tl)
            .unwrap();
        Project::new("demo", tl)
    }

    #[test]
    fn json_roundtrip() {
        let p = sample_project();
        let json = p.to_json().unwrap();
        let back = Project::from_json(&json).unwrap();
        assert_eq!(p, back);
    }

    #[test]
    fn zip_roundtrip() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-test-{}.fctsproj", std::process::id()));
        let p = sample_project();
        p.save(&path).unwrap();
        let back = Project::load(&path).unwrap();
        assert_eq!(p, back);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn newer_schema_is_rejected_with_message() {
        let p = sample_project();
        let json = p
            .to_json()
            .unwrap()
            .replace(&format!("\"schema_version\": {CURRENT_SCHEMA}"), "\"schema_version\": 999");
        let err = Project::from_json(&json).unwrap_err();
        match err {
            DomainError::FormatMismatch { clip } => assert!(clip.contains("newer")),
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn missing_schema_version_is_rejected() {
        let err = Project::from_json("{\"name\":\"x\",\"timeline\":{}}").unwrap_err();
        assert!(matches!(err, DomainError::InvalidTime { .. }));
    }

    #[test]
    fn not_a_zip_is_rejected() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-bad-{}.fctsproj", std::process::id()));
        std::fs::write(&path, b"definitely not a zip").unwrap();
        assert!(Project::load(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
