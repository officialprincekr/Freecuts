import { useState } from "react";
import { savedUserName, saveUserName } from "./profile";
import {
  PALETTES,
  THEME_MODES,
  applyTheme,
  applySavedTheme,
  saveTheme,
  type Palette,
  type ThemeMode,
} from "./theme";

export function SettingsPanel() {
  const initial = applySavedTheme();
  const [mode, setMode] = useState<ThemeMode>(initial.mode);
  const [palette, setPalette] = useState<Palette>(initial.palette);
  const [name, setName] = useState(savedUserName());

  const choose = (nextMode: ThemeMode, nextPalette: Palette) => {
    setMode(nextMode);
    setPalette(nextPalette);
    applyTheme(nextMode, nextPalette);
    saveTheme(nextMode, nextPalette);
  };

  return (
    <section className="panel">
      <h2 className="panel-title">Settings</h2>

      <h3 className="section-title" style={{ marginTop: 4 }}>Your name</h3>
      <input
        className="input"
        aria-label="Your name"
        placeholder="e.g. Prince"
        value={name}
        onChange={(e) => {
          setName(e.target.value);
          saveUserName(e.target.value);
        }}
      />
      <p className="hint" style={{ marginTop: 4 }}>
        New projects start with an “Edited by {name.trim() || "…"}” title clip.
      </p>

      <h3 className="section-title" style={{ marginTop: 4 }}>Theme</h3>
      <div className="row">
        {THEME_MODES.map((m) => (
          <button
            key={m.id}
            type="button"
            className={`theme-card${mode === m.id ? " theme-card-active" : ""}`}
            aria-pressed={mode === m.id}
            onClick={() => choose(m.id, palette)}
          >
            <div style={{ fontWeight: 600, fontSize: 13 }}>{m.name}</div>
            <div className="hint">{m.hint}</div>
          </button>
        ))}
      </div>

      <h3 className="section-title">Color palette</h3>
      <div className="row">
        {PALETTES.map((p) => {
          const swatch = mode === "light" ? p.light : p.dark;
          const active = palette === p.id;
          return (
            <button
              key={p.id}
              type="button"
              className={`chip${active ? " chip-active" : ""}`}
              aria-pressed={active}
              title={p.name}
              onClick={() => choose(mode, p.id)}
            >
              <span className="chip-dot" style={{ background: swatch }} />
              {p.name}
            </button>
          );
        })}
      </div>

      <div className="theme-preview">
        Preview: <span style={{ color: "var(--accent)", fontWeight: 600 }}>accent text</span> ·{" "}
        <span className="hint">muted text</span> ·{" "}
        <span className="theme-preview-btn">button</span>
      </div>

      <h3 className="section-title">About</h3>
      <p className="hint" style={{ margin: 0 }}>
        FreeCuts · local-first video editor. Everything runs on this device -
        no account, no upload. Themes are saved on this device only.
      </p>
    </section>
  );
}
