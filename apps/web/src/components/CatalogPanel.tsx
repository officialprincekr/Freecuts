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

export function CatalogPanel() {
  const [manifest, setManifest] = useState<CatalogManifest | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [category, setCategory] = useState<string>("luts");
  const [query, setQuery] = useState<string>("");
  const [applied, setApplied] = useState<CatalogItem | null>(null);

  useEffect(() => {
    let active = true;
    fetch("./catalog/manifest.json")
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.json() as Promise<CatalogManifest>;
      })
      .then((data) => {
        if (active) setManifest(data);
      })
      .catch((e: unknown) => {
        if (active) setError(e instanceof Error ? e.message : String(e));
      });
    return () => {
      active = false;
    };
  }, []);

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

      {applied && (
        <div className="flex items-center justify-between rounded border border-emerald-800 bg-emerald-950/60 px-2 py-1 text-xs text-emerald-300">
          <span>
            Selected: <strong>{prettyName(applied.file)}</strong> ({applied.license},{" "}
            {formatBytes(applied.size_bytes)}, sha256 {applied.sha256.slice(0, 8)}…)
          </span>
          <button
            type="button"
            onClick={() => setApplied(null)}
            className="text-emerald-400 hover:underline"
          >
            Dismiss
          </button>
        </div>
      )}

      <div className="grid max-h-64 grid-cols-2 gap-2 overflow-y-auto sm:grid-cols-4 md:grid-cols-6">
        {filtered.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setApplied(item)}
            className={`flex flex-col overflow-hidden rounded border text-left transition hover:border-cyan-500 ${
              applied?.id === item.id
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
