import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AiPanel } from "./AiPanel";
import { CatalogPanel } from "./CatalogPanel";
import { EditorScreen } from "./editor/EditorScreen";
import { ErrorBoundary } from "./ErrorBoundary";
import type { Project } from "./editor/model";
import { Icon } from "./icons";
import { pickFile } from "./importMedia";

interface ProjectRow {
  path: string;
  name: string;
  modified: number;
}
import { SettingsPanel } from "./SettingsPanel";

const phoneFrame = () =>
  import.meta.env.DEV && new URLSearchParams(window.location.search).get("frame") === "phone";

const WELCOME_KEY = "freecuts-welcomed";

function needsWelcome(): boolean {
  if (import.meta.env.DEV && new URLSearchParams(window.location.search).size > 0) return false;
  try {
    return localStorage.getItem(WELCOME_KEY) === null;
  } catch {
    return false;
  }
}

export function App() {
  const [welcomed, setWelcomed] = useState(!needsWelcome());
  const [path, setPath] = useState("");
  const [project, setProject] = useState<Project | null>(null);
  const [savedJson, setSavedJson] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);

  const [projects, setProjects] = useState<ProjectRow[]>([]);
  const [tab, setTab] = useState<"home" | "catalog" | "ai" | "settings">("home");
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

  if (!welcomed) {
    return (
      <main className="shell shell-phone">
        <section className="welcome">
          <div className="brand-lg">
            <span className="brand-dot">●</span> FreeCuts
          </div>
          <h1>Welcome to FreeCuts</h1>
          <p className="hint">
            A local-first video editor: your footage never leaves the device.
            Cut, caption, translate and matte without an account.
          </p>
          <p className="hint" style={{ fontSize: 11 }}>
            By continuing you confirm you are 13 or older and accept the terms of use.
          </p>
          <button
            className="btn btn-accent"
            style={{ width: "100%" }}
            onClick={() => {
              try {
                localStorage.setItem(WELCOME_KEY, "1");
              } catch {
                // Storage is optional.
              }
              setWelcomed(true);
            }}
          >
            Get started
          </button>
        </section>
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
          projectPath={path}
        />
      </>
    );
    return phoneFrame() ? <div className="editor-frame">{screen}</div> : screen;
  }

  return (
    <main className={`shell shell-with-nav${phoneFrame() ? " shell-phone" : ""}`}>
      <header className="header">
        <div className="brand">
          <span className="brand-dot">●</span>
          FreeCuts
          <span className="brand-sub">local-first video editor</span>
        </div>
      </header>

      {tab === "home" && (
        <>
      <button type="button" className="hero-card" onClick={() => void newProject()}>
        <span className="hero-plus">+</span> New project
      </button>

      <nav className="quick-grid" aria-label="Quick tools">
        {(
          [
            { icon: "plus", label: "New", action: () => void newProject() },
            { icon: "text", label: "Captions", action: () => setTab("ai") },
            { icon: "filters", label: "Catalog", action: () => setTab("catalog") },
            { icon: "eye", label: "Themes", action: () => setTab("settings") },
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

      {tab === "home" && projects.length > 0 && (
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

        </>
      )}

      {tab === "catalog" && (
        <ErrorBoundary>
          <CatalogPanel />
        </ErrorBoundary>
      )}
      {tab === "ai" && (
        <ErrorBoundary>
          <AiPanel />
        </ErrorBoundary>
      )}
      {tab === "settings" && (
        <ErrorBoundary>
          <SettingsPanel />
        </ErrorBoundary>
      )}

      <nav className="bottom-nav" aria-label="Sections">
        {(
          [
            { id: "home", icon: "eye", label: "Home" },
            { id: "catalog", icon: "filters", label: "Catalog" },
            { id: "ai", icon: "effects", label: "AI" },
            { id: "settings", icon: "speed", label: "Settings" },
          ] as const
        ).map((item) => (
          <button
            key={item.id}
            type="button"
            className={`nav-item${tab === item.id ? " nav-item-active" : ""}`}
            aria-current={tab === item.id ? "page" : undefined}
            onClick={() => setTab(item.id)}
          >
            <Icon name={item.icon} size={20} />
            {item.label}
          </button>
        ))}
      </nav>
      {tab === "home" && (
        <button type="button" className="fab" aria-label="New project" onClick={() => void newProject()}>
          <Icon name="plus" size={22} />
        </button>
      )}
    </main>
  );
}
