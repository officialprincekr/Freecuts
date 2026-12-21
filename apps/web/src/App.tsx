import { useRef, useState } from "react";
import { CatalogPanel } from "./components/CatalogPanel";
import { ExportDialog } from "./components/ExportDialog";
import { Inspector } from "./components/Inspector";
import { Timeline } from "./components/Timeline";
import { Transport } from "./components/Transport";
import { parseProjectArchive, serializeProject } from "./project";
import { useEditor } from "./store";

export function App() {
  const { project, setProject, zoom, setZoom } = useEditor();
  const fileInput = useRef<HTMLInputElement>(null);
  const [error, setError] = useState<string | null>(null);
  const [showExport, setShowExport] = useState(false);

  const importProject = async (file: File) => {
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      setProject(parseProjectArchive(bytes));
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div className="flex min-h-screen flex-col gap-3 bg-zinc-950 p-4 text-zinc-200">
      <header className="flex flex-wrap items-center gap-3">
        <h1 className="text-lg font-semibold">
          FreeCuts <span className="text-sm font-normal text-zinc-500">web</span>
        </h1>
        <span className="text-sm text-zinc-500">{project.name}</span>
        <div className="grow" />
        <input
          ref={fileInput}
          type="file"
          accept=".fctsproj"
          className="hidden"
          onChange={(e) => {
            const file = e.target.files?.[0];
            if (file) void importProject(file);
          }}
        />
        <button
          type="button"
          onClick={() => fileInput.current?.click()}
          className="rounded-md border border-zinc-700 bg-zinc-800 px-3 py-1 text-sm hover:bg-zinc-700"
        >
          Open .fctsproj
        </button>
        <button
          type="button"
          onClick={() => {
            const bytes = serializeProject(useEditor.getState().project);
            // zipSync returns a fresh full-buffer array, so its buffer is the archive.
            const url = URL.createObjectURL(
              new Blob([bytes.buffer as ArrayBuffer], { type: "application/zip" }),
            );
            const a = document.createElement("a");
            a.href = url;
            a.download = `${project.name}.fctsproj`;
            a.click();
            URL.revokeObjectURL(url);
          }}
          className="rounded-md border border-zinc-700 bg-zinc-800 px-3 py-1 text-sm hover:bg-zinc-700"
        >
          Save .fctsproj
        </button>
        <button
          type="button"
          onClick={() => setShowExport(true)}
          className="rounded-md bg-cyan-600 px-3 py-1 text-sm font-medium text-white hover:bg-cyan-500"
        >
          Export
        </button>
        <label className="flex items-center gap-2 text-xs text-zinc-500">
          Zoom
          <input
            type="range"
            min={1}
            max={16}
            value={zoom}
            onChange={(e) => setZoom(Number(e.target.value))}
          />
        </label>
      </header>

      {error && (
        <div className="rounded-md border border-red-800 bg-red-950 px-3 py-2 text-sm text-red-300">
          {error}
        </div>
      )}

      <Transport />

      <div className="flex gap-3">
        <div className="grow">
          <Timeline />
        </div>
        <Inspector />
      </div>

      <CatalogPanel />

      {showExport && <ExportDialog onClose={() => setShowExport(false)} />}

      <footer className="text-xs text-zinc-600">
        Space play · ←/→ frame step (Shift ×10) · Home/End · imported projects stay on this device
      </footer>
    </div>
  );
}
