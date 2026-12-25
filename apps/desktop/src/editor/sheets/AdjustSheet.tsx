import { SheetHeader } from "./shared";
import {
  applyClipTemplate,
  captureClipTemplate,
  setBrightness,
  setContrast,
  setRotation,
  setSaturation,
  setStabilize,
  setToneCurve,
  setWheels,
  setTemperature,
  setVibrance,
  type Clip,
  type ClipTemplate,
  type Project,
} from "../model";
import type { Selection } from "./shared";

export function AdjustSheet({ project, selected, selection, onChange, onClose, clipTemplates, templateName, setTemplateName, onTemplatesChange }: {
  project: Project;
  selected: Clip;
  selection: Selection;
  onChange: (p: Project) => void;
  onClose: () => void;
  clipTemplates: ClipTemplate[];
  templateName: string;
  setTemplateName: (v: string) => void;
  onTemplatesChange: (next: ClipTemplate[]) => void;
}) {
  return (
        <div className="sheet-backdrop" onClick={() => onClose()}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <SheetHeader onClose={onClose} title="Video Adjustments" icon="sliders" />

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Brightness {Number(selected.brightness ?? 0).toFixed(2)}
              <input
                type="range"
                min={-50}
                max={50}
                defaultValue={Math.round((selected.brightness ?? 0) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setBrightness(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Contrast {Number(selected.contrast ?? 1).toFixed(2)}
              <input
                type="range"
                min={50}
                max={150}
                defaultValue={Math.round((selected.contrast ?? 1) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setContrast(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Saturation {Number(selected.saturation ?? 1).toFixed(2)}
              <input
                type="range"
                min={0}
                max={200}
                defaultValue={Math.round((selected.saturation ?? 1) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setSaturation(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Vibrance {Number(selected.vibrance ?? 0).toFixed(2)}
              <input
                type="range"
                min={-100}
                max={100}
                defaultValue={Math.round((selected.vibrance ?? 0) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setVibrance(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            <label className="hint" style={{ display: "block", marginTop: 10 }}>
              Temperature {Number(selected.temperature ?? 0).toFixed(2)}
              <input
                type="range"
                min={-100}
                max={100}
                defaultValue={Math.round((selected.temperature ?? 0) * 100)}
                style={{ width: "100%" }}
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  onChange(setTemperature(project, selection.trackId, selection.clipId, v) ?? project);
                }}
              />
            </label>

            {(
              [
                ["Lift", "lift", selected.lift ?? 0],
                ["Gamma", "gamma", selected.gamma ?? 0],
                ["Gain", "gain_wheel", selected.gain_wheel ?? 0],
                ["Tone curve", "tone_curve", selected.tone_curve ?? 0],
              ] as ["Lift" | "Gamma" | "Gain" | "Tone curve", "lift" | "gamma" | "gain_wheel" | "tone_curve", number][]
            ).map(([label, key, value]) => (
              <label key={key} className="hint" style={{ display: "block", marginTop: 10 }}>
                {label} {value.toFixed(2)}
                <input
                  type="range"
                  min={-100}
                  max={100}
                  defaultValue={Math.round(value * 100)}
                  style={{ width: "100%" }}
                  aria-label={`${label} slider`}
                  onChange={(e) => {
                    const v = Number(e.target.value) / 100;
                    onChange(
                      key === "tone_curve"
                        ? setToneCurve(project, selection.trackId, selection.clipId, v) ?? project
                        : setWheels(project, selection.trackId, selection.clipId, key, v) ?? project,
                    );
                  }}
                />
              </label>
            ))}

            <h3 className="section-title">Rotation</h3>
            <div className="row" style={{ gap: 8, marginTop: 6 }}>
              {[0, 90, 180, 270].map((deg) => (
                <button
                  key={deg}
                  className={`chip${(selected.rotation ?? 0) === deg ? " chip-active" : ""}`}
                  onClick={() =>
                    onChange(setRotation(project, selection.trackId, selection.clipId, deg) ?? project)
                  }
                >
                  {deg}°
                </button>
              ))}
            </div>

            <h3 className="section-title">Stabilization</h3>
            <label className="hint" style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 6 }}>
              <input
                type="checkbox"
                checked={selected.stabilize === true}
                onChange={(e) =>
                  onChange(setStabilize(project, selection.trackId, selection.clipId, e.target.checked) ?? project)
                }
              />
              Stabilize clip (crop-smoothing in preview &amp; export)
            </label>

            <h3 className="section-title">Templates</h3>
            <div className="row" style={{ gap: 6, marginTop: 6 }}>
              <input
                type="text"
                value={templateName}
                placeholder="Template name"
                aria-label="Template name"
                onChange={(e) => setTemplateName(e.target.value)}
                style={{ flex: 1 }}
              />
              <button
                className="btn"
                onClick={() => {
                  const name = templateName.trim() || "My template";
                  const next = [...clipTemplates.filter((t) => t.name !== name), captureClipTemplate(selected, name)];
                  onTemplatesChange(next);
                  setTemplateName("");
                }}
              >
                Save current
              </button>
            </div>
            {clipTemplates.length === 0 ? (
              <p className="hint" style={{ marginTop: 6 }}>No saved templates yet.</p>
            ) : (
              <div style={{ marginTop: 6 }}>
                {clipTemplates.map((t) => (
                  <div key={t.name} className="row" style={{ gap: 6, marginBottom: 4 }}>
                    <span style={{ flex: 1 }}>{t.name}</span>
                    <button
                      className="btn"
                      onClick={() =>
                        onChange(applyClipTemplate(project, selection.trackId, selection.clipId, t) ?? project)
                      }
                    >
                      Apply
                    </button>
                    <button
                      className="btn"
                      aria-label={`Delete template ${t.name}`}
                      onClick={() => {
                        const next = clipTemplates.filter((x) => x.name !== t.name);
                        onTemplatesChange(next);
                      }}
                    >
                      Delete
                    </button>
                  </div>
                ))}
              </div>
            )}

            <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
              <button
                className="btn"
                onClick={() =>
                  onChange(
                    setBrightness(project, selection.trackId, selection.clipId, 0) ??
                      setContrast(project, selection.trackId, selection.clipId, 1) ??
                      setSaturation(project, selection.trackId, selection.clipId, 1) ??
                      setRotation(project, selection.trackId, selection.clipId, 0) ??
                      project,
                  )
                }
              >
                Reset
              </button>
              <button className="btn btn-accent" onClick={() => onClose()}>
                Done
              </button>
            </div>
          </div>
        </div>
  );
}
