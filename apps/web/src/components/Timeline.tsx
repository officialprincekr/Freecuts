import { useEditor } from "../store";
import { clipEnd, type TrackKind } from "../types";

const KIND_COLORS: Record<TrackKind, string> = {
  Video: "bg-sky-700/70 border-sky-400",
  Audio: "bg-emerald-700/70 border-emerald-400",
  Text: "bg-amber-700/70 border-amber-400",
  Sticker: "bg-fuchsia-700/70 border-fuchsia-400",
  Effect: "bg-zinc-700/70 border-zinc-400",
};

export function Timeline() {
  const {
    project,
    playhead,
    zoom,
    selection,
    setPlayhead,
    select,
    duration,
  } = useEditor();
  const total = Math.max(duration(), 1);
  const width = total * zoom + 200;

  return (
    <div className="overflow-x-auto rounded-lg border border-zinc-800 bg-zinc-900">
      <div className="relative" style={{ width, minHeight: "9rem" }} onClick={(e) => {
        const rect = e.currentTarget.getBoundingClientRect();
        setPlayhead((e.clientX - rect.left) / zoom);
      }}>
        {project.timeline.tracks.map((track) => (
          <div key={track.id} className="relative h-10 border-b border-zinc-800">
            <span className="absolute left-1 top-1 z-10 text-[10px] uppercase tracking-wide text-zinc-500">
              {track.name}
            </span>
            {track.clips.map((clip) => {
              const selected =
                selection?.trackId === track.id && selection.clipId === clip.id;
              return (
                <button
                  key={clip.id}
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    select({ trackId: track.id, clipId: clip.id });
                  }}
                  className={`absolute top-1 h-8 overflow-hidden rounded border px-2 text-left text-xs text-white ${KIND_COLORS[track.kind]} ${
                    selected ? "ring-2 ring-white" : ""
                  }`}
                  style={{ left: clip.start * zoom, width: Math.max(clip.duration * zoom, 8) }}
                  title={`${clip.name} [${clip.start}, ${clipEnd(clip)})`}
                >
                  {clip.name}
                </button>
              );
            })}
          </div>
        ))}
        {project.timeline.markers.map((marker) => (
          <div
            key={`m-${marker.frame}`}
            className="absolute top-0 h-full w-px bg-amber-400/60"
            style={{ left: marker.frame * zoom }}
            title={marker.label}
          />
        ))}
        <div
          className="pointer-events-none absolute top-0 h-full w-0.5 bg-red-500"
          style={{ left: playhead * zoom }}
        />
      </div>
    </div>
  );
}
