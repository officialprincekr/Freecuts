import { SheetHeader } from "./shared";

export interface StickerItem {
  file: string;
  asset_url: string;
  preview_path: string | null;
}

export function StickersSheet({ stickers, onAdd, onClose }: {
  stickers: StickerItem[];
  onAdd: (sticker: StickerItem) => void;
  onClose: () => void;
}) {
  return (
        <div className="sheet-backdrop" onClick={() => onClose()}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader onClose={onClose} title="Stickers" icon="sparkles" />
            <div className="row" style={{ gap: 6, margin: "12px 0", maxHeight: 220, overflowY: "auto" }}>
              {stickers.length === 0 && <p className="hint">No stickers found in the catalog.</p>}
              {stickers.map((sticker) => (
                <button
                  key={sticker.file}
                  className="chip"
                  onClick={() => onAdd(sticker)}
                >
                  {sticker.preview_path && (
                    <img
                      src={`./catalog/${sticker.preview_path}`}
                      alt=""
                      style={{ width: 16, height: 16 }}
                    />
                  )}
                  {sticker.file.replace(/\.[^.]+$/, "")}
                </button>
              ))}
            </div>
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn" onClick={() => onClose()}>
                Close
              </button>
            </div>
          </div>
        </div>
  );
}
