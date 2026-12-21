import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AiPanel } from "./AiPanel";
import { CatalogPanel } from "./CatalogPanel";
import { ExportDialog } from "./ExportDialog";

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

const input =
  "w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1 font-mono text-sm text-zinc-200";
const btn =
  "rounded-md border border-zinc-700 bg-zinc-800 px-3 py-1 text-sm text-zinc-200 hover:bg-zinc-700";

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
    <main style={{ fontFamily: "system-ui", background: "#09090b", color: "#e4e4e7", minHeight: "100vh", padding: 16 }}>
      <h1 style={{ fontSize: 18, marginBottom: 12 }}>FreeCuts</h1>
      <div style={{ display: "flex", gap: 8, marginBottom: 12 }}>
        <input
          className={input}
          value={path}
          placeholder="/path/to/project.fctsproj"
          onChange={(e) => setPath(e.target.value)}
        />
        <button className={btn} onClick={() => void open()}>
          Open
        </button>
        <button className={btn} onClick={() => void save()} disabled={!project}>
          Save
        </button>
        <button className={btn} onClick={() => setShowExport(true)}>
          Export
        </button>
      </div>
      {error && (
        <pre style={{ color: "#fca5a5", background: "#450a0a", padding: 8, borderRadius: 6 }}>{error}</pre>
      )}
      {project && (
        <section>
          <p style={{ marginBottom: 8 }}>
            {project.name} · schema v{project.schema_version} · {project.timeline.fps.num}/
            {project.timeline.fps.den} fps
          </p>
          {project.timeline.tracks.map((track) => (
            <div key={track.id} style={{ marginBottom: 8 }}>
              <strong>
                {track.name} <span style={{ color: "#71717a" }}>({track.kind})</span>
              </strong>
              <ul style={{ margin: "4px 0 0 16px", color: "#a1a1aa" }}>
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
      {showExport && (
        <ExportDialog
          projectName={project?.name ?? "freecuts-project"}
          onClose={() => setShowExport(false)}
        />
      )}
    </main>
  );
}
