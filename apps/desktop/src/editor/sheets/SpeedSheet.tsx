import { SheetHeader } from "./shared";
import { setSpeed, setSpeedRamp, type Clip, type Project } from "../model";
import type { Selection } from "./shared";

export function SpeedSheet({ project, selected, selection, onChange, onClose }: { project: Project; selected: Clip; selection: Selection; onChange: (p: Project) => void; onClose: () => void }) {
  return (
        <div className="sheet-backdrop" onClick={() => onClose()}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader onClose={onClose} title="Speed" icon="speed" />
            <h3 className="section-title">Constant</h3>
            <label className="hint" style={{ display: "block", margin: "0 0 8px" }}>
              {(selected.speed_milli / 1000).toFixed(2)}x
              <input
                type="range"
                min={25}
                max={400}
                defaultValue={selected.speed_milli / 10}
                aria-label="Speed"
                style={{ width: "100%" }}
                onChange={(e) =>
                  onChange(
                    setSpeed(project, selection.trackId, selection.clipId, Number(e.target.value) * 10) ??
                      project,
                  )
                }
              />
            </label>
            <div className="row" style={{ gap: 6 }}>
              {[250, 500, 1000, 1500, 2000, 4000].map((milli) => (
                <button
                  key={milli}
                  className={`chip${selected.speed_milli === milli ? " chip-active" : ""}`}
                  aria-pressed={selected.speed_milli === milli}
                  onClick={() =>
                    onChange(setSpeed(project, selection.trackId, selection.clipId, milli) ?? project)
                  }
                >
                  {milli / 1000}x
                </button>
              ))}
            </div>
            <h3 className="section-title">Curve</h3>
            <div className="row" style={{ gap: 6 }}>
              {(["Montage", "Hero", "Bullet", "JumpCut"] as const).map((preset) => (
                <button
                  key={preset}
                  className="chip"
                  onClick={() =>
                    onChange(setSpeedRamp(project, selection.trackId, selection.clipId, preset) ?? project)
                  }
                >
                  {preset}
                </button>
              ))}
              <button
                className="chip"
                onClick={() =>
                  onChange(setSpeedRamp(project, selection.trackId, selection.clipId, null) ?? project)
                }
              >
                Remove curve
              </button>
            </div>
            <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
              <button className="btn btn-accent" onClick={() => onClose()}>
                Done
              </button>
            </div>
          </div>
        </div>
  );
}
