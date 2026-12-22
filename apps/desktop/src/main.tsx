import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Toaster } from "./Toaster";
import { installDevPreviewMock } from "./devPreview";
import { applySavedTheme, applyTheme, type Palette, type ThemeMode } from "./theme";
import "./styles.css";

installDevPreviewMock();
// Dev preview: ?theme=light|dark|amoled&palette=ocean forces a theme for
// visual checks; otherwise the saved one applies.
const params = import.meta.env.DEV ? new URLSearchParams(window.location.search) : null;
const forcedTheme = params?.get("theme") as ThemeMode | null;
if (forcedTheme === "light" || forcedTheme === "dark" || forcedTheme === "amoled") {
  applyTheme(forcedTheme, (params?.get("palette") as Palette | null) ?? "violet");
} else {
  applySavedTheme();
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
    <Toaster />
  </StrictMode>,
);
