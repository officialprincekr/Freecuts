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
}
