# FreeCuts docs site

A tiny static site generator for this repository's markdown documentation.

## Build

```sh
node docs/site/build.mjs
```

No dependencies are required beyond Node.js 22+. Do not run `npm install`; the
generator is a single self-contained `build.mjs`.

## Output

Everything is written to `docs/site/dist/`:

- `index.html` — landing page listing every document
- one HTML page per source document: `README.md`, `GOVERNANCE.md`,
  `docs/*.md` and `docs/adr/*.md`

The output is a dark theme matching the FreeCuts look (zinc-950 background,
sky accent) with inline CSS, so the pages work offline and can be opened
directly from disk. `dist/` is gitignored; rebuild it whenever the markdown
changes.

## Sources

| Source | Page |
|---|---|
| `README.md` | `readme.html` |
| `GOVERNANCE.md` | `governance.html` |
| `docs/architecture.md` | `architecture.html` |
| `docs/development.md` | `development.html` |
| `docs/parity.md` | `parity.html` |
| `docs/parity-gaps.md` | `parity-gaps.html` |
| `docs/adr/ADR-*.md` | `adr-*.html` |

Relative markdown links between these documents are rewritten to the generated
HTML pages. Any new `docs/*.md` or `docs/adr/*.md` file is picked up
automatically on the next build.
