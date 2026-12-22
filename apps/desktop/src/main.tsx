import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Toaster } from "./Toaster";
import { installDevPreviewMock } from "./devPreview";
import { applySavedTheme } from "./theme";
import "./styles.css";

installDevPreviewMock();
applySavedTheme();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
    <Toaster />
  </StrictMode>,
);
