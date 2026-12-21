import { useEffect, useMemo, useState } from "react";

interface CatalogItem {
  id: string;
  category: string;
  file: string;
  license: string;
  size_bytes: number;
  sha256: string;
  asset_path: string;
  asset_url: string;
  preview_path: string | null;
  preview_url: string | null;
  bundled_by_default: boolean;
}

interface CatalogManifest {
  schema_version: number;
  total_items: number;
  items: CatalogItem[];
}

const CACHE_NAME = "freecuts-catalog-v1";
const REMOTE_MANIFEST_URL =
  "https://raw.githubusercontent.com/officialprincekr/freecuts-assets/main/manifest.json";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function prettyName(file: string): string {
  return file
    .replace(/\.[^.]+$/, "")
    .replace(/[-_]+/g, " ")
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

async function sha256Hex(buffer: ArrayBuffer): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", buffer);
  return Array.from(new Uint8Array(digest))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

export function CatalogPanel() {
  const [manifest, setManifest] = useState<CatalogManifest | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [category, setCategory] = useState<string>("luts");
  const [query, setQuery] = useState<string>("");
  const [selected, setSelected] = useState<CatalogItem | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    const loadInitial = async () => {
      try {
        const cache = "caches" in window ? await caches.open(CACHE_NAME) : null;
        const cached = cache ? await cache.match(REMOTE_MANIFEST_URL) : undefined;
        const res = cached ?? (await fetch("./catalog/manifest.json"));
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const data = (await res.json()) as CatalogManifest;
        if (active) setManifest(data);
      } catch (e: unknown) {
        if (active) setError(e instanceof Error ? e.message : String(e));
      }
    };
    void loadInitial();
    return () => {
      active = false;
    };
  }, []);

  const refreshCatalog = async () => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const res = await fetch(REMOTE_MANIFEST_URL, { cache: "no-store" });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data = (await res.clone().json()) as CatalogManifest;
      if (!Array.isArray(data.items)) throw new Error("Invalid manifest schema");
      if ("caches" in window) {
        const cache = await caches.open(CACHE_NAME);
        await cache.put(REMOTE_MANIFEST_URL, res);
      }
      setManifest(data);
      setStatus(`Catalog updated (${data.total_items} assets)`);
    } catch (e: unknown) {
      setError(`Refresh failed: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const downloadAndVerify = async (item: CatalogItem) => {
    setBusy(true);
    setStatus(null);
    try {
      const cache = "caches" in window ? await caches.open(CACHE_NAME) : null;
      const cached = cache ? await cache.match(item.asset_url) : undefined;
      const res = cached ?? (await fetch(item.asset_url));
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const buf = await res.clone().arrayBuffer();
      const got = await sha256Hex(buf);
      if (got !== item.sha256) {
        throw new Error(`SHA-256 mismatch (expected ${item.sha256.slice(0, 8)}…, got ${got.slice(0, 8)}…)`);
      }
      if (cache && !cached) {
        await cache.put(item.asset_url, res);
      }
      setStatus(cached ? "Cached & SHA-256 verified" : "Downloaded, cached & SHA-256 verified");
    } catch (e: unknown) {
      setStatus(`Error: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const categories = useMemo(() => {
    if (!manifest) return [];
    return Array.from(new Set(manifest.items.map((i) => i.category))).sort();
  }, [manifest]);

  const filtered = useMemo(() => {
    if (!manifest) return [];
    const q = query.trim().toLowerCase();
    return manifest.items.filter(
      (i) =>
        i.category === category &&
        (!q || i.file.toLowerCase().includes(q) || i.id.toLowerCase().includes(q)),
    );
  }, [manifest, category, query]);

  return (
    <section className="flex flex-col gap-2 rounded-lg border border-zinc-800 bg-zinc-900 p-3">
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="text-sm font-semibold text-zinc-200">Catalog</h2>
        {manifest && (
          <span className="text-xs text-zinc-500">{manifest.total_items} assets</span>
        )}
        <div className="grow" />
        <input
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search presets…"
          className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1 text-xs text-zinc-200 placeholder:text-zinc-600 focus:border-cyan-500 focus:outline-none"
        />
        <button
          type="button"
          disabled={busy}
          onClick={() => void refreshCatalog()}
          className="rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-xs text-zinc-200 hover:bg-zinc-700 disabled:opacity-50"
        >
          Refresh Catalog
        </button>
      </div>

      {error && (
        <div className="rounded border border-amber-800 bg-amber-950 px-2 py-1 text-xs text-amber-300">
          Catalog unavailable offline ({error})
        </div>
      )}

      <div className="flex flex-wrap gap-1">
        {categories.map((cat) => (
          <button
            key={cat}
            type="button"
            onClick={() => setCategory(cat)}
            className={`rounded px-2 py-0.5 text-xs ${
              cat === category
                ? "bg-cyan-600 text-white"
                : "border border-zinc-700 bg-zinc-800 text-zinc-300 hover:bg-zinc-700"
            }`}
          >
            {cat}
          </button>
        ))}
      </div>

      {selected && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-emerald-800 bg-emerald-950/60 px-2 py-1.5 text-xs text-emerald-300">
          <span>
            Selected: <strong>{prettyName(selected.file)}</strong> ({selected.license},{" "}
            {formatBytes(selected.size_bytes)}, sha256 {selected.sha256.slice(0, 8)}…)
            {status && <span className="ml-2 text-cyan-300">· {status}</span>}
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void downloadAndVerify(selected)}
              className="rounded bg-cyan-600 px-2 py-0.5 text-white hover:bg-cyan-500 disabled:opacity-50"
            >
              {busy ? "Downloading…" : "Download & Verify"}
            </button>
            <button
              type="button"
              onClick={() => {
                setSelected(null);
                setStatus(null);
              }}
              className="text-emerald-400 hover:underline"
            >
              Dismiss
            </button>
          </div>
        </div>
      )}

      <div className="grid max-h-64 grid-cols-2 gap-2 overflow-y-auto sm:grid-cols-4 md:grid-cols-6">
        {filtered.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => {
              setSelected(item);
              setStatus(null);
            }}
            className={`flex flex-col overflow-hidden rounded border text-left transition hover:border-cyan-500 ${
              selected?.id === item.id
                ? "border-cyan-400 bg-zinc-800"
                : "border-zinc-800 bg-zinc-950"
            }`}
          >
            {item.preview_path && item.category === "luts" ? (
              <img
                src={`./catalog/${item.preview_path}`}
                alt={prettyName(item.file)}
                loading="lazy"
                className="aspect-video w-full object-cover"
              />
            ) : (
              <div className="flex aspect-video w-full items-center justify-center bg-zinc-800/70 text-[10px] uppercase tracking-wider text-zinc-500">
                {item.category}
              </div>
            )}
            <div className="flex flex-col gap-0.5 p-1.5">
              <span className="truncate text-[11px] font-medium text-zinc-200">
                {prettyName(item.file)}
              </span>
              <span className="flex justify-between text-[10px] text-zinc-500">
                <span>{item.license}</span>
                <span>{formatBytes(item.size_bytes)}</span>
              </span>
            </div>
          </button>
        ))}
      </div>
    </section>
  );
}
