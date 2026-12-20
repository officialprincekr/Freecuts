// Mirror of the freecuts-core project schema (.fctsproj project.json).
// Serde newtype structs (Frame, TrackId, ...) serialize as plain numbers, and
// unit enums serialize as strings.

export type TrackKind = "Video" | "Audio" | "Text" | "Sticker" | "Effect";

export type ClipSource = "Media" | { Sequence: number };

export interface Rational {
  num: number;
  den: number;
}

export interface Keyframe {
  frame: number;
  value: number;
  interp: "Hold" | "Linear" | { Bezier: { x1: number; y1: number; x2: number; y2: number } };
}

export interface Curve {
  keys: Keyframe[];
}

export type Animations = Record<string, Curve>;

export interface Clip {
  id: number;
  name: string;
  start: number;
  duration: number;
  source_in: number;
  animations?: Animations;
  reversed?: boolean;
  speed_milli?: number;
  freeze_frame?: number | null;
  group_id?: number | null;
  source?: ClipSource;
  generator?: unknown;
}

export interface Track {
  id: number;
  kind: TrackKind;
  name: string;
  locked: boolean;
  muted: boolean;
  hidden: boolean;
  clips: Clip[];
}

export interface Marker {
  frame: number;
  label: string;
  color?: string | null;
}

export interface NestedSequence {
  id: number;
  name: string;
  timeline: Timeline;
}

export interface Timeline {
  fps: Rational;
  tracks: Track[];
  markers: Marker[];
  sequences?: NestedSequence[];
}

export interface Project {
  schema_version: number;
  name: string;
  timeline: Timeline;
}

export const CURRENT_SCHEMA = 1;

export function clipEnd(clip: Clip): number {
  return clip.start + clip.duration;
}

export function timelineDuration(timeline: Timeline): number {
  let max = 0;
  for (const track of timeline.tracks) {
    for (const clip of track.clips) {
      max = Math.max(max, clipEnd(clip));
    }
  }
  return max;
}
