// One clip on the timeline.
//
// The timeline can hold thousands of clips (the dev stress URL loads 1000),
// and every pill used to be an inline button re-created whenever anything in
// the editor state changed - selecting one clip re-rendered all of them.
// This component is memoized, and the editor passes stable callbacks plus
// primitive geometry, so a selection or a drag only re-renders the pills
// whose props actually changed.

import { memo } from "react";
import { keyframeCount, type Clip } from "./model";

export type DragMode = "move" | "left" | "right";

export interface ClipPillProps {
  clip: Clip;
  trackId: number;
  trackKind: string;
  /** True when this clip is the current selection. */
  active: boolean;
  /** Position and length to draw (the drag preview wins while dragging). */
  start: number;
  duration: number;
  pxPerFrame: number;
  /** Project frames per second, for the selected clip's duration label. */
  fps?: number;
  /** Optional media frame shown behind the clip label. */
  thumb?: string;
  onStartDrag: (e: React.PointerEvent, trackId: number, clip: Clip, mode: DragMode) => void;
  onMoveDrag: (e: React.PointerEvent) => void;
  onEndDrag: () => void;
  onSelect: (trackId: number, clip: Clip) => void;
}

function ClipPillImpl({
  clip,
  trackId,
  trackKind,
  active,
  start,
  duration,
  pxPerFrame,
  fps = 30,
  thumb,
  onStartDrag,
  onMoveDrag,
  onEndDrag,
  onSelect,
}: ClipPillProps) {
  const keyframes = keyframeCount(clip);
  // Every gesture surface (body + trim handles) needs the full pointer set:
  // pointer capture retargets moves to the element that started the drag.
  const gesture = (mode: DragMode) => ({
    onPointerDown: (e: React.PointerEvent) => onStartDrag(e, trackId, clip, mode),
    onPointerMove: onMoveDrag,
    onPointerUp: onEndDrag,
    onPointerCancel: onEndDrag,
  });
  return (
    <button
      className={`tl-clip${active ? " tl-clip-active" : ""} tl-clip-${trackKind.toLowerCase()}`}
      style={{
        left: start * pxPerFrame,
        width: Math.max(14, duration * pxPerFrame),
        ...(thumb
          ? {
              backgroundImage: `linear-gradient(90deg, rgba(0, 0, 0, 0.7), rgba(0, 0, 0, 0.3)), url(${thumb})`,
              backgroundSize: "cover",
              backgroundPosition: "center",
            }
          : {}),
      }}
      title={`${clip.name} [${clip.start}, ${clip.start + clip.duration})`}
      {...gesture("move")}
      onClick={(e) => {
        e.stopPropagation();
        onSelect(trackId, clip);
      }}
    >
      {clip.name}
      {clip.reversed && " rev"}
      {clip.freeze_frame !== null && " frz"}
      {clip.speed_milli !== 1000 && ` ${clip.speed_milli / 1000}x`}
      {keyframes > 0 && ` kf${keyframes}`}
      {clip.transition_in ? ` t:${clip.transition_in.kind}` : ""}
      {active && (
        <>
          <span className="tl-clip-duration" aria-hidden="true">
            {(duration / Math.max(1, fps)).toFixed(1)}s
          </span>
          <span className="tl-handle tl-handle-left" aria-hidden="true" {...gesture("left")} />
          <span className="tl-handle tl-handle-right" aria-hidden="true" {...gesture("right")} />
        </>
      )}
    </button>
  );
}

export const ClipPill = memo(ClipPillImpl);
