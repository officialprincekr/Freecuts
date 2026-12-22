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
  onStartDrag,
  onMoveDrag,
  onEndDrag,
  onSelect,
}: ClipPillProps) {
  const keyframes = keyframeCount(clip);
  return (
    <button
      className={`tl-clip${active ? " tl-clip-active" : ""} tl-clip-${trackKind.toLowerCase()}`}
      style={{ left: start * pxPerFrame, width: Math.max(14, duration * pxPerFrame) }}
      title={`${clip.name} [${clip.start}, ${clip.start + clip.duration})`}
      onPointerDown={(e) => onStartDrag(e, trackId, clip, "move")}
      onPointerMove={onMoveDrag}
      onPointerUp={onEndDrag}
      onPointerCancel={onEndDrag}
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
    </button>
  );
}

export const ClipPill = memo(ClipPillImpl);
