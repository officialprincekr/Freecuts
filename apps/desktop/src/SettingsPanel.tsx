import { useState } from "react";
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

  const choose = (nextMode: ThemeMode, nextPalette: Palette) => {
    setMode(nextMode);
    setPalette(nextPalette);
    applyTheme(nextMode, nextPalette);
    saveTheme(nextMode, nextPalette);
  };

  const card = (active: boolean): React.CSSProperties => ({
    textAlign: "left",
    padding: "8px 10px",
    borderRadius: 8,
    cursor: "pointer",
    border: `1px solid ${active ? "var(--accent)" : "var(--border)"}`,
    background: active ? "var(--accent-soft)" : "var(--surface)",
    color: "var(--text)",
  });

  return (
    <section
      style={{
        marginTop: 16,
        padding: 12,
        borderRadius: 10,
        border: "1px solid var(--border)",
        background: "var(--surface)",
        color: "var(--text)",
      }}
    >
      <h2 style={{ fontSize: 14, marginBottom: 8 }}>Settings</h2>

      <h3 style={{ fontSize: 13, margin: "4px 0 6px", color: "var(--muted)" }}>Theme</h3>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        {THEME_MODES.map((m) => (
          <button
            key={m.id}
            type="button"
            style={{ ...card(mode === m.id), minWidth: 130 }}
            onClick={() => choose(m.id, palette)}
          >
            <div style={{ fontWeight: 600, fontSize: 13 }}>{m.name}</div>
            <div style={{ fontSize: 11, color: "var(--muted)" }}>{m.hint}</div>
          </button>
        ))}
      </div>

      <h3 style={{ fontSize: 13, margin: "12px 0 6px", color: "var(--muted)" }}>Color palette</h3>
      <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
        {PALETTES.map((p) => {
          const swatch = mode === "light" ? p.light : p.dark;
          const active = palette === p.id;
          return (
            <button
              key={p.id}
              type="button"
              title={p.name}
              onClick={() => choose(mode, p.id)}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                padding: "4px 10px 4px 6px",
                borderRadius: 999,
                cursor: "pointer",
                border: `2px solid ${active ? swatch : "var(--border)"}`,
                background: active ? "var(--accent-soft)" : "var(--surface-2)",
                color: "var(--text)",
                fontSize: 12,
              }}
            >
              <span
                style={{
                  width: 14,
                  height: 14,
                  borderRadius: 999,
                  background: swatch,
                  display: "inline-block",
                }}
              />
              {p.name}
            </button>
          );
        })}
      </div>

      <div
        style={{
          marginTop: 12,
          padding: 8,
          borderRadius: 8,
          border: "1px solid var(--border)",
          background: "var(--bg)",
          fontSize: 12,
          color: "var(--text)",
        }}
      >
        Preview:{" "}
        <span style={{ color: "var(--accent)", fontWeight: 600 }}>accent text</span> ·{" "}
        <span style={{ color: "var(--muted)" }}>muted text</span> ·{" "}
        <span
          style={{
            background: "var(--accent)",
            color: "var(--accent-text)",
            padding: "1px 8px",
            borderRadius: 999,
          }}
        >
          button
        </span>
      </div>
    </section>
  );
}
