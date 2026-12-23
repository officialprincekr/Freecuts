#!/usr/bin/env node
// End-to-end checks of the desktop UI against the vite dev server, driven by
// the obscura headless browser. Each scenario runs real DOM interactions
// (clicks, typing, slider drags) and asserts on the resulting state.
//
// Usage: node scripts/e2e.mjs [baseURL]
// Requires: obscura on PATH and `npm run dev` already serving the app.

import { spawnSync } from "node:child_process";

const BASE = process.argv[2] ?? "http://localhost:5173";
let failures = 0;
let passes = 0;

function check(name, result, assertions) {
  let parsed;
  try {
    parsed = JSON.parse(result);
  } catch {
    failures += 1;
    console.log(`FAIL ${name}: eval returned non-JSON: ${String(result).slice(0, 300)}`);
    return;
  }
  for (const [key, expected] of Object.entries(assertions)) {
    const actual = parsed[key];
    const ok = JSON.stringify(actual) === JSON.stringify(expected);
    if (ok) {
      passes += 1;
      console.log(`ok   ${name} · ${key} = ${JSON.stringify(actual)}`);
    } else {
      failures += 1;
      console.log(`FAIL ${name} · ${key}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
    }
  }
}

function run(name, url, script, assertions) {
  const res = spawnSync(
    "obscura",
    ["scrape", url, "--allow-private-network", "-q", "-e", script],
    { encoding: "utf8", timeout: 180_000 },
  );
  if (res.status !== 0 && !res.stdout) {
    failures += 1;
    console.log(`FAIL ${name}: obscura failed (${res.status}): ${res.stderr.slice(0, 300)}`);
    return;
  }
  let evalResult;
  try {
    const out = JSON.parse(res.stdout);
    evalResult = (Array.isArray(out) ? out[0] : out.results?.[0])?.eval;
  } catch {
    failures += 1;
    console.log(`FAIL ${name}: cannot parse obscura output: ${res.stdout.slice(0, 300)}`);
    return;
  }
  if (evalResult === undefined) {
    failures += 1;
    console.log(`FAIL ${name}: no eval result in ${res.stdout.slice(0, 300)}`);
    return;
  }
  check(name, evalResult, assertions);
}

const helpers = `
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const byText = (sel, text) => [...document.querySelectorAll(sel)].find((el) => el.textContent.trim().includes(text));
  // Walk the prototype chain: some webviews lack the accessor on the
  // element's own prototype.
  const setValue = (el, value) => {
    let proto = Object.getPrototypeOf(el);
    while (proto && !Object.getOwnPropertyDescriptor(proto, "value")?.set) {
      proto = Object.getPrototypeOf(proto);
    }
    Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };
`;

// 1. First-run welcome gate leads into the app.
run(
  "welcome gate",
  `${BASE}/`,
  `(async () => { ${helpers}
    const start = byText("button", "Get started");
    const welcomeShown = !!start;
    start?.click();
    await wait(120);
    const hero = !!byText("button", "New project");
    return JSON.stringify({ welcomeShown, hero });
  })()`,
  { welcomeShown: true, hero: true },
);

// 2. Catalog search filters the asset grid.
run(
  "catalog search",
  `${BASE}/?only=catalog`,
  `(async () => { ${helpers}
    for (let i = 0; i < 50 && document.querySelectorAll(".panel button img").length === 0; i++) await wait(100);
    const tiles = () => [...document.querySelectorAll(".panel button")].filter((b) => b.querySelector("img"));
    const total = tiles().length;
    const search = document.querySelector('input[aria-label="Search assets"]');
    setValue(search, "noir");
    await wait(200);
    const names = tiles().map((b) => b.textContent.trim().toLowerCase());
    const filtered = names.length > 0 && names.length < total && names.every((n) => n.includes("noir"));
    return JSON.stringify({ total, filteredCount: names.length, filtered });
  })()`,
  { filtered: true },
);

// 3. Selecting a catalog asset fetches and verifies it automatically.
run(
  "catalog auto-fetch",
  `${BASE}/?only=catalog`,
  `(async () => { ${helpers}
    let tile;
    for (let i = 0; i < 50; i++) {
      tile = [...document.querySelectorAll("button")].find((b) => b.querySelector("img"));
      if (tile) break;
      await wait(100);
    }
    tile?.click();
    for (let i = 0; i < 100; i++) {
      await wait(200);
      const status = document.body.textContent;
      if (status.includes("Ready - verified") || status.includes("Ready (cached)")) return JSON.stringify({ ready: true });
      if (status.includes("Error:")) return JSON.stringify({ ready: false, error: status.slice(status.indexOf("Error:"), status.indexOf("Error:") + 120) });
    }
    return JSON.stringify({ ready: false, error: "timeout" });
  })()`,
  { ready: true },
);

// 4. Theme switch applies the CSS variables.
run(
  "theme switch",
  `${BASE}/?only=settings`,
  `(async () => { ${helpers}
    byText("button", "AMOLED").click();
    await wait(80);
    const amoled = document.documentElement.style.getPropertyValue("--bg");
    byText("button", "Light").click();
    await wait(80);
    const light = document.documentElement.style.getPropertyValue("--bg");
    byText("button", "Ocean").click();
    await wait(80);
    const accent = document.documentElement.style.getPropertyValue("--accent");
    return JSON.stringify({ amoled, light, accentChanged: accent.length > 0 });
  })()`,
  { amoled: "#000000", light: "#f7f6f2", accentChanged: true },
);

// 5. Editor: select a clip, split it, undo, delete.
run(
  "editor clip tools",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    const clips = () => document.querySelectorAll(".tl-clip").length;
    const before = clips();
    document.querySelector(".tl-clip")?.click();
    await wait(80);
    const clipTools = !!byText("button", "Split") && !!byText("button", "Back");
    // Playhead sits at the clip start after selecting: scroll it 40px in (20 frames).
    const scroller = document.querySelector(".timeline-scroll");
    scroller.scrollLeft = 40;
    scroller.dispatchEvent(new Event("scroll"));
    await wait(80);
    byText("button", "Split").click();
    await wait(80);
    const afterSplit = clips();
    const undo = document.querySelector('button[aria-label="Undo"]');
    undo?.click();
    await wait(80);
    const afterUndo = clips();
    document.querySelector(".tl-clip")?.click();
    await wait(80);
    byText("button", "Delete").click();
    await wait(80);
    const afterDelete = clips();
    return JSON.stringify({ before, clipTools, afterSplit, afterUndo, afterDelete });
  })()`,
  { before: 4, clipTools: true, afterSplit: 5, afterUndo: 4, afterDelete: 3 },
);

// 6. Export sheet: sliders are live.
run(
  "export sheet",
  `${BASE}/?screen=editor&sheet=export`,
  `(async () => { ${helpers}
    const sizeText = () => [...document.querySelectorAll("p")].find((p) => p.textContent.includes("Estimated file size"))?.textContent ?? "";
    const before = sizeText();
    const sliders = [...document.querySelectorAll('.sheet input[type="range"]')];
    setValue(sliders[0], "4"); // 4K
    await wait(80);
    const after = sizeText();
    const labels = document.querySelector(".sheet").textContent;
    return JSON.stringify({ before, after, changed: before !== after, hasAspects: labels.includes("9:16") && labels.includes("16:9") });
  })()`,
  { changed: true, hasAspects: true },
);

// 7. Text-animation preview appears and animates (Text sheet -> Animate tab).
run(
  "animation preview",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    const textClip = [...document.querySelectorAll(".tl-clip")].find((c) => c.textContent.includes("Title"));
    textClip?.click();
    await wait(150);
    byText("button", "Style")?.click();
    await wait(200);
    byText("button", "Animate")?.click();
    let chip;
    for (let i = 0; i < 40; i++) { chip = byText("button", "Fade In"); if (chip) break; await wait(100); }
    chip?.click();
    await wait(500);
    const span = document.querySelector('.anim-stage span[style*="opacity"]');
    const first = span?.getAttribute("style") ?? "";
    await wait(500);
    const second = span?.getAttribute("style") ?? "";
    return JSON.stringify({ appeared: !!span, animated: first !== second && first.length > 0 });
  })()`,
  { appeared: true, animated: true },
);

// 8. Empty project: the editor renders its empty state and stays usable.
run(
  "empty project",
  `${BASE}/?screen=editor&empty=1`,
  `(async () => { ${helpers}
    await wait(100);
    const clips = document.querySelectorAll(".tl-clip").length;
    const toolbar = !!byText("button", "Text") && !!byText("button", "Save");
    const play = document.querySelector('button[aria-label="Play"]');
    play?.click();
    await wait(150);
    const playing = document.querySelector('button[aria-label="Pause"]') !== null;
    play && document.querySelector('button[aria-label="Pause"]')?.click();
    byText("button", "Export")?.click();
    await wait(100);
    const sheet = !!document.querySelector(".sheet");
    return JSON.stringify({ clips, toolbar, playing, sheet });
  })()`,
  { clips: 0, toolbar: true, playing: true, sheet: true },
);

// 9. Rapid clicks never break the editor.
run(
  "rapid clicks",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    const first = document.querySelector(".tl-clip");
    first?.click();
    await wait(50);
    const split = byText("button", "Split");
    for (let i = 0; i < 12; i++) split?.click(); // hammer
    await wait(200);
    const undo = document.querySelector('button[aria-label="Undo"]');
    for (let i = 0; i < 25; i++) undo?.click(); // more undos than edits
    await wait(200);
    const clips = document.querySelectorAll(".tl-clip").length;
    const appAlive = !!byText("button", "New project") || !!document.querySelector(".editor");
    const boundary = document.body.textContent.includes("Something went wrong");
    return JSON.stringify({ clips, appAlive, boundary });
  })()`,
  { clips: 4, appAlive: true, boundary: false },
);

// 10. Large caption import: 300 cues parse and scan for fillers.
const bigSrt = (() => {
  const ts = (ms) => {
    const p = (n, w = 2) => String(n).padStart(w, "0");
    return `${p(Math.floor(ms / 3600000))}:${p(Math.floor(ms / 60000) % 60)}:${p(Math.floor(ms / 1000) % 60)},${p(ms % 1000, 3)}`;
  };
  let out = "";
  for (let i = 0; i < 300; i++) {
    out += `${i + 1}\n${ts(i * 1000)} --> ${ts((i + 1) * 1000)}\n${i % 10 === 0 ? "um okay" : `line ${i}`}\n\n`;
  }
  return out;
})();

run(
  "large caption import",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    byText("button", "Captions")?.click();
    let area;
    for (let i = 0; i < 50; i++) { area = document.querySelector("textarea"); if (area) break; await wait(100); }
    setValue(area, ${JSON.stringify(bigSrt)});
    await wait(50);
    byText("button", "Fillers")?.click();
    let note = "";
    for (let i = 0; i < 50; i++) {
      note = [...document.querySelectorAll("p")].map((p) => p.textContent).find((t) => t?.includes("cues")) ?? "";
      if (note) break;
      await wait(100);
    }
    const cueCount = Number(note.match(/^(\\d+)/)?.[1] ?? 0);
    const fromFile = !!byText("button", "From file");
    return JSON.stringify({ cueCount, fromFile });
  })()`,
  // SRT has no word timing, so the filler scan correctly finds none.
  { cueCount: 300, fromFile: true },
);

// 11. Large timeline is virtualized: mount count stays bounded, the window
// follows the scroll, and the mounted pills stay interactive.
run(
  "timeline virtualization",
  `${BASE}/?screen=editor&stress=300`,
  `(async () => { ${helpers}
    await wait(300);
    const mounted = document.querySelectorAll(".tl-clip").length;
    const bounded = mounted > 0 && mounted < 300;
    const scroller = document.querySelector(".timeline-scroll");
    scroller.scrollLeft = 1600;
    scroller.dispatchEvent(new Event("scroll"));
    await wait(300);
    const mountedAfter = document.querySelectorAll(".tl-clip").length;
    const names = [...document.querySelectorAll(".tl-clip")].map((el) => el.textContent).join(" ");
    const windowFollowed = /c0-(1[5-9]|2\\d)/.test(names);
    document.querySelector(".tl-clip")?.click();
    await wait(100);
    const selected = !!document.querySelector(".tl-clip-active");
    return JSON.stringify({ bounded, boundedAfterScroll: mountedAfter < 300, windowFollowed, selected });
  })()`,
  { bounded: true, boundedAfterScroll: true, windowFollowed: true, selected: true },
);

// 12. In-app render: the export sheet renders through the IPC bridge and
// shows the resulting video path.
run(
  "in-app render",
  `${BASE}/?screen=editor&sheet=export`,
  `(async () => { ${helpers}
    await wait(200);
    const renderBtn = byText("button", "Render");
    renderBtn?.click();
    await wait(700);
    const path = document.querySelector(".pre")?.textContent ?? "";
    const done = document.body.textContent.includes("Video rendered");
    const toast = [...document.querySelectorAll(".toast")].map((t) => t.textContent).join(" ");
    return JSON.stringify({ clicked: !!renderBtn, done, path, toast });
  })()`,
  { clicked: true, done: true, path: "/data/app/exports/Preview project.mp4", toast: "Render finished" },
);

// 13. Trim handles: the selected clip gets edge handles that resize it.
run(
  "trim handles",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    const fire = (el, type, x) =>
      el.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, clientX: x, clientY: 10, isPrimary: true }));
    const pill = document.querySelector(".tl-clip");
    pill.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    await wait(100);
    const handles = pill.querySelectorAll(".tl-handle").length;
    const width = () => document.querySelector(".tl-clip-active").getBoundingClientRect().width;
    const w0 = width();
    const right = pill.querySelector(".tl-handle-right");
    fire(right, "pointerdown", 150);
    fire(right, "pointermove", 190);
    fire(right, "pointerup", 190);
    await wait(120);
    const w1 = width();
    const left = pill.querySelector(".tl-handle-left");
    fire(left, "pointerdown", 200);
    fire(left, "pointermove", 240);
    fire(left, "pointerup", 240);
    await wait(120);
    const w2 = width();
    return JSON.stringify({ handles, grew: w1 > w0, shrank: w2 < w1 });
  })()`,
  { handles: 2, grew: true, shrank: true },
);

// 14. Back and focus layers: sheets take focus, Escape closes them, the
// system back button closes the sheet, then the editor, then the tab.
run(
  "back and focus layers",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    document.querySelector(".tl-clip")?.click();
    await wait(80);
    byText("button", "Basic")?.click();
    await wait(120);
    const sheet = document.querySelector(".sheet");
    const focusInSheet = !!sheet && sheet.contains(document.activeElement);
    // Poll instead of fixed waits: the headless browser is slow and each
    // run must give the same answer.
    const until = async (predicate, ms = 4000) => {
      const t0 = Date.now();
      while (!predicate() && Date.now() - t0 < ms) await wait(50);
      return !!predicate();
    };
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    const escapeClosed = await until(() => !document.querySelector(".sheet"));
    byText("button", "Basic")?.click();
    await wait(120);
    const reopened = !!document.querySelector(".sheet");
    history.back();
    const backClosedSheet = await until(
      () => !document.querySelector(".sheet") && !!document.querySelector(".editor"),
    );
    history.back();
    const backLeftEditor = await until(() => !document.querySelector(".editor"));
    byText("button", "Catalog")?.click();
    const catalogShown = await until(() => document.querySelectorAll(".panel").length > 0);
    history.back();
    const backToHome = await until(() => !!byText("button", "New project"));
    return JSON.stringify({ focusInSheet, escapeClosed, reopened, backClosedSheet, backLeftEditor, catalogShown, backToHome });
  })()`,
  {
    focusInSheet: true,
    escapeClosed: true,
    reopened: true,
    backClosedSheet: true,
    backLeftEditor: true,
    catalogShown: true,
    backToHome: true,
  },
);

// 15. Keyboard shortcuts: Space plays/pauses, Delete removes the selected
// clip and Ctrl+Z brings it back.
run(
  "keyboard shortcuts",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    const key = (k, extra = {}) =>
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, ...extra }));
    await wait(100);
    key(" ");
    await wait(120);
    const playing = !!document.querySelector('button[aria-label="Pause"]');
    key(" ");
    await wait(120);
    const paused = !!document.querySelector('button[aria-label="Play"]');
    document.querySelector(".tl-clip")?.click();
    await wait(80);
    const before = document.querySelectorAll(".tl-clip").length;
    key("Delete");
    await wait(120);
    const afterDelete = document.querySelectorAll(".tl-clip").length;
    key("z", { ctrlKey: true });
    await wait(120);
    const afterUndo = document.querySelectorAll(".tl-clip").length;
    return JSON.stringify({ playing, paused, before, afterDelete, afterUndo });
  })()`,
  { playing: true, paused: true, before: 4, afterDelete: 3, afterUndo: 4 },
);

// 16. Pinch zooms the timeline (two-pointer gesture on the scroll area).
run(
  "pinch zoom",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    const scroller = document.querySelector(".timeline-scroll");
    const pill = document.querySelector(".tl-clip");
    const w0 = pill.getBoundingClientRect().width;
    const fire = (type, id, x, y) =>
      scroller.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: id, clientX: x, clientY: y, isPrimary: id === 1 }));
    fire("pointerdown", 1, 100, 300);
    fire("pointerdown", 2, 200, 300);
    fire("pointermove", 2, 300, 300);
    await wait(120);
    const w1 = pill.getBoundingClientRect().width;
    fire("pointerup", 1, 100, 300);
    fire("pointerup", 2, 300, 300);
    return JSON.stringify({ zoomed: w1 > w0 * 1.5 });
  })()`,
  { zoomed: true },
);

// 17. Focus flow: opening a project focuses the timeline, closing leaves
// the editor's focus behind.
run(
  "focus flow",
  `${BASE}/?frame=phone`,
  `(async () => { ${helpers}
    await wait(200);
    byText("button", "New project")?.click();
    await wait(400);
    const inTimeline = document.activeElement?.classList?.contains("timeline-scroll") ?? false;
    document.querySelector('button[aria-label="Close editor"]')?.click();
    await wait(500);
    const leftEditor = !document.querySelector(".editor");
    const focusRestored = !document.activeElement?.closest?.(".editor");
    return JSON.stringify({ inTimeline, leftEditor, focusRestored });
  })()`,
  { inTimeline: true, leftEditor: true, focusRestored: true },
);

// 17b. Drafts: the projects list starts empty and a left project is kept,
// listed and resumable.
run(
  "draft projects",
  `${BASE}/?frame=phone`,
  `(async () => { ${helpers}
    await wait(300);
    const emptyHint = document.body.textContent.includes("No saved projects yet");
    byText("button", "New project")?.click();
    await wait(400);
    const inEditor = !!document.querySelector(".editor");
    document.querySelector('button[aria-label="Close editor"]')?.click();
    await wait(600);
    const rows = [...document.querySelectorAll(".project-row")];
    const draftName = rows[0]?.textContent?.trim() ?? "";
    const hasThumb = !!document.querySelector(".project-row img");
    rows[0]?.click();
    await wait(500);
    const resumed = !!document.querySelector(".editor");
    return JSON.stringify({ emptyHint, inEditor, draftCount: rows.length, isDraft: draftName.includes("Untitled"), hasThumb, resumed });
  })()`,
  { emptyHint: true, inEditor: true, draftCount: 1, isDraft: true, hasThumb: true, resumed: true },
);

// 18. Dragging a clip onto another track moves it there (cross-track drop).
run(
  "cross-track drag",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    const tracks = [...document.querySelectorAll(".tl-track")];
    const counts = () => tracks.map((t) => t.querySelectorAll(".tl-clip").length).join(",");
    const before = counts();
    const pill = tracks[0].querySelector(".tl-clip");
    const r0 = tracks[0].getBoundingClientRect();
    const r2 = tracks[2].getBoundingClientRect();
    const x = r0.left + 100;
    const fire = (type, cx, cy) =>
      pill.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, clientX: cx, clientY: cy, isPrimary: true }));
    fire("pointerdown", x, r0.top + r0.height / 2);
    fire("pointermove", x + 10, r2.top + r2.height / 2);
    await wait(60);
    const highlighted = !!document.querySelector(".tl-track-drop");
    fire("pointerup", x + 10, r2.top + r2.height / 2);
    await wait(150);
    const after = counts();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "z", ctrlKey: true, bubbles: true }));
    await wait(150);
    const undone = counts();
    return JSON.stringify({ before, highlighted, after, undone });
  })()`,
  { before: "2,1,1", highlighted: true, after: "1,1,2", undone: "2,1,1" },
);

// 19. Dragging near another clip's edge snaps to it (magnetic timeline).
run(
  "magnetic snapping",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    const title = [...document.querySelectorAll(".tl-clip")].find((el) => el.textContent.trim().startsWith("Title"));
    const row = title.closest(".tl-track").getBoundingClientRect();
    const r = title.getBoundingClientRect();
    const x = r.left + 10;
    const y = row.top + row.height / 2;
    const fire = (type, cx, cy) =>
      title.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, clientX: cx, clientY: cy, isPrimary: true }));
    fire("pointerdown", x, y);
    fire("pointermove", x + 96, y); // raw start would be frame 58
    fire("pointerup", x + 96, y);
    await wait(150);
    const pill = [...document.querySelectorAll(".tl-clip")].find((el) => el.textContent.trim().startsWith("Title"));
    return JSON.stringify({ left: pill.style.left });
  })()`,
  { left: "120px" }, // frame 60: snapped to the neighbouring clips' edge
);

// 20. Sheets dismiss with a downward swipe from their header.
run(
  "sheet swipe dismiss",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    const ev = (type, x, y) => new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, clientX: x, clientY: y, isPrimary: true });
    const openClip = async () => {
      document.querySelector(".tl-clip")?.click();
      await wait(80);
      byText("button", "Basic")?.click();
      await wait(120);
    };
    const swipe = async (dy) => {
      const sheet = document.querySelector(".sheet");
      const r = sheet.getBoundingClientRect();
      const x = r.left + 150;
      sheet.dispatchEvent(ev("pointerdown", x, r.top + 20));
      document.dispatchEvent(ev("pointermove", x, r.top + 20 + dy));
      document.dispatchEvent(ev("pointerup", x, r.top + 20 + dy));
      await wait(350);
      return !document.querySelector(".sheet");
    };
    await openClip();
    const smallDragStaysOpen = !(await swipe(30));
    const bigDragCloses = await swipe(140);
    return JSON.stringify({ smallDragStaysOpen, bigDragCloses });
  })()`,
  { smallDragStaysOpen: true, bigDragCloses: true },
);

// 21. Track management: rename, reorder, delete with undo.
run(
  "track management",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    const rows = () => [...document.querySelectorAll(".tl-rail-row")].map((r) => r.querySelector(".tl-label-btn")?.textContent.trim());
    const before = rows().join(",");
    document.querySelector(".tl-rail-row .tl-label-btn")?.click();
    await wait(120);
    const sheetShown = document.body.textContent.includes("Track V1");
    const input = document.querySelector('input[aria-label="Track name"]');
    setValue(input, "Main");
    input.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    await wait(150);
    const renamed = rows()[0];
    byText("button", "Move down")?.click();
    await wait(150);
    const moved = rows().join(",");
    byText("button", "Delete track")?.click();
    await wait(150);
    const afterDelete = rows().length;
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "z", ctrlKey: true, bubbles: true }));
    await wait(150);
    const afterUndo = rows().length;
    return JSON.stringify({ before, sheetShown, renamed, moved, afterDelete, afterUndo });
  })()`,
  { before: "V1,A1,T1", sheetShown: true, renamed: "Main", moved: "A1,Main,T1", afterDelete: 2, afterUndo: 3 },
);

// 22. Media picker: Videos/Photos tabs, thumbnail tiles, multi-select and Add.
run(
  "media sheet",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    byText("button", "Media")?.click();
    await wait(800);
    const videoTiles = document.querySelectorAll(".media-tile").length;
    document.querySelector(".media-tile")?.click();
    byText("button", "Photos")?.click();
    await wait(400);
    const photoTiles = document.querySelectorAll(".media-tile").length;
    const thumbs = document.querySelectorAll(".sheet .media-tile img").length;
    document.querySelector(".media-tile")?.click();
    await wait(100);
    const addBtn = byText("button", "Add (2)");
    const clipsBefore = document.querySelectorAll(".tl-clip").length;
    addBtn?.click();
    await wait(150);
    const clipsAfter = document.querySelectorAll(".tl-clip").length;
    return JSON.stringify({ videoTiles, photoTiles, thumbs, added: clipsAfter > clipsBefore });
  })()`,
  { videoTiles: 1, photoTiles: 1, thumbs: 1, added: true },
);

// 23. Long press opens the clip menu; copy then paste adds a clip.
run(
  "long-press clip menu",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(200);
    const press = async () => {
      const pill = document.querySelector(".tl-clip");
      const r = pill.getBoundingClientRect();
      const x = r.left + 10;
      const y = r.top + 10;
      const ev = (type) => new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, clientX: x, clientY: y, isPrimary: true });
      pill.dispatchEvent(ev("pointerdown"));
      await wait(650);
      pill.dispatchEvent(ev("pointerup"));
      pill.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    };
    await press();
    const menuShown = document.body.textContent.includes("Paste at playhead");
    byText("button", "Copy")?.click();
    await wait(120);
    const clipsBefore = document.querySelectorAll(".tl-clip").length;
    await press();
    byText("button", "Paste at playhead")?.click();
    await wait(150);
    const clipsAfter = document.querySelectorAll(".tl-clip").length;
    return JSON.stringify({ menuShown, pasted: clipsAfter > clipsBefore });
  })()`,
  { menuShown: true, pasted: true },
);

// 24. Close gap pulls later clips left; ripple delete also closes the hole.
run(
  "ripple and gap",
  `${BASE}/?screen=editor&stress=100`,
  `(async () => { ${helpers}
    await wait(300);
    const pillByText = (prefix) => [...document.querySelectorAll(".tl-clip")].find((el) => el.textContent.trim().startsWith(prefix));
    const press = async () => {
      const pill = document.querySelector(".tl-clip");
      const r = pill.getBoundingClientRect();
      const x = r.left + 10;
      const y = r.top + 10;
      const ev = (type) => new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, clientX: x, clientY: y, isPrimary: true });
      pill.dispatchEvent(ev("pointerdown"));
      await wait(650);
      pill.dispatchEvent(ev("pointerup"));
      pill.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    };
    const secondStart = () => pillByText("c0-1")?.style.left;
    const before = secondStart();
    await press();
    byText("button", "Close gap")?.click();
    await wait(150);
    const afterGapClose = secondStart();
    await press();
    byText("button", "Ripple delete")?.click();
    await wait(150);
    const afterRipple = secondStart();
    const count = document.querySelectorAll(".tl-clip").length;
    return JSON.stringify({ before, afterGapClose, afterRipple, count });
  })()`,
  // Clips sit every 40 frames with 38-frame length: a 2-frame gap -> 76px,
  // then the 38-frame ripple delete lands the next clip at 0.
  { before: "80px", afterGapClose: "76px", afterRipple: "0", count: 99 },
);

// 25. Home is minimal: no catalog strip or tabs, project search works,
// and the nav has exactly Home + Settings.
run(
  "home stays minimal",
  `${BASE}/?frame=phone`,
  `(async () => { ${helpers}
    await wait(700);
    const catalogTabs = document.querySelectorAll(".tab-row .tab").length;
    const assetCards = document.querySelectorAll(".asset-card").length;
    const bottomNav = document.querySelectorAll(".nav-item").length;
    const quick = [...document.querySelectorAll(".quick-tile")].map((n) => n.textContent.trim());
    document.querySelector('button[aria-label="Search projects"]')?.click();
    await wait(200);
    const searchInput = !!document.querySelector('input[aria-label="Search projects"]');
    document.querySelector('button[aria-label="Menu"]')?.click();
    await wait(200);
    const menuItems = [...document.querySelectorAll(".app-menu button")].map((b) => b.textContent.trim());
    return JSON.stringify({
      noCatalog: catalogTabs === 0 && assetCards === 0,
      noBottomNav: bottomNav === 0,
      menuItems,
      quick,
      searchInput,
    });
  })()`,
  { noCatalog: true, noBottomNav: true, menuItems: ["Settings"], quick: [], searchInput: true },
);

// 26. Project rows: create + save, then rename / duplicate / delete via the kebab.
run(
  "project row actions",
  `${BASE}/?frame=phone`,
  `(async () => { ${helpers}
    await wait(500);
    byText("button", "New project")?.click();
    await wait(500);
    byText("button", "Save")?.click();
    await wait(400);
    document.querySelector('button[aria-label="Close editor"]')?.click();
    await wait(500);
    const rows = () => document.querySelectorAll(".project-item").length;
    const created = rows();
    // Rename.
    document.querySelector('.project-kebab')?.click();
    await wait(150);
    byText("button", "Rename")?.click();
    await wait(150);
    const input = document.querySelector('input[aria-label="Project name"]');
    setValue(input, "My Renamed");
    byText("button", "Save")?.click();
    await wait(500);
    const renamed = [...document.querySelectorAll(".project-meta strong")].map((s) => s.textContent).some((t) => t === "My Renamed");
    // Duplicate.
    document.querySelector('.project-kebab')?.click();
    await wait(150);
    byText("button", "Duplicate")?.click();
    await wait(500);
    const afterDuplicate = rows();
    // Delete lives behind a left swipe, then hold-to-confirm.
    const row = document.querySelector(".project-swipe .project-row");
    const rect = row.getBoundingClientRect();
    const x0 = rect.left + rect.width / 2;
    row.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: x0 }));
    row.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x0 - 100 }));
    row.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientX: x0 - 100 }));
    await wait(250);
    const swiped = (document.querySelector(".project-swipe .project-row")?.style.transform ?? "").includes("-88");
    // Tapping elsewhere closes it again (no stale reveal left behind).
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    await wait(250);
    const closedAfterOutside = !(document.querySelector(".project-swipe .project-row")?.style.transform ?? "").includes("-88");
    // Re-open for the hold checks.
    const row2 = document.querySelector(".project-swipe .project-row");
    row2.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: x0 }));
    row2.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x0 - 100 }));
    row2.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientX: x0 - 100 }));
    await wait(250);
    const del = () => document.querySelector(".project-swipe-delete");
    del()?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    await wait(300);
    del()?.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    await wait(900);
    const afterShortHold = rows();
    del()?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    await wait(1200);
    const afterDelete = rows();
    return JSON.stringify({ created, renamed, afterDuplicate, swiped, closedAfterOutside, afterShortHold, afterDelete });
  })()`,
  { created: 1, renamed: true, afterDuplicate: 2, swiped: true, closedAfterOutside: true, afterShortHold: 2, afterDelete: 1 },
);

// 27. Repeat toggle: playback loops by default, stops at the end when off.
run(
  "repeat toggle",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(400);
    const scroller = document.querySelector(".timeline-scroll");
    const play = () => document.querySelector('button[aria-label="Play"], button[aria-label="Pause"]');
    const seekEnd = () => {
      scroller.scrollLeft = scroller.scrollWidth;
      scroller.dispatchEvent(new Event("scroll", { bubbles: true }));
    };
    // Repeat on (default): after the end, playback continues (still Pause).
    seekEnd();
    await wait(100);
    play()?.click();
    await wait(1500);
    const looping = play()?.getAttribute("aria-label") === "Pause";
    play()?.click();
    await wait(100);
    // Repeat off: playback stops at the end (label returns to Play).
    document.querySelector('button[aria-label="Repeat is on"]')?.click();
    await wait(100);
    seekEnd();
    await wait(100);
    play()?.click();
    await wait(1500);
    const stopped = play()?.getAttribute("aria-label") === "Play";
    return JSON.stringify({ looping, stopped });
  })()`,
  { looping: true, stopped: true },
);

// 27. Menu dismissal (outside click / Escape) and multi-select bulk delete.
run(
  "project select mode and menu dismissal",
  `${BASE}/?frame=phone`,
  `(async () => { ${helpers}
    await wait(500);
    // Make sure there is at least one project.
    if (document.querySelectorAll(".project-item").length === 0) {
      byText("button", "New project")?.click();
      await wait(400);
      byText("button", "Save")?.click();
      await wait(300);
      document.querySelector('button[aria-label="Close editor"]')?.click();
      await wait(400);
    }
    // The options menu closes on outside tap.
    document.querySelector('.project-kebab')?.click();
    await wait(150);
    const menuOpened = !!document.querySelector(".project-menu");
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    await wait(150);
    const closedOnOutside = !document.querySelector(".project-menu");
    // ...and on Escape (also serves the system back path).
    document.querySelector('.project-kebab')?.click();
    await wait(150);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await wait(150);
    const closedOnEscape = !document.querySelector(".project-menu");
    // Multi-select starts with a long press on a row (no Select button).
    const before = document.querySelectorAll(".project-item").length;
    const pressRow = () => document.querySelector(".project-item .project-row");
    pressRow()?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: 200 }));
    await wait(600);
    pressRow()?.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientX: 200 }));
    await wait(250);
    const selectionStarted = !!document.querySelector(".project-row-select");
    byText("button", "Select all")?.click();
    await wait(150);
    byText("button", "Delete ")?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    await wait(1200);
    const after = document.querySelectorAll(".project-item").length;
    return JSON.stringify({ menuOpened, closedOnOutside, closedOnEscape, hadProjects: before > 0, selectionStarted, after });
  })()`,
  { menuOpened: true, closedOnOutside: true, closedOnEscape: true, hadProjects: true, selectionStarted: true, after: 0 },
);

// 28. Mask sheet: chroma key controls appear and toggle the sliders.
run(
  "chroma key controls",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(400);
    document.querySelector(".tl-clip")?.click();
    await wait(200);
    byText("button", "Mask")?.click();
    await wait(200);
    const hasSection = !!byText("strong", "Chroma key") || document.body.textContent.includes("Chroma key");
    const toggle = [...document.querySelectorAll('input[type="checkbox"]')].find((c) => c.closest("label")?.textContent.includes("green screen"));
    const slidersBefore = document.querySelectorAll('input[aria-label="Key colour"], input[type="color"]').length;
    toggle?.click();
    await wait(200);
    const colorInput = document.querySelector('input[type="color"]');
    const afterSliders = [...document.querySelectorAll('.sheet input[type="range"]')].length;
    return JSON.stringify({ hasSection, toggled: !!toggle, colorInput: !!colorInput, slidersBefore, afterSliders });
  })()`,
  { hasSection: true, toggled: true, colorInput: true },
);

// 29. A name set in Settings becomes the greeting clip of new projects.
run(
  "new project greeting clip",
  `${BASE}/?frame=phone`,
  `(async () => { ${helpers}
    await wait(500);
    document.querySelector('button[aria-label="Menu"]')?.click();
    await wait(200);
    byText("button", "Settings")?.click();
    await wait(300);
    const nameInput = document.querySelector('input[aria-label="Your name"]');
    setValue(nameInput, "Prince");
    await wait(150);
    const stored = localStorage.getItem("freecuts-user-name");
    document.querySelector('button[aria-label="Back"]')?.click();
    await wait(300);
    byText("button", "New project")?.click();
    await wait(600);
    const texts = [...document.querySelectorAll(".tl-clip")].map((c) => c.textContent);
    const greeting = texts.some((t) => t.includes("Edited by Prince"));
    return JSON.stringify({ stored, greeting });
  })()`,
  { stored: "Prince", greeting: true },
);

// 30. Imported media appears in the picker and lands on the timeline.
run(
  "media import lands on the timeline",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(400);
    const clipsBefore = document.querySelectorAll(".tl-clip").length;
    // The same call the file picker makes after a file is chosen.
    await window.__TAURI_INTERNALS__.invoke("import_media", { name: "testclip.mp4", dataBase64: "AAAA" });
    await wait(200);
    byText("button", "Media")?.click();
    await wait(500);
    const tile = [...document.querySelectorAll(".media-tile")].find((t) => t.textContent.includes("testclip.mp4"));
    const listed = !!tile;
    tile?.click();
    await wait(200);
    byText("button", "Add (")?.click();
    await wait(500);
    const clipsAfter = document.querySelectorAll(".tl-clip").length;
    return JSON.stringify({ listed, added: clipsAfter > clipsBefore, clipsBefore, clipsAfter });
  })()`,
  { listed: true, added: true },
);

// 31. Detach audio moves a video clip's sound onto an audio track.
run(
  "detach audio",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(400);
    const clip = document.querySelector(".tl-clip");
    const before = document.querySelectorAll(".tl-clip").length;
    const rect = clip.getBoundingClientRect();
    const x = rect.left + 20, y = rect.top + 10;
    clip.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: x, clientY: y }));
    await wait(700);
    clip.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientX: x, clientY: y }));
    await wait(300);
    const menuOpen = !!document.querySelector(".menu-item");
    byText("button", "Detach audio")?.click();
    await wait(400);
    const after = document.querySelectorAll(".tl-clip").length;
    const named = document.body.textContent.includes("(audio)");
    return JSON.stringify({ menuOpen, grew: after > before, named });
  })()`,
  { menuOpen: true, grew: true, named: true },
);

// 32. New project opens the media picker with an import action.
run(
  "new project opens the media picker",
  `${BASE}/?frame=phone`,
  `(async () => { ${helpers}
    await wait(500);
    byText("button", "New project")?.click();
    await wait(700);
    const picker = !!document.querySelector(".sheet-media");
    const importBtn = !!document.querySelector('.sheet-media button[aria-label="Import media"]');
    return JSON.stringify({ picker, importBtn });
  })()`,
  { picker: true, importBtn: true },
);

// 33. The real file-picker path: injecting Files into the input the app
// clicks must import them - small files in one call, large ones in chunks.
run(
  "importing files from the picker",
  `${BASE}/?screen=editor`,
  `(async () => { ${helpers}
    await wait(400);
    const calls = [];
    const origInvoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, args) => { calls.push(cmd); return origInvoke(cmd, args); };
    const files = [
      new File([new Uint8Array([0, 1, 2, 3])], "e2e-small.mp4", { type: "video/mp4" }),
      new File([new Uint8Array(9 * 1024 * 1024)], "e2e-big.mp4", { type: "video/mp4" }),
    ];
    let nextFile = 0;
    const realClick = HTMLInputElement.prototype.click;
    HTMLInputElement.prototype.click = function () {
      if (this.type === "file") {
        const file = files[nextFile++];
        Object.defineProperty(this, "files", { value: [file], configurable: true });
        this.dispatchEvent(new Event("change"));
        return;
      }
      return realClick.call(this);
    };
    byText("button", "Media")?.click();
    await wait(400);
    const importBtn = () => document.querySelector('.sheet-media button[aria-label="Import media"]');
    importBtn()?.click();
    await wait(700);
    importBtn()?.click();
    await wait(2500);
    HTMLInputElement.prototype.click = realClick;
    window.__TAURI_INTERNALS__.invoke = origInvoke;
    const names = [...document.querySelectorAll(".media-tile-name")].map((t) => t.textContent);
    const source = calls.includes("import_media");
    const begin = calls.filter((c) => c === "import_media_begin").length;
    const chunks = calls.filter((c) => c === "import_media_chunk").length;
    return JSON.stringify({
      smallListed: names.includes("e2e-small.mp4"),
      bigListed: names.includes("e2e-big.mp4"),
      smallSingleShot: source,
      bigChunked: begin === 1 && chunks >= 2,
    });
  })()`,
  { smallListed: true, bigListed: true, smallSingleShot: true, bigChunked: true },
);

console.log(`\n${passes} checks passed, ${failures} failed`);
process.exit(failures === 0 ? 0 : 1);
