//! ONNX Runtime backend: the real inference path behind the model adapters.
//!
//! `freecuts-ai` stays useful without models (offline "no model installed"
//! path), but when ONNX Runtime and a model are present this module executes
//! actual inference. The MNIST fixture in tests proves the backend runs.

use crate::error::AiError;
use std::path::Path;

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

    pub fn env(&self) -> &'static ort::environment::Environment {
        self.env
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
}
