import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AiPanel } from "./AiPanel";
import { CatalogPanel } from "./CatalogPanel";
import { EditorScreen } from "./editor/EditorScreen";
import type { Project } from "./editor/model";
import { pickFile } from "./importMedia";
import { SettingsPanel } from "./SettingsPanel";

export function App() {
  const [path, setPath] = useState("");
  const [project, setProject] = useState<Project | null>(null);
  const [savedJson, setSavedJson] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);

  const dirty = project !== null && JSON.stringify(project) !== savedJson;

  const newProject = async () => {
    const name = `Untitled ${new Date().toISOString().slice(0, 16).replace(/[T:]/g, "-")}`;
    try {
      const defaultPath: string = await invoke("default_project_path", { name });
      setPath(defaultPath);
      setProject({ schema_version: 1, name, timeline: { fps: { num: 30, den: 1 }, tracks: [] } });
      setSavedJson("");
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const importProject = async () => {
    try {
      const picked = await pickFile(".fctsproj,.zip,application/zip");
      if (!picked) return;
      setPath(picked.path);
      const json: string = await invoke("open_project", { path: picked.path });
      const parsed = JSON.parse(json) as Project;
      setProject(parsed);
      setSavedJson(JSON.stringify(parsed));
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const open = async () => {
    setOpening(true);
    try {
      const json: string = await invoke("open_project", { path });
      const parsed = JSON.parse(json) as Project;
      setProject(parsed);
      setSavedJson(JSON.stringify(parsed));
      setError(null);
    } catch (e) {
      setError(String(e));
      setProject(null);
    } finally {
      setOpening(false);
    }
  };

  const save = async () => {
    if (!project || !path) return;
    try {
      const json = JSON.stringify(project);
      await invoke("save_project", { path, projectJson: json });
      setSavedJson(json);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  if (project) {
    return (
      <>
        {error && (
          <pre className="error" style={{ margin: 12 }}>
            {error}
          </pre>
        )}
        <EditorScreen
          project={project}
          onChange={setProject}
          onClose={() => setProject(null)}
          onSave={() => void save()}
          canSave={path !== "" && dirty}
        />
      </>
    );
  }

  return (
    <main className="shell">
      <header className="header">
        <div className="brand">
          <span className="brand-dot">●</span>
          FreeCuts
          <span className="brand-sub">local-first video editor</span>
        </div>
      </header>

      <button type="button" className="hero-card" onClick={() => void newProject()}>
        <span className="hero-plus">+</span> New project
      </button>

      <div className="row" style={{ marginTop: 12 }}>
        <input
          className="input grow"
          value={path}
          placeholder="/path/to/project.fctsproj"
          aria-label="Project file path"
          onChange={(e) => setPath(e.target.value)}
        />
        <button className="btn" onClick={() => void open()} disabled={opening || path.trim() === ""}>
          {opening ? "Opening…" : "Open"}
        </button>
        <button className="btn" onClick={() => void importProject()}>
          Import…
        </button>
      </div>

      {error && <pre className="error" style={{ marginTop: 12 }}>{error}</pre>}

      <CatalogPanel />
      <AiPanel />
      <SettingsPanel />
    </main>
  );
}
