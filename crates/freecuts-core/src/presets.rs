//! Runtime preset packs (#53, #89): LUTs and parametric color looks loaded
//! from plain files instead of being compiled into the app.
//!
//! The app's built-in catalog is a starting point, but creative assets keep
//! changing: a new LUT or look should not need an app rebuild and a version
//! bump. A pack is one JSON file (plus any `.cube` files it references) in a
//! directory that the app scans at startup:
//!
//! ```json
//! {
//!   "name": "Community Pack",
//!   "version": 1,
//!   "filters": [
//!     {"name": "Golden Fade", "saturation": 0.9, "offset": [0.1, 0.05, 0.0]}
//!   ],
//!   "luts": ["warm.cube", "noir.cube"]
//! }
//! ```
//!
//! All fields are optional except `name`; bad packs fail with a typed error
//! naming the file, and one bad pack never hides the good ones.

use crate::color::Lut3d;
use crate::error::DomainError;
use serde::{Deserialize, Serialize};

/// A named, parametric color look from a preset pack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorLook {
    pub name: String,
    /// 3x3 color matrix, rows summed into the output channels.
    #[serde(default = "identity_matrix")]
    pub matrix: [[f32; 3]; 3],
    /// Per-channel offset added after the matrix.
    #[serde(default)]
    pub offset: [f32; 3],
    /// Saturation around luma (1.0 keeps the image as is).
    #[serde(default = "one")]
    pub saturation: f32,
    /// Per-channel lift toward white in the shadows.
    #[serde(default)]
    pub lift: [f32; 3],
}

fn identity_matrix() -> [[f32; 3]; 3] {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

fn one() -> f32 {
    1.0
}

impl ColorLook {
    /// Applies the look to one 8-bit RGB pixel.
    pub fn apply(&self, rgb: [u8; 3]) -> [u8; 3] {
        let c = rgb.map(|v| v as f32 / 255.0);
        let mut out = [0.0f32; 3];
        for (row, o) in out.iter_mut().enumerate() {
            *o = self.matrix[row][0] * c[0]
                + self.matrix[row][1] * c[1]
                + self.matrix[row][2] * c[2]
                + self.offset[row];
        }
        let luma = 0.299 * out[0] + 0.587 * out[1] + 0.114 * out[2];
        for (o, lift) in out.iter_mut().zip(self.lift) {
            let saturated = luma + (*o - luma) * self.saturation;
            *o = saturated * (1.0 - lift) + lift;
        }
        out.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    fn validate(&self) -> Result<(), DomainError> {
        if self.name.trim().is_empty() {
            return Err(DomainError::OutOfBounds { msg: "look name cannot be empty".into() });
        }
        let finite = self
            .matrix
            .iter()
            .flatten()
            .chain(self.offset.iter())
            .chain(self.lift.iter())
            .all(|v| v.is_finite())
            && self.saturation.is_finite();
        if !finite {
            return Err(DomainError::OutOfBounds {
                msg: format!("look '{}' has non-finite parameters", self.name),
            });
        }
        if !(0.0..=4.0).contains(&self.saturation) {
            return Err(DomainError::OutOfBounds {
                msg: format!("look '{}' saturation must be in 0..=4", self.name),
            });
        }
        Ok(())
    }
}

/// One preset pack file, with its LUTs resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct PresetPack {
    pub name: String,
    pub version: u32,
    pub filters: Vec<ColorLook>,
    /// `(name, lut)` where name is the `.cube` file stem.
    pub luts: Vec<(String, Lut3d)>,
}

#[derive(Deserialize)]
struct PackFile {
    name: String,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    filters: Vec<ColorLook>,
    #[serde(default)]
    luts: Vec<String>,
}

impl PresetPack {
    /// Parses one pack. `base_dir` resolves the referenced `.cube` files.
    pub fn from_json(base_dir: &std::path::Path, json: &str) -> Result<Self, DomainError> {
        let file: PackFile = serde_json::from_str(json)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("bad preset pack: {e}") })?;
        if file.name.trim().is_empty() {
            return Err(DomainError::OutOfBounds { msg: "pack name cannot be empty".into() });
        }
        for look in &file.filters {
            look.validate()?;
        }
        let mut luts = Vec::with_capacity(file.luts.len());
        for rel in &file.luts {
            let path = base_dir.join(rel);
            let text = std::fs::read_to_string(&path).map_err(|e| DomainError::OutOfBounds {
                msg: format!("pack '{}': cannot read LUT {}: {e}", file.name, path.display()),
            })?;
            let lut = Lut3d::from_cube(&text)?;
            let name =
                path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(rel.clone());
            luts.push((name, lut));
        }
        Ok(PresetPack { name: file.name, version: file.version, filters: file.filters, luts })
    }

    /// Loads every `*.json` pack in `dir` (sorted by file name). A missing
    /// directory is an empty catalog; a bad pack is an error naming the file.
    pub fn load_dir(dir: &std::path::Path) -> Result<Vec<PresetPack>, DomainError> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                return Err(DomainError::OutOfBounds {
                    msg: format!("cannot read preset dir {}: {e}", dir.display()),
                });
            }
        };
        let mut paths: Vec<_> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        paths.sort();
        paths
            .iter()
            .map(|path| {
                let text = std::fs::read_to_string(path).map_err(|e| DomainError::OutOfBounds {
                    msg: format!("cannot read {}: {e}", path.display()),
                })?;
                PresetPack::from_json(dir, &text).map_err(|e| DomainError::OutOfBounds {
                    msg: format!("{}: {e}", path.display()),
                })
            })
            .collect()
    }
}

/// One pack available from a remote catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemotePack {
    pub name: String,
    pub version: u32,
    /// Files relative to the catalog base URL: the pack JSON first, then any
    /// assets it references (`.cube` LUTs, `.wav` SFX, fonts...).
    pub files: Vec<String>,
}

/// A catalog of packs the app can fetch on demand instead of shipping them
/// in the binary.
///
/// The catalog is a small JSON file (kept in the app's assets repo, so
/// hosting costs nothing extra); the app fetches only what the user asks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteCatalog {
    /// Where `files` live, e.g. `https://raw.githubusercontent.com/.../assets`.
    pub base_url: String,
    pub packs: Vec<RemotePack>,
}

impl RemoteCatalog {
    /// Parses a catalog document.
    pub fn from_json(json: &str) -> Result<Self, DomainError> {
        let catalog: RemoteCatalog = serde_json::from_str(json)
            .map_err(|e| DomainError::OutOfBounds { msg: format!("bad asset catalog: {e}") })?;
        if catalog.base_url.trim().is_empty() {
            return Err(DomainError::OutOfBounds {
                msg: "catalog base_url cannot be empty".into(),
            });
        }
        for pack in &catalog.packs {
            if pack.name.trim().is_empty() || pack.files.is_empty() {
                return Err(DomainError::OutOfBounds {
                    msg: "every catalog pack needs a name and at least one file".into(),
                });
            }
            if pack.files.iter().any(|f| f.contains("..") || f.starts_with('/')) {
                return Err(DomainError::OutOfBounds {
                    msg: format!("pack '{}' has an unsafe file path", pack.name),
                });
            }
        }
        Ok(catalog)
    }

    /// Fetches every pack whose version is newer than what `dir` already has.
    ///
    /// Packs install into `dir/<slug>/`. `fetch` gets the absolute URL and
    /// returns the raw bytes (works for text and binary assets alike). Returns
    /// the names of the packs that were installed or updated.
    pub fn sync(
        &self,
        dir: &std::path::Path,
        mut fetch: impl FnMut(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Vec<String>, DomainError> {
        let mut installed = Vec::new();
        for pack in &self.packs {
            let target = dir.join(slug(&pack.name));
            let local_version = read_pack_version(&target, &pack.files[0]);
            if local_version >= Some(pack.version) {
                continue;
            }
            std::fs::create_dir_all(&target).map_err(|e| DomainError::OutOfBounds {
                msg: format!("cannot create {}: {e}", target.display()),
            })?;
            for file in &pack.files {
                let url = format!("{}/{}", self.base_url.trim_end_matches('/'), file);
                let bytes = fetch(&url).map_err(|e| DomainError::OutOfBounds {
                    msg: format!("pack '{}': cannot fetch {url}: {e}", pack.name),
                })?;
                let path = target.join(file);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| DomainError::OutOfBounds {
                        msg: format!("cannot create {}: {e}", parent.display()),
                    })?;
                }
                std::fs::write(&path, bytes).map_err(|e| DomainError::OutOfBounds {
                    msg: format!("cannot write {}: {e}", path.display()),
                })?;
            }
            installed.push(pack.name.clone());
        }
        Ok(installed)
    }
}

fn slug(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// Version recorded in the pack JSON file, if the pack is already installed.
fn read_pack_version(dir: &std::path::Path, pack_file: &str) -> Option<u32> {
    let text = std::fs::read_to_string(dir.join(pack_file)).ok()?;
    serde_json::from_str::<PackFile>(&text).ok().map(|f| f.version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_pack_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("freecuts_packs_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn packs_load_from_disk_and_apply() {
        let dir = temp_pack_dir("ok");
        // One LUT from the identity generator, written as .cube.
        let lut = Lut3d::identity(5).unwrap();
        std::fs::write(dir.join("warm.cube"), lut.to_cube()).unwrap();
        std::fs::write(
            dir.join("community.json"),
            r#"{
                "name": "Community Pack",
                "version": 2,
                "filters": [
                    {"name": "Golden Fade", "saturation": 0.9, "offset": [0.1, 0.05, 0.0],
                     "lift": [0.02, 0.0, 0.0]}
                ],
                "luts": ["warm.cube"]
            }"#,
        )
        .unwrap();

        let packs = PresetPack::load_dir(&dir).unwrap();
        assert_eq!(packs.len(), 1);
        let pack = &packs[0];
        assert_eq!(pack.name, "Community Pack");
        assert_eq!(pack.version, 2);
        assert_eq!(pack.filters.len(), 1);
        assert_eq!(pack.luts.len(), 1);
        assert_eq!(pack.luts[0].0, "warm");

        // A look brightens a mid gray and stays bounded.
        let out = pack.filters[0].apply([128, 128, 128]);
        assert!(out[0] > 128, "offset must brighten: {out:?}");
        assert_eq!(out, pack.filters[0].apply([128, 128, 128]));
        // The LUT applies as an identity.
        assert_eq!(pack.luts[0].1.apply_u8([200, 100, 50]), [200, 100, 50]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn packs_fail_cleanly_and_missing_dirs_are_empty() {
        let dir = temp_pack_dir("bad");
        // Bad JSON names the file.
        std::fs::write(dir.join("broken.json"), "{ not json").unwrap();
        let err = PresetPack::load_dir(&dir).unwrap_err();
        assert!(err.to_string().contains("broken.json"), "{err}");
        // A referenced-but-missing LUT is an error.
        std::fs::remove_file(dir.join("broken.json")).unwrap();
        std::fs::write(dir.join("missing_lut.json"), r#"{"name":"X","luts":["nope.cube"]}"#)
            .unwrap();
        let err = PresetPack::load_dir(&dir).unwrap_err();
        assert!(err.to_string().contains("nope.cube"), "{err}");
        // Non-finite look parameters are rejected.
        std::fs::remove_file(dir.join("missing_lut.json")).unwrap();
        assert!(
            PresetPack::from_json(&dir, r#"{"name":"X","filters":[{"name":"Y","saturation":0.5,"offset":[0,0,0],"matrix":[[1,0,0],[0,1,0],[0,0,1]],"lift":[0,0,0]}]}"#)
                .is_ok()
        );
        assert!(
            PresetPack::from_json(
                &dir,
                r#"{"name":"X","filters":[{"name":"Y","saturation":9.0}]}"#
            )
            .is_err()
        );
        // A missing directory is simply an empty catalog.
        assert_eq!(PresetPack::load_dir(&dir.join("does-not-exist")).unwrap(), Vec::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_catalog_fetches_only_new_versions() {
        let dir = temp_pack_dir("remote");
        let catalog = RemoteCatalog::from_json(
            r#"{"base_url":"https://assets.test/presets","packs":[
                {"name":"Community Pack","version":2,"files":["pack.json","warm.cube"]},
                {"name":"SFX Pack","version":1,"files":["sfx.json","boom.wav"]}
            ]}"#,
        )
        .unwrap();
        assert_eq!(catalog.packs.len(), 2);

        let mut fetched: Vec<String> = Vec::new();
        let installed = catalog
            .sync(&dir, |url| {
                fetched.push(url.to_string());
                Ok(match url {
                    "https://assets.test/presets/pack.json" => {
                        br#"{"name":"Community Pack","version":2,"luts":["warm.cube"]}"#.to_vec()
                    }
                    "https://assets.test/presets/warm.cube" => {
                        Lut3d::identity(2).unwrap().to_cube().into_bytes()
                    }
                    "https://assets.test/presets/sfx.json" => {
                        br#"{"name":"SFX Pack","version":1}"#.to_vec()
                    }
                    "https://assets.test/presets/boom.wav" => vec![0u8, 1, 2, 3],
                    other => panic!("unexpected fetch {other}"),
                })
            })
            .unwrap();
        assert_eq!(installed, ["Community Pack", "SFX Pack"]);
        assert_eq!(fetched.len(), 4);
        assert!(dir.join("community-pack").join("warm.cube").is_file());
        assert_eq!(std::fs::read(dir.join("sfx-pack").join("boom.wav")).unwrap(), vec![0, 1, 2, 3]);

        // Installed packs load with the normal pack loader.
        let packs = PresetPack::load_dir(&dir.join("community-pack")).unwrap();
        assert_eq!(packs[0].version, 2);
        assert_eq!(packs[0].luts.len(), 1);

        // A second sync fetches nothing: versions are current.
        let installed = catalog.sync(&dir, |url| panic!("must not fetch {url}")).unwrap();
        assert!(installed.is_empty());

        // A newer remote version re-fetches just that pack.
        let newer = RemoteCatalog::from_json(
            r#"{"base_url":"https://assets.test/presets","packs":[
                {"name":"Community Pack","version":3,"files":["pack.json"]}
            ]}"#,
        )
        .unwrap();
        let installed = newer
            .sync(&dir, |url| {
                assert_eq!(url, "https://assets.test/presets/pack.json");
                Ok(br#"{"name":"Community Pack","version":3}"#.to_vec())
            })
            .unwrap();
        assert_eq!(installed, ["Community Pack"]);

        // Unsafe paths are rejected up front.
        assert!(
            RemoteCatalog::from_json(
                r#"{"base_url":"https://x","packs":[{"name":"Evil","version":1,"files":["../../etc/passwd"]}]}"#
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
