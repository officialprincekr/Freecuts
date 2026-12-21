import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AiPanel } from "./AiPanel";
import { CatalogPanel } from "./CatalogPanel";
import { ExportDialog } from "./ExportDialog";
import { SettingsPanel } from "./SettingsPanel";
import { buttonStyle, errorStyle, inputStyle } from "./ui";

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

  const open = async () => {
    try {
      const json: string = await invoke("open_project", { path });
      setProject(JSON.parse(json) as Project);
      setError(null);
    } catch (e) {
      setError(String(e));
      setProject(null);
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
    <main
      style={{
        fontFamily: "system-ui",
        background: "var(--bg)",
        color: "var(--text)",
        minHeight: "100vh",
        padding: 16,
        transition: "background 0.2s ease, color 0.2s ease",
      }}
    >
      <h1 style={{ fontSize: 18, marginBottom: 12, letterSpacing: 0.5 }}>
        FreeCuts <span style={{ color: "var(--accent)", fontSize: 12 }}>●</span>
      </h1>
      <div style={{ display: "flex", gap: 8, marginBottom: 12 }}>
        <input
          style={inputStyle}
          value={path}
          placeholder="/path/to/project.fctsproj"
          onChange={(e) => setPath(e.target.value)}
        />
        <button style={buttonStyle} onClick={() => void open()}>
          Open
        </button>
        <button style={buttonStyle} onClick={() => void save()} disabled={!project}>
          Save
        </button>
        <button style={buttonStyle} onClick={() => setShowExport(true)}>
          Export
        </button>
      </div>
      {error && <pre style={errorStyle}>{error}</pre>}
      {project && (
        <section>
          <p style={{ marginBottom: 8 }}>
            {project.name} · schema v{project.schema_version} · {project.timeline.fps.num}/
            {project.timeline.fps.den} fps
          </p>
          {project.timeline.tracks.map((track) => (
            <div key={track.id} style={{ marginBottom: 8 }}>
              <strong>
                {track.name} <span style={{ color: "var(--muted)" }}>({track.kind})</span>
              </strong>
              <ul style={{ margin: "4px 0 0 16px", color: "var(--muted)" }}>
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
