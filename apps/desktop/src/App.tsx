import { useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { CatalogPanel } from "./CatalogPanel";
import { EditorScreen } from "./editor/EditorScreen";
import { ErrorBoundary } from "./ErrorBoundary";
import type { Project } from "./editor/model";
import { addTextClip } from "./editor/model";
import { Icon } from "./icons";
import { pickFile } from "./importMedia";
import { savedUserName } from "./profile";

interface ProjectRow {
  path: string;
  name: string;
  modified: number;
}
import { SettingsPanel } from "./SettingsPanel";
import { toast } from "./toast";

const phoneFrame = () =>
  import.meta.env.DEV && new URLSearchParams(window.location.search).get("frame") === "phone";

const WELCOME_KEY = "freecuts-welcomed";

/** Webview URL for an on-device media path (asset protocol inside Tauri). */
function assetSrc(path: string): string {
  const internals = (window as unknown as { __TAURI_INTERNALS__?: { convertFileSrc?: unknown } })
    .__TAURI_INTERNALS__;
  if (internals && typeof internals.convertFileSrc === "function") return convertFileSrc(path);
  return path;
}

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
  const [tab, setTab] = useState<"home" | "catalog" | "settings">("home");
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [menuOpen, setMenuOpen] = useState(false);

  // The hamburger menu closes on outside tap and Escape.
  useEffect(() => {
    if (!menuOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenuOpen(false);
    };
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.(".app-menu, .home-topbar")) return;
      setMenuOpen(false);
    };
    window.addEventListener("keydown", onKey);
    document.addEventListener("pointerdown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      document.removeEventListener("pointerdown", onDown);
    };
  }, [menuOpen]);
  const filteredProjects = query.trim()
    ? projects.filter((p) => p.name.toLowerCase().includes(query.trim().toLowerCase()))
    : projects;
  const dirty = project !== null && JSON.stringify(project) !== savedJson;

  // Focus follows the flow: after the welcome gate the primary action gets
  // focus, and closing the editor returns it to whatever opened it.
  const heroRef = useRef<HTMLButtonElement>(null);
  const prevWelcomed = useRef(welcomed);
  useEffect(() => {
    if (!prevWelcomed.current && welcomed) heroRef.current?.focus();
    prevWelcomed.current = welcomed;
  }, [welcomed]);
  const openerRef = useRef<HTMLElement | null>(null);
  const hadProject = useRef(false);
  // Capture the opener at the click, not in an effect: the editor focuses
  // its timeline on mount and would otherwise become its own opener.
  const showEditor = (next: Project) => {
    openerRef.current = document.activeElement as HTMLElement | null;
    setProject(next);
  };
  useEffect(() => {
    if (project) {
      hadProject.current = true;
    } else if (hadProject.current) {
      hadProject.current = false;
      openerRef.current?.focus?.();
      openerRef.current = null;
    }
  }, [project]);

  // One history entry marks "away from Home", so the system back button
  // returns to Home before it leaves the app. The editor adds its own
  // entries on top (see EditorScreen).
  const tabRef = useRef(tab);
  tabRef.current = tab;
  const projectOpenRef = useRef(false);
  projectOpenRef.current = project !== null;
  const switchTab = (id: typeof tab) => {
    if (id === tab) return;
    if (tab === "home") {
      history.pushState({ freecuts: "tab" }, "");
    } else if (id === "home" && history.state?.freecuts === "tab") {
      history.back(); // popstate below switches the tab
      return;
    }
    setTab(id);
  };
  useEffect(() => {
    const onPop = () => {
      if (projectOpenRef.current) return; // the editor handles its own layers
      if (tabRef.current !== "home") setTab("home");
    };
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);

  // Dev preview convenience: /?screen=editor opens the mock project.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    if (new URLSearchParams(window.location.search).get("screen") !== "editor") return;
    invoke<string>("open_project", { path: "/preview.fctsproj" })
      .then((json) => {
        const parsed = JSON.parse(json) as Project;
        showEditor(parsed);
        setSavedJson(JSON.stringify(parsed));
      })
      .catch(() => {});
  }, []);

  // Reload the saved projects whenever the editor closes.
  const refreshProjects = () => {
    invoke<string>("list_projects")
      .then((json) => {
        const parsed: unknown = JSON.parse(json);
        setProjects(Array.isArray(parsed) ? (parsed as ProjectRow[]) : []);
      })
      .catch(() => setProjects([]));
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (project) return;
    refreshProjects();
  }, [project]);

  // ---- project row actions (rename / duplicate / delete) ----
  const [menuFor, setMenuFor] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<{ path: string; name: string } | null>(null);
  /** Path whose delete button is being held down (fill animation runs). */
  const [holding, setHolding] = useState<string | null>(null);
  const holdTimer = useRef<number | null>(null);
  /** Multi-select mode for deleting many projects at once. */
  const [selectMode, setSelectMode] = useState(false);
  const [checkedPaths, setCheckedPaths] = useState<Set<string>>(new Set());

  // The options menu closes on outside tap, Escape, and the system back
  // button (a history entry is armed while it is open, like the editor's
  // sheets).
  useEffect(() => {
    if (menuFor === null) return;
    window.history.pushState({ freecuts: "menu" }, "");
    const onPop = () => setMenuFor(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenuFor(null);
    };
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.(".project-menu, .project-kebab")) return;
      setMenuFor(null);
    };
    window.addEventListener("popstate", onPop);
    window.addEventListener("keydown", onKey);
    document.addEventListener("pointerdown", onDown);
    return () => {
      window.removeEventListener("popstate", onPop);
      window.removeEventListener("keydown", onKey);
      document.removeEventListener("pointerdown", onDown);
      // Closed from the UI: drop the armed entry so back still leaves Home.
      if (window.history.state?.freecuts === "menu") window.history.back();
    };
  }, [menuFor]);

  const cancelHold = () => {
    setHolding(null);
    if (holdTimer.current !== null) {
      window.clearTimeout(holdTimer.current);
      holdTimer.current = null;
    }
  };

  // One gesture on a row: press-and-hold starts multi-select, dragging left
  // reveals the delete action (rubber-banded past its resting width).
  const SWIPE_W = 88;
  const SWIPE_MAX = 150;
  const LONG_PRESS_MS = 450;
  const [swipeOpen, setSwipeOpen] = useState<string | null>(null);
  const swipeDrag = useRef<{ path: string; startX: number; dx: number } | null>(null);
  const lastSwipeDx = useRef(0);
  const pressTimer = useRef<number | null>(null);
  const suppressClick = useRef(false);

  const clearPress = () => {
    if (pressTimer.current !== null) {
      window.clearTimeout(pressTimer.current);
      pressTimer.current = null;
    }
  };

  /** Translation for a drag position: 1:1 to the resting width, then a
   * rubber band so it visibly keeps going but resists. */
  const swipeX = (path: string, dx: number): number => {
    const base = swipeOpen === path ? -SWIPE_W : 0;
    const raw = base + dx;
    if (raw >= 0) return 0;
    if (raw >= -SWIPE_W) return raw;
    return Math.max(-SWIPE_MAX, -SWIPE_W + (raw + SWIPE_W) * 0.35);
  };

  const rowDown = (path: string) => (e: React.PointerEvent<HTMLButtonElement>) => {
    swipeDrag.current = { path, startX: e.clientX, dx: 0 };
    lastSwipeDx.current = 0;
    suppressClick.current = false;
    clearPress();
    pressTimer.current = window.setTimeout(() => {
      pressTimer.current = null;
      suppressClick.current = true;
      setSelectMode(true);
      setCheckedPaths(new Set([path]));
    }, LONG_PRESS_MS);
  };

  const rowMove = (path: string) => (e: React.PointerEvent<HTMLButtonElement>) => {
    const d = swipeDrag.current;
    if (!d || d.path !== path) return;
    d.dx = e.clientX - d.startX;
    if (Math.abs(d.dx) > 8) clearPress();
    if (d.dx < -4) {
      lastSwipeDx.current = d.dx;
      e.currentTarget.style.transition = "none";
      e.currentTarget.style.transform = `translateX(${swipeX(path, d.dx)}px)`;
    }
  };

  const rowUp = (path: string) => (e: React.PointerEvent<HTMLButtonElement>) => {
    clearPress();
    const d = swipeDrag.current;
    swipeDrag.current = null;
    if (!d || d.path !== path) return;
    if (lastSwipeDx.current === 0) return; // a press, not a drag
    const base = swipeOpen === path ? -SWIPE_W : 0;
    const open = base + d.dx < -SWIPE_W / 2;
    e.currentTarget.style.transition = "";
    e.currentTarget.style.transform = open ? `translateX(-${SWIPE_W}px)` : "";
    setSwipeOpen(open ? path : null);
  };

  // Tapping elsewhere closes an open swipe row.
  useEffect(() => {
    if (swipeOpen === null) return;
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.(".project-swipe")) return;
      setSwipeOpen(null);
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
  }, [swipeOpen]);

  // Releasing anywhere cancels the hold, even if the pointer left the button.
  useEffect(() => {
    if (holding === null) return;
    const end = () => cancelHold();
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    return () => {
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [holding]);

  // Hold-to-delete: a full press runs the action, letting go early cancels,
  // so a stray tap can never remove a project. The pointer is captured so a
  // re-render (the label changes while held) can't fake a pointer-leave.
  const startHold = (key: string, action: () => void, el?: HTMLElement, pointerId?: number) => {
    if (holdTimer.current !== null) return;
    if (el && pointerId !== undefined) {
      try {
        el.setPointerCapture(pointerId);
      } catch {
        // Capture is best-effort.
      }
    }
    setHolding(key);
    holdTimer.current = window.setTimeout(() => {
      holdTimer.current = null;
      setHolding(null);
      action();
    }, 900);
  };

  const submitRename = async () => {
    if (!renaming) return;
    try {
      const target: string = await invoke("rename_project", {
        path: renaming.path,
        newName: renaming.name,
      });
      if (path === renaming.path) setPath(target);
      setRenaming(null);
      refreshProjects();
      toast("Project renamed");
    } catch (e) {
      setError(String(e));
    }
  };

  const duplicateProject = async (p: string) => {
    try {
      await invoke("duplicate_project", { path: p });
      setMenuFor(null);
      refreshProjects();
      toast("Project duplicated");
    } catch (e) {
      setError(String(e));
    }
  };

  const removeProject = async (p: string) => {
    try {
      await invoke("delete_project", { path: p });
      if (path === p) setPath("");
      setMenuFor(null);
      refreshProjects();
      toast("Project deleted");
    } catch (e) {
      setError(String(e));
    }
  };

  /** Deletes every checked project in one go (multi-select). */
  const removeCheckedProjects = async () => {
    const targets = [...checkedPaths];
    let failed = 0;
    let firstError = "";
    for (const p of targets) {
      try {
        await invoke("delete_project", { path: p });
        if (path === p) setPath("");
      } catch (e) {
        failed += 1;
        if (!firstError) firstError = String(e);
      }
    }
    if (firstError) setError(firstError);
    setCheckedPaths(new Set());
    setSelectMode(false);
    refreshProjects();
    toast(
      failed > 0
        ? `${targets.length - failed} deleted, ${failed} failed`
        : `${targets.length} project${targets.length === 1 ? "" : "s"} deleted`,
    );
  };

  // Project cards show a rendered first frame; one call per path.
  const [projectThumbs, setProjectThumbs] = useState<Record<string, string>>({});
  const thumbPending = useRef(new Set<string>());
  useEffect(() => {
    for (const row of projects) {
      if (row.path in projectThumbs || thumbPending.current.has(row.path)) continue;
      thumbPending.current.add(row.path);
      invoke<string>("project_thumbnail", { path: row.path })
        .then((thumb) => {
          setProjectThumbs((prev) => (row.path in prev ? prev : { ...prev, [row.path]: thumb }));
        })
        .catch(() => {
          setProjectThumbs((prev) => (row.path in prev ? prev : { ...prev, [row.path]: "" }));
        })
        .finally(() => thumbPending.current.delete(row.path));
    }
  }, [projects, projectThumbs]);

  const newProject = async () => {
    const name = `Untitled ${new Date().toISOString().slice(0, 16).replace(/[T:]/g, "-")}`;
    try {
      const defaultPath: string = await invoke("default_project_path", { name });
      setPath(defaultPath);
      const who = savedUserName();
      const greeting = who ? `Edited by ${who}` : "Made with FreeCuts";
      const base: Project = {
        schema_version: 1,
        name,
        timeline: { fps: { num: 30, den: 1 }, tracks: [] },
      };
      // A fresh project opens with a greeting title clip on a text track.
      showEditor(addTextClip(base, 0, greeting));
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
      // Copy into app storage first so the project also appears in the list.
      const target: string = await invoke("import_project", { path: picked.path });
      setPath(target);
      const json: string = await invoke("open_project", { path: target });
      const parsed = JSON.parse(json) as Project;
      showEditor(parsed);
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
      showEditor(parsed);
      setSavedJson(JSON.stringify(parsed));
      setError(null);
    } catch (e) {
      setError(String(e));
      setProject(null);
    } finally {
      setOpening(false);
    }
  };

  const save = async (): Promise<boolean> => {
    if (!project || !path) return false;
    try {
      const json = JSON.stringify(project);
      await invoke("save_project", { path, projectJson: json });
      setSavedJson(json);
      setError(null);
      toast("Project saved");
      return true;
    } catch (e) {
      setError(String(e));
      toast("Save failed");
      return false;
    }
  };

  // Dev preview: /?only=ai renders a single panel for visual checks.
  const only = import.meta.env.DEV ? new URLSearchParams(window.location.search).get("only") : null;
  if (only && !project) {
    return (
      <main className="shell shell-phone">
        {only === "catalog" && <CatalogPanel />}
        {only === "settings" && <SettingsPanel />}
      </main>
    );
  }

  if (!welcomed) {
    return (
      <main className="shell shell-phone">
        <section className="welcome">
          <div className="brand-mark" aria-hidden="true">
            <Icon name="film" size={26} />
          </div>
          <div className="brand-lg">FreeCuts</div>
          <p className="welcome-tagline">The local-first video editor.</p>
          <div className="welcome-points">
            <span className="welcome-point">Offline</span>
            <span className="welcome-point">Private</span>
            <span className="welcome-point">No account</span>
          </div>
          <p className="hint welcome-copy">
            Cut, caption, translate and matte your footage - it never leaves the device.
          </p>
          <button
            className="btn btn-accent welcome-cta"
            autoFocus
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
          <p className="hint welcome-terms">
            By continuing you confirm you are 13 or older and accept the terms of use.
          </p>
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
          onClose={() => {
            // Leaving keeps the work: unsaved edits become a draft you can
            // resume from the projects list.
            if (!dirty || !path) {
              setProject(null);
              return;
            }
            void save().then((ok) => {
              if (ok) setProject(null);
            });
          }}
          onSave={() => void save()}
          canSave={path !== "" && dirty}
          projectPath={path}
        />
      </>
    );
    return phoneFrame() ? <div className="editor-frame">{screen}</div> : screen;
  }

  return (
    <main className={`shell${phoneFrame() ? " shell-phone" : ""}`}>
      <h1 className="sr-only">FreeCuts</h1>
      <div className="home-topbar">
        {tab === "home" ? (
          <button
            type="button"
            className="icon-btn"
            aria-label="Menu"
            aria-expanded={menuOpen}
            onClick={() => setMenuOpen((v) => !v)}
          >
            <Icon name="menu" size={22} />
          </button>
        ) : (
          <button
            type="button"
            className="icon-btn"
            aria-label="Back"
            onClick={() => switchTab("home")}
          >
            <Icon name="back" size={22} />
          </button>
        )}
        <span className="home-top-actions">
          <button
            type="button"
            className="icon-btn"
            aria-label={searchOpen ? "Close search" : "Search projects"}
            aria-expanded={searchOpen}
            onClick={() => {
              setSearchOpen((open) => !open);
              setQuery("");
            }}
          >
            <Icon name={searchOpen ? "close" : "search"} size={22} />
          </button>
        </span>
      </div>

      {searchOpen && (
        <input
          className="search-input"
          type="search"
          autoFocus
          placeholder="Search projects…"
          aria-label="Search projects"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      )}

      {menuOpen && (
        <div className="app-menu" role="menu">
          <button
            role="menuitem"
            onClick={() => {
              switchTab("settings");
              setMenuOpen(false);
            }}
          >
            <Icon name="settings" size={16} /> Settings
          </button>
        </div>
      )}

      {tab === "home" && (
        <>
      <button type="button" className="hero-card" ref={heroRef} onClick={() => void newProject()}>
        <span className="hero-plus">
          <Icon name="plus" size={24} />
        </span>
        <strong>New project</strong>
      </button>

      <section className="panel panel-plain">
        <div className="panel-head">
          <h2 className="panel-title">Projects</h2>
          {selectMode ? (
            <span className="row" style={{ gap: 6 }}>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => {
                  const clearing =
                    checkedPaths.size === filteredProjects.length && filteredProjects.length > 0;
                  setCheckedPaths(
                    clearing ? new Set() : new Set(filteredProjects.map((r) => r.path)),
                  );
                  if (clearing) setSelectMode(false);
                }}
              >
                {checkedPaths.size === filteredProjects.length && filteredProjects.length > 0
                  ? "Clear"
                  : "Select all"}
              </button>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => {
                  setSelectMode(false);
                  setCheckedPaths(new Set());
                }}
              >
                Cancel
              </button>
            </span>
          ) : (
            <span className="row" style={{ gap: 6 }}>
              <button
                type="button"
                className="btn btn-ghost"
                aria-label="Import project"
                title="Import project"
                onClick={() => void importProject()}
              >
                <Icon name="plus" size={16} /> Import…
              </button>
            </span>
          )}
        </div>
        {selectMode && (
          <div className="row" style={{ marginBottom: 10 }}>
            <button
              type="button"
              className={`btn project-menu-danger project-menu-hold${holding === "bulk" ? " holding" : ""}`}
              disabled={checkedPaths.size === 0}
              onPointerDown={(e) => {
                e.preventDefault();
                startHold("bulk", () => void removeCheckedProjects(), e.currentTarget, e.pointerId);
              }}
              onPointerUp={cancelHold}
              onPointerLeave={cancelHold}
              onPointerCancel={cancelHold}
              onKeyDown={(e) => {
                if ((e.key === "Enter" || e.key === " ") && !e.repeat) {
                  startHold("bulk", () => void removeCheckedProjects());
                }
              }}
              onKeyUp={cancelHold}
              onBlur={cancelHold}
            >
              <span>
                {holding === "bulk"
                  ? "Keep holding…"
                  : `Delete ${checkedPaths.size} project${checkedPaths.size === 1 ? "" : "s"}`}
              </span>
            </button>
          </div>
        )}
        {filteredProjects.length === 0 ? (
          <p className="hint">
            {query.trim()
              ? `No projects match "${query.trim()}".`
              : "No saved projects yet - create one above."}
          </p>
        ) : (
          <ul className="project-list">
            {filteredProjects.map((row) => (
              <li key={row.path}>
                {renaming?.path === row.path ? (
                  <div className="project-rename-row">
                    <input
                      className="input grow"
                      aria-label="Project name"
                      autoFocus
                      value={renaming.name}
                      onChange={(e) => setRenaming({ path: row.path, name: e.target.value })}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void submitRename();
                        else if (e.key === "Escape") setRenaming(null);
                      }}
                    />
                    <button className="btn btn-accent" onClick={() => void submitRename()}>
                      <Icon name="check" size={14} /> Save
                    </button>
                    <button className="btn" onClick={() => setRenaming(null)}>
                      <Icon name="close" size={14} /> Cancel
                    </button>
                  </div>
                ) : selectMode ? (
                  <button
                    type="button"
                    className={`project-row project-row-select${checkedPaths.has(row.path) ? " project-row-checked" : ""}`}
                    aria-pressed={checkedPaths.has(row.path)}
                    onClick={() =>
                      setCheckedPaths((prev) => {
                        const next = new Set(prev);
                        if (next.has(row.path)) next.delete(row.path);
                        else next.add(row.path);
                        // Nothing selected: the selection bar closes.
                        if (next.size === 0) setSelectMode(false);
                        return next;
                      })
                    }
                  >
                    <span
                      className={`project-check${checkedPaths.has(row.path) ? " project-check-on" : ""}`}
                      aria-hidden="true"
                    >
                      {checkedPaths.has(row.path) && <Icon name="check" size={14} />}
                    </span>
                    <span className="project-meta">
                      <strong>{row.name}</strong>
                      <span className="hint">
                        {row.modified ? new Date(row.modified * 1000).toLocaleString() : ""}
                      </span>
                    </span>
                  </button>
                ) : (
                  <div className="project-item">
                    <div className="project-swipe">
                      <button
                        type="button"
                        className={`project-swipe-delete project-menu-hold${holding === `swipe-${row.path}` ? " holding" : ""}`}
                        aria-label={`Delete ${row.name}`}
                        onPointerDown={(e) => {
                          e.preventDefault();
                          startHold(
                            `swipe-${row.path}`,
                            () => void removeProject(row.path),
                            e.currentTarget,
                            e.pointerId,
                          );
                        }}
                        onPointerUp={cancelHold}
                        onPointerCancel={cancelHold}
                        onKeyDown={(e) => {
                          if ((e.key === "Enter" || e.key === " ") && !e.repeat) {
                            startHold(`swipe-${row.path}`, () => void removeProject(row.path));
                          }
                        }}
                        onKeyUp={cancelHold}
                        onBlur={cancelHold}
                      >
                        <span>
                          {holding === `swipe-${row.path}` ? "Hold…" : "Hold to delete"}
                        </span>
                      </button>
                      <button
                      type="button"
                      className="project-row"
                      onPointerDown={rowDown(row.path)}
                      onPointerMove={rowMove(row.path)}
                      onPointerUp={rowUp(row.path)}
                      onPointerCancel={rowUp(row.path)}
                      // Always controlled: a stale imperative transform must never
                      // leave the delete action showing after an outside tap.
                      style={{
                        transform:
                          swipeOpen === row.path ? "translateX(-88px)" : "translateX(0px)",
                      }}
                      onClick={() => {
                        if (suppressClick.current) {
                          suppressClick.current = false;
                          return;
                        }
                        if (Math.abs(lastSwipeDx.current) > 8) return; // a swipe, not a tap
                        if (swipeOpen === row.path) {
                          setSwipeOpen(null);
                          return;
                        }
                        setPath(row.path);
                        void (async () => {
                          try {
                            const json: string = await invoke("open_project", { path: row.path });
                            const parsed = JSON.parse(json) as Project;
                            showEditor(parsed);
                            setSavedJson(JSON.stringify(parsed));
                            setError(null);
                          } catch (e) {
                            setError(String(e));
                          }
                        })();
                      }}
                    >
                      {projectThumbs[row.path] ? (
                        <img
                          className="project-thumb project-thumb-img"
                          src={assetSrc(projectThumbs[row.path])}
                          alt=""
                        />
                      ) : (
                        <span className="project-thumb" aria-hidden="true">
                          {row.name.slice(0, 1).toUpperCase()}
                        </span>
                      )}
                      <span className="project-meta">
                        <strong>{row.name}</strong>
                        <span className="hint">
                          {row.modified ? new Date(row.modified * 1000).toLocaleString() : ""}
                        </span>
                      </span>
                      </button>
                    </div>
                    <button
                      type="button"
                      className="project-kebab"
                      aria-label={`Options for ${row.name}`}
                      aria-expanded={menuFor === row.path}
                      onClick={() => {
                        setMenuFor(menuFor === row.path ? null : row.path);
                        cancelHold();
                      }}
                    >
                      <Icon name="more" size={18} />
                    </button>
                    {menuFor === row.path && (
                      <div className="project-menu" role="menu">
                        <button
                          role="menuitem"
                          onClick={() => {
                            setRenaming({ path: row.path, name: row.name });
                            setMenuFor(null);
                          }}
                        >
                          <Icon name="edit" size={14} /> Rename
                        </button>
                        <button role="menuitem" onClick={() => void duplicateProject(row.path)}>
                          <Icon name="duplicate" size={14} /> Duplicate
                        </button>
                      </div>
                    )}
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
        <details
          className="path-open"
          onToggle={(e) => {
            if (e.currentTarget.open) e.currentTarget.querySelector("input")?.focus();
          }}
        >
          <summary className="hint">Open from a file path</summary>
          <div className="row" style={{ marginTop: 8 }}>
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
          </div>
        </details>
      </section>

      {error && <pre className="error" style={{ marginTop: 12 }}>{error}</pre>}

        </>
      )}

      {tab === "catalog" && (
        <ErrorBoundary>
          <CatalogPanel />
        </ErrorBoundary>
      )}
      {tab === "settings" && (
        <ErrorBoundary>
          <SettingsPanel />
        </ErrorBoundary>
      )}
    </main>
  );
}
