import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AiPanel } from "./AiPanel";
import { CatalogPanel } from "./CatalogPanel";
import { EditorScreen } from "./editor/EditorScreen";
import type { Project } from "./editor/model";
import { Icon } from "./icons";
import { pickFile } from "./importMedia";

interface ProjectRow {
  path: string;
  name: string;
  modified: number;
}
import { SettingsPanel } from "./SettingsPanel";

function scrollToPanel(id: string) {
  document.getElementById(id)?.scrollIntoView({ behavior: "smooth", block: "start" });
}

const phoneFrame = () =>
  import.meta.env.DEV && new URLSearchParams(window.location.search).get("frame") === "phone";

export function App() {
  const [path, setPath] = useState("");
  const [project, setProject] = useState<Project | null>(null);
  const [savedJson, setSavedJson] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);

  const [projects, setProjects] = useState<ProjectRow[]>([]);
  const dirty = project !== null && JSON.stringify(project) !== savedJson;

  // Dev preview convenience: /?screen=editor opens the mock project.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    if (new URLSearchParams(window.location.search).get("screen") !== "editor") return;
    invoke<string>("open_project", { path: "/preview.fctsproj" })
      .then((json) => {
        const parsed = JSON.parse(json) as Project;
        setProject(parsed);
        setSavedJson(JSON.stringify(parsed));
      })
      .catch(() => {});
  }, []);

  // Reload the saved projects whenever the editor closes.
  useEffect(() => {
    if (project) return;
    invoke<string>("list_projects")
      .then((json) => {
        const parsed: unknown = JSON.parse(json);
        setProjects(Array.isArray(parsed) ? (parsed as ProjectRow[]) : []);
      })
      .catch(() => setProjects([]));
  }, [project]);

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

  // Dev preview: /?only=ai renders a single panel for visual checks.
  const only = import.meta.env.DEV ? new URLSearchParams(window.location.search).get("only") : null;
  if (only && !project) {
    return (
      <main className="shell shell-phone">
        {only === "catalog" && <CatalogPanel />}
        {only === "ai" && <AiPanel />}
        {only === "settings" && <SettingsPanel />}
      </main>
    );
  }

  if (project) {
    const screen = (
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
    return phoneFrame() ? <div className="editor-frame">{screen}</div> : screen;
  }

  return (
    <main className={`shell${phoneFrame() ? " shell-phone" : ""}`}>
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

      <nav className="quick-grid" aria-label="Quick tools">
        {(
          [
            { icon: "plus", label: "New", action: () => void newProject() },
            { icon: "text", label: "Captions", action: () => scrollToPanel("ai") },
            { icon: "filters", label: "Catalog", action: () => scrollToPanel("catalog") },
            { icon: "eye", label: "Themes", action: () => scrollToPanel("settings") },
          ] as const
        ).map((tool) => (
          <button key={tool.label} type="button" className="quick-tile" onClick={tool.action}>
            <span className="quick-icon">
              <Icon name={tool.icon} size={22} />
            </span>
            {tool.label}
          </button>
        ))}
      </nav>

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

      {projects.length > 0 && (
        <section className="panel">
          <h2 className="panel-title">Projects</h2>
          <ul style={{ listStyle: "none", margin: 0, padding: 0 }}>
            {projects.map((row) => (
              <li key={row.path}>
                <button
                  type="button"
                  className="project-row"
                  onClick={() => {
                    setPath(row.path);
                    void (async () => {
                      try {
                        const json: string = await invoke("open_project", { path: row.path });
                        const parsed = JSON.parse(json) as Project;
                        setProject(parsed);
                        setSavedJson(JSON.stringify(parsed));
                        setError(null);
                      } catch (e) {
                        setError(String(e));
                      }
                    })();
                  }}
                >
                  <strong>{row.name}</strong>
                  <span className="hint">
                    {row.modified ? new Date(row.modified * 1000).toLocaleString() : ""}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <div id="catalog">
        <CatalogPanel />
      </div>
      <div id="ai">
        <AiPanel />
      </div>
      <div id="settings">
        <SettingsPanel />
      </div>
    </main>
  );
}
