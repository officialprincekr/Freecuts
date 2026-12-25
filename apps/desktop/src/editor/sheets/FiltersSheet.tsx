import { SheetHeader } from "./shared";
import { setColorFilter, setComposite, type Clip, type Project } from "../model";
import type { Selection } from "./shared";

export function FiltersSheet({ project, selected, selection, onChange, onClose, catalog }: { project: Project; selected: Clip; selection: Selection; onChange: (p: Project) => void; onClose: () => void; catalog: Record<string, string[]> }) {
        const grade = (selected.color_grade ?? {}) as Record<string, unknown>;
        const current = typeof grade.filter === "string" ? (grade.filter as string) : null;
        const strength = typeof grade.filter_strength === "number" ? (grade.filter_strength as number) : 1;
        return (
          <div className="sheet-backdrop" onClick={() => onClose()}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <SheetHeader onClose={onClose} title="Filters" icon="filters" />
              {/* Option grid; per-filter previews need renderer data that the
                  catalog does not carry yet. */}
              <div className="filter-grid">
                {(catalog["color_filters"] ?? []).map((name) => (
                  <button
                    key={name}
                    className="filter-card"
                    aria-pressed={current === name}
                    onClick={() =>
                      onChange(setColorFilter(project, selection.trackId, selection.clipId, name, strength) ?? project)
                    }
                  >
                    {name}
                  </button>
                ))}
              </div>
              {current && (
                <label className="hint" style={{ display: "block" }}>
                  Intensity {(strength * 100).toFixed(0)}%
                  <input
                    type="range"
                    min={0}
                    max={100}
                    defaultValue={strength * 100}
                    style={{ width: "100%" }}
                    onChange={(e) =>
                      onChange(
                        setColorFilter(project, selection.trackId, selection.clipId, current, Number(e.target.value) / 100) ?? project,
                      )
                    }
                  />
                </label>
              )}
              <h3 className="section-title">Video effects</h3>
              <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
                {["Shake", "Glitch", "Vignette", "Blur"].map((effect) => {
                  const active = (
                    ((selected.composite ?? {}) as { effects?: string[] }).effects ?? []
                  ).includes(effect);
                  return (
                    <button
                      key={effect}
                      className={`chip${active ? " chip-active" : ""}`}
                      aria-pressed={active}
                      onClick={() => {
                        const composite = (selected.composite ?? {}) as {
                          effects?: string[];
                        } & Record<string, unknown>;
                        const list = composite.effects ?? [];
                        onChange(
                          setComposite(project, selection.trackId, selection.clipId, {
                            ...composite,
                            effects: active
                              ? list.filter((e) => e !== effect)
                              : [...list, effect],
                          }) ?? project,
                        );
                      }}
                    >
                      {effect}
                    </button>
                  );
                })}
              </div>
              <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
                <button
                  className="btn"
                  onClick={() =>
                    onChange(setColorFilter(project, selection.trackId, selection.clipId, null) ?? project)
                  }
                >
                  Clear
                </button>
                <button className="btn btn-accent" onClick={() => onClose()}>
                  Done
                </button>
              </div>
            </div>
          </div>
        );
}
