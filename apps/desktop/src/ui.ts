import type { CSSProperties } from "react";

// Shared control styles driven by the theme CSS variables.

export const inputStyle: CSSProperties = {
  width: "100%",
  borderRadius: 6,
  border: "1px solid var(--border)",
  background: "var(--surface-2)",
  color: "var(--text)",
  padding: "4px 8px",
  fontFamily: "ui-monospace, monospace",
  fontSize: 13,
};

export const buttonStyle: CSSProperties = {
  borderRadius: 6,
  border: "1px solid var(--border)",
  background: "var(--surface-2)",
  color: "var(--text)",
  padding: "4px 12px",
  fontSize: 13,
  cursor: "pointer",
};

export const accentButtonStyle: CSSProperties = {
  ...buttonStyle,
  background: "var(--accent)",
  color: "var(--accent-text)",
  border: "none",
  fontWeight: 600,
};

export const preStyle: CSSProperties = {
  overflow: "auto",
  borderRadius: 6,
  background: "var(--surface-2)",
  color: "var(--text)",
  padding: 8,
  fontFamily: "ui-monospace, monospace",
  fontSize: 12,
  border: "1px solid var(--border)",
};

export const errorStyle: CSSProperties = {
  color: "var(--danger-text)",
  background: "var(--danger-bg)",
  padding: 8,
  borderRadius: 6,
};

export const panelStyle: CSSProperties = {
  border: "1px solid var(--border)",
  background: "var(--surface)",
  color: "var(--text)",
  borderRadius: 10,
};
