import { invoke } from "@tauri-apps/api/core";

// Picks a file with the platform file chooser and stores it on the device
// through the Rust side. Resolves null when the user cancels.

export interface ImportedFile {
  path: string;
  name: string;
}

/** Opens the file chooser and copies the picked file into app storage. */
export function pickFile(accept: string): Promise<ImportedFile | null> {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.style.display = "none";
    // Some webviews only deliver the change event for an attached input.
    document.body.appendChild(input);
    const done = () => input.remove();
    input.onchange = () => {
      const file = input.files?.[0];
      if (!file) {
        done();
        resolve(null);
        return;
      }
      importFile(file).then(
        (r) => {
          done();
          resolve(r);
        },
        (e) => {
          done();
          reject(e);
        },
      );
    };
    // Some webviews never fire a change event on cancel; that is fine, the
    // promise just stays pending until the next pick.
    input.click();
  });
}

/** 4 MB per IPC chunk: a phone video never sits in memory whole. */
const IMPORT_CHUNK = 4 * 1024 * 1024;

async function blobToBase64(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const chunk = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

/** Copies a File into app storage, streaming large files in chunks. */
export async function importFile(file: File): Promise<ImportedFile> {
  if (file.size <= IMPORT_CHUNK) {
    const dataBase64 = await blobToBase64(file);
    const path: string = await invoke("import_media", { name: file.name, dataBase64 });
    return { path, name: file.name };
  }
  const path: string = await invoke("import_media_begin", { name: file.name });
  for (let i = 0; i < file.size; i += IMPORT_CHUNK) {
    const dataBase64 = await blobToBase64(file.slice(i, i + IMPORT_CHUNK));
    await invoke("import_media_chunk", { path, dataBase64 });
  }
  return { path, name: file.name };
}

/**
 * Opens the file chooser and resolves the picked text file's contents.
 * Resolves null when the user cancels.
 */
export function pickTextFile(accept: string): Promise<{ name: string; text: string } | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.onchange = () => {
      const file = input.files?.[0];
      if (!file) {
        resolve(null);
        return;
      }
      void file.text().then((text) => resolve({ name: file.name, text }));
    };
    input.click();
  });
}

/** Kind of media from a file name. */
export function mediaKind(name: string): "audio" | "image" | "video" {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus"].includes(ext)) return "audio";
  if (["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"].includes(ext)) return "image";
  return "video";
}
