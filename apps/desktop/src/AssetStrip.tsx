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
 * Catalog section of Home: an underlined tab row over a horizontal strip of
 * real previews (CapCut's template row anatomy), tap a card to open Catalog.
 */
export function AssetStrip({ onOpen }: { onOpen: () => void }) {
  const [items, setItems] = useState<StripItem[]>([]);
  const [category, setCategory] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    fetch("./catalog/manifest.json")
      .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
      .then((data: { items: StripItem[] }) => {
        if (active) setItems(data.items.filter((i) => i.preview_path));
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  if (items.length === 0) return null;

  const categories = [...new Set(items.map((i) => i.category))].slice(0, 4);
  const active = category ?? categories[0];
  const shown = items.filter((i) => i.category === active).slice(0, 8);

  return (
    <section className="strip-section" aria-label="Catalog previews">
      <div className="panel-head">
        <h2 className="panel-title">Catalog</h2>
        <button type="button" className="btn btn-ghost" onClick={onOpen}>
          See all
        </button>
      </div>
      <div className="tab-row" role="tablist" aria-label="Catalog sections">
        {categories.map((c) => (
          <button
            key={c}
            type="button"
            role="tab"
            aria-selected={active === c}
            className={`tab${active === c ? " tab-active" : ""}`}
            onClick={() => setCategory(c)}
          >
            {prettyName(c)}
          </button>
        ))}
      </div>
      <div className="asset-strip">
        {shown.map((item) => (
          <button key={item.id} type="button" className="asset-card" onClick={onOpen}>
            <img src={`./catalog/${item.preview_path}`} alt="" loading="lazy" />
            <span className="asset-card-name">{prettyName(item.file)}</span>
          </button>
        ))}
      </div>
    </section>
  );
}
