// Theme system: 3 surface modes x 5 accent palettes.
// Colors are exposed as CSS variables so every component follows the theme,
// and accent text is picked for contrast so controls always stand out.

export type ThemeMode = "light" | "dark" | "amoled";
export type Palette = "violet" | "ocean" | "ember" | "emerald" | "sunset" | "clay" | "sky" | "sage";

export interface PaletteDef {
  id: Palette;
  name: string;
  /** Accent on dark/amoled surfaces. */
  dark: string;
  /** Accent on light surfaces (darker shade keeps contrast). */
  light: string;
}

export const PALETTES: PaletteDef[] = [
  { id: "violet", name: "Violet", dark: "#a78bfa", light: "#7c3aed" },
  { id: "ocean", name: "Ocean", dark: "#22d3ee", light: "#0891b2" },
  { id: "ember", name: "Ember", dark: "#fb923c", light: "#ea580c" },
  { id: "emerald", name: "Emerald", dark: "#34d399", light: "#059669" },
  { id: "sunset", name: "Sunset", dark: "#ec4899", light: "#db2777" },
  { id: "clay", name: "Clay", dark: "#d97757", light: "#b4552f" },
  { id: "sky", name: "Sky", dark: "#6a9bcc", light: "#3a6ea5" },
  { id: "sage", name: "Sage", dark: "#8fa36b", light: "#5f7340" },
];

export const THEME_MODES: { id: ThemeMode; name: string; hint: string }[] = [
  { id: "light", name: "Light", hint: "Bright surfaces" },
  { id: "dark", name: "Dark", hint: "Soft dark gray" },
  { id: "amoled", name: "AMOLED", hint: "True black - only active pixels light up" },
];

function hexToRgb(hex: string): [number, number, number] {
  const h = hex.replace("#", "");
  const full = h.length === 3 ? h.split("").map((c) => c + c).join("") : h;
  return [parseInt(full.slice(0, 2), 16), parseInt(full.slice(2, 4), 16), parseInt(full.slice(4, 6), 16)];
}

function channel(c: number): number {
  const v = c / 255;
  return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
}

/** WCAG relative luminance. */
export function luminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map(channel);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio between two colors (1..21). */
export function contrastRatio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** Black or white text, whichever contrasts more with `bg`. */
export function bestTextOn(bg: string): string {
  return contrastRatio("#111111", bg) >= contrastRatio("#ffffff", bg) ? "#111111" : "#ffffff";
}

/** CSS variables for one mode + palette combination. */
export function themeVars(mode: ThemeMode, palette: Palette): Record<string, string> {
  const def = PALETTES.find((p) => p.id === palette) ?? PALETTES[0];
  const surfaces =
    mode === "light"
      ? {
          "--bg": "#f7f6f2",
          "--surface": "#fffefb",
          "--surface-2": "#ecebe4",
          "--border": "#d6d3c9",
          "--text": "#1a1917",
          "--muted": "#5b5850",
          "--danger-bg": "#fee2e2",
          "--danger-text": "#991b1b",
          "--ok-text": "#047857",
        }
      : mode === "amoled"
        ? {
            // True black: only the pixels that carry content are lit.
            "--bg": "#000000",
            "--surface": "#000000",
            "--surface-2": "#0e0e10",
            "--border": "#211f1d",
            "--text": "#f2f2f4",
            "--muted": "#9a9aa3",
            "--danger-bg": "#2a0a0a",
            "--danger-text": "#fca5a5",
            "--ok-text": "#6ee7b7",
          }
        : {
            // "Video pink on dark + timeline blue" system: navy-slate dark
            // surfaces, soft white text, hairline borders.
            "--bg": "#0f172a",
            "--surface": "#192134",
            "--surface-2": "#201a32",
            "--border": "rgba(255, 255, 255, 0.08)",
            "--text": "#ffffff",
            "--muted": "#94a3b8",
            "--danger-bg": "#450a0a",
            "--danger-text": "#fca5a5",
            "--ok-text": "#6ee7b7",
          };
  const accent = mode === "light" ? def.light : def.dark;
  return {
    ...surfaces,
    "--accent": accent,
    "--accent-text": bestTextOn(accent),
    "--accent-soft": mode === "light" ? `${accent}1a` : `${accent}26`,
  };
}

const STORAGE_KEY = "freecuts-theme";

/** Applies one mode + palette combination to the document. */
export function applyTheme(mode: ThemeMode, palette: Palette): void {
  const root = document.documentElement;
  for (const [key, value] of Object.entries(themeVars(mode, palette))) {
    root.style.setProperty(key, value);
  }
  root.dataset.theme = mode;
  root.dataset.palette = palette;
  root.style.colorScheme = mode === "light" ? "light" : "dark";
}

/** Persists the selection. */
export function saveTheme(mode: ThemeMode, palette: Palette): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ mode, palette }));
  } catch {
    // Storage is optional (private mode, tests).
  }
}

/** Applies the stored selection (or the dark default) at startup. */
export function applySavedTheme(): { mode: ThemeMode; palette: Palette } {
  let mode: ThemeMode = "dark";
  // Video-editor default: pink primary on navy-slate dark (design-system
  // match for a short video editor).
  let palette: Palette = "sunset";
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as { mode?: ThemeMode; palette?: Palette };
      if (parsed.mode) mode = parsed.mode;
      if (parsed.palette) palette = parsed.palette;
    }
  } catch {
    // Fall back to the defaults.
  }
  applyTheme(mode, palette);
  return { mode, palette };
}
