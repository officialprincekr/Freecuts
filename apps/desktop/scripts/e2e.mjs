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
  const setValue = (el, value) => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype
      : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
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

// 7. Text-animation preview appears and animates.
run(
  "animation preview",
  `${BASE}/?only=ai`,
  `(async () => { ${helpers}
    const chip = byText("button", "Fade In");
    chip?.click();
    await wait(400);
    const span = document.querySelector('span[style*="opacity"]');
    const first = span?.getAttribute("style") ?? "";
    await wait(500);
    const second = span?.getAttribute("style") ?? "";
    return JSON.stringify({ appeared: !!span, animated: first !== second && first.length > 0 });
  })()`,
  { appeared: true, animated: true },
);

console.log(`\n${passes} checks passed, ${failures} failed`);
process.exit(failures === 0 ? 0 : 1);
