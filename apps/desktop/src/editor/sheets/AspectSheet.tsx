import { SheetHeader } from "./shared";
import { setCanvasAspect, type Project } from "../model";

export function AspectSheet({ project, onChange, onClose }: { project: Project; onChange: (p: Project) => void; onClose: () => void }) {
  return (
        <div className="sheet-backdrop" onClick={() => onClose()}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader onClose={onClose} title="Aspect ratio" icon="aspect" />
            <div className="row" style={{ gap: 6, margin: "12px 0" }}>
              {(
                [
                  ["9:16", [1080, 1920]],
                  ["16:9", [1920, 1080]],
                  ["1:1", [1080, 1080]],
                  ["4:3", [1440, 1080]],
                  ["4:5", [1080, 1350]],
                  ["2.35:1", [2048, 872]],
                ] as [string, [number, number]][]
              ).map(([label, size]) => {
                const active = project.aspect?.[0] === size[0] && project.aspect?.[1] === size[1];
                return (
                  <button
                    key={label}
                    className={`chip${active ? " chip-active" : ""}`}
                    aria-pressed={active}
                    onClick={() => onChange(setCanvasAspect(project, size))}
                  >
                    {label}
                  </button>
                );
              })}
              <button className="chip" onClick={() => onChange(setCanvasAspect(project, null))}>
                Fit
              </button>
            </div>
            <p className="hint">
              {project.aspect ? `${project.aspect[0]}×${project.aspect[1]} canvas` : "Follows the source"}
            </p>
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button className="btn btn-accent" onClick={() => onClose()}>
                Done
              </button>
            </div>
          </div>
        </div>
  );
}
