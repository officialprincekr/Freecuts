//! Project file: `.fctsproj` = zipped, versioned JSON with schema migrations.

use crate::error::DomainError;
use crate::model::Timeline;
use crate::time::Frame;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

/// Current on-disk schema version. Bump on breaking changes and add a migration.
pub const CURRENT_SCHEMA: u32 = 1;

const PROJECT_ENTRY: &str = "project.json";

/// Root document stored inside a `.fctsproj` archive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    pub timeline: Timeline,
    /// Optional canvas size (width, height) for the preview and exports.
    #[serde(default)]
    pub aspect: Option<(u32, u32)>,
    /// Optional cover frame shown as the project thumbnail.
    #[serde(default)]
    pub cover: Option<Frame>,
    /// Optional canvas background color (`#RRGGBB`) behind scaled clips.
    #[serde(default)]
    pub canvas_color: Option<String>,
}

impl Project {
    pub fn new(name: impl Into<String>, timeline: Timeline) -> Self {
        Project {
            schema_version: CURRENT_SCHEMA,
            name: name.into(),
            timeline,
            aspect: None,
            cover: None,
            canvas_color: None,
        }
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

    /// Crash-safe save: writes to a sibling temp file, fsyncs, then renames
    /// over the target. A crash either leaves the old file intact or the new one
    /// complete, never a half-written project.
    pub fn save_atomic(&self, path: &Path) -> Result<(), DomainError> {
        let tmp = path.with_extension("fctsproj.tmp");
        self.save(&tmp)?;
        // fsync the temp file before the rename so the rename never publishes
        // unflushed data.
        let file = File::open(&tmp)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("open {tmp:?}: {e}") })?;
        file.sync_all()
            .map_err(|e| DomainError::OutOfBounds { msg: format!("fsync {tmp:?}: {e}") })?;
        std::fs::rename(&tmp, path)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("rename into {path:?}: {e}") })?;
        Ok(())
    }
}

/// Append-only autosave journal of project snapshots (JSON lines).
///
/// After a crash, [`Journal::latest`] returns the last complete snapshot; a
/// torn final line is simply ignored. [`Journal::compact`] truncates history
/// to the latest snapshot.
pub struct Journal {
    path: std::path::PathBuf,
}

impl Journal {
    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        Journal { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Appends one snapshot as a single line. Lines are written atomically
    /// enough for recovery: a torn tail is discarded by [`latest`](Self::latest).
    pub fn append(&self, project: &Project) -> Result<(), DomainError> {
        use std::fs::OpenOptions;
        let line = serde_json::to_string(project)
            .map_err(|e| DomainError::InvalidTime { msg: format!("serialize snapshot: {e}") })?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("open journal: {e}") })?;
        writeln!(file, "{line}")
            .map_err(|e| DomainError::OutOfBounds { msg: format!("append journal: {e}") })?;
        file.sync_data()
            .map_err(|e| DomainError::OutOfBounds { msg: format!("fsync journal: {e}") })?;
        Ok(())
    }

    /// Returns the most recent complete snapshot, or `None` when the journal
    /// is empty or every line is corrupt.
    pub fn latest(&self) -> Result<Option<Project>, DomainError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(DomainError::OutOfBounds { msg: format!("read journal: {e}") });
            }
        };
        for line in text.lines().rev() {
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(project) = Project::from_json(line) {
                return Ok(Some(project));
            }
            // torn or corrupt snapshot: fall through to the previous one
        }
        Ok(None)
    }

    /// Rewrites the journal to contain only the latest snapshot.
    pub fn compact(&self) -> Result<(), DomainError> {
        let Some(project) = self.latest()? else {
            return Ok(());
        };
        let line = serde_json::to_string(&project)
            .map_err(|e| DomainError::InvalidTime { msg: format!("serialize snapshot: {e}") })?;
        let tmp = self.path.with_extension("journal.tmp");
        std::fs::write(&tmp, format!("{line}\n"))
            .map_err(|e| DomainError::OutOfBounds { msg: format!("write journal tmp: {e}") })?;
        std::fs::rename(&tmp, &self.path)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("rename journal: {e}") })?;
        Ok(())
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

    #[test]
    fn atomic_save_leaves_no_temp_file() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-atomic-nested-{}.fctsproj", std::process::id()));
        let p = sample_project();
        p.save_atomic(&path).unwrap();
        assert!(path.exists());
        assert!(!path.with_extension("fctsproj.tmp").exists());
        assert_eq!(Project::load(&path).unwrap(), p);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn journal_recovers_latest_snapshot() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-journal-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let journal = Journal::new(&path);
        assert_eq!(journal.latest().unwrap(), None);
        let mut p1 = sample_project();
        p1.name = "one".into();
        journal.append(&p1).unwrap();
        let mut p2 = sample_project();
        p2.name = "two".into();
        journal.append(&p2).unwrap();
        assert_eq!(journal.latest().unwrap().unwrap().name, "two");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn journal_ignores_torn_last_line() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-torn-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let journal = Journal::new(&path);
        let mut good = sample_project();
        good.name = "good".into();
        journal.append(&good).unwrap();
        // simulate a crash mid-write: half a JSON line
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(f, "{{\"schema_version\": 1, \"name\": \"tor").unwrap();
        assert_eq!(journal.latest().unwrap().unwrap().name, "good");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn journal_compact_keeps_one_snapshot() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-compact-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let journal = Journal::new(&path);
        journal.append(&sample_project()).unwrap();
        journal.append(&sample_project()).unwrap();
        journal.compact().unwrap();
        let lines = std::fs::read_to_string(&path).unwrap().lines().count();
        assert_eq!(lines, 1);
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn atomic_save_replaces_and_leaves_no_tmp() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-atomic-replace-{}.fctsproj", std::process::id()));
        let tmp = path.with_extension("fctsproj.tmp");
        let p = sample_project();
        p.save_atomic(&path).unwrap();
        let back = Project::load(&path).unwrap();
        assert_eq!(p, back);
        assert!(!tmp.exists());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn journal_replays_last_snapshot() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-journal-{}.log", std::process::id()));
        let journal = Journal::new(&path);
        let p1 = sample_project();
        journal.append(&p1).unwrap();
        let mut tl = p1.timeline.clone();
        let track = tl.add_track(crate::model::TrackKind::Audio, "A1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "music", Frame(0), Frame(400))), &mut tl)
            .unwrap();
        let p2 = Project::new("demo", tl);
        journal.append(&p2).unwrap();
        assert_eq!(journal.latest().unwrap(), Some(p2.clone()));
        journal.compact().unwrap();
        assert_eq!(journal.latest().unwrap(), Some(p2));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn journal_ignores_torn_final_line() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-torn-{}.log", std::process::id()));
        let journal = Journal::new(&path);
        let p = sample_project();
        journal.append(&p).unwrap();
        // Simulate a crash mid-write: half a JSON line at the end.
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut f, b"{\"schema_version\": 1, \"name\": \"tor").unwrap();
        assert_eq!(journal.latest().unwrap(), Some(p));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn v1_legacy_json_without_attachments_deserializes_cleanly() {
        let legacy_json = r#"{
            "schema_version": 1,
            "name": "legacy-v1",
            "timeline": {
                "fps": { "num": 30, "den": 1 },
                "tracks": [{
                    "id": 1,
                    "kind": "Video",
                    "name": "V1",
                    "locked": false,
                    "muted": false,
                    "hidden": false,
                    "clips": [{
                        "id": 2,
                        "name": "old-clip",
                        "start": 0,
                        "duration": 30,
                        "source_in": 0
                    }]
                }],
                "markers": [],
                "next_id": 3
            }
        }"#;
        let proj = Project::from_json(legacy_json).unwrap();
        let track = &proj.timeline.tracks[0];
        assert_eq!(track.audio_strip, crate::audio::AudioChannelStrip::default());
        let clip = &track.clips[0];
        assert_eq!(clip.media_path, None);
        assert_eq!(clip.composite, crate::compositing::CompositeState::default());
        assert_eq!(clip.color_grade, crate::color::ColorGrade::default());
        assert_eq!(clip.audio_strip, crate::audio::AudioChannelStrip::default());
        assert_eq!(clip.rich_text, None);
        assert_eq!(clip.speed_ramp, None);
        assert_eq!(clip.optical_flow, None);
        assert_eq!(clip.audio_stretch, None);
        assert_eq!(clip.stabilization, None);
        assert_eq!(clip.motion_track, None);
        assert_eq!(clip.adjustment_layer, None);
        assert_eq!(proj.timeline.validate(), Ok(()));
    }
}
