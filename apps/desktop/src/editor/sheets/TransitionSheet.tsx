import { SheetHeader } from "./shared";
import { setTransition, type Clip, type Project } from "../model";
import type { Selection } from "./shared";

export function TransitionSheet({ project, selected, selection, onChange, onClose, catalog }: {
  project: Project;
  selected: Clip;
  selection: Selection;
  onChange: (p: Project) => void;
  onClose: () => void;
  catalog: Record<string, string[]>;
}) {
  return (
        <div className="sheet-backdrop" onClick={() => onClose()}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader onClose={onClose} title="Transition into this clip" icon="transition" />
            <div className="row" style={{ gap: 6, margin: "12px 0" }}>
              {(catalog["transitions"] ?? []).map((kind) => (
                <button
                  key={kind}
                  className={`chip${selected.transition_in?.kind === kind ? " chip-active" : ""}`}
                  aria-pressed={selected.transition_in?.kind === kind}
                  onClick={() =>
                    onChange(
                      setTransition(project, selection.trackId, selection.clipId, {
                        kind,
                        duration: selected.transition_in?.duration ?? 15,
                      }) ?? project,
                    )
                  }
                >
                  {kind}
                </button>
              ))}
            </div>
            {selected.transition_in && (
              <label className="hint" style={{ display: "block" }}>
                Duration {selected.transition_in.duration}f
                <input
                  type="range"
                  min={1}
                  max={60}
                  defaultValue={selected.transition_in.duration}
                  style={{ width: "100%" }}
                  onChange={(e) =>
                    onChange(
                      setTransition(project, selection.trackId, selection.clipId, {
                        kind: selected.transition_in!.kind,
                        duration: Number(e.target.value),
                      }) ?? project,
                    )
                  }
                />
              </label>
            )}
            <div className="row" style={{ justifyContent: "flex-end", marginTop: 8 }}>
              <button
                className="btn"
                onClick={() =>
                  onChange(setTransition(project, selection.trackId, selection.clipId, null) ?? project)
                }
              >
                Remove
              </button>
              <button className="btn btn-accent" onClick={() => onClose()}>
                Done
              </button>
            </div>
          </div>
        </div>
  );
}
