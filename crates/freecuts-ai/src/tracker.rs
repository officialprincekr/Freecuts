//! Motion tracking adapters (#35): OpenCV CSRT/KCF runtime probe + pure-Rust
//! deterministic ZNCC (Zero-Mean Normalized Cross-Correlation) and SSD template
//! tracker fallback implemented from first principles.

use crate::error::AiError;
use crate::job::{CancelToken, Progress, ProgressFn};
use crate::runtime::{ProbeEnv, RuntimeCapability, RuntimeKind};
use freecuts_core::{
    Frame, MotionTrackAttachment, MotionTrackTarget, MotionTrackerKind, TrackedBbox,
};
use serde::{Deserialize, Serialize};

/// Row-major 8-bit luma frame buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LumaFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl LumaFrame {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Result<Self, AiError> {
        if width == 0 || height == 0 {
            return Err(AiError::InvalidInput { msg: "frame dimensions must be > 0".into() });
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| AiError::InvalidInput { msg: "frame dimensions overflow".into() })?;
        if data.len() != expected {
            return Err(AiError::InvalidInput {
                msg: format!("luma buffer length {} != {}x{}", data.len(), width, height),
            });
        }
        Ok(LumaFrame { width, height, data })
    }

    /// Deterministic integer BT.601 luma conversion: `(77*R + 150*G + 29*B) >> 8`.
    pub fn from_rgb24(width: u32, height: u32, rgb: &[u8]) -> Result<Self, AiError> {
        if width == 0 || height == 0 {
            return Err(AiError::InvalidInput { msg: "frame dimensions must be > 0".into() });
        }
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| AiError::InvalidInput { msg: "frame dimensions overflow".into() })?;
        let expected = pixels
            .checked_mul(3)
            .ok_or_else(|| AiError::InvalidInput { msg: "rgb buffer size overflow".into() })?;
        if rgb.len() != expected {
            return Err(AiError::InvalidInput {
                msg: format!("rgb24 buffer length {} != {}x{}x3", rgb.len(), width, height),
            });
        }
        let mut data = Vec::with_capacity(pixels);
        for px in rgb.as_chunks::<3>().0 {
            let y = (77 * px[0] as u32 + 150 * px[1] as u32 + 29 * px[2] as u32) >> 8;
            data.push(y as u8);
        }
        Ok(LumaFrame { width, height, data })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackBbox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl TrackBbox {
    pub fn center(self) -> (u32, u32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }

    pub fn validate(self, frame_w: u32, frame_h: u32) -> Result<(), AiError> {
        if self.width == 0 || self.height == 0 {
            return Err(AiError::InvalidInput { msg: "track bbox must have positive size".into() });
        }
        let right = self.x.checked_add(self.width);
        let bottom = self.y.checked_add(self.height);
        if right.is_none_or(|r| r > frame_w) || bottom.is_none_or(|b| b > frame_h) {
            return Err(AiError::InvalidInput { msg: "track bbox exceeds frame bounds".into() });
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackerAlgorithm {
    OpenCvCsrt,
    OpenCvKcf,
    PureRustNcc,
    PureRustSsd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchMetric {
    /// Zero-Mean Normalized Cross-Correlation (brightness/contrast invariant).
    #[default]
    Ncc,
    /// Sum of Squared Differences (exact intensity match).
    Ssd,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackConfig {
    pub search_radius_px: u32,
    /// Confidence threshold in `[0.0, 1.0]` below which `TrackPoint.valid` is `false`.
    pub min_confidence: f32,
    pub metric: MatchMetric,
}

impl Default for TrackConfig {
    fn default() -> Self {
        TrackConfig { search_radius_px: 24, min_confidence: 0.65, metric: MatchMetric::Ncc }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackPoint {
    pub frame: Frame,
    pub bbox: TrackBbox,
    /// Confidence in `[0.0, 1.0]`.
    pub confidence: f32,
    pub valid: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackResult {
    pub algorithm: TrackerAlgorithm,
    pub points: Vec<TrackPoint>,
    /// Non-empty when degraded (e.g. OpenCV missing -> pure-Rust fallback).
    pub warnings: Vec<String>,
}

impl TrackResult {
    /// Converts pixel-space tracking output into a normalized `[0.0, 1.0]`
    /// [`MotionTrackAttachment`] suitable for `Clip::motion_track` (#35).
    pub fn to_motion_track_attachment(
        &self,
        target_id: u64,
        target: MotionTrackTarget,
        frame_w: u32,
        frame_h: u32,
    ) -> Result<MotionTrackAttachment, AiError> {
        if frame_w == 0 || frame_h == 0 {
            return Err(AiError::InvalidInput { msg: "frame dimensions must be > 0".into() });
        }
        if self.points.is_empty() {
            return Err(AiError::InvalidInput {
                msg: "cannot attach empty tracking result".into(),
            });
        }
        let tracker = match self.algorithm {
            TrackerAlgorithm::OpenCvCsrt => MotionTrackerKind::Csrt,
            TrackerAlgorithm::OpenCvKcf => MotionTrackerKind::Kcf,
            TrackerAlgorithm::PureRustNcc | TrackerAlgorithm::PureRustSsd => {
                MotionTrackerKind::NccFallback
            }
        };
        let fw = frame_w as f32;
        let fh = frame_h as f32;
        let keyframes = self
            .points
            .iter()
            .map(|p| TrackedBbox {
                frame: p.frame,
                x: (p.bbox.x as f32 / fw).clamp(0.0, 1.0),
                y: (p.bbox.y as f32 / fh).clamp(0.0, 1.0),
                width: (p.bbox.width as f32 / fw).clamp(1e-6, 1.0),
                height: (p.bbox.height as f32 / fh).clamp(1e-6, 1.0),
                confidence: p.confidence.clamp(0.0, 1.0),
            })
            .collect();
        Ok(MotionTrackAttachment {
            target_id,
            tracker,
            target,
            keyframes,
            attach_position: true,
            attach_scale: false,
            attach_rotation: false,
        })
    }
}

pub trait TrackerAdapter {
    fn id(&self) -> &str;
    fn probe(&self, env: &ProbeEnv) -> RuntimeCapability;
    fn track_region(
        &self,
        frames: &[LumaFrame],
        initial_bbox: TrackBbox,
        start_frame: Frame,
        config: &TrackConfig,
        cancel: &CancelToken,
        on_progress: Option<ProgressFn<'_>>,
    ) -> Result<TrackResult, AiError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenCvAlgorithm {
    Csrt,
    Kcf,
}

#[derive(Clone, Debug)]
pub struct OpenCvTrackerAdapter {
    pub algorithm: OpenCvAlgorithm,
    env: ProbeEnv,
}

impl OpenCvTrackerAdapter {
    pub fn new(algorithm: OpenCvAlgorithm) -> Self {
        OpenCvTrackerAdapter { algorithm, env: ProbeEnv::default() }
    }

    pub fn with_env(mut self, env: ProbeEnv) -> Self {
        self.env = env;
        self
    }
}

impl TrackerAdapter for OpenCvTrackerAdapter {
    fn id(&self) -> &str {
        match self.algorithm {
            OpenCvAlgorithm::Csrt => "opencv-csrt",
            OpenCvAlgorithm::Kcf => "opencv-kcf",
        }
    }

    fn probe(&self, env: &ProbeEnv) -> RuntimeCapability {
        let bin = env.has_executable("FREECUTS_OPENCV_BIN", &["opencv_version"]);
        let lib = env.has_library(
            "FREECUTS_OPENCV_LIB",
            &[
                "libopencv_tracking.so",
                "libopencv_video.so",
                "opencv_tracking4.dll",
                "libopencv_tracking.dylib",
            ],
        );
        let available = bin.is_some() && lib.is_some();
        RuntimeCapability {
            adapter_id: self.id().to_string(),
            runtime: RuntimeKind::OpenCvCsrtKcf,
            available,
            model_status: None,
            fallback_available: true,
            reason: if available {
                "OpenCV tracking runtime detected".into()
            } else {
                "OpenCV CSRT/KCF runtime (libopencv_tracking / opencv_version) not installed".into()
            },
            install_hint: Some(
                "Install OpenCV contrib tracking (CSRT/KCF) or use PureRustTemplateTracker".into(),
            ),
        }
    }

    fn track_region(
        &self,
        _frames: &[LumaFrame],
        _initial_bbox: TrackBbox,
        _start_frame: Frame,
        _config: &TrackConfig,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<TrackResult, AiError> {
        cancel.check("opencv_track_region")?;
        let cap = self.probe(&self.env);
        let reason = if cap.available {
            "OpenCV native C-ABI bridge is disabled in pure-Rust build".to_string()
        } else {
            cap.reason
        };
        Err(AiError::RuntimeUnavailable {
            runtime: "OpenCV CSRT/KCF".into(),
            feature: "motion-tracking (#35)".into(),
            reason,
            fallback: Some("PureRustTemplateTracker (ZNCC/SSD)".into()),
            install_hint: cap.install_hint.unwrap_or_default(),
        })
    }
}

/// First-principles deterministic 2D integral-image ZNCC / SSD template tracker.
#[derive(Clone, Copy, Debug, Default)]
pub struct PureRustTemplateTracker {
    pub metric: MatchMetric,
}

impl PureRustTemplateTracker {
    pub fn new(metric: MatchMetric) -> Self {
        PureRustTemplateTracker { metric }
    }
}

impl TrackerAdapter for PureRustTemplateTracker {
    fn id(&self) -> &str {
        match self.metric {
            MatchMetric::Ncc => "pure-rust-zncc",
            MatchMetric::Ssd => "pure-rust-ssd",
        }
    }

    fn probe(&self, _env: &ProbeEnv) -> RuntimeCapability {
        RuntimeCapability {
            adapter_id: self.id().to_string(),
            runtime: RuntimeKind::PureRustFallback,
            available: true,
            model_status: None,
            fallback_available: false,
            reason: "pure-Rust integral-image ZNCC/SSD tracker always available".into(),
            install_hint: None,
        }
    }

    fn track_region(
        &self,
        frames: &[LumaFrame],
        initial_bbox: TrackBbox,
        start_frame: Frame,
        config: &TrackConfig,
        cancel: &CancelToken,
        mut on_progress: Option<ProgressFn<'_>>,
    ) -> Result<TrackResult, AiError> {
        cancel.check("track_region")?;
        if !config.min_confidence.is_finite() || !(0.0..=1.0).contains(&config.min_confidence) {
            return Err(AiError::InvalidInput {
                msg: "min_confidence must be finite in 0.0..=1.0".into(),
            });
        }
        let algorithm = match self.metric {
            MatchMetric::Ncc => TrackerAlgorithm::PureRustNcc,
            MatchMetric::Ssd => TrackerAlgorithm::PureRustSsd,
        };
        if frames.is_empty() {
            return Ok(TrackResult { algorithm, points: Vec::new(), warnings: Vec::new() });
        }

        let w = frames[0].width;
        let h = frames[0].height;
        for (idx, f) in frames.iter().enumerate() {
            if f.width != w || f.height != h {
                return Err(AiError::InvalidInput {
                    msg: format!("frame {idx} dimensions {}x{} != {w}x{h}", f.width, f.height),
                });
            }
        }
        initial_bbox.validate(w, h)?;

        let tw = initial_bbox.width as usize;
        let th = initial_bbox.height as usize;
        let w_usize = w as usize;
        let n_pixels = (tw * th) as i128;

        // Extract template patch from frame 0 and precompute its sums.
        let mut template = Vec::with_capacity(tw * th);
        let mut sum_t: i128 = 0;
        let mut sum_tt: i128 = 0;
        for j in 0..th {
            let row_start = (initial_bbox.y as usize + j) * w_usize + initial_bbox.x as usize;
            for i in 0..tw {
                let val = frames[0].data[row_start + i];
                template.push(val);
                let v = val as i128;
                sum_t += v;
                sum_tt += v * v;
            }
        }
        let var_term_t = (n_pixels * sum_tt - sum_t * sum_t).max(0);

        let mut points = Vec::with_capacity(frames.len());
        points.push(TrackPoint {
            frame: start_frame,
            bbox: initial_bbox,
            confidence: 1.0,
            valid: true,
        });
        if let Some(cb) = on_progress.as_deref_mut() {
            cb(&Progress::new("track_region", 1, frames.len()));
        }

        let mut anchor = (initial_bbox.x, initial_bbox.y);
        let max_cx = w - initial_bbox.width;
        let max_cy = h - initial_bbox.height;
        let max_ssd = (n_pixels as f64) * 255.0 * 255.0;

        for (k, frame) in frames.iter().enumerate().skip(1) {
            cancel.check("track_region")?;

            let x_min = anchor.0.saturating_sub(config.search_radius_px);
            let y_min = anchor.1.saturating_sub(config.search_radius_px);
            let x_max = anchor.0.saturating_add(config.search_radius_px).min(max_cx);
            let y_max = anchor.1.saturating_add(config.search_radius_px).min(max_cy);

            let (sat_sum, sat_sq) = if self.metric == MatchMetric::Ncc {
                build_integral_images(frame)
            } else {
                (Vec::new(), Vec::new())
            };

            let mut best_x = anchor.0;
            let mut best_y = anchor.1;
            let mut best_conf = -1.0_f64;
            let mut best_dist = u64::MAX;

            for cy in y_min..=y_max {
                for cx in x_min..=x_max {
                    let conf = match self.metric {
                        MatchMetric::Ncc => {
                            let (sum_p, sum_pp) = rect_sums(
                                &sat_sum,
                                &sat_sq,
                                w_usize + 1,
                                cx as usize,
                                cy as usize,
                                tw,
                                th,
                            );
                            let mut sum_pt: i128 = 0;
                            for j in 0..th {
                                let f_row = (cy as usize + j) * w_usize + cx as usize;
                                let t_row = j * tw;
                                for i in 0..tw {
                                    sum_pt +=
                                        frame.data[f_row + i] as i128 * template[t_row + i] as i128;
                                }
                            }
                            let var_term_p = (n_pixels * sum_pp - sum_p * sum_p).max(0);
                            if var_term_t == 0 && var_term_p == 0 {
                                let diff_mean = (sum_p - sum_t) as f64 / n_pixels as f64;
                                (1.0 - (diff_mean / 255.0).powi(2)).clamp(0.0, 1.0)
                            } else if var_term_t == 0 || var_term_p == 0 {
                                0.0
                            } else {
                                let num = (n_pixels * sum_pt - sum_p * sum_t) as f64;
                                let den = ((var_term_t as f64) * (var_term_p as f64)).sqrt();
                                if den > 0.0 { (num / den).clamp(0.0, 1.0) } else { 0.0 }
                            }
                        }
                        MatchMetric::Ssd => {
                            let mut ssd: u64 = 0;
                            for j in 0..th {
                                let f_row = (cy as usize + j) * w_usize + cx as usize;
                                let t_row = j * tw;
                                for i in 0..tw {
                                    let diff =
                                        frame.data[f_row + i] as i64 - template[t_row + i] as i64;
                                    ssd += (diff * diff) as u64;
                                }
                            }
                            (1.0 - (ssd as f64) / max_ssd).clamp(0.0, 1.0)
                        }
                    };

                    let dist = cx.abs_diff(anchor.0) as u64 + cy.abs_diff(anchor.1) as u64;
                    let strictly_better = conf > best_conf + 1e-12;
                    let tie_better = (conf - best_conf).abs() <= 1e-12
                        && (dist < best_dist
                            || (dist == best_dist
                                && (cy < best_y || (cy == best_y && cx < best_x))));
                    if strictly_better || tie_better {
                        best_conf = conf;
                        best_x = cx;
                        best_y = cy;
                        best_dist = dist;
                    }
                }
            }

            let conf_f32 = best_conf.clamp(0.0, 1.0) as f32;
            let valid = conf_f32 >= config.min_confidence;
            if valid {
                anchor = (best_x, best_y);
            }
            points.push(TrackPoint {
                frame: Frame(start_frame.as_i64() + k as i64),
                bbox: TrackBbox {
                    x: best_x,
                    y: best_y,
                    width: initial_bbox.width,
                    height: initial_bbox.height,
                },
                confidence: conf_f32,
                valid,
            });
            if let Some(cb) = on_progress.as_deref_mut() {
                cb(&Progress::new("track_region", k + 1, frames.len()));
            }
        }

        Ok(TrackResult { algorithm, points, warnings: Vec::new() })
    }
}

fn build_integral_images(frame: &LumaFrame) -> (Vec<u64>, Vec<u64>) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let stride = w + 1;
    let mut sat_sum = vec![0u64; stride * (h + 1)];
    let mut sat_sq = vec![0u64; stride * (h + 1)];
    for y in 0..h {
        let mut row_sum = 0u64;
        let mut row_sq = 0u64;
        for x in 0..w {
            let v = frame.data[y * w + x] as u64;
            row_sum += v;
            row_sq += v * v;
            let idx = (y + 1) * stride + (x + 1);
            let above = y * stride + (x + 1);
            sat_sum[idx] = sat_sum[above] + row_sum;
            sat_sq[idx] = sat_sq[above] + row_sq;
        }
    }
    (sat_sum, sat_sq)
}

fn rect_sums(
    sat_sum: &[u64],
    sat_sq: &[u64],
    stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> (i128, i128) {
    let x1 = x;
    let y1 = y;
    let x2 = x + w;
    let y2 = y + h;
    let tl = y1 * stride + x1;
    let tr = y1 * stride + x2;
    let bl = y2 * stride + x1;
    let br = y2 * stride + x2;
    let sum = sat_sum[br] + sat_sum[tl] - sat_sum[tr] - sat_sum[bl];
    let sq = sat_sq[br] + sat_sq[tl] - sat_sq[tr] - sat_sq[bl];
    (sum as i128, sq as i128)
}

/// Attempts OpenCV CSRT probing and degrades explicitly to [`PureRustTemplateTracker`]
/// when OpenCV is absent or unlinked in pure-Rust builds (#35).
pub fn track_with_fallback(
    env: &ProbeEnv,
    frames: &[LumaFrame],
    initial_bbox: TrackBbox,
    start_frame: Frame,
    config: &TrackConfig,
    cancel: &CancelToken,
    on_progress: Option<ProgressFn<'_>>,
) -> Result<TrackResult, AiError> {
    let opencv = OpenCvTrackerAdapter::new(OpenCvAlgorithm::Csrt).with_env(env.clone());
    let cap = opencv.probe(env);
    let mut result = PureRustTemplateTracker::new(config.metric).track_region(
        frames,
        initial_bbox,
        start_frame,
        config,
        cancel,
        on_progress,
    )?;
    if !cap.available {
        result.warnings.push(format!(
            "OpenCV CSRT/KCF runtime unavailable ({}); degraded to pure-Rust ZNCC/SSD template tracker",
            cap.reason
        ));
    } else {
        result.warnings.push(
            "OpenCV runtime detected on host, using pure-Rust ZNCC/SSD template tracker in zero-FFI build"
                .into(),
        );
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textured_frame(
        w: u32,
        h: u32,
        patch_x: i32,
        patch_y: i32,
        scale: f32,
        bias: f32,
    ) -> LumaFrame {
        let mut data = vec![20u8; (w * h) as usize];
        // Textured background that differs from the target pattern.
        for y in 0..h {
            for x in 0..w {
                data[(y * w + x) as usize] = (((x * 7 + y * 13) % 35) + 10) as u8;
            }
        }
        // High-contrast 12x12 target pattern.
        for j in 0..12i32 {
            for i in 0..12i32 {
                let gx = patch_x + i;
                let gy = patch_y + j;
                if gx >= 0 && gx < w as i32 && gy >= 0 && gy < h as i32 {
                    let base = if (i + j) % 2 == 0 { 220.0 } else { 40.0 } + (i as f32 * 5.0)
                        - (j as f32 * 3.0);
                    let val = (base * scale + bias).clamp(0.0, 255.0) as u8;
                    data[(gy as u32 * w + gx as u32) as usize] = val;
                }
            }
        }
        LumaFrame::new(w, h, data).unwrap()
    }

    #[test]
    fn opencv_adapter_probes_missing_and_returns_runtime_unavailable() {
        let env = ProbeEnv::default();
        let adapter = OpenCvTrackerAdapter::new(OpenCvAlgorithm::Csrt);
        let cap = adapter.probe(&env);
        assert!(!cap.available);
        assert!(cap.fallback_available);
        let f = LumaFrame::new(16, 16, vec![128; 256]).unwrap();
        let err = adapter
            .track_region(
                &[f],
                TrackBbox { x: 2, y: 2, width: 4, height: 4 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap_err();
        assert!(matches!(err, AiError::RuntimeUnavailable { .. }));
        assert!(err.to_string().contains("OpenCV"));
    }

    #[test]
    fn opencv_adapter_probe_detects_injected_fake_runtime() {
        let root = std::env::temp_dir().join(format!("freecuts_cv_probe_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        let lib = root.join("lib");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(bin.join("opencv_version"), b"4.9.0").unwrap();
        std::fs::write(lib.join("libopencv_tracking.so"), b"fake-so").unwrap();
        let env = ProbeEnv { bin_dirs: vec![bin], lib_dirs: vec![lib], ..Default::default() };
        let cap = OpenCvTrackerAdapter::new(OpenCvAlgorithm::Kcf).probe(&env);
        let _ = std::fs::remove_dir_all(&root);
        assert!(cap.available);
    }

    #[test]
    fn pure_rust_ncc_tracks_shifted_textured_patch() {
        let frames = vec![
            textured_frame(64, 64, 20, 20, 1.0, 0.0),
            textured_frame(64, 64, 25, 23, 1.0, 0.0),
            textured_frame(64, 64, 21, 25, 1.0, 0.0),
            textured_frame(64, 64, 21, 19, 1.0, 0.0),
        ];
        let tracker = PureRustTemplateTracker::new(MatchMetric::Ncc);
        let res = tracker
            .track_region(
                &frames,
                TrackBbox { x: 20, y: 20, width: 12, height: 12 },
                Frame(10),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert_eq!(res.algorithm, TrackerAlgorithm::PureRustNcc);
        assert_eq!(res.points.len(), 4);
        assert_eq!((res.points[1].bbox.x, res.points[1].bbox.y), (25, 23));
        assert_eq!((res.points[2].bbox.x, res.points[2].bbox.y), (21, 25));
        assert_eq!((res.points[3].bbox.x, res.points[3].bbox.y), (21, 19));
        assert_eq!(res.points[3].frame, Frame(13));
        assert!(res.points.iter().all(|p| p.confidence > 0.99 && p.valid));

        let attachment =
            res.to_motion_track_attachment(42, MotionTrackTarget::Clip, 64, 64).unwrap();
        assert_eq!(attachment.validate(), Ok(()));
    }

    #[test]
    fn pure_rust_ncc_is_illumination_invariant() {
        let frames = vec![
            textured_frame(64, 64, 20, 20, 1.0, 0.0),
            textured_frame(64, 64, 26, 24, 0.7, 25.0),
        ];
        let ncc = PureRustTemplateTracker::new(MatchMetric::Ncc)
            .track_region(
                &frames,
                TrackBbox { x: 20, y: 20, width: 12, height: 12 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert_eq!((ncc.points[1].bbox.x, ncc.points[1].bbox.y), (26, 24));
        assert!(ncc.points[1].confidence > 0.98);

        let ssd = PureRustTemplateTracker::new(MatchMetric::Ssd)
            .track_region(
                &frames,
                TrackBbox { x: 20, y: 20, width: 12, height: 12 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert!(ssd.points[1].confidence < ncc.points[1].confidence);
    }

    #[test]
    fn pure_rust_ssd_tracks_exact_patch_and_tiebreaks_deterministically() {
        let f = textured_frame(32, 32, 10, 10, 1.0, 0.0);
        let res = PureRustTemplateTracker::new(MatchMetric::Ssd)
            .track_region(
                &[f.clone(), f],
                TrackBbox { x: 10, y: 10, width: 12, height: 12 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert_eq!(res.points[1].bbox, res.points[0].bbox);
        assert!((res.points[1].confidence - 1.0).abs() < 1e-6);
    }

    #[test]
    fn tracker_clamps_search_window_at_frame_borders() {
        let f0 = textured_frame(32, 32, 0, 0, 1.0, 0.0);
        let f1 = textured_frame(32, 32, 20, 20, 1.0, 0.0);
        let tracker = PureRustTemplateTracker::new(MatchMetric::Ncc);
        let r0 = tracker
            .track_region(
                &[f0.clone(), f0],
                TrackBbox { x: 0, y: 0, width: 12, height: 12 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert_eq!((r0.points[1].bbox.x, r0.points[1].bbox.y), (0, 0));

        let r1 = tracker
            .track_region(
                &[f1.clone(), f1],
                TrackBbox { x: 20, y: 20, width: 12, height: 12 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert_eq!((r1.points[1].bbox.x, r1.points[1].bbox.y), (20, 20));
    }

    #[test]
    fn tracker_handles_flat_patch_and_occlusion_without_nan() {
        let flat = LumaFrame::new(32, 32, vec![50u8; 32 * 32]).unwrap();
        let res = PureRustTemplateTracker::new(MatchMetric::Ncc)
            .track_region(
                &[flat.clone(), flat],
                TrackBbox { x: 4, y: 4, width: 8, height: 8 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert!(res.points.iter().all(|p| p.confidence.is_finite()));

        // Occlusion on frame 1 (uniform zero), re-acquired on frame 2.
        let f0 = textured_frame(48, 48, 12, 12, 1.0, 0.0);
        let occ = LumaFrame::new(48, 48, vec![0u8; 48 * 48]).unwrap();
        let f2 = textured_frame(48, 48, 16, 14, 1.0, 0.0);
        let res = PureRustTemplateTracker::new(MatchMetric::Ncc)
            .track_region(
                &[f0, occ, f2],
                TrackBbox { x: 12, y: 12, width: 12, height: 12 },
                Frame(0),
                &TrackConfig::default(),
                &CancelToken::new(),
                None,
            )
            .unwrap();
        assert!(!res.points[1].valid);
        assert!(res.points[2].valid);
        assert_eq!((res.points[2].bbox.x, res.points[2].bbox.y), (16, 14));
    }

    #[test]
    fn tracker_respects_cancel_token_and_progress_and_empty_frames() {
        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert!(matches!(
            PureRustTemplateTracker::default().track_region(
                &[],
                TrackBbox { x: 0, y: 0, width: 4, height: 4 },
                Frame(0),
                &TrackConfig::default(),
                &cancelled,
                None,
            ),
            Err(AiError::Cancelled { .. })
        ));

        let rgb = vec![100u8; 16 * 16 * 3];
        let luma = LumaFrame::from_rgb24(16, 16, &rgb).unwrap();
        let mut last_pct = 0u8;
        let mut cb = |p: &Progress| {
            last_pct = p.percent();
        };
        let res = track_with_fallback(
            &ProbeEnv::default(),
            &[luma.clone(), luma],
            TrackBbox { x: 2, y: 2, width: 4, height: 4 },
            Frame(0),
            &TrackConfig::default(),
            &CancelToken::new(),
            Some(&mut cb),
        )
        .unwrap();
        assert_eq!(last_pct, 100);
        assert!(!res.warnings.is_empty());
        assert!(res.warnings[0].contains("degraded"));
    }
}
