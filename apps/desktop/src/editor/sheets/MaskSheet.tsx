import { Icon } from "../../icons";
import { SheetHeader } from "./shared";
import { setComposite, type Clip, type Project } from "../model";
import type { Selection } from "./shared";

export function MaskSheet({ project, selected, selection, onChange, onClose }: {
  project: Project;
  selected: Clip;
  selection: Selection;
  onChange: (p: Project) => void;
  onClose: () => void;
}) {
        const composite = (selected.composite ?? {}) as Record<string, unknown>;
        const masks = (composite.masks ?? []) as {
          shape: Record<string, unknown>;
          invert: boolean;
          feather_px: number;
          tracked_target_id: number | null;
        }[];
        const update = (nextMasks: unknown[]) =>
          onChange(
            setComposite(project, selection.trackId, selection.clipId, {
              ...composite,
              masks: nextMasks,
            }) ?? project,
          );
        const addMask = (shape: Record<string, unknown>) =>
          update([...masks, { shape, invert: false, feather_px: 0, tracked_target_id: null }]);
        return (
          <div className="sheet-backdrop" onClick={() => onClose()}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <SheetHeader onClose={onClose} title="Mask" icon="eye" />
              <div className="shape-row" style={{ margin: "12px 0" }}>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Rect: { x: 0.1, y: 0.1, w: 0.8, h: 0.8 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <rect x="7" y="4" width="26" height="16" rx="2" />
                  </svg>
                  Rectangle
                </button>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Ellipse: { cx: 0.5, cy: 0.5, rx: 0.4, ry: 0.4 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <ellipse cx="20" cy="12" rx="13" ry="8" />
                  </svg>
                  Ellipse
                </button>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Luma: { min: 0.2, max: 0.8 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <defs>
                      <linearGradient id="luma-grad">
                        <stop offset="0" stopColor="#000" />
                        <stop offset="1" stopColor="#fff" />
                      </linearGradient>
                    </defs>
                    <rect x="7" y="4" width="26" height="16" rx="2" fill="url(#luma-grad)" />
                  </svg>
                  Luma
                </button>
                <button
                  className="shape-card"
                  onClick={() =>
                    addMask({
                      Freeform: {
                        points: [
                          [0.5, 0.1],
                          [0.9, 0.9],
                          [0.1, 0.9],
                        ],
                      },
                    })
                  }
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <polygon points="20,4 33,20 7,20" />
                  </svg>
                  Freeform
                </button>
                <button
                  className="shape-card"
                  onClick={() => addMask({ Color: { key_rgb: [0, 1, 0], tolerance: 0.2 } })}
                >
                  <svg viewBox="0 0 40 24" aria-hidden="true">
                    <rect x="7" y="4" width="26" height="16" rx="2" />
                    <circle cx="20" cy="12" r="5" fill="var(--bg)" />
                  </svg>
                  Color
                </button>
              </div>
              {masks.length === 0 && <p className="hint">No masks on this clip yet.</p>}
              {masks.map((mask, index) => (
                <div
                  key={index}
                  style={{
                    border: "1px solid var(--border)",
                    borderRadius: 8,
                    padding: 8,
                    marginBottom: 6,
                  }}
                >
                  <div className="row" style={{ justifyContent: "space-between" }}>
                    <span style={{ fontSize: 12 }}>
                      {Object.keys(mask.shape)[0]} #{index + 1}
                    </span>
                    <div className="row" style={{ gap: 6 }}>
                      <label className="hint">
                        <input
                          type="checkbox"
                          checked={mask.invert}
                          onChange={(e) =>
                            update(
                              masks.map((m, i) =>
                                i === index ? { ...m, invert: e.target.checked } : m,
                              ),
                            )
                          }
                        />{" "}
                        Invert
                      </label>
                      <button
                        className="btn"
                        onClick={() => update(masks.filter((_, i) => i !== index))}
                      >
                        Remove
                      </button>
                    </div>
                  </div>
                  <label className="hint" style={{ display: "block", marginTop: 6 }}>
                    Feather {mask.feather_px.toFixed(0)}px
                    <input
                      type="range"
                      min={0}
                      max={50}
                      defaultValue={mask.feather_px}
                      style={{ width: "100%" }}
                      onChange={(e) =>
                        update(
                          masks.map((m, i) =>
                            i === index ? { ...m, feather_px: Number(e.target.value) } : m,
                          ),
                        )
                      }
                    />
                  </label>
                  {/* Shape geometry: normalized 0..1 sliders per parameter. */}
                  {Object.entries(mask.shape).map(([kind, params]) => (
                    <div key={kind} style={{ marginTop: 4 }}>
                      {Object.entries(params as Record<string, number>)
                        .filter(([, value]) => typeof value === "number")
                        .map(([param, value]) => (
                        <label key={param} className="hint" style={{ display: "block" }}>
                          {kind} {param} {(value * 100).toFixed(0)}%
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.01}
                            defaultValue={value}
                            aria-label={`${kind} ${param}`}
                            style={{ width: "100%" }}
                            onChange={(e) =>
                              update(
                                masks.map((m, i) =>
                                  i === index
                                    ? {
                                        ...m,
                                        shape: {
                                          [kind]: {
                                            ...(params as Record<string, number>),
                                            [param]: Number(e.target.value),
                                          },
                                        },
                                      }
                                    : m,
                                ),
                              )
                            }
                          />
                        </label>
                      ))}
                    </div>
                  ))}
                </div>
              ))}
              {/* Chroma key: remove one colour (green screen) in the export. */}
              {(() => {
                const ck = ((selected.composite as { chroma_key?: Record<string, unknown> } | undefined)
                  ?.chroma_key ?? {}) as Record<string, unknown>;
                const enabled = ck.enabled === true;
                const keyRgb = Array.isArray(ck.key_rgb) ? (ck.key_rgb as number[]) : [0, 1, 0];
                const num = (k: string, d: number) =>
                  typeof ck[k] === "number" ? (ck[k] as number) : d;
                const setCk = (patch: Record<string, unknown>) =>
                  onChange(
                    setComposite(project, selection.trackId, selection.clipId, {
                      ...(selected.composite ?? {}),
                      chroma_key: {
                        enabled: false,
                        key_rgb: [0, 1, 0],
                        similarity: 0.35,
                        smoothness: 0.1,
                        despill: 0.5,
                        edge_px: 0,
                        ...ck,
                        ...patch,
                      },
                    }) ?? project,
                  );
                const hex = `#${keyRgb
                  .map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, "0"))
                  .join("")}`;
                return (
                  <>
                    <h3 className="section-title">Chroma key</h3>
                    <label className="hint" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <input
                        type="checkbox"
                        checked={enabled}
                        onChange={(e) => setCk({ enabled: e.target.checked })}
                      />
                      Remove one colour (green screen)
                    </label>
                    {enabled && (
                      <>
                        <label className="hint" style={{ display: "block", marginTop: 6 }}>
                          Key colour{" "}
                          <input
                            type="color"
                            aria-label="Key colour"
                            value={hex}
                            onChange={(e) => {
                              const h = e.target.value;
                              setCk({
                                key_rgb: [1, 3, 5].map(
                                  (i) => parseInt(h.slice(i, i + 2), 16) / 255,
                                ),
                              });
                            }}
                          />
                        </label>
                        <label className="hint" style={{ display: "block" }}>
                          Similarity {(num("similarity", 0.35) * 100).toFixed(0)}%
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.01}
                            defaultValue={num("similarity", 0.35)}
                            style={{ width: "100%" }}
                            onChange={(e) => setCk({ similarity: Number(e.target.value) })}
                          />
                        </label>
                        <label className="hint" style={{ display: "block" }}>
                          Smoothness {(num("smoothness", 0.1) * 100).toFixed(0)}%
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.01}
                            defaultValue={num("smoothness", 0.1)}
                            style={{ width: "100%" }}
                            onChange={(e) => setCk({ smoothness: Number(e.target.value) })}
                          />
                        </label>
                      </>
                    )}
                  </>
                );
              })()}
              <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
                <button className="btn btn-accent" onClick={() => onClose()}>
                  <Icon name="check" size={14} /> Done
                </button>
              </div>
            </div>
          </div>
        );
}
