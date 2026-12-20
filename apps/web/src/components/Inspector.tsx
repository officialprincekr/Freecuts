import { useEditor } from "../store";

export function Inspector() {
  const { project, selection, updateClip, playhead } = useEditor();
  if (!selection) {
    return (
      <aside className="w-64 shrink-0 rounded-lg border border-zinc-800 bg-zinc-900 p-3 text-sm text-zinc-500">
        <p className="mb-1 font-medium text-zinc-300">Inspector</p>
        <p>No clip selected.</p>
        <p className="mt-2 text-xs">Playhead: frame {Math.round(playhead)}</p>
      </aside>
    );
  }
  const track = project.timeline.tracks.find((t) => t.id === selection.trackId);
  const clip = track?.clips.find((c) => c.id === selection.clipId);
  if (!clip) return null;

  const num = (v: string, fallback: number): number => {
    const n = Number.parseInt(v, 10);
    return Number.isFinite(n) ? n : fallback;
  };

  return (
    <aside className="w-64 shrink-0 rounded-lg border border-zinc-800 bg-zinc-900 p-3 text-sm">
      <p className="mb-2 font-medium text-zinc-300">Inspector</p>
      <p className="mb-3 truncate text-zinc-400">
        {clip.name} <span className="text-zinc-600">#{clip.id}</span>
      </p>
      <label className="mb-2 flex items-center justify-between gap-2 text-zinc-400">
        Start
        <input
          type="number"
          min={0}
          value={clip.start}
          onChange={(e) =>
            updateClip(selection.trackId, clip.id, { start: Math.max(0, num(e.target.value, clip.start)) })
          }
          className="w-20 rounded border border-zinc-700 bg-zinc-800 px-1 py-0.5 text-right text-zinc-200"
        />
      </label>
      <label className="mb-2 flex items-center justify-between gap-2 text-zinc-400">
        Duration
        <input
          type="number"
          min={1}
          value={clip.duration}
          onChange={(e) =>
            updateClip(selection.trackId, clip.id, {
              duration: Math.max(1, num(e.target.value, clip.duration)),
            })
          }
          className="w-20 rounded border border-zinc-700 bg-zinc-800 px-1 py-0.5 text-right text-zinc-200"
        />
      </label>
      <label className="mb-2 flex items-center justify-between gap-2 text-zinc-400">
        Source in
        <input
          type="number"
          min={0}
          value={clip.source_in}
          onChange={(e) =>
            updateClip(selection.trackId, clip.id, {
              source_in: Math.max(0, num(e.target.value, clip.source_in)),
            })
          }
          className="w-20 rounded border border-zinc-700 bg-zinc-800 px-1 py-0.5 text-right text-zinc-200"
        />
      </label>
      <p className="mt-3 text-xs text-zinc-600">
        Edits are local to this session; saving back to .fctsproj lands with the Tauri shell.
      </p>
    </aside>
  );
}
