import { useEffect } from "react";
import { useEditor } from "../store";
import { formatTimecode, rationalToNumber } from "../time";

export function Transport() {
  const { project, playhead, playing, setPlaying, step, setPlayhead, duration } = useEditor();
  const fps = project.timeline.fps;

  // Playback clock: advance the playhead at project fps while playing.
  useEffect(() => {
    if (!playing) return;
    const rate = rationalToNumber(fps) || 30;
    const id = window.setInterval(() => {
      const next = useEditor.getState().playhead + rate / 30;
      if (next >= duration()) {
        useEditor.getState().setPlaying(false);
        useEditor.getState().setPlayhead(duration());
      } else {
        useEditor.getState().setPlayhead(next);
      }
    }, 1000 / 30);
    return () => window.clearInterval(id);
  }, [playing, fps, duration]);

  // Keyboard shortcuts: space, arrows, home/end.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement) return;
      if (e.key === " ") {
        e.preventDefault();
        useEditor.getState().togglePlay();
      } else if (e.key === "ArrowLeft") {
        useEditor.getState().step(e.shiftKey ? -10 : -1);
      } else if (e.key === "ArrowRight") {
        useEditor.getState().step(e.shiftKey ? 10 : 1);
      } else if (e.key === "Home") {
        useEditor.getState().setPlayhead(0);
      } else if (e.key === "End") {
        useEditor.getState().setPlayhead(useEditor.getState().duration());
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const btn =
    "rounded-md border border-zinc-700 bg-zinc-800 px-2.5 py-1 text-sm text-zinc-200 hover:bg-zinc-700";

  return (
    <div className="flex items-center gap-2">
      <button type="button" className={btn} onClick={() => setPlayhead(0)} title="Start (Home)">
        ⏮
      </button>
      <button type="button" className={btn} onClick={() => step(-1)} title="Previous frame (←)">
        ◀
      </button>
      <button type="button" className={btn} onClick={() => setPlaying(!playing)} title="Play (Space)">
        {playing ? "⏸" : "▶"}
      </button>
      <button type="button" className={btn} onClick={() => step(1)} title="Next frame (→)">
        ▶
      </button>
      <button type="button" className={btn} onClick={() => setPlayhead(duration())} title="End (End)">
        ⏭
      </button>
      <span className="ml-2 font-mono text-sm text-zinc-300">{formatTimecode(playhead, fps)}</span>
      <span className="text-xs text-zinc-500">
        / {formatTimecode(duration(), fps)} · {fps.num}/{fps.den} fps
      </span>
    </div>
  );
}
