import { SheetHeader } from "./shared";
import { addAnimationPreset, type Clip, type Project } from "../model";
import type { Selection } from "./shared";

export function AnimateSheet({ project, selected, selection, onChange, onClose }: { project: Project; selected: Clip; selection: Selection; onChange: (p: Project) => void; onClose: () => void }) {
  return (
        <div className="sheet-backdrop" onClick={() => onClose()}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader onClose={onClose} title="Animate" icon="effects" />
            <p className="hint">Keyframe presets, written into the clip's animation curves.</p>
            <div className="row" style={{ gap: 6, margin: "12px 0" }}>
              {(
                [
                  ["fadeIn", "Fade In"],
                  ["fadeOut", "Fade Out"],
                  ["popIn", "Pop In"],
                  ["slowZoom", "Slow Zoom"],
                ] as const
              ).map(([preset, label]) => (
                <button
                  key={preset}
                  className="chip"
                  onClick={() =>
                    onChange(
                      addAnimationPreset(project, selection.trackId, selection.clipId, preset) ??
                        project,
                    )
                  }
                >
                  {label}
                </button>
              ))}
            </div>
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn btn-accent" onClick={() => onClose()}>
                Done
              </button>
            </div>
          </div>
        </div>
  );
}
