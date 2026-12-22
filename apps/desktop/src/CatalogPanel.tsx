import { useEffect, useMemo, useState } from "react";

interface CatalogItem {
  id: string;
  category: string;
  file: string;
  license: string;
  size_bytes: number;
  sha256: string;
  asset_url: string;
  preview_path: string | null;
}

interface CatalogManifest {
  total_items: number;
  items: CatalogItem[];
}

const CACHE_NAME = "freecuts-catalog-v1";

function prettyName(file: string): string {
  return file
    .replace(/\.[^.]+$/, "")
    .replace(/[-_]+/g, " ")
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

async function sha256Hex(buffer: ArrayBuffer): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", buffer);
  return Array.from(new Uint8Array(digest))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

export function CatalogPanel() {
  const [manifest, setManifest] = useState<CatalogManifest | null>(null);
  const [category, setCategory] = useState("luts");
  const [selected, setSelected] = useState<CatalogItem | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [query, setQuery] = useState("");

  useEffect(() => {
    let active = true;
    fetch("./catalog/manifest.json")
      .then((r) => (r.ok ? (r.json() as Promise<CatalogManifest>) : Promise.reject(r.status)))
      .then((d) => {
        if (active) setManifest(d);
      })
      .catch(() => {
        if (active) setStatus("Catalog manifest unavailable offline");
      });
    return () => {
      active = false;
    };
  }, []);

  const categories = useMemo(
    () => (manifest ? Array.from(new Set(manifest.items.map((i) => i.category))).sort() : []),
    [manifest],
  );

  const items = useMemo(() => {
    if (!manifest) return [];
    const q = query.trim().toLowerCase();
    return manifest.items.filter(
      (i) =>
        i.category === category &&
        (q === "" || prettyName(i.file).toLowerCase().includes(q) || i.file.toLowerCase().includes(q)),
    );
  }, [manifest, category, query]);

  // Assets are fetched, verified and cached automatically - the user only picks.
  useEffect(() => {
    if (!selected) return;
    let active = true;
    setStatus("Fetching…");
    (async () => {
      try {
        const cache = "caches" in window ? await caches.open(CACHE_NAME) : null;
        const cached = cache ? await cache.match(selected.asset_url) : undefined;
        const res = cached ?? (await fetch(selected.asset_url));
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const got = await sha256Hex(await res.clone().arrayBuffer());
        if (got !== selected.sha256) throw new Error("SHA-256 mismatch");
        if (cache && !cached) await cache.put(selected.asset_url, res);
        if (active) setStatus(cached ? "Ready (cached)" : "Ready - verified");
      } catch (e) {
        if (active) setStatus(`Error: ${e instanceof Error ? e.message : String(e)}`);
      }
    })();
    return () => {
      active = false;
    };
  }, [selected]);

  const ready = status?.startsWith("Ready") ?? false;

  return (
    <section className="panel">
      <div className="row" style={{ marginBottom: 8 }}>
        <h2 className="panel-title" style={{ margin: 0 }}>
          Catalog
        </h2>
        {manifest && <span className="hint">{manifest.total_items} assets</span>}
      </div>

      <input
        className="input"
        style={{ marginBottom: 8 }}
        placeholder="Search"
        aria-label="Search assets"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />

      <div className="row chip-row" style={{ gap: 4, marginBottom: 8 }}>
        {categories.map((cat) => (
          <button
            key={cat}
            type="button"
            onClick={() => setCategory(cat)}
            className={`chip${cat === category ? " chip-active" : ""}`}
            aria-pressed={cat === category}
          >
            {cat}
            <span className="chip-count">
              {manifest?.items.filter((i) => i.category === cat).length ?? 0}
            </span>
          </button>
        ))}
      </div>

      {selected && (
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: 8,
            padding: "6px 10px",
            marginBottom: 8,
            borderRadius: 8,
            border: `1px solid ${ready ? "var(--accent)" : "var(--border)"}`,
            background: "var(--surface-2)",
            fontSize: 12,
          }}
        >
          <span style={{ minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            <strong>{prettyName(selected.file)}</strong>{" "}
            <span className="hint">
              {selected.license} · {formatBytes(selected.size_bytes)}
            </span>
          </span>
          <span style={{ color: ready ? "var(--ok-text)" : "var(--muted)", whiteSpace: "nowrap" }}>
            {status}
          </span>
        </div>
      )}

      {items.length === 0 && (
        <p className="hint">
          No assets match{query ? ` "${query}"` : ""}
          {query && (
            <>
              {" "}
              <button type="button" className="btn btn-ghost" onClick={() => setQuery("")}>
                Clear
              </button>
            </>
          )}
        </p>
      )}
      <div className="catalog-grid">
        {items.map((item) => (
          <button
            key={item.id}
            type="button"
            className="catalog-card"
            onClick={() => setSelected(item)}
            aria-pressed={selected?.id === item.id}
          >
            {item.preview_path ? (
              <img
                className="catalog-thumb"
                src={`./catalog/${item.preview_path}`}
                alt={prettyName(item.file)}
                loading="lazy"
              />
            ) : (
              <div className="catalog-fallback">{item.category}</div>
            )}
            <div className="catalog-name">{prettyName(item.file)}</div>
          </button>
        ))}
      </div>
    </section>
  );
}
