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
  const [busy, setBusy] = useState(false);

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

  const items = useMemo(
    () => (manifest ? manifest.items.filter((i) => i.category === category) : []),
    [manifest, category],
  );

  const downloadAndVerify = async (item: CatalogItem) => {
    setBusy(true);
    setStatus(null);
    try {
      const cache = "caches" in window ? await caches.open(CACHE_NAME) : null;
      const cached = cache ? await cache.match(item.asset_url) : undefined;
      const res = cached ?? (await fetch(item.asset_url));
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const got = await sha256Hex(await res.clone().arrayBuffer());
      if (got !== item.sha256) throw new Error("SHA-256 mismatch");
      if (cache && !cached) await cache.put(item.asset_url, res);
      setStatus(cached ? "Cached & verified" : "Downloaded & SHA-256 verified");
    } catch (e) {
      setStatus(`Error: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section
      style={{
        marginTop: 16,
        padding: 12,
        borderRadius: 8,
        border: "1px solid #27272a",
        background: "var(--surface)",
      }}
    >
      <div style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 8 }}>
        <strong style={{ fontSize: 14 }}>Catalog</strong>
        {manifest && (
          <span style={{ fontSize: 12, color: "var(--muted)" }}>{manifest.total_items} assets</span>
        )}
      </div>

      <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginBottom: 8 }}>
        {categories.map((cat) => (
          <button
            key={cat}
            type="button"
            onClick={() => setCategory(cat)}
            style={{
              padding: "2px 8px",
              fontSize: 11,
              borderRadius: 4,
              border: "1px solid #3f3f46",
              background: cat === category ? "var(--accent)" : "var(--surface-2)",
              color: "var(--text)",
              cursor: "pointer",
            }}
          >
            {cat}
          </button>
        ))}
      </div>

      {selected && (
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            padding: "6px 8px",
            marginBottom: 8,
            borderRadius: 6,
            border: "1px solid #065f46",
            background: "var(--surface-2)",
            fontSize: 12,
          }}
        >
          <span>
            <strong>{prettyName(selected.file)}</strong> ({selected.license},{" "}
            {formatBytes(selected.size_bytes)}) {status ? `· ${status}` : ""}
          </span>
          <button
            type="button"
            disabled={busy}
            onClick={() => void downloadAndVerify(selected)}
            style={{
              padding: "2px 8px",
              borderRadius: 4,
              border: "none",
              background: "var(--accent)",
              color: "var(--accent-text)",
              cursor: "pointer",
            }}
          >
            {busy ? "Downloading…" : "Download & Verify"}
          </button>
        </div>
      )}

      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fill, minmax(120px, 1fr))",
          gap: 8,
          maxHeight: 240,
          overflowY: "auto",
        }}
      >
        {items.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => {
              setSelected(item);
              setStatus(null);
            }}
            style={{
              padding: 0,
              overflow: "hidden",
              textAlign: "left",
              borderRadius: 6,
              border: selected?.id === item.id ? "1px solid #22d3ee" : "1px solid #27272a",
              background: "var(--bg)",
              color: "var(--text)",
              cursor: "pointer",
            }}
          >
            {item.preview_path && item.category === "luts" ? (
              <img
                src={`./catalog/${item.preview_path}`}
                alt={prettyName(item.file)}
                loading="lazy"
                style={{ width: "100%", aspectRatio: "16/9", objectFit: "cover", display: "block" }}
              />
            ) : (
              <div
                style={{
                  width: "100%",
                  aspectRatio: "16/9",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  background: "var(--surface-2)",
                  fontSize: 10,
                  color: "var(--muted)",
                  textTransform: "uppercase",
                }}
              >
                {item.category}
              </div>
            )}
            <div style={{ padding: 6 }}>
              <div style={{ fontSize: 11, fontWeight: 500, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                {prettyName(item.file)}
              </div>
              <div style={{ fontSize: 10, color: "var(--muted)" }}>
                {item.license} · {formatBytes(item.size_bytes)}
              </div>
            </div>
          </button>
        ))}
      </div>
    </section>
  );
}
