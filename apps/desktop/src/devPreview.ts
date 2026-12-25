// Browser preview bridge.
//
// When the UI is served by vite alone (no Tauri host), stub the IPC layer so
// every screen is explorable in a normal browser. Only active in dev builds
// outside the Tauri shell - the production bundle inside the app is untouched.

interface MockProject {
  schema_version: number;
  name: string;
  timeline: {
    fps: { num: number; den: number };
    tracks: {
      id: number;
      kind: string;
      name: string;
      locked: boolean;
      clips: Record<string, unknown>[];
    }[];
  };
}

const clip = (id: number, name: string, start: number, duration: number, extra: Record<string, unknown> = {}) => ({
  id,
  name,
  start,
  duration,
  source_in: 0,
  reversed: false,
  speed_milli: 1000,
  freeze_frame: null,
  ...extra,
});

const mockProject: MockProject = {
  schema_version: 3,
  name: "Preview project",
  timeline: {
    fps: { num: 30, den: 1 },
    tracks: [
      {
        id: 1,
        kind: "Video",
        name: "V1",
        locked: false,
        clips: [clip(1, "intro", 0, 60, { media_path: "/sample.mp4" }), clip(2, "main", 60, 120)],
      },
      {
        id: 2,
        kind: "Audio",
        name: "A1",
        locked: false,
        clips: [clip(3, "music", 0, 180)],
      },
      {
        id: 3,
        kind: "Text",
        name: "T1",
        locked: false,
        clips: [clip(4, "Title", 10, 50, { rich_text: { content: "Title" } })],
      },
    ],
  },
};

const MEDIA_KEY = "freecuts-preview-media";
const PROJECTS_KEY = "freecuts-preview-projects";
const PROJECT_KEY_PREFIX = "freecuts-preview-project:";

/** Projects saved from the browser preview (stored like the app's files). */
function readPreviewProjects(): { path: string; name: string; modified: number }[] {
  try {
    const raw = localStorage.getItem(PROJECTS_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed)
      ? (parsed as { path: string; name: string; modified: number }[])
      : [];
  } catch {
    return [];
  }
}

/** Media imported in the browser preview (kept like the app's media dir). */
function readPreviewMedia(): { path: string; name: string; size: number; dataBase64?: string }[] {
  try {
    const raw = localStorage.getItem(MEDIA_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? (parsed as { path: string; name: string; size: number }[]) : [];
  } catch {
    return [];
  }
}

export function installDevPreviewMock(): void {
  if (!import.meta.env.DEV || "__TAURI_INTERNALS__" in window) return;
  const nameFromPath = (p: string) => p.split("/").pop() ?? "";
  const extFromPath = (name: string) => name.split(".").pop()?.toLowerCase() ?? "";
  const handlers: Record<string, (args?: Record<string, unknown>) => unknown> = {
    open_project: (args) => {
      const path = String(args?.path ?? "");
      try {
        const stored = localStorage.getItem(`${PROJECT_KEY_PREFIX}${path}`);
        if (stored) return stored;
      } catch {
        // Storage is optional.
      }
      const params = new URLSearchParams(window.location.search);
      if (params.get("empty") === "1") {
        return JSON.stringify({
          ...mockProject,
          name: "Empty project",
          timeline: { ...mockProject.timeline, tracks: [] },
        });
      }
      // ?stress=N loads N clips over 10 tracks to measure heavy timelines.
      const stress = Number(params.get("stress") ?? 0);
      if (stress > 0) {
        const tracks = Array.from({ length: 10 }, (_, t) => ({
          id: t + 1,
          kind: t === 9 ? "Audio" : t === 8 ? "Text" : "Video",
          name: `T${t + 1}`,
          locked: false,
          clips: Array.from({ length: Math.ceil(stress / 10) }, (_, i) => ({
            id: t * 100_000 + i + 1,
            name: `c${t}-${i}`,
            start: i * 40,
            duration: 38,
            source_in: 0,
            reversed: false,
            speed_milli: 1000,
            freeze_frame: null,
          })),
        }));
        return JSON.stringify({
          ...mockProject,
          name: `Stress ${stress}`,
          timeline: { ...mockProject.timeline, tracks },
        });
      }
      return JSON.stringify(mockProject);
    },
    save_project: (args) => {
      // Persist like the app: the project list only shows what was saved.
      const path = String(args?.path ?? "");
      if (!path) return null;
      const name = path.split("/").pop()?.replace(/\.fctsproj$/, "") ?? "project";
      try {
        const rows = readPreviewProjects().filter((r) => r.path !== path);
        rows.unshift({ path, name, modified: Math.floor(Date.now() / 1000) });
        localStorage.setItem(PROJECTS_KEY, JSON.stringify(rows));
        localStorage.setItem(`${PROJECT_KEY_PREFIX}${path}`, String(args?.projectJson ?? ""));
      } catch {
        // Storage is optional.
      }
      return null;
    },
    ai_catalog: () =>
      JSON.stringify({
        color_filters: ["Vintage", "Noir", "Warm", "Cinematic"],
        text_animations: ["Fade In", "Pop", "Typewriter"],
        text_styles: ["Clean", "Bold Outline"],
        voice_effects: ["Robot", "Echo"],
        transitions: ["Dissolve", "Wipe", "Zoom", "Glitch", "Flash", "Burn"],
      }),
    caption_import: (args) => {
      // Minimal SRT/VTT parse so the browser preview behaves like the app.
      const text = String(args?.text ?? "").replace(/\r/g, "");
      const cues = [];
      for (const block of text.split(/\n\n+/)) {
        const lines = block.split("\n").filter((l) => l.trim() !== "");
        const timing = lines.find((l) => l.includes("-->"));
        if (!timing) continue;
        const [a, b] = timing.split("-->").map((s) => s.trim());
        const frames = (ts: string) => {
          const [h, m, rest] = ts.split(":");
          const [s, ms] = rest.replace(",", ".").split(".");
          return Math.round((Number(h) * 3600 + Number(m) * 60 + Number(s) + Number(ms ?? 0) / 1000) * 30);
        };
        const body = lines.filter((l) => l !== timing && !/^\d+$/.test(l.trim())).join(" ");
        cues.push({ start: frames(a), end: frames(b), text: body, secondary_text: null, words: [] });
      }
      return JSON.stringify(cues);
    },
    caption_export: () => "WEBVTT\n\n",
    load_preset_packs: () => JSON.stringify([]),
    list_media: () =>
      JSON.stringify([
        ...readPreviewMedia(),
        { path: "/data/app/media/beach.mp4", name: "beach.mp4", size: 4200000 },
        { path: "/data/app/media/voice.wav", name: "voice.wav", size: 880000 },
        { path: "/data/app/media/logo.png", name: "logo.png", size: 24000 },
      ]),
    list_projects: () => JSON.stringify(readPreviewProjects()),
    import_project: (args) => String(args?.path ?? ""),
    default_project_path: (args) => `/data/app/${String(args?.name ?? "Untitled")}.fctsproj`,
    rename_project: (args) => {
      const path = String(args?.path ?? "");
      const dir = path.split("/").slice(0, -1).join("/");
      const safe = String(args?.newName ?? "")
        .trim()
        .replace(/[^A-Za-z0-9._ -]/g, "_");
      if (!safe) throw new Error("project name is empty");
      const target = `${dir}/${safe}.fctsproj`;
      if (target === path) return path;
      const rows = readPreviewProjects();
      if (rows.some((r) => r.path === target)) {
        throw new Error(`a project named "${safe}" already exists`);
      }
      try {
        const content = localStorage.getItem(`${PROJECT_KEY_PREFIX}${path}`);
        localStorage.setItem(
          PROJECTS_KEY,
          JSON.stringify(
            rows.map((r) => (r.path === path ? { ...r, path: target, name: safe } : r)),
          ),
        );
        if (content !== null) {
          localStorage.removeItem(`${PROJECT_KEY_PREFIX}${path}`);
          localStorage.setItem(`${PROJECT_KEY_PREFIX}${target}`, content);
        }
      } catch {
        // Storage is optional.
      }
      return target;
    },
    delete_project: (args) => {
      const path = String(args?.path ?? "");
      try {
        localStorage.setItem(
          PROJECTS_KEY,
          JSON.stringify(readPreviewProjects().filter((r) => r.path !== path)),
        );
        localStorage.removeItem(`${PROJECT_KEY_PREFIX}${path}`);
      } catch {
        // Storage is optional.
      }
      return null;
    },
    duplicate_project: (args) => {
      const path = String(args?.path ?? "");
      const stem = path.split("/").pop()?.replace(/\.fctsproj$/, "") ?? "project";
      let target = `/data/app/${stem} copy.fctsproj`;
      let n = 2;
      while (readPreviewProjects().some((r) => r.path === target)) {
        target = `/data/app/${stem} copy ${n}.fctsproj`;
        n += 1;
      }
      try {
        const content = localStorage.getItem(`${PROJECT_KEY_PREFIX}${path}`) ?? "";
        const name = target.split("/").pop()?.replace(/\.fctsproj$/, "") ?? "copy";
        const rows = readPreviewProjects();
        rows.unshift({ path: target, name, modified: Math.floor(Date.now() / 1000) });
        localStorage.setItem(PROJECTS_KEY, JSON.stringify(rows));
        localStorage.setItem(`${PROJECT_KEY_PREFIX}${target}`, content);
      } catch {
        // Storage is optional.
      }
      return target;
    },
    export_file: () => "/data/app/exports/export.json",
    media_thumbnail: async (args) => {
      const path = String(args?.path ?? "");

      // 1. Imported images: return the actual image data URL from localStorage.
      try {
        const rows = readPreviewMedia();
        const row = rows.find((r) => r.path === path);
        if (row?.dataBase64 && /\.(png|jpe?g|webp|gif|bmp)$/i.test(nameFromPath(path))) {
          return `data:image/${extFromPath(nameFromPath(path))};base64,${row.dataBase64}`;
        }
      } catch {
        // Fall through to placeholder below.
      }

      // 2. Images (non-imported): colored placeholder SVG.
      if (/\.(png|jpe?g|webp|gif|bmp)$/i.test(path)) {
        const name = path.split("/").pop() ?? "img";
        const letter = name[0]?.toUpperCase() ?? "I";
        const colors = ["#a78bfa", "#34d399", "#fbbf24", "#fb7185", "#60a5fa"];
        const color = colors[letter.charCodeAt(0) % colors.length];
        const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"><rect width="160" height="90" fill="${color}"/><text x="80" y="52" font-size="24" fill="#ffffff" text-anchor="middle" font-family="sans-serif">${letter}</text></svg>`;
        return "data:image/svg+xml," + encodeURIComponent(svg);
      }

      // 3. Videos: extract a real frame from the bundled sample.mp4.
      if (/\.(mp4|webm|mov)$/i.test(path)) {
        return await new Promise<string>((resolve) => {
          const video = document.createElement("video");
          video.src = "/sample.mp4";
          video.muted = true;
          video.preload = "auto";
          video.onloadeddata = () => {
            video.currentTime = Math.min(1, (video.duration || 2) / 2);
          };
          video.onseeked = () => {
            const canvas = document.createElement("canvas");
            canvas.width = 160;
            canvas.height = Math.max(
              1,
              Math.round((160 * (video.videoHeight || 90)) / (video.videoWidth || 160)),
            );
            canvas.getContext("2d")?.drawImage(video, 0, 0, canvas.width, canvas.height);
            try {
              resolve(canvas.toDataURL("image/png"));
            } catch {
              resolve("");
            }
          };
          video.onerror = () => resolve("");
          setTimeout(() => resolve(""), 3000);
        });
      }

      // 4. Audio: waveform-style placeholder SVG.
      if (/\.(mp3|wav|m4a|aac|flac|ogg|opus)$/i.test(path)) {
        const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"><rect width="160" height="90" fill="#10b981"/><path d="M20,30 L30,60 L40,30 L50,70 L60,30 L70,50 L80,30 L90,60 L100,30 L110,40 L120,30 L130,50 L140,30" stroke="#ffffff" stroke-width="3" fill="none" stroke-linecap="round"/><text x="80" y="80" font-size="12" fill="#ffffff" text-anchor="middle" font-family="sans-serif">♪</text></svg>`;
        return "data:image/svg+xml," + encodeURIComponent(svg);
      }

      return "";
    },
    project_thumbnail: (args) => {
      const name = String(args?.path ?? "").split("/").pop() ?? "project";
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="88" height="88"><rect width="88" height="88" fill="#262523"/><text x="44" y="52" font-size="30" fill="#a78bfa" text-anchor="middle" font-family="sans-serif">${(name[0] ?? "P").toUpperCase()}</text></svg>`;
      return "data:image/svg+xml," + encodeURIComponent(svg);
    },
    // Simulates a device render so the export flow is testable in a browser.
    render_project: async () => {
      await new Promise((r) => setTimeout(r, 300));
      return "/data/app/exports/Preview project.mp4";
    },
    import_media: (args) => {
      const name = String(args?.name ?? "import.bin");
      const path = `/data/app/media/${name}`;
      try {
        const rows = readPreviewMedia().filter((r) => r.path !== path);
        rows.unshift({ path, name, size: String(args?.dataBase64 ?? "").length, dataBase64: (args?.dataBase64 as string | undefined) });
        localStorage.setItem(MEDIA_KEY, JSON.stringify(rows));
      } catch {
        // Storage is optional.
      }
      return path;
    },
    import_media_begin: (args) => {
      const name = String(args?.name ?? "import.bin");
      const path = `/data/app/media/${name}`;
      try {
        const rows = readPreviewMedia().filter((r) => r.path !== path);
        rows.unshift({ path, name, size: 0 });
        localStorage.setItem(MEDIA_KEY, JSON.stringify(rows));
      } catch {
        // Storage is optional.
      }
      return path;
    },
    import_media_chunk: (args) => {
      const path = String(args?.path ?? "");
      try {
        const rows = readPreviewMedia().map((r) =>
          r.path === path ? { ...r, size: r.size + String(args?.dataBase64 ?? "").length } : r,
        );
        localStorage.setItem(MEDIA_KEY, JSON.stringify(rows));
      } catch {
        // Storage is optional.
      }
      return null;
    },
    find_filler_cuts: () => JSON.stringify([]),
    set_text_animation: (args) => {
      const text = JSON.parse(String(args?.richTextJson ?? "{}"));
      return JSON.stringify({ ...text, animation: String(args?.animation ?? "FadeIn") });
    },
    apply_text_style: (args) => {
      const text = JSON.parse(String(args?.richTextJson ?? "{}"));
      const style = String(args?.style ?? "Clean");
      const looks: Record<string, Record<string, unknown>> = {
        Clean: { font_size_px: 48, color: "#E4E4E7", effects: {} },
        "Bold Outline": {
          font_size_px: 56,
          color: "#FFFFFF",
          effects: { stroke_px: 6, stroke_color: "#000000" },
        },
      };
      return JSON.stringify({ ...text, ...(looks[style] ?? looks.Clean) });
    },
    sample_text_animation: (args) => {
      const frame = Number(args?.frame ?? 0);
      const duration = Math.max(1, Number(args?.duration ?? 60));
      const t = Math.min(1, frame / duration);
      return JSON.stringify({
        opacity: t,
        scale: 1,
        offset: [0, (1 - t) * 40],
        visible_chars: null,
        rotation_deg: 0,
      });
    },
  };
  (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"] = {
    invoke: async (cmd: string, args?: Record<string, unknown>) => handlers[cmd]?.(args) ?? null,
  };
}
