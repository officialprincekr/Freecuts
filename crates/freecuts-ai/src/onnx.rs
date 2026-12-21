//! ONNX Runtime backend: the real inference path behind the model adapters.
//!
//! `freecuts-ai` stays useful without models (offline "no model installed"
//! path), but when ONNX Runtime and a model are present this module executes
//! actual inference. The MNIST fixture in tests proves the backend runs.

use crate::error::AiError;
use crate::matting::{RgbFrame, bilinear_resize_f32};
use crate::tracker::LumaFrame;
use std::path::Path;

/// Typed input tensor data for multi-input ONNX runs.
#[derive(Clone, Debug)]
pub enum TensorData {
    F32(Vec<f32>),
    I64(Vec<i64>),
}

/// A loaded ONNX model. Sessions are not `Sync`, so callers hold one per job.
pub struct OnnxSession {
    session: ort::session::Session,
    env: &'static ort::environment::Environment,
}

fn environment() -> &'static ort::environment::Environment {
    static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
    ENV.get_or_init(|| {
        ort::init()
            .with_name("freecuts")
            .with_telemetry(false)
            .build()
            .expect("ONNX Runtime environment")
    })
}

impl OnnxSession {
    /// Loads a model from disk.
    pub fn from_file(path: &Path) -> Result<Self, AiError> {
        if !path.exists() {
            return Err(AiError::ModelNotInstalled {
                model_id: path.display().to_string(),
                hint: "install the model from models/manifest.json".into(),
            });
        }
        let env = environment();
        let session = ort::session::Session::builder(env)
            .and_then(|mut b| b.commit_from_file(path))
            .map_err(|e| AiError::RuntimeUnavailable {
                runtime: "ONNX Runtime".into(),
                feature: "onnx inference".into(),
                reason: e.to_string(),
                fallback: None,
                install_hint: "Install ONNX Runtime (the ort crate ships prebuilt binaries)".into(),
            })?;
        Ok(OnnxSession { session, env })
    }

    pub fn input_names(&self) -> Vec<String> {
        self.session.inputs().iter().map(|i| i.name().to_string()).collect()
    }

    pub fn output_names(&self) -> Vec<String> {
        self.session.outputs().iter().map(|o| o.name().to_string()).collect()
    }

    /// Runs a single f32 tensor through the model and returns the f32 output.
    pub fn run_f32(
        &mut self,
        input_name: &str,
        shape: Vec<usize>,
        data: Vec<f32>,
        output_name: &str,
    ) -> Result<Vec<f32>, AiError> {
        let tensor = ort::value::Tensor::from_array((shape, data))
            .map_err(|e| AiError::InvalidInput { msg: format!("bad input tensor: {e}") })?;
        let outputs = self.session.run(ort::inputs![input_name => tensor]).map_err(|e| {
            AiError::RuntimeUnavailable {
                runtime: "ONNX Runtime".into(),
                feature: "onnx inference".into(),
                reason: e.to_string(),
                fallback: None,
                install_hint: "Check that the model and input names match".into(),
            }
        })?;
        let (_, values) = outputs[output_name]
            .try_extract_tensor::<f32>()
            .map_err(|e| AiError::InvalidInput { msg: format!("bad output tensor: {e}") })?;
        Ok(values.to_vec())
    }

    /// Runs the model with multiple named inputs and returns multiple named outputs.
    /// Each entry in `inputs` maps an input name to a (shape, data) tuple.
    /// Returns a map of output name -> Vec<f32>.
    pub fn run<'a>(
        &mut self,
        inputs: &[(&'a str, Vec<usize>, TensorData)],
        output_names: &[&'a str],
    ) -> Result<Vec<(&'a str, Vec<f32>)>, AiError> {
        // Build the input list for session.run; tensors of different element
        // types are upcast to the type-erased dynamic tensor.
        use ort::session::SessionInputValue;
        let input_tensors: Vec<(String, SessionInputValue<'_>)> = inputs
            .iter()
            .map(|(name, shape, data)| {
                let bad = |e: ort::Error| AiError::InvalidInput {
                    msg: format!("bad input tensor for {name}: {e}"),
                };
                let value: SessionInputValue = match data {
                    TensorData::F32(d) => {
                        ort::value::Tensor::from_array((shape.clone(), d.clone()))
                            .map_err(bad)?
                            .upcast()
                            .into()
                    }
                    TensorData::I64(d) => {
                        ort::value::Tensor::from_array((shape.clone(), d.clone()))
                            .map_err(bad)?
                            .upcast()
                            .into()
                    }
                };
                Ok((name.to_string(), value))
            })
            .collect::<Result<Vec<_>, AiError>>()?;

        let outputs = self.session.run(input_tensors).map_err(|e| AiError::RuntimeUnavailable {
            runtime: "ONNX Runtime".into(),
            feature: "onnx inference".into(),
            reason: e.to_string(),
            fallback: None,
            install_hint: "Check that the model and input names match".into(),
        })?;

        // Extract requested output tensors
        let mut results = Vec::with_capacity(output_names.len());
        for name in output_names {
            let output_tensor = outputs.get(name).ok_or_else(|| AiError::InvalidInput {
                msg: format!("output '{}' not found in model outputs", name),
            })?;
            let (_, values) = output_tensor.try_extract_tensor::<f32>().map_err(|e| {
                AiError::InvalidInput { msg: format!("bad output tensor for '{}': {e}", name) }
            })?;
            results.push((*name, values.to_vec()));
        }
        Ok(results)
    }

    pub fn env(&self) -> &'static ort::environment::Environment {
        self.env
    }
}

/// Resolves a model install path to an actual `.onnx` file.
///
/// Model manifests point at a model directory (`models/<id>`), so when `path`
/// is a directory the first `*.onnx` file inside (sorted, deterministic) is
/// used. A direct file path is returned unchanged.
pub fn resolve_onnx_model(path: &Path) -> Result<std::path::PathBuf, AiError> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    if path.is_dir() {
        let mut candidates: Vec<std::path::PathBuf> = std::fs::read_dir(path)
            .map_err(|e| AiError::InvalidInput {
                msg: format!("cannot read model directory {}: {e}", path.display()),
            })?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "onnx"))
            .collect();
        candidates.sort();
        if let Some(first) = candidates.into_iter().next() {
            return Ok(first);
        }
    }
    Err(AiError::ModelNotInstalled {
        model_id: path.display().to_string(),
        hint: "place the model's .onnx file in the model directory".into(),
    })
}

/// Real-time Video Matting (RVM) session.
///
/// Wraps an `rvm_mobilenetv3` ONNX export: each call feeds the RGB source plus
/// the four recurrent state tensors, and carries the returned states into the
/// next frame so mattes stay stable across a clip. Call [`RvmSession::reset`]
/// when the clip changes.
///
/// Frames may be any size; they are bilinearly resized to the session size
/// (both dimensions must be multiples of 32, the model's deepest stride).
pub struct RvmSession {
    session: OnnxSession,
    height: usize,
    width: usize,
    /// Source downsampling ratio fed to the model. Keep at 1.0 when feeding
    /// full-resolution frames (the model then skips its internal downscale).
    downsample_ratio: f32,
    /// r1..r4 recurrent states, carried between frames.
    states: [Vec<f32>; 4],
}

/// Recurrent state channel counts for r1..r4.
const RVM_STATE_CHANNELS: [usize; 4] = [16, 20, 40, 64];
/// Recurrent state spatial divisors for r1..r4 (H/2, H/4, H/8, H/16),
/// matching the decoder feature resolutions of this export.
const RVM_STATE_DIVISORS: [usize; 4] = [2, 4, 8, 16];

impl RvmSession {
    /// Loads an RVM ONNX model and prepares a session for `height` x `width`
    /// frames. Both dimensions must be multiples of 32.
    pub fn from_file(model_path: &Path, height: usize, width: usize) -> Result<Self, AiError> {
        if height == 0 || width == 0 || !height.is_multiple_of(32) || !width.is_multiple_of(32) {
            return Err(AiError::InvalidInput {
                msg: format!("RVM frame size {width}x{height} must be non-zero multiples of 32"),
            });
        }
        let session = OnnxSession::from_file(model_path)?;
        let mut rvm = RvmSession {
            session,
            height,
            width,
            downsample_ratio: 1.0,
            states: Default::default(),
        };
        rvm.reset();
        Ok(rvm)
    }

    /// Sets the source downsampling ratio fed to the model (default 1.0).
    pub fn with_downsample_ratio(mut self, ratio: f32) -> Self {
        if ratio.is_finite() && ratio > 0.0 {
            self.downsample_ratio = ratio;
        }
        self
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn width(&self) -> usize {
        self.width
    }

    /// Clears the recurrent states - call when starting a new clip.
    pub fn reset(&mut self) {
        self.states = std::array::from_fn(|i| {
            let len = RVM_STATE_CHANNELS[i]
                * (self.height / RVM_STATE_DIVISORS[i])
                * (self.width / RVM_STATE_DIVISORS[i]);
            vec![0.0f32; len]
        });
    }

    /// Runs one frame through the model and returns the soft alpha matte
    /// (`pha`, one f32 per pixel in `[0, 1]`, row-major at session size).
    ///
    /// The recurrent states are updated in place for the next frame.
    pub fn process(&mut self, frame: &LumaFrame) -> Result<Vec<f32>, AiError> {
        let src = self.rgb_source(frame);
        let (h, w) = (self.height, self.width);

        let mut inputs: Vec<(&str, Vec<usize>, TensorData)> = Vec::with_capacity(6);
        inputs.push(("src", vec![1, 3, h, w], TensorData::F32(src)));
        for (i, name) in ["r1i", "r2i", "r3i", "r4i"].iter().enumerate() {
            let div = RVM_STATE_DIVISORS[i];
            inputs.push((
                name,
                vec![1, RVM_STATE_CHANNELS[i], h / div, w / div],
                TensorData::F32(self.states[i].clone()),
            ));
        }
        inputs.push(("downsample_ratio", vec![1], TensorData::F32(vec![self.downsample_ratio])));

        let outputs = self.session.run(&inputs, &["pha", "r1o", "r2o", "r3o", "r4o"])?;

        let mut alpha = Vec::new();
        for (name, values) in outputs {
            match name {
                "pha" => alpha = values,
                "r1o" => self.states[0] = values,
                "r2o" => self.states[1] = values,
                "r3o" => self.states[2] = values,
                "r4o" => self.states[3] = values,
                _ => {}
            }
        }
        if alpha.len() != h * w {
            return Err(AiError::InvalidInput {
                msg: format!("RVM alpha has {} values, expected {}", alpha.len(), h * w),
            });
        }
        // `pha` is already sigmoid-activated by the model; clamp for safety.
        for a in &mut alpha {
            *a = a.clamp(0.0, 1.0);
        }
        Ok(alpha)
    }

    /// Bilinearly resizes the luma frame to the session size and expands it to
    /// an NCHW RGB tensor in `[0, 1]` (gray input, r = g = b).
    fn rgb_source(&self, frame: &LumaFrame) -> Vec<f32> {
        let (sw, sh) = (frame.width as usize, frame.height as usize);
        let (dw, dh) = (self.width, self.height);
        let plane = dw * dh;
        let mut out = vec![0.0f32; 3 * plane];
        let x_scale = if dw > 1 { (sw as f32) / (dw as f32) } else { 0.0 };
        let y_scale = if dh > 1 { (sh as f32) / (dh as f32) } else { 0.0 };
        for y in 0..dh {
            let sy = (y as f32) * y_scale;
            let y0 = (sy as usize).min(sh - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let fy = sy - (y0 as f32);
            for x in 0..dw {
                let sx = (x as f32) * x_scale;
                let x0 = (sx as usize).min(sw - 1);
                let x1 = (x0 + 1).min(sw - 1);
                let fx = sx - (x0 as f32);
                let p00 = frame.data[y0 * sw + x0] as f32;
                let p10 = frame.data[y0 * sw + x1] as f32;
                let p01 = frame.data[y1 * sw + x0] as f32;
                let p11 = frame.data[y1 * sw + x1] as f32;
                let top = p00 + (p10 - p00) * fx;
                let bottom = p01 + (p11 - p01) * fx;
                let value = (top + (bottom - top) * fy) / 255.0;
                let i = y * dw + x;
                out[i] = value;
                out[plane + i] = value;
                out[2 * plane + i] = value;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mnist() -> Option<OnnxSession> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/mnist-12.onnx");
        match OnnxSession::from_file(&path) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("ONNX Runtime unavailable, skipping: {e}");
                None
            }
        }
    }

    #[test]
    fn mnist_inference_runs_and_is_deterministic() {
        let Some(mut session) = mnist() else { return };
        assert_eq!(session.input_names(), vec!["Input3".to_string()]);
        assert_eq!(session.output_names(), vec!["Plus214_Output_0".to_string()]);

        let input = vec![0.0f32; 28 * 28];
        let a = session
            .run_f32("Input3", vec![1, 1, 28, 28], input.clone(), "Plus214_Output_0")
            .unwrap();
        let b = session.run_f32("Input3", vec![1, 1, 28, 28], input, "Plus214_Output_0").unwrap();
        assert_eq!(a.len(), 10);
        assert_eq!(a, b, "same input must give the same scores");
        assert!(a.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn missing_model_reports_the_offline_path() {
        let err =
            OnnxSession::from_file(Path::new("/nonexistent/model.onnx")).err().expect("must fail");
        assert!(matches!(err, AiError::ModelNotInstalled { .. }));
    }

    #[test]
    fn rvm_renders_an_alpha_matte() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/rvm/rvm_mobilenetv3_fp32.onnx");
        if !path.exists() {
            eprintln!("RVM model not present, skipping");
            return;
        }
        let mut rvm = RvmSession::from_file(&path, 128, 128).unwrap();

        // Synthetic portrait-ish frame: a bright blob on a dark background.
        let (w, h) = (128u32, 128u32);
        let mut data = vec![20u8; (w * h) as usize];
        for y in 32..96 {
            for x in 32..96 {
                let dx = x as i32 - 64;
                let dy = y as i32 - 64;
                if dx * dx + dy * dy < 26 * 26 {
                    data[(y * w + x) as usize] = 220;
                }
            }
        }
        let frame = LumaFrame::new(w, h, data).unwrap();

        let alpha = rvm.process(&frame).unwrap();
        assert_eq!(alpha.len(), (w * h) as usize);
        assert!(
            alpha.iter().all(|a| a.is_finite() && (0.0..=1.0).contains(a)),
            "alpha must be finite and in [0, 1]"
        );

        // Recurrent states must flow: a second frame gives a valid matte too.
        let alpha2 = rvm.process(&frame).unwrap();
        assert!(alpha2.iter().all(|a| a.is_finite() && (0.0..=1.0).contains(a)));

        // reset() makes the first frame deterministic again.
        rvm.reset();
        let alpha1b = rvm.process(&frame).unwrap();
        assert_eq!(alpha, alpha1b, "same frame after reset must give the same matte");

        // Write the matte as a PGM next to the test artifacts for inspection.
        let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/rvm-artifacts");
        std::fs::create_dir_all(&out_dir).unwrap();
        let mut pgm = format!("P5\n{w} {h}\n255\n").into_bytes();
        pgm.extend(alpha.iter().map(|a| (a * 255.0).round() as u8));
        let pgm_path = out_dir.join("alpha.pgm");
        std::fs::write(&pgm_path, pgm).unwrap();
        eprintln!("wrote {}", pgm_path.display());
    }
}
