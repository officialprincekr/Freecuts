//! FreeCuts desktop shell: a thin Tauri v2 layer over freecuts-core.
//!
//! All editing logic lives in freecuts-core (shared with the CLI and web);
//! this crate only exposes IPC commands and the window.

use freecuts_core::Project;

/// Loads a `.fctsproj` and returns it as JSON for the frontend.
#[tauri::command]
fn open_project(path: String) -> Result<String, String> {
    let project = Project::load(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    serde_json::to_string(&project).map_err(|e| e.to_string())
}

/// Saves a project JSON back to a `.fctsproj` (atomic write).
#[tauri::command]
fn save_project(path: String, project_json: String) -> Result<(), String> {
    let project: Project = serde_json::from_str(&project_json).map_err(|e| e.to_string())?;
    project
        .save_atomic(std::path::Path::new(&path))
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![open_project, save_project])
        .run(tauri::generate_context!())
        .expect("error while running FreeCuts");
}
