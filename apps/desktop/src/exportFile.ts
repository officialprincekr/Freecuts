import { invoke } from "@tauri-apps/api/core";

// Exports go through the Rust side into app storage: blob downloads are
// unreliable inside the Android webview.

/** Saves text content as an exported file and returns its on-device path. */
export async function exportText(name: string, text: string): Promise<string> {
  const bytes = new TextEncoder().encode(text);
  const chunk = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return invoke<string>("export_file", { name, dataBase64: btoa(binary) });
}
