import { useEffect, useState } from "react";

interface StripItem {
  id: string;
  category: string;
  file: string;
  preview_path: string | null;
}

function prettyName(file: string): string {
  return file
    .replace(/\.[^.]+$/, "")
    .replace(/[-_]+/g, " ")
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

/**
 * Horizontal strip of catalog assets on Home, like CapCut's template row:
 * real previews from the catalog manifest, tap to open the Catalog tab.
 */
export function AssetStrip({ onOpen }: { onOpen: () => void }) {
  const [items, setItems] = useState<StripItem[]>([]);

  useEffect(() => {
    let active = true;
    fetch("./catalog/manifest.json")
      .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
      .then((data: { items: StripItem[] }) => {
        if (active) setItems(data.items.filter((i) => i.preview_path).slice(0, 8));
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  if (items.length === 0) return null;

  return (
    <section className="strip-section" aria-label="Catalog previews">
      <div className="panel-head">
        <h2 className="panel-title">Catalog</h2>
        <button type="button" className="btn btn-ghost" onClick={onOpen}>
          See all
        </button>
      </div>
      <div className="asset-strip">
        {items.map((item) => (
          <button key={item.id} type="button" className="asset-card" onClick={onOpen}>
            <img src={`./catalog/${item.preview_path}`} alt="" loading="lazy" />
            <span className="asset-card-name">{prettyName(item.file)}</span>
          </button>
        ))}
      </div>
    </section>
  );
}
