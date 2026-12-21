import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AiPanel } from "./AiPanel";
import { CatalogPanel } from "./CatalogPanel";
import { ExportDialog } from "./ExportDialog";
import { SettingsPanel } from "./SettingsPanel";

interface Clip {
  id: number;
  name: string;
  start: number;
  duration: number;
}

interface Track {
  id: number;
  kind: string;
  name: string;
  clips: Clip[];
}

interface Timeline {
  fps: { num: number; den: number };
  tracks: Track[];
}

interface Project {
  schema_version: number;
  name: string;
  timeline: Timeline;
}

export function App() {
  const [path, setPath] = useState("");
  const [project, setProject] = useState<Project | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showExport, setShowExport] = useState(false);
  const [opening, setOpening] = useState(false);

  const open = async () => {
    setOpening(true);
    try {
      const json: string = await invoke("open_project", { path });
      setProject(JSON.parse(json) as Project);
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
      await invoke("save_project", { path, projectJson: JSON.stringify(project) });
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <main className="shell">
      <header className="header">
        <div className="brand">
          <span className="brand-dot">●</span>
          FreeCuts
          <span className="brand-sub">local-first video editor</span>
        </div>
      </header>

      <div className="row">
        <input
          className="input grow"
          value={path}
          placeholder="/path/to/project.fctsproj"
          aria-label="Project file path"
          onChange={(e) => setPath(e.target.value)}
        />
        <button className="btn" onClick={() => void open()} disabled={opening}>
          {opening ? "Opening…" : "Open"}
        </button>
        <button className="btn" onClick={() => void save()} disabled={!project}>
          Save
        </button>
        <button className="btn" onClick={() => setShowExport(true)}>
          Export
        </button>
      </div>

      {error && <pre className="error" style={{ marginTop: 12 }}>{error}</pre>}

      {project && (
        <section className="panel">
          <h2 className="panel-title">
            {project.name} · schema v{project.schema_version} · {project.timeline.fps.num}/
            {project.timeline.fps.den} fps
          </h2>
          {project.timeline.tracks.map((track) => (
            <div key={track.id} style={{ marginBottom: 8 }}>
              <strong>
                {track.name} <span className="hint">({track.kind})</span>
              </strong>
              <ul className="clip-list">
                {track.clips.map((clip) => (
                  <li key={clip.id}>
                    {clip.name} [{clip.start}, {clip.start + clip.duration})
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </section>
      )}

      <CatalogPanel />
      <AiPanel />
      <SettingsPanel />

      {showExport && (
        <ExportDialog
          projectName={project?.name ?? "freecuts-project"}
          onClose={() => setShowExport(false)}
        />
      )}
    </main>
  );
}
