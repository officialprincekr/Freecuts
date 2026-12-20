#!/usr/bin/env node
// FreeCuts docs site generator.
// Dependency-free: reads the repository's markdown docs and emits static HTML
// into docs/site/dist/. Run with `node docs/site/build.mjs` (Node 22+).

import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url)); // docs/site
const ROOT = resolve(HERE, "..", ".."); // repository root
const DIST = join(HERE, "dist");

// ---------------------------------------------------------------------------
// Sources
// ---------------------------------------------------------------------------

function collectSources() {
  const sources = ["README.md", "GOVERNANCE.md"];

  const docsDir = join(ROOT, "docs");
  const docs = readdirSync(docsDir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith(".md"))
    .map((entry) => entry.name)
    .sort();
  for (const name of docs) sources.push(`docs/${name}`);

  const adrDir = join(docsDir, "adr");
  if (existsSync(adrDir)) {
    const adrs = readdirSync(adrDir, { withFileTypes: true })
      .filter((entry) => entry.isFile() && entry.name.endsWith(".md"))
      .map((entry) => entry.name)
      .sort();
    for (const name of adrs) sources.push(`docs/adr/${name}`);
  }

  return sources;
}

/** Stable output filename for a source markdown file. */
function slugFor(sourceRel) {
  return sourceRel
    .replace(/^docs\//, "")
    .replace(/\.md$/i, "")
    .replace(/[\\/]/g, "-")
    .replace(/^adr-ADR-/i, "adr-")
    .toLowerCase();
}

function groupFor(sourceRel) {
  if (sourceRel.startsWith("docs/adr/")) return "Decision records";
  if (sourceRel === "README.md" || sourceRel === "GOVERNANCE.md") return "Project";
  return "Guides";
}

// ---------------------------------------------------------------------------
// Small markdown renderer
// ---------------------------------------------------------------------------

function escapeHtml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

function escapeAttr(value) {
  return escapeHtml(value).replace(/"/g, "&quot;");
}

function slugifyHeading(text) {
  return (
    text
      .toLowerCase()
      .replace(/[^\p{L}\p{N}]+/gu, "-")
      .replace(/^-+|-+$/g, "") || "section"
  );
}

function stripInline(text) {
  return text
    .replace(/`([^`]*)`/g, "$1")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/__([^_]+)__/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .trim();
}

function inline(text, ctx, allowLinks = true) {
  const stash = [];
  const keep = (html) => {
    stash.push(html);
    return `\u0000S${stash.length - 1}\u0000`;
  };

  // Code spans first so markup inside them is left alone.
  let out = text.replace(/`([^`]+)`/g, (_, code) =>
    keep(`<code>${escapeHtml(code)}</code>`),
  );

  if (allowLinks) {
    // Images before links (a link regex would otherwise eat the label).
    out = out.replace(
      /!\[([^\]]*)\]\(([^)\s]+)(?:\s+"([^"]*)")?\)/g,
      (_, alt, src, title) => {
        const url = ctx.resolveLink ? ctx.resolveLink(src) : src;
        const titleAttr = title ? ` title="${escapeAttr(title)}"` : "";
        return keep(
          `<img src="${escapeAttr(url)}" alt="${escapeAttr(alt)}"${titleAttr}>`,
        );
      },
    );
    out = out.replace(
      /\[([^\]]+)\]\(([^)\s]+)(?:\s+"([^"]*)")?\)/g,
      (_, label, href, title) => {
        const url = ctx.resolveLink ? ctx.resolveLink(href) : href;
        const titleAttr = title ? ` title="${escapeAttr(title)}"` : "";
        return keep(
          `<a href="${escapeAttr(url)}"${titleAttr}>${inline(label, ctx, false)}</a>`,
        );
      },
    );
  }

  out = escapeHtml(out);

  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  out = out.replace(/__([^_]+)__/g, "<strong>$1</strong>");
  out = out.replace(
    /(^|[^*])\*([^*\s](?:[^*]*[^*\s])?)\*(?!\*)/g,
    "$1<em>$2</em>",
  );

  out = out.replace(/\u0000S(\d+)\u0000/g, (_, index) => stash[Number(index)]);
  return out;
}

function splitRow(line) {
  let row = line.trim();
  if (row.startsWith("|")) row = row.slice(1);
  if (row.endsWith("|") && !row.endsWith("\\|")) row = row.slice(0, -1);
  return row
    .split(/(?<!\\)\|/)
    .map((cell) => cell.trim().replace(/\\\|/g, "|"));
}

function isTableSep(line) {
  if (!line || !line.includes("|")) return false;
  const cells = splitRow(line);
  return (
    cells.length > 0 &&
    cells.every((cell) => /^:?-+:?$/.test(cell.replace(/\s/g, "")))
  );
}

function isBlockStart(line, next) {
  return (
    /^\s*$/.test(line) ||
    /^\s*(`{3,}|~{3,})/.test(line) ||
    /^#{1,6}\s+/.test(line) ||
    /^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line) ||
    /^\s*>/.test(line) ||
    /^\s*([-*+]|\d+[.)])\s+/.test(line) ||
    (/^\s*\|/.test(line) && next !== undefined && isTableSep(next))
  );
}

function renderTable(header, rows, ctx) {
  const columns = header.length;
  const cell = (content, tag = "td") => {
    const plain = stripInline(content);
    const statusClass =
      plain === "✅" ? ' class="status-ok"' : plain === "☐" ? ' class="status-todo"' : "";
    return `<${tag}${statusClass}>${inline(content, ctx)}</${tag}>`;
  };

  let html = `<div class="table-wrap"><table><thead><tr>${header
    .map((content) => cell(content, "th"))
    .join("")}</tr></thead><tbody>`;

  for (const row of rows) {
    if (row.length === 1 && row[0] !== "") {
      html += `<tr class="section-row"><td colspan="${columns}">${inline(
        row[0],
        ctx,
      )}</td></tr>`;
    } else {
      html += `<tr>${row.map((content) => cell(content)).join("")}</tr>`;
    }
  }

  return `${html}</tbody></table></div>`;
}

function renderMarkdown(markdown, ctx) {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const out = [];
  let title = null;
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];

    if (/^\s*$/.test(line)) {
      i += 1;
      continue;
    }

    // Fenced code block.
    const fence = line.match(/^\s*(`{3,}|~{3,})\s*([\w+-]*)\s*$/);
    if (fence) {
      const marker = fence[1][0];
      const minLength = fence[1].length;
      const lang = fence[2];
      const closeRe = new RegExp(`^\\s*${marker}{${minLength},}\\s*$`);
      const buffer = [];
      i += 1;
      while (i < lines.length && !closeRe.test(lines[i])) {
        buffer.push(lines[i]);
        i += 1;
      }
      i += 1; // closing fence
      const langClass = lang ? ` class="language-${escapeAttr(lang)}"` : "";
      out.push(
        `<pre><code${langClass}>${escapeHtml(buffer.join("\n"))}</code></pre>`,
      );
      continue;
    }

    // Heading.
    const heading = line.match(/^(#{1,6})\s+(.*)$/);
    if (heading) {
      const level = heading[1].length;
      const text = heading[2].replace(/\s+#+\s*$/, "");
      const plain = stripInline(text);
      if (level === 1 && title === null) title = plain;
      out.push(
        `<h${level} id="${escapeAttr(slugifyHeading(plain))}">${inline(
          text,
          ctx,
        )}</h${level}>`,
      );
      i += 1;
      continue;
    }

    // Horizontal rule.
    if (/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line)) {
      out.push("<hr>");
      i += 1;
      continue;
    }

    // Blockquote.
    if (/^\s*>/.test(line)) {
      const buffer = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) {
        buffer.push(lines[i].replace(/^\s*> ?/, ""));
        i += 1;
      }
      out.push(
        `<blockquote>${renderMarkdown(buffer.join("\n"), ctx).html}</blockquote>`,
      );
      continue;
    }

    // Table.
    if (
      /^\s*\|/.test(line) &&
      i + 1 < lines.length &&
      isTableSep(lines[i + 1])
    ) {
      const header = splitRow(line);
      i += 2;
      const rows = [];
      while (i < lines.length && /^\s*\|/.test(lines[i])) {
        if (!isTableSep(lines[i])) rows.push(splitRow(lines[i]));
        i += 1;
      }
      out.push(renderTable(header, rows, ctx));
      continue;
    }

    // List.
    const listItem = line.match(/^\s*([-*+]|\d+[.)])\s+(.*)$/);
    if (listItem) {
      const ordered = /^\d/.test(listItem[1]);
      const items = [];
      while (i < lines.length) {
        const match = lines[i].match(/^\s*([-*+]|\d+[.)])\s+(.*)$/);
        if (match && /^\d/.test(match[1]) === ordered) {
          items.push(match[2]);
          i += 1;
          continue;
        }
        // Indented continuation of the previous item.
        if (
          items.length > 0 &&
          /^\s+\S/.test(lines[i]) &&
          !/^\s*([-*+]|\d+[.)])\s+/.test(lines[i])
        ) {
          items[items.length - 1] += ` ${lines[i].trim()}`;
          i += 1;
          continue;
        }
        break;
      }
      const tag = ordered ? "ol" : "ul";
      out.push(
        `<${tag}>${items
          .map((item) => `<li>${inline(item, ctx)}</li>`)
          .join("")}</${tag}>`,
      );
      continue;
    }

    // Paragraph.
    const paragraph = [];
    while (
      i < lines.length &&
      !isBlockStart(lines[i], lines[i + 1])
    ) {
      paragraph.push(lines[i].trim());
      i += 1;
    }
    if (paragraph.length > 0) {
      out.push(`<p>${inline(paragraph.join(" "), ctx)}</p>`);
    }
  }

  return { html: out.join("\n"), title };
}

// ---------------------------------------------------------------------------
// Page shell and styles
// ---------------------------------------------------------------------------

const CSS = `
:root {
  color-scheme: dark;
  --bg: #09090b;
  --panel: #18181b;
  --panel-soft: #111113;
  --border: #27272a;
  --border-strong: #3f3f46;
  --text: #e4e4e7;
  --muted: #a1a1aa;
  --faint: #71717a;
  --accent: #38bdf8;
  --accent-strong: #0ea5e9;
  --accent-soft: rgba(56, 189, 248, 0.12);
  --ok: #4ade80;
  --todo: #fbbf24;
}
* { box-sizing: border-box; }
html { scroll-behavior: smooth; }
body {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font: 16px/1.7 ui-sans-serif, system-ui, -apple-system, "Segoe UI", Roboto,
    "Helvetica Neue", Arial, "Noto Sans", sans-serif;
  -webkit-font-smoothing: antialiased;
}
a { color: var(--accent); text-decoration: none; }
a:hover { color: #7dd3fc; text-decoration: underline; text-underline-offset: 3px; }
.topbar {
  position: sticky;
  top: 0;
  z-index: 10;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 24px;
  background: rgba(9, 9, 11, 0.82);
  backdrop-filter: blur(12px);
  border-bottom: 1px solid var(--border);
}
.brand {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  color: var(--text);
  font-weight: 650;
  letter-spacing: -0.01em;
}
.brand:hover { color: var(--text); text-decoration: none; }
.brand .mark {
  display: inline-grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
  color: #082f49;
  font-size: 12px;
  font-weight: 800;
  letter-spacing: 0.02em;
}
.brand .dim { color: var(--muted); font-weight: 500; }
.topbar nav { display: flex; gap: 18px; font-size: 14px; }
.topbar nav a { color: var(--muted); }
.topbar nav a:hover { color: var(--accent); text-decoration: none; }
main {
  width: min(100% - 40px, 900px);
  margin: 0 auto;
  padding: 40px 0 80px;
}
main.wide { width: min(100% - 40px, 1080px); }
h1, h2, h3, h4, h5, h6 {
  line-height: 1.25;
  letter-spacing: -0.02em;
  margin: 2em 0 0.55em;
  scroll-margin-top: 80px;
}
h1 { font-size: clamp(2rem, 4vw, 2.6rem); margin-top: 0; }
h2 {
  font-size: 1.5rem;
  padding-bottom: 0.3em;
  border-bottom: 1px solid var(--border);
}
h3 { font-size: 1.2rem; }
h4 { font-size: 1.02rem; color: var(--muted); text-transform: uppercase; letter-spacing: 0.08em; }
p { margin: 0.7em 0; }
ul, ol { padding-left: 1.4em; }
li { margin: 0.3em 0; }
li::marker { color: var(--accent); }
strong { color: #fafafa; }
hr { border: 0; border-top: 1px solid var(--border); margin: 2.4em 0; }
blockquote {
  margin: 1.2em 0;
  padding: 0.4em 1.1em;
  border-left: 3px solid var(--accent);
  background: var(--panel-soft);
  color: var(--muted);
  border-radius: 0 8px 8px 0;
}
code, pre {
  font-family: "JetBrains Mono", "SFMono-Regular", ui-monospace, Menlo, Consolas,
    "Liberation Mono", monospace;
}
code {
  font-size: 0.87em;
  background: var(--panel);
  border: 1px solid var(--border);
  border-radius: 5px;
  padding: 0.12em 0.38em;
  color: #bae6fd;
}
pre {
  margin: 1.2em 0;
  padding: 16px 18px;
  overflow-x: auto;
  background: var(--panel-soft);
  border: 1px solid var(--border);
  border-radius: 10px;
  font-size: 13.5px;
  line-height: 1.6;
}
pre code { background: none; border: 0; padding: 0; color: var(--text); }
img { max-width: 100%; height: auto; border-radius: 10px; }
.table-wrap {
  margin: 1.3em 0;
  overflow-x: auto;
  border: 1px solid var(--border);
  border-radius: 10px;
}
table { width: 100%; border-collapse: collapse; font-size: 14px; }
th, td {
  padding: 9px 13px;
  text-align: left;
  vertical-align: top;
  border-bottom: 1px solid var(--border);
}
thead th {
  background: var(--panel);
  color: #fafafa;
  font-size: 12px;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  white-space: nowrap;
}
tbody tr:last-child td { border-bottom: 0; }
tbody tr:hover { background: rgba(255, 255, 255, 0.02); }
tr.section-row td {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 650;
  letter-spacing: 0.02em;
  border-bottom: 1px solid var(--border-strong);
}
td.status-ok { color: var(--ok); font-size: 16px; text-align: center; }
td.status-todo { color: var(--todo); font-size: 16px; text-align: center; }
.page-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  align-items: center;
  margin: 0 0 26px;
  color: var(--faint);
  font-size: 13px;
}
.page-meta code { font-size: 12px; }
footer {
  border-top: 1px solid var(--border);
  padding: 24px;
  color: var(--faint);
  font-size: 13px;
  text-align: center;
}
footer code { font-size: 12px; }
.hero { padding: 26px 0 10px; }
.hero .eyebrow {
  display: inline-block;
  margin-bottom: 14px;
  padding: 4px 10px;
  border: 1px solid var(--border-strong);
  border-radius: 999px;
  color: var(--accent);
  background: var(--accent-soft);
  font-size: 12px;
  font-weight: 650;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.hero h1 { margin-bottom: 0.3em; }
.hero p { max-width: 640px; color: var(--muted); font-size: 1.05rem; }
.group { margin-top: 42px; }
.group > h2 { font-size: 1.05rem; text-transform: uppercase; letter-spacing: 0.1em; border: 0; padding: 0; color: var(--muted); }
.cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 14px; }
.card {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 18px 18px 16px;
  background: var(--panel-soft);
  border: 1px solid var(--border);
  border-radius: 12px;
  transition: border-color 140ms ease, transform 140ms ease, background 140ms ease;
}
.card:hover {
  border-color: var(--accent-strong);
  background: var(--panel);
  transform: translateY(-2px);
  text-decoration: none;
}
.card .card-title { color: var(--text); font-weight: 650; font-size: 1rem; }
.card .card-desc { color: var(--muted); font-size: 13.5px; line-height: 1.55; }
.card .card-path { margin-top: auto; padding-top: 8px; color: var(--faint); font-size: 12px; font-family: ui-monospace, Menlo, Consolas, monospace; }
@media (max-width: 620px) {
  .topbar { padding: 10px 16px; }
  main { width: calc(100% - 32px); padding-top: 28px; }
  table { font-size: 13px; }
  th, td { padding: 7px 9px; }
}
`;

function navHtml(pageMap) {
  const link = (source, label) =>
    pageMap.has(source) ? `<a href="${pageMap.get(source)}">${label}</a>` : "";
  return [
    `<a href="index.html">All pages</a>`,
    link("docs/parity.md", "Parity"),
    link("docs/architecture.md", "Architecture"),
    link("GOVERNANCE.md", "Governance"),
  ].join("");
}

function layout({ title, body, wide = false, pageMap }) {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<title>${escapeHtml(title)} · FreeCuts Docs</title>
<style>${CSS}</style>
</head>
<body>
<header class="topbar">
  <a class="brand" href="index.html"><span class="mark">FC</span> FreeCuts <span class="dim">Docs</span></a>
  <nav>${navHtml(pageMap)}</nav>
</header>
<main${wide ? ' class="wide"' : ""}>
${body}
</main>
<footer>FreeCuts documentation · generated by <code>docs/site/build.mjs</code></footer>
</body>
</html>
`;
}

// ---------------------------------------------------------------------------
// Build
// ---------------------------------------------------------------------------

function build() {
  const sources = collectSources();
  const pageMap = new Map(sources.map((source) => [source, `${slugFor(source)}.html`]));

  const entries = [];
  for (const sourceRel of sources) {
    const markdown = readFileSync(join(ROOT, sourceRel), "utf8");
    const ctx = {
      sourceRel,
      resolveLink(href) {
        if (
          /^[a-z][a-z0-9+.-]*:/i.test(href) ||
          href.startsWith("#") ||
          href.startsWith("//")
        ) {
          return href;
        }
        const match = href.match(/^([^#?]*)([#?].*)?$/);
        const target = match[1];
        const suffix = match[2] || "";
        if (!target) return href;

        const resolved = join(dirname(sourceRel), target).split("\\").join("/");
        const normalized = resolved.replace(/^\.\//, "");
        if (pageMap.has(normalized)) return pageMap.get(normalized) + suffix;
        if (pageMap.has(`${normalized}.md`)) {
          return pageMap.get(`${normalized}.md`) + suffix;
        }

        // Non-page asset (image, license, ...): point at the real file.
        const absolute = resolve(ROOT, normalized);
        if (existsSync(absolute)) {
          return relative(DIST, absolute).split("\\").join("/") + suffix;
        }
        return href;
      },
    };

    const { html, title } = renderMarkdown(markdown, ctx);
    const plainTitle = title || sourceRel.replace(/^docs\//, "").replace(/\.md$/, "");
    const output = `${slugFor(sourceRel)}.html`;

    writeFileSync(
      join(DIST, output),
      layout({
        title: plainTitle,
        body: `<div class="page-meta"><span>Source: <code>${escapeHtml(
          sourceRel,
        )}</code></span></div>\n${html}`,
        wide: sourceRel === "docs/parity.md" || sourceRel === "docs/parity-gaps.md",
        pageMap,
      }),
    );

    entries.push({
      sourceRel,
      output,
      title: plainTitle,
      group: groupFor(sourceRel),
      description: firstParagraph(markdown),
    });
  }

  writeFileSync(
    join(DIST, "index.html"),
    layout({ title: "Documentation", body: indexBody(entries), pageMap }),
  );

  const counts = new Map();
  for (const entry of entries) counts.set(entry.group, (counts.get(entry.group) || 0) + 1);

  console.log(`FreeCuts docs site built → ${relative(process.cwd(), DIST) || DIST}`);
  for (const entry of entries) {
    console.log(`  ${entry.output.padEnd(30)} ← ${entry.sourceRel}`);
  }
  console.log(`  ${"index.html".padEnd(30)} ← landing page`);
  console.log(
    `${entries.length + 1} pages total (${[...counts.entries()]
      .map(([group, count]) => `${group}: ${count}`)
      .join(", ")}).`,
  );
}

function firstParagraph(markdown) {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const truncate = (text) =>
    text.length > 150 ? `${text.slice(0, 147).trimEnd()}…` : text;

  let inFence = false;
  let buffer = [];
  const flush = () => {
    const text = stripInline(buffer.join(" "))
      .replace(/\s+/g, " ")
      .trim();
    buffer = [];
    return text;
  };

  for (const line of lines) {
    if (/^\s*(`{3,}|~{3,})/.test(line)) {
      inFence = !inFence;
      continue;
    }
    if (inFence) continue;

    const isBreak =
      /^\s*$/.test(line) ||
      /^\s*\|/.test(line) ||
      /^#{1,6}\s+/.test(line) ||
      /^\s*>/.test(line) ||
      /^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line);

    if (isBreak) {
      const text = flush();
      if (text.length >= 25) return truncate(text);
      continue;
    }

    const listItem = line.match(/^\s*([-*+]|\d+[.)])\s+(.*)$/);
    buffer.push(listItem ? listItem[2] : line.trim());
  }

  return truncate(flush());
}

function indexBody(entries) {
  const order = ["Project", "Guides", "Decision records"];
  const groups = new Map();
  for (const entry of entries) {
    if (!groups.has(entry.group)) groups.set(entry.group, []);
    groups.get(entry.group).push(entry);
  }

  let html = `<section class="hero">
  <span class="eyebrow">FreeCuts · open source video editor</span>
  <h1>Documentation</h1>
  <p>Architecture, development notes, the CapCut parity matrix and the governance rules that keep FreeCuts watermark-free, offline-first and deterministic.</p>
</section>`;

  for (const group of order) {
    const items = groups.get(group);
    if (!items) continue;
    html += `<section class="group"><h2>${escapeHtml(group)}</h2><div class="cards">`;
    for (const item of items) {
      html += `<a class="card" href="${escapeAttr(item.output)}">
  <span class="card-title">${escapeHtml(item.title)}</span>
  <span class="card-desc">${escapeHtml(item.description || "Read the document.")}</span>
  <span class="card-path">${escapeHtml(item.sourceRel)}</span>
</a>`;
    }
    html += `</div></section>`;
  }

  return html;
}

// Clean output so deleted sources don't leave stale pages behind.
rmSync(DIST, { recursive: true, force: true });
mkdirSync(DIST, { recursive: true });
build();
