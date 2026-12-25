import { SheetHeader } from "./shared";
import { setAudioStrip, setDucking, type Clip, type Project } from "../model";
import type { Selection } from "./shared";

export function AudioSheet({ project, selected, selection, onChange, onClose }: { project: Project; selected: Clip; selection: Selection; onChange: (p: Project) => void; onClose: () => void }) {
        const strip = (selected.audio_strip ?? {}) as Record<string, unknown>;
        const number = (key: string, fallback: number) =>
          typeof strip[key] === "number" ? (strip[key] as number) : fallback;
        const flag = (key: string) => strip[key] === true;
        const fades = (strip.fades ?? {}) as Record<string, unknown>;
        const fade = (key: string) => (typeof fades[key] === "number" ? (fades[key] as number) : 0);
        const update = (patch: Record<string, unknown>) =>
          onChange(
            setAudioStrip(project, selection.trackId, selection.clipId, { ...strip, ...patch }) ??
              project,
          );
        return (
          <div className="sheet-backdrop" onClick={() => onClose()}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <SheetHeader onClose={onClose} title="Audio" icon="audio" />

              <label className="hint" style={{ display: "block", marginTop: 10 }}>
                Volume {number("gain_db", 0).toFixed(0)} dB
                <input
                  type="range"
                  min={-30}
                  max={12}
                  defaultValue={number("gain_db", 0)}
                  style={{ width: "100%" }}
                  onChange={(e) => update({ gain_db: Number(e.target.value) })}
                />
              </label>

              <h3 className="section-title">EQ</h3>
              {(
                [
                  [200, "Low"],
                  [1000, "Mid"],
                  [6000, "High"],
                ] as const
              ).map(([freq, label]) => {
                const bands = (strip.eq ?? []) as { freq_hz: number; gain_db: number; q: number }[];
                const gain = bands.find((b) => Math.abs(b.freq_hz - freq) < 10)?.gain_db ?? 0;
                return (
                  <label key={label} className="hint" style={{ display: "block" }}>
                    {label} {gain.toFixed(0)} dB
                    <input
                      type="range"
                      min={-20}
                      max={20}
                      defaultValue={gain}
                      aria-label={`${label} EQ`}
                      style={{ width: "100%" }}
                      onChange={(e) => {
                        const g = Number(e.target.value);
                        const rest = bands.filter((b) => Math.abs(b.freq_hz - freq) >= 10);
                        update({
                          eq: g === 0 ? rest : [...rest, { freq_hz: freq, gain_db: g, q: 1.0 }],
                        });
                      }}
                    />
                  </label>
                );
              })}

              {(
                [
                  ["Fade in", "fade_in"],
                  ["Fade out", "fade_out"],
                ] as const
              ).map(([label, key]) => (
                <label key={key} className="hint" style={{ display: "block", marginTop: 10 }}>
                  {label} {fade(key)}f
                  <input
                    type="range"
                    min={0}
                    max={90}
                    defaultValue={fade(key)}
                    style={{ width: "100%" }}
                    aria-label={`${label} frames`}
                    onChange={(e) =>
                      update({ fades: { ...fades, [key]: Number(e.target.value) } })
                    }
                  />
                </label>
              ))}

              <h3 className="section-title">Ducking</h3>
              <label className="hint" style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 6 }}>
                <input
                  type="checkbox"
                  checked={selected.ducking === true}
                  onChange={(e) =>
                    onChange(setDucking(project, selection.trackId, selection.clipId, e.target.checked) ?? project)
                  }
                />
                Lower this clip while other audio plays
              </label>
              {selected.ducking === true && (
                <label className="hint" style={{ display: "block", marginTop: 6 }}>
                  Ducked level {Math.round((selected.duck_depth ?? 0.35) * 100)}%
                  <input
                    type="range"
                    min={0}
                    max={100}
                    defaultValue={Math.round((selected.duck_depth ?? 0.35) * 100)}
                    style={{ width: "100%" }}
                    onChange={(e) =>
                      onChange(
                        setDucking(project, selection.trackId, selection.clipId, true, Number(e.target.value) / 100) ??
                          project,
                      )
                    }
                  />
                </label>
              )}

              {(
                [
                  ["normalize_loudness", "Normalize loudness"],
                  ["noise_reduction_enabled", "Noise reduction"],
                  ["voice_isolation_enabled", "Voice isolation"],
                  ["room_tone_match", "Room tone match"],
                ] as const
              ).map(([key, label]) => (
                <label key={key} className="hint" style={{ display: "block", marginTop: 8 }}>
                  <input
                    type="checkbox"
                    checked={flag(key)}
                    onChange={(e) => update({ [key]: e.target.checked })}
                  />{" "}
                  {label}
                </label>
              ))}

              <div className="row" style={{ justifyContent: "flex-end", marginTop: 10 }}>
                <button
                  className="btn"
                  onClick={() => update({ gain_db: 0, pan: 0, fades: { fade_in: 0, fade_out: 0 }, normalize_loudness: false, noise_reduction_enabled: false, voice_isolation_enabled: false, room_tone_match: false })}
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
