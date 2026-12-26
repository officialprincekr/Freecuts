// Editor-side project model and pure edit operations.
// The project stays the JSON that freecuts-core produced; these helpers are
// the UI's local edit layer with an undo stack.

export interface Clip {
  id: number;
  name: string;
  start: number;
  duration: number;
  source_in: number;
  reversed: boolean;
  speed_milli: number;
  freeze_frame: number | null;
  animations?: Record<string, unknown>;
  transition_in?: { kind: string; duration: number } | null;
  rich_text?: { content: string } | null;
  /** Audio: gain multiplier (0 = silent, 1 = unity, 2 = +6 dB). Default 1. */
  volume?: number;
  /** Audio: fade-in length in frames. Default 0. */
  fade_in_frames?: number;
  /** Audio: fade-out length in frames. Default 0. */
  fade_out_frames?: number;
  /** Video: brightness offset (-0.5 .. 0.5). Default 0. */
  brightness?: number;
  /** Video: contrast multiplier (0.5 .. 1.5). Default 1. */
  contrast?: number;
  /** Video: saturation multiplier (0 .. 2). Default 1. */
  saturation?: number;
  /** Video: vibrance (-1 .. 1), saturation that protects skin tones. Default 0. */
  vibrance?: number;
  /** Video: warm (+) / cool (-) tint (-1 .. 1). Default 0. */
  temperature?: number;
  /** Video: rotation degrees (0, 90, 180, 270). Default 0. */
  rotation?: number;
  /** Text: caption text content. */
  text?: string;
  /** Stabilization pass (crop-zoom smoothing in preview/export). Default false. */
  stabilize?: boolean;
  /** Audio ducking: lower this clip under other audio. Default false. */
  ducking?: boolean;
  /** Ducking remainder gain while another clip is audible (0..1). Default 0.35. */
  duck_depth?: number;
  /** Speed-curve points written by setSpeedRamp. */
  speed_ramp?: { points: { frame: number; speed_milli: number }[]; curve: string } | null;
  /** Color wheels, luminance scalars: lift adds shadows, gamma midtones, gain highlights. */
  lift?: number;
  gamma?: number;
  gain_wheel?: number;
  /** Tone curve, power-curve S strength (-1..1, 0 = linear). */
  tone_curve?: number;
  /** Fade shape for fade_in/out: "linear" | "equal" | "smooth". Default linear. */
  fade_curve?: string;
  /** Compound clip: id of the sub-timeline in project.nested_timelines. */
  nested_timeline_id?: string;
  [key: string]: unknown;
}

export interface Track {
  id: number;
  kind: string;
  name: string;
  locked: boolean;
  muted?: boolean;
  hidden?: boolean;
  clips: Clip[];
}

export interface Timeline {
  fps: { num: number; den: number };
  tracks: Track[];
}

export interface Marker {
  frame: number;
  label: string;
}

export interface Project {
  schema_version: number;
  name: string;
  timeline: Timeline;
  /** Timeline bookmarks (click to seek). */
  markers?: Marker[];
  /** Sub-timelines referenced by compound (nested) clips, by id. */
  nested_timelines?: Record<string, Timeline>;
  aspect?: [number, number] | null;
  cover?: number | null;
  canvas_color?: string | null;
  [key: string]: unknown;
}

export function fpsOf(timeline: Timeline): number {
  return timeline.fps.num / timeline.fps.den;
}

export function totalFrames(project: Project): number {
  let max = 0;
  for (const track of project.timeline.tracks) {
    for (const clip of track.clips) max = Math.max(max, clip.start + clip.duration);
  }
  return max;
}

function nextClipId(project: Project): number {
  let max = 0;
  for (const track of project.timeline.tracks) {
    for (const clip of track.clips) max = Math.max(max, clip.id);
  }
  return max + 1;
}

function clone(project: Project): Project {
  return JSON.parse(JSON.stringify(project)) as Project;
}

function findClip(project: Project, trackId: number, clipId: number): [Track, Clip] | null {
  const track = project.timeline.tracks.find((t) => t.id === trackId);
  const clip = track?.clips.find((c) => c.id === clipId);
  return track && clip ? [track, clip] : null;
}

/** Splits a clip at `at` (timeline frame). Returns null when nothing changes. */
export function splitClip(project: Project, trackId: number, clipId: number, at: number): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  if (at <= clip.start || at >= clip.start + clip.duration) return null;
  const right: Clip = {
    ...JSON.parse(JSON.stringify(clip)),
    id: nextClipId(next),
    name: `${clip.name} (2)`,
    start: at,
    duration: clip.start + clip.duration - at,
    source_in: clip.source_in + (at - clip.start),
  };
  clip.duration = at - clip.start;
  found[0].clips.push(right);
  found[0].clips.sort((a, b) => a.start - b.start);
  return next;
}

/** Deletes a clip. */
export function deleteClip(project: Project, trackId: number, clipId: number): Project | null {
  const next = clone(project);
  const track = next.timeline.tracks.find((t) => t.id === trackId);
  if (!track) return null;
  const before = track.clips.length;
  track.clips = track.clips.filter((c) => c.id !== clipId);
  return track.clips.length === before ? null : next;
}

/** Duplicates a clip right after its end. */
export function duplicateClip(project: Project, trackId: number, clipId: number): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  found[0].clips.push({
    ...JSON.parse(JSON.stringify(clip)),
    id: nextClipId(next),
    name: `${clip.name} (copy)`,
    start: clip.start + clip.duration,
  });
  found[0].clips.sort((a, b) => a.start - b.start);
  return next;
}

/** Moves a clip's sound onto an audio track and mutes the original clip. */
export function detachAudio(project: Project, trackId: number, clipId: number): Project | null {
  const found = findClip(project, trackId, clipId);
  if (!found) return null;
  const [track, clip] = found;
  if (track.kind === "Audio" || !clip.media_path) return null;
  let next = project.timeline.tracks.some((t) => t.kind === "Audio")
    ? clone(project)
    : addTrack(project, "Audio");
  const audioTrack = next.timeline.tracks.find((t) => t.kind === "Audio");
  const target = findClip(next, trackId, clipId);
  if (!audioTrack || !target) return null;
  const [, source] = target;
  audioTrack.clips.push({
    ...(JSON.parse(JSON.stringify(source)) as Clip),
    id: nextClipId(next),
    name: `${source.name} (audio)`,
    composite: undefined,
    rich_text: null,
  });
  audioTrack.clips.sort((a, b) => a.start - b.start);
  source.audio_muted = true;
  return next;
}

/** Moves a clip onto another track, keeping its timing. */
export function moveClipToTrack(
  project: Project,
  fromTrackId: number,
  clipId: number,
  toTrackId: number,
): Project | null {
  if (fromTrackId === toTrackId) return project;
  const next = clone(project);
  const from = next.timeline.tracks.find((t) => t.id === fromTrackId);
  const to = next.timeline.tracks.find((t) => t.id === toTrackId);
  if (!from || !to || to.locked) return null;
  const index = from.clips.findIndex((c) => c.id === clipId);
  if (index < 0) return null;
  const [clip] = from.clips.splice(index, 1);
  to.clips.push(clip);
  to.clips.sort((a, b) => a.start - b.start);
  return next;
}

/** A clip copied out of the timeline, ready to paste elsewhere. */
export interface ClipClipboard {
  trackKind: string;
  clip: Clip;
}

/** Pastes a copied clip at `at` on the first track of its kind. */
export function pasteClip(project: Project, copied: ClipClipboard, at: number): Project | null {
  const next = clone(project);
  const track =
    next.timeline.tracks.find((t) => t.kind === copied.trackKind && !t.locked) ??
    next.timeline.tracks.find((t) => !t.locked);
  if (!track) return null;
  track.clips.push({
    ...(JSON.parse(JSON.stringify(copied.clip)) as Clip),
    id: nextClipId(next),
    start: Math.max(0, Math.round(at)),
  });
  track.clips.sort((a, b) => a.start - b.start);
  return next;
}

/** Deletes a clip and pulls everything after it back to close the hole. */
export function rippleDeleteClip(project: Project, trackId: number, clipId: number): Project | null {
  const next = clone(project);
  const track = next.timeline.tracks.find((t) => t.id === trackId);
  if (!track) return null;
  const index = track.clips.findIndex((c) => c.id === clipId);
  if (index < 0) return null;
  const [removed] = track.clips.splice(index, 1);
  const removedEnd = removed.start + removed.duration;
  for (const c of track.clips) {
    if (c.start >= removedEnd) c.start -= removed.duration;
    else if (c.start >= removed.start) c.start = removed.start;
  }
  track.clips.sort((a, b) => a.start - b.start);
  return next;
}

/** Pulls the clips after this one left so the gap behind it closes. */
export function closeGap(project: Project, trackId: number, clipId: number): Project | null {
  const next = clone(project);
  const track = next.timeline.tracks.find((t) => t.id === trackId);
  if (!track) return null;
  const clip = track.clips.find((c) => c.id === clipId);
  if (!clip) return null;
  const end = clip.start + clip.duration;
  const following = track.clips
    .filter((c) => c.start >= end)
    .sort((a, b) => a.start - b.start);
  const nextStart = following[0]?.start;
  if (nextStart === undefined || nextStart <= end) return null;
  const gap = nextStart - end;
  for (const c of following) c.start -= gap;
  return next;
}

/** Sets the speed (milli) and rescales the timeline duration to match. */
export function setSpeed(project: Project, trackId: number, clipId: number, speedMilli: number): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  const clamped = Math.min(100_000, Math.max(100, Math.round(speedMilli)));
  if (clamped === clip.speed_milli) return null;
  clip.duration = Math.max(1, Math.round((clip.duration * clip.speed_milli) / clamped));
  clip.speed_milli = clamped;
  return next;
}

/** Toggles reverse playback. */
export function toggleReverse(project: Project, trackId: number, clipId: number): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].reversed = !found[1].reversed;
  return next;
}

/** Freezes the clip on the source frame under `at`, or clears the hold. */
export function toggleFreeze(project: Project, trackId: number, clipId: number, at: number): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  if (clip.freeze_frame !== null) {
    clip.freeze_frame = null;
  } else {
    const local = Math.max(0, Math.min(clip.duration - 1, at - clip.start));
    clip.freeze_frame = clip.source_in + local;
  }
  return next;
}

/** Sets clip opacity (0..1) through the composite state. */
export function setOpacity(project: Project, trackId: number, clipId: number, opacity: number): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const composite = (found[1].composite ?? {}) as Record<string, unknown>;
  found[1].composite = { ...composite, opacity: Math.min(1, Math.max(0, opacity)) };
  return next;
}

/** Audio: set clip volume/gain (0 = silent, 1 = unity, 2 = +6 dB). */
export function setVolume(
  project: Project,
  trackId: number,
  clipId: number,
  volume: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].volume = Math.min(2, Math.max(0, volume));
  return next;
}

/** Audio: set fade-in length in frames. */
export function setFadeIn(
  project: Project,
  trackId: number,
  clipId: number,
  frames: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].fade_in_frames = Math.max(0, frames);
  return next;
}

/** Audio: set fade-out length in frames. */
export function setFadeOut(
  project: Project,
  trackId: number,
  clipId: number,
  frames: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].fade_out_frames = Math.max(0, frames);
  return next;
}

/** Video: set brightness offset (-0.5 .. 0.5). */
export function setBrightness(
  project: Project,
  trackId: number,
  clipId: number,
  brightness: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].brightness = Math.min(0.5, Math.max(-0.5, brightness));
  return next;
}

/** Video: set contrast multiplier (0.5 .. 1.5). */
export function setContrast(
  project: Project,
  trackId: number,
  clipId: number,
  contrast: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].contrast = Math.min(1.5, Math.max(0.5, contrast));
  return next;
}

/** Video: set saturation multiplier (0 .. 2). */
export function setSaturation(
  project: Project,
  trackId: number,
  clipId: number,
  saturation: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].saturation = Math.min(2, Math.max(0, saturation));
  return next;
}

/** Video: set vibrance (-1 .. 1). */
export function setVibrance(
  project: Project,
  trackId: number,
  clipId: number,
  vibrance: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].vibrance = Math.min(1, Math.max(-1, vibrance));
  return next;
}

/** Video: set temperature tint (-1 cool .. 1 warm). */
export function setTemperature(
  project: Project,
  trackId: number,
  clipId: number,
  temperature: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].temperature = Math.min(1, Math.max(-1, temperature));
  return next;
}

/** Video: set rotation degrees (0, 90, 180, 270). */
export function setRotation(
  project: Project,
  trackId: number,
  clipId: number,
  rotation: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].rotation = ((rotation % 360) + 360) % 360;
  return next;
}

/** Stabilization on/off. */
export function setStabilize(
  project: Project,
  trackId: number,
  clipId: number,
  enabled: boolean,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].stabilize = enabled;
  return next;
}

/** Audio ducking on/off with remainder gain (0..1) while other audio plays. */
export function setDucking(
  project: Project,
  trackId: number,
  clipId: number,
  enabled: boolean,
  depth?: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].ducking = enabled;
  if (depth !== undefined) found[1].duck_depth = Math.min(1, Math.max(0, depth));
  return next;
}

/** Color wheels: lift (shadows), gamma (midtones), gain (highlights). */
export function setWheels(
  project: Project,
  trackId: number,
  clipId: number,
  wheel: "lift" | "gamma" | "gain_wheel",
  value: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1][wheel] = Math.min(1, Math.max(-1, value));
  return next;
}

/** Tone curve power (-1..1). */
export function setToneCurve(
  project: Project,
  trackId: number,
  clipId: number,
  value: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].tone_curve = Math.min(1, Math.max(-1, value));
  return next;
}

/** Fade shape: "linear" | "equal" (equal-power) | "smooth" (S-curve). */
export function setFadeCurve(
  project: Project,
  trackId: number,
  clipId: number,
  shape: string,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].fade_curve = shape === "equal" || shape === "smooth" ? shape : "linear";
  return next;
}

/** Adds (or replaces) a timeline marker at `frame`. */
export function addMarker(project: Project, frame: number, label: string): Project {
  const next = clone(project);
  const markers = (next.markers ?? []).filter((mk) => mk.frame !== frame);
  markers.push({ frame: Math.max(0, Math.round(frame)), label: label.trim() || "Marker" });
  markers.sort((a, b) => a.frame - b.frame);
  next.markers = markers;
  return next;
}

/** Removes the marker at `frame`, if any. */
export function removeMarker(project: Project, frame: number): Project {
  const next = clone(project);
  next.markers = (next.markers ?? []).filter((mk) => mk.frame !== frame);
  return next;
}

/** A saved clip-style template (adjustments + audio + look), applied by name. */
export interface ClipTemplate {
  name: string;
  brightness?: number;
  contrast?: number;
  saturation?: number;
  rotation?: number;
  volume?: number;
  fade_in_frames?: number;
  fade_out_frames?: number;
  stabilize?: boolean;
  ducking?: boolean;
  duck_depth?: number;
  lut?: string | null;
}

/** Captures a clip's current style as a reusable template. */
export function captureClipTemplate(clip: Clip, name: string): ClipTemplate {
  const grade = (clip.color_grade ?? {}) as Record<string, unknown>;
  return {
    name,
    brightness: clip.brightness ?? 0,
    contrast: clip.contrast ?? 1,
    saturation: clip.saturation ?? 1,
    rotation: clip.rotation ?? 0,
    volume: clip.volume ?? 1,
    fade_in_frames: clip.fade_in_frames ?? 0,
    fade_out_frames: clip.fade_out_frames ?? 0,
    stabilize: clip.stabilize === true,
    ducking: clip.ducking === true,
    duck_depth: clip.duck_depth ?? 0.35,
    lut: typeof grade.filter === "string" ? (grade.filter as string) : null,
  };
}

/** Applies a template's style fields onto a clip (unset fields untouched). */
export function applyClipTemplate(
  project: Project,
  trackId: number,
  clipId: number,
  template: ClipTemplate,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const clip = found[1];
  if (template.brightness !== undefined) clip.brightness = template.brightness;
  if (template.contrast !== undefined) clip.contrast = template.contrast;
  if (template.saturation !== undefined) clip.saturation = template.saturation;
  if (template.rotation !== undefined) clip.rotation = template.rotation;
  if (template.volume !== undefined) clip.volume = template.volume;
  if (template.fade_in_frames !== undefined) clip.fade_in_frames = template.fade_in_frames;
  if (template.fade_out_frames !== undefined) clip.fade_out_frames = template.fade_out_frames;
  if (template.stabilize !== undefined) clip.stabilize = template.stabilize;
  if (template.ducking !== undefined) clip.ducking = template.ducking;
  if (template.duck_depth !== undefined) clip.duck_depth = template.duck_depth;
  if (template.lut !== undefined) {
    const grade = ((clip.color_grade ?? {}) as Record<string, unknown>) ?? {};
    clip.color_grade = { ...grade, filter: template.lut, filter_strength: 1 };
  }
  return next;
}

/** Text: set caption text content. */
export function setText(
  project: Project,
  trackId: number,
  clipId: number,
  text: string,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].text = text;
  if (found[1].rich_text) found[1].rich_text.content = text;
  found[1].name = text.slice(0, 24) || "Text";
  return next;
}

/** Trims a clip: `left` moves the in-point, `right` extends the out-point
 * (negative values trim). Clamps to a 1-frame minimum. */
export function trimClip(
  project: Project,
  trackId: number,
  clipId: number,
  left: number,
  right: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  const newLeft = Math.max(0, Math.min(clip.duration - 1, left));
  const newDuration = Math.max(1, clip.duration - newLeft + right);
  if (newLeft === 0 && newDuration === clip.duration) return null;
  clip.start += newLeft;
  clip.source_in += newLeft;
  clip.duration = newDuration;
  return next;
}

/** Inserts (or replaces) a keyframe on an animated clip property. */
export function addKeyframe(
  project: Project,
  trackId: number,
  clipId: number,
  property: string,
  frame: number,
  value: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  const animations = (clip.animations ?? {}) as Record<string, { keys: { frame: number; value: number; interp: string }[] }>;
  const curve = animations[property] ?? { keys: [] };
  const local = Math.max(0, frame - clip.start);
  const keys = curve.keys.filter((k) => k.frame !== local);
  keys.push({ frame: local, value, interp: "Linear" });
  keys.sort((a, b) => a.frame - b.frame);
  animations[property] = { keys };
  clip.animations = animations;
  return next;
}

/** Number of keyframes on a clip (all properties). */
export function keyframeCount(clip: Clip): number {
  const animations = (clip.animations ?? {}) as Record<string, { keys: unknown[] }>;
  return Object.values(animations).reduce((sum, c) => sum + (c?.keys?.length ?? 0), 0);
}

/** Adds a track of `kind` and returns the new project. */
export function addTrack(project: Project, kind: string): Project {
  const next = clone(project);
  const id = next.timeline.tracks.reduce((m, t) => Math.max(m, t.id), 0) + 1;
  const prefix = kind === "Audio" ? "A" : kind === "Text" ? "T" : "V";
  next.timeline.tracks.push({ id, kind, name: `${prefix}${id}`, locked: false, clips: [] });
  return next;
}

/** Adds imported media as a clip on a track of the matching kind. */
export function addMediaClip(
  project: Project,
  kind: "audio" | "image" | "video",
  name: string,
  mediaPath: string,
  at: number,
): Project {
  const trackKind = kind === "audio" ? "Audio" : "Video";
  let next = project.timeline.tracks.some((t) => t.kind === trackKind)
    ? clone(project)
    : addTrack(project, trackKind);
  const track = next.timeline.tracks.find((t) => t.kind === trackKind)!;
  track.clips.push({
    id: nextClipId(next),
    name,
    start: at,
    duration: 90,
    source_in: 0,
    reversed: false,
    speed_milli: 1000,
    freeze_frame: null,
    media_path: mediaPath,
  });
  track.clips.sort((a, b) => a.start - b.start);
  return next;
}

export type AnimationPreset = "fadeIn" | "fadeOut" | "popIn" | "slowZoom";

export type SpeedCurvePreset = "Montage" | "Hero" | "Bullet" | "JumpCut";

/** Renames a clip. */
export function renameClip(
  project: Project,
  trackId: number,
  clipId: number,
  name: string,
): Project | null {
  const trimmed = name.trim();
  if (!trimmed) return null;
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].name = trimmed;
  return next;
}

/** Sets or clears the canvas size (width, height). */
export function setCanvasAspect(
  project: Project,
  aspect: [number, number] | null,
): Project {
  return { ...project, aspect };
}

/** Directly sets a clip's timing (drag-move and trim gestures). */
export function setClipTiming(
  project: Project,
  trackId: number,
  clipId: number,
  start: number,
  duration: number,
  sourceIn: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const clip = found[1];
  clip.start = Math.max(0, Math.round(start));
  clip.duration = Math.max(1, Math.round(duration));
  clip.source_in = Math.max(0, Math.round(sourceIn));
  return next;
}

/** Sets or clears the clip's one-tap color filter with an intensity. */
export function setColorFilter(
  project: Project,
  trackId: number,
  clipId: number,
  filter: string | null,
  strength = 1,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const grade = ((found[1].color_grade ?? {}) as Record<string, unknown>) ?? {};
  found[1].color_grade = {
    ...grade,
    filter,
    filter_strength: filter === null ? 1 : Math.min(1, Math.max(0, strength)),
  };
  return next;
}

/** Flips a track flag (mute / lock / hide). */
export function toggleTrackFlag(
  project: Project,
  trackId: number,
  flag: "muted" | "locked" | "hidden",
): Project | null {
  const next = clone(project);
  const track = next.timeline.tracks.find((t) => t.id === trackId);
  if (!track) return null;
  track[flag] = !(track[flag] ?? false);
  return next;
}

/** Renames a track. */
export function renameTrack(project: Project, trackId: number, name: string): Project | null {
  const trimmed = name.trim();
  const next = clone(project);
  const track = next.timeline.tracks.find((t) => t.id === trackId);
  if (!track || !trimmed || track.name === trimmed) return null;
  track.name = trimmed;
  return next;
}

/** Removes a track and everything on it. */
export function deleteTrack(project: Project, trackId: number): Project | null {
  const next = clone(project);
  const tracks = next.timeline.tracks.filter((t) => t.id !== trackId);
  if (tracks.length === next.timeline.tracks.length) return null;
  next.timeline.tracks = tracks;
  return next;
}

/** Moves a track one row up (-1) or down (+1). */
export function moveTrack(project: Project, trackId: number, direction: -1 | 1): Project | null {
  const next = clone(project);
  const tracks = next.timeline.tracks;
  const index = tracks.findIndex((t) => t.id === trackId);
  const target = index + direction;
  if (index < 0 || target < 0 || target >= tracks.length) return null;
  [tracks[index], tracks[target]] = [tracks[target], tracks[index]];
  return next;
}

/** Writes a speed-ramp curve preset into the clip. */
export function setSpeedRamp(
  project: Project,
  trackId: number,
  clipId: number,
  preset: SpeedCurvePreset | null,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  if (preset === null) {
    clip.speed_ramp = null;
    return next;
  }
  const end = Math.max(1, clip.duration - 1);
  const at = (f: number) => Math.round((end * f) / 4);
  const points: { frame: number; speed_milli: number }[] =
    preset === "Montage"
      ? [{ frame: 0, speed_milli: 1500 }, { frame: at(2), speed_milli: 600 }, { frame: end, speed_milli: 1500 }]
      : preset === "Hero"
        ? [{ frame: 0, speed_milli: 800 }, { frame: at(2), speed_milli: 300 }, { frame: end, speed_milli: 800 }]
        : preset === "Bullet"
          ? [{ frame: 0, speed_milli: 3000 }, { frame: at(2), speed_milli: 1000 }, { frame: end, speed_milli: 1000 }]
          : [
              { frame: 0, speed_milli: 2000 },
              { frame: at(1), speed_milli: 500 },
              { frame: at(2), speed_milli: 2000 },
              { frame: at(3), speed_milli: 500 },
              { frame: end, speed_milli: 2000 },
            ];
  clip.speed_ramp = { points, curve: "Smooth" };
  return next;
}

/** Writes a preset's keyframes into the clip's animations. */
export function addAnimationPreset(
  project: Project,
  trackId: number,
  clipId: number,
  preset: AnimationPreset,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  type Keys = { frame: number; value: number; interp: string }[];
  const animations = (clip.animations ?? {}) as Record<string, { keys: Keys }>;
  const last = Math.max(1, clip.duration - 1);
  const span = Math.min(15, last);
  const set = (property: string, keys: Keys) => {
    animations[property] = { keys: keys.sort((a, b) => a.frame - b.frame) };
  };
  switch (preset) {
    case "fadeIn":
      set("opacity", [
        { frame: 0, value: 0, interp: "Linear" },
        { frame: span, value: 1, interp: "Linear" },
      ]);
      break;
    case "fadeOut":
      set("opacity", [
        { frame: Math.max(0, last - span), value: 1, interp: "Linear" },
        { frame: last, value: 0, interp: "Linear" },
      ]);
      break;
    case "popIn":
      set("scale", [
        { frame: 0, value: 0.5, interp: "Linear" },
        { frame: span, value: 1, interp: "Linear" },
      ]);
      break;
    case "slowZoom":
      set("scale", [
        { frame: 0, value: 1, interp: "Linear" },
        { frame: last, value: 1.15, interp: "Linear" },
      ]);
      break;
  }
  clip.animations = animations;
  return next;
}

/** Places caption cues as text clips on a Text track. */
export function addCaptionClips(
  project: Project,
  cues: { start: number; end: number; text: string }[],
  at: number,
): Project {
  let next = project.timeline.tracks.some((t) => t.kind === "Text")
    ? clone(project)
    : addTrack(project, "Text");
  const track = next.timeline.tracks.find((t) => t.kind === "Text")!;
  for (const cue of cues) {
    if (!cue.text.trim()) continue;
    track.clips.push({
      id: nextClipId(next),
      name: cue.text.slice(0, 24),
      start: at + cue.start,
      duration: Math.max(1, cue.end - cue.start),
      source_in: 0,
      reversed: false,
      speed_milli: 1000,
      freeze_frame: null,
      rich_text: { content: cue.text },
    });
  }
  track.clips.sort((a, b) => a.start - b.start);
  return next;
}

/** Replaces a clip's audio channel strip. */
export function setAudioStrip(
  project: Project,
  trackId: number,
  clipId: number,
  strip: unknown,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].audio_strip = strip;
  return next;
}

/** Sets or clears the transition into a clip. */
export function setTransition(
  project: Project,
  trackId: number,
  clipId: number,
  transition: { kind: string; duration: number } | null,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].transition_in = transition;
  return next;
}

/** Replaces a clip's compositing state (blend, opacity, masks, key). */
export function setComposite(
  project: Project,
  trackId: number,
  clipId: number,
  composite: unknown,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].composite = composite as Clip["composite"];
  return next;
}

/** Replaces a clip's rich-text document. */
export function setRichText(
  project: Project,
  trackId: number,
  clipId: number,
  richText: unknown,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  found[1].rich_text = richText as Clip["rich_text"];
  return next;
}

/** Adds several media items in order, each right after the previous one. */
/** Per-clip placement in the export frame: center position (fraction of
 * frame width/height), uniform scale vs the fitted frame, rotation. */
export interface ClipTransform {
  position: [number, number];
  scale: number;
  rotation_deg: number;
  /** Box size as fractions of frame width/height (collage tiles). */
  size?: [number, number];
  /** Mirror horizontally / vertically. */
  flip_h?: boolean;
  flip_v?: boolean;
}

export const DEFAULT_CLIP_TRANSFORM: ClipTransform = {
  position: [0.5, 0.5],
  scale: 1,
  rotation_deg: 0,
  size: [1, 1],
};

/** Merges a partial transform into the clip's composite state. */
export function setClipTransform(
  project: Project,
  trackId: number,
  clipId: number,
  patch: Partial<ClipTransform>,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const composite = (found[1].composite ?? {}) as Record<string, unknown>;
  const prev = (composite.transform ?? {}) as Partial<ClipTransform>;
  found[1].composite = {
    ...composite,
    transform: {
      position: patch.position ?? prev.position ?? DEFAULT_CLIP_TRANSFORM.position,
      scale: patch.scale ?? prev.scale ?? DEFAULT_CLIP_TRANSFORM.scale,
      rotation_deg: patch.rotation_deg ?? prev.rotation_deg ?? 0,
      size: patch.size ?? prev.size ?? DEFAULT_CLIP_TRANSFORM.size,
      flip_h: patch.flip_h ?? prev.flip_h ?? false,
      flip_v: patch.flip_v ?? prev.flip_v ?? false,
    },
  };
  return next;
}

/** Adds a catalog sticker image on its own Sticker track (composited over
 * the video at render time), centered at half frame width. */
export function addStickerClip(
  project: Project,
  name: string,
  mediaPath: string,
  at: number,
): Project {
  let next = project.timeline.tracks.some((t) => t.kind === "Sticker")
    ? clone(project)
    : addTrack(project, "Sticker");
  const track = next.timeline.tracks.find((t) => t.kind === "Sticker")!;
  track.clips.push({
    id: nextClipId(next),
    name,
    start: at,
    duration: 90,
    source_in: 0,
    reversed: false,
    speed_milli: 1000,
    freeze_frame: null,
    media_path: mediaPath,
    composite: {
      opacity: 1,
      transform: { position: [0.5, 0.5], scale: 0.5, rotation_deg: 0 },
    },
  });
  track.clips.sort((a, b) => a.start - b.start);
  return next;
}

/** Collage tile layouts: center position + box size (frame fractions). */
export const COLLAGE_LAYOUTS: Record<number, { position: [number, number]; size: [number, number] }[]> = {
  2: [
    { position: [0.25, 0.5], size: [0.5, 1] },
    { position: [0.75, 0.5], size: [0.5, 1] },
  ],
  3: [
    { position: [0.5, 0.25], size: [1, 0.5] },
    { position: [0.25, 0.75], size: [0.5, 0.5] },
    { position: [0.75, 0.75], size: [0.5, 0.5] },
  ],
  4: [
    { position: [0.25, 0.25], size: [0.5, 0.5] },
    { position: [0.75, 0.25], size: [0.5, 0.5] },
    { position: [0.25, 0.75], size: [0.5, 0.5] },
    { position: [0.75, 0.75], size: [0.5, 0.5] },
  ],
};

/** Places one image per tile on stacked video tracks so the render
 * composites them into a grid (first tile is the base layer). */
export function addCollageClips(
  project: Project,
  items: { name: string; path: string }[],
  at: number,
  layout: number,
): Project {
  const tiles = COLLAGE_LAYOUTS[layout] ?? COLLAGE_LAYOUTS[4];
  let next = clone(project);
  items.slice(0, tiles.length).forEach((item, i) => {
    let videoTracks = next.timeline.tracks.filter((t) => t.kind === "Video");
    while (videoTracks.length <= i) {
      next = addTrack(next, "Video");
      videoTracks = next.timeline.tracks.filter((t) => t.kind === "Video");
    }
    const track = videoTracks[i];
    track.clips.push({
      id: nextClipId(next),
      name: item.name,
      start: at,
      duration: 90,
      source_in: 0,
      reversed: false,
      speed_milli: 1000,
      freeze_frame: null,
      media_path: item.path,
      composite: {
        opacity: 1,
        transform: {
          position: tiles[i].position,
          size: tiles[i].size,
          scale: 1,
          rotation_deg: 0,
        },
      },
    });
    track.clips.sort((a, b) => a.start - b.start);
  });
  return next;
}

export function addMediaClips(
  project: Project,
  items: { kind: "audio" | "image" | "video"; name: string; path: string }[],
  at: number,
): Project {
  let next = project;
  let cursor = at;
  for (const item of items) {
    next = addMediaClip(next, item.kind, item.name, item.path, cursor);
    cursor += 90;
  }
  return next;
}

/** Appends a text clip at the playhead. */
export function addTextClip(project: Project, at: number, content: string): Project {
  let next = addTrack(project, "Text");
  const track = [...next.timeline.tracks].reverse().find((t) => t.kind === "Text")!;
  track.clips.push({
    id: nextClipId(next),
    name: content.slice(0, 24) || "Text",
    start: at,
    duration: 90,
    source_in: 0,
    reversed: false,
    speed_milli: 1000,
    freeze_frame: null,
    rich_text: { content },
  });
  return next;
}

/** Deletes timeline-frame ranges on a track by splitting + ripple delete. */
export function removeRanges(
  project: Project,
  trackId: number,
  ranges: { startFrame: number; endFrame: number }[],
): Project {
  let next = project;
  const sorted = [...ranges].sort((a, b) => b.startFrame - a.startFrame);
  for (const range of sorted) {
    const track = next.timeline.tracks.find((t) => t.id === trackId);
    if (!track) break;
    // Clip containing the range start (or starting exactly at it).
    let clip = track.clips.find(
      (c) => range.startFrame >= c.start && range.startFrame < c.start + c.duration,
    );
    if (!clip) continue;
    if (range.startFrame > clip.start) {
      const split = splitClip(next, trackId, clip.id, range.startFrame);
      if (!split) continue;
      next = split;
      const t2 = next.timeline.tracks.find((t) => t.id === trackId)!;
      clip = t2.clips.find((c) => c.start === range.startFrame) ?? clip;
    }
    const clipEnd = clip.start + clip.duration;
    if (range.endFrame < clipEnd) {
      const split = splitClip(next, trackId, clip.id, range.endFrame);
      if (!split) continue;
      next = split;
    }
    const removed = rippleDeleteClip(next, trackId, clip.id);
    if (removed) next = removed;
  }
  return next;
}

/** Wraps a clip into a compound (nested) clip holding its own sub-timeline. */
export function createNestedClip(
  project: Project,
  trackId: number,
  clipId: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [, clip] = found;
  if (clip.nested_timeline_id) return null;
  const id = `nested_${nextClipId(next)}_${Math.floor(clip.start)}`;
  const inner: Clip = {
    ...(JSON.parse(JSON.stringify(clip)) as Clip),
    id: nextClipId(next),
    start: 0,
  };
  next.nested_timelines = {
    ...(next.nested_timelines ?? {}),
    [id]: {
      fps: { ...next.timeline.fps },
      tracks: [{ id: 1, kind: found[0].kind, name: clip.name, locked: false, clips: [inner] }],
    },
  };
  clip.nested_timeline_id = id;
  delete clip.media_path;
  clip.name = `${clip.name} (nested)`;
  return next;
}

/** Expands a compound clip back into its inner clips on the same track. */
export function flattenNestedClip(
  project: Project,
  trackId: number,
  clipId: number,
): Project | null {
  const next = clone(project);
  const found = findClip(next, trackId, clipId);
  if (!found) return null;
  const [track, clip] = found;
  const timeline = clip.nested_timeline_id ? next.nested_timelines?.[clip.nested_timeline_id] : undefined;
  if (!timeline) return null;
  const expanded: Clip[] = [];
  for (const innerTrack of timeline.tracks) {
    if (innerTrack.kind !== track.kind) continue;
    for (const inner of innerTrack.clips) {
      expanded.push({
        ...(JSON.parse(JSON.stringify(inner)) as Clip),
        id: nextClipId(next),
        start: clip.start + inner.start,
      });
    }
  }
  if (expanded.length === 0) return null;
  track.clips = [...track.clips.filter((c) => c.id !== clipId), ...expanded].sort(
    (a, b) => a.start - b.start,
  );
  const rest = { ...(next.nested_timelines ?? {}) };
  delete rest[clip.nested_timeline_id!];
  next.nested_timelines = rest;
  return next;
}

/**
 * Export-path flattening: recursively replaces compound clips with their
 * inner clips (offset to the wrapper's start, fresh ids), so renderers that
 * don't understand nesting still produce the inner content. Volume of the
 * wrapper multiplies through, mirroring the Android exporter.
 */
export function expandNestedClips(project: Project): Project {
  const next = clone(project);
  const source = project.nested_timelines ?? {};
  let maxId = 0;
  const collectIds = (p: Project, d: number) => {
    for (const t of p.timeline.tracks) for (const c of t.clips) maxId = Math.max(maxId, c.id);
    if (d <= 0) return;
    for (const tl of Object.values(p.nested_timelines ?? {})) {
      for (const t of tl.tracks) for (const c of t.clips) maxId = Math.max(maxId, c.id);
    }
  };
  collectIds(next, 1);
  const freshId = () => ++maxId;
  const expand = (clips: Clip[], depth: number): Clip[] =>
    clips.flatMap((clip) => {
      const tl =
        depth < 4 && clip.nested_timeline_id ? source[clip.nested_timeline_id] : undefined;
      if (!tl) return [clip];
      const inner = tl.tracks.flatMap((t) => t.clips);
      const shifted = inner.map((c) => ({
        ...JSON.parse(JSON.stringify(c)),
        id: freshId(),
        start: clip.start + c.start,
        volume: (c.volume ?? 1) * (clip.volume ?? 1),
      }));
      return expand(shifted, depth + 1);
    });
  for (const track of next.timeline.tracks) {
    track.clips = expand(track.clips, 0).sort((a, b) => a.start - b.start);
  }
  next.nested_timelines = {};
  return next;
}

/**
 * Export preparation: expands nested clips, then maps the editor's
 * top-level clip fields (brightness/volume/ducking/...) onto the core
 * schema (color_grade wheels+hsl+white balance, audio_strip, stabilization)
 * so the Rust renderer actually applies them. Mapped editor-only keys are
 * removed from the prepared copy.
 */
export function prepareForRender(project: Project): Project {
  const next = expandNestedClips(project);
  const rec = next as unknown as Record<string, unknown>;

  // Markers live on the timeline in the core schema.
  const topMarkers = (rec.markers ?? []) as Marker[];
  (next.timeline as unknown as Record<string, unknown>).markers = topMarkers.map((mk) => ({
    frame: mk.frame,
    label: mk.label,
    color: null,
  }));
  delete rec.markers;

  for (const track of next.timeline.tracks) {
    for (const clip of track.clips) {
      const c = clip as unknown as Record<string, unknown>;
      const num = (v: unknown): number | undefined =>
        typeof v === "number" && Number.isFinite(v) ? v : undefined;

      // ---- color_grade mapping ----
      const grade = ((clip.color_grade ?? {}) as Record<string, unknown>) ?? {};
      const wheels = ((grade.wheels ?? {}) as Record<string, unknown>) ?? {};
      const liftArr = Array.isArray(wheels.lift) ? [...(wheels.lift as number[])] : [0, 0, 0, 0];
      const gammaArr = Array.isArray(wheels.gamma) ? [...(wheels.gamma as number[])] : [1, 1, 1, 1];
      const gainArr = Array.isArray(wheels.gain) ? [...(wheels.gain as number[])] : [1, 1, 1, 1];
      let wheelsTouched = false;
      const brightness = num(clip.brightness);
      const lift = num(clip.lift);
      if (brightness !== undefined || lift !== undefined) {
        const add = (brightness ?? 0) + (lift ?? 0) * 0.22;
        for (let i = 0; i < 4; i++) liftArr[i] = (liftArr[i] ?? 0) + add;
        wheelsTouched = true;
      }
      const gammaWheel = num(clip.gammaWheel);
      const gammaTop = num(clip.gamma);
      const gammaVal = gammaWheel ?? gammaTop;
      if (gammaVal !== undefined) {
        const g = Math.max(0.05, 1 + gammaVal * 0.5);
        for (let i = 0; i < 4; i++) gammaArr[i] = g;
        wheelsTouched = true;
      }
      const contrast = num(clip.contrast);
      const gainWheel = num(clip.gainWheel) ?? num(clip.gain_wheel);
      if (contrast !== undefined || gainWheel !== undefined) {
        const base = contrast ?? gainArr[0] ?? 1;
        const v = base * (1 + (gainWheel ?? 0) * 0.25);
        for (let i = 0; i < 4; i++) gainArr[i] = v;
        wheelsTouched = true;
      }
      if (wheelsTouched) grade.wheels = { lift: liftArr, gamma: gammaArr, gain: gainArr };

      const saturation = num(clip.saturation);
      const vibrance = num(clip.vibrance);
      if (saturation !== undefined || vibrance !== undefined) {
        const hsl = ((grade.hsl ?? {}) as Record<string, unknown>) ?? {};
        let s = typeof hsl.saturation === "number" ? hsl.saturation : 0;
        if (saturation !== undefined) s = saturation - 1;
        if (vibrance !== undefined) s += vibrance * 0.5;
        grade.hsl = { ...hsl, saturation: s };
      }

      const temperature = num(clip.temperature);
      if (temperature !== undefined) {
        const wb = ((grade.white_balance ?? {}) as Record<string, unknown>) ?? {};
        grade.white_balance = {
          ...wb,
          temperature_k: Math.min(12000, Math.max(1000, Math.round(6500 + temperature * 2000))),
        };
      }

      const toneCurve = num(clip.tone_curve);
      if (toneCurve !== undefined) {
        const curves = ((grade.curves ?? {}) as Record<string, unknown>) ?? {};
        const exponent = 1 - Math.min(1, Math.max(-1, toneCurve)) * 0.6;
        const points: [number, number][] = [];
        for (let i = 0; i <= 8; i++) {
          const x = i / 8;
          points.push([x, Math.pow(x, exponent)]);
        }
        grade.curves = { ...curves, luma: points };
      }
      if (Object.keys(grade).length > 0) clip.color_grade = grade as Clip["color_grade"];

      // ---- audio_strip mapping ----
      const strip = ((clip.audio_strip ?? {}) as Record<string, unknown>) ?? {};
      let stripTouched = false;
      const volume = num(clip.volume);
      if (volume !== undefined) {
        const existing = typeof strip.gain_db === "number" ? strip.gain_db : 0;
        strip.gain_db = volume <= 0 ? -60 : existing + Math.round(20 * Math.log10(volume) * 100) / 100;
        stripTouched = true;
      }
      const fadeIn = num(clip.fade_in_frames);
      const fadeOut = num(clip.fade_out_frames);
      // Fade curve shape: editor string -> core int (0=linear, 1=equal-power,
      // 2=smooth), matching Android's shapeFade(). The Rust renderer maps it
      // to the ffmpeg afade `curve=` option (tri/qsin/desi).
      const fadeCurveValue =
        clip.fade_curve === "equal" ? 1 : clip.fade_curve === "smooth" ? 2 : clip.fade_curve === "linear" ? 0 : undefined;
      if (fadeIn !== undefined || fadeOut !== undefined || fadeCurveValue !== undefined) {
        const fades = ((strip.fades ?? {}) as Record<string, unknown>) ?? {};
        strip.fades = {
          fade_in: fadeIn ?? (typeof fades.fade_in === "number" ? fades.fade_in : 0),
          fade_out: fadeOut ?? (typeof fades.fade_out === "number" ? fades.fade_out : 0),
          fade_curve:
            fadeCurveValue ??
            (typeof fades.fade_curve === "number" && Number.isFinite(fades.fade_curve as number)
              ? (fades.fade_curve as number)
              : 0),
        };
        stripTouched = true;
      }
      if (clip.ducking !== undefined) {
        const depth = num(clip.duck_depth) ?? 0.35;
        strip.ducking = {
          enabled: clip.ducking === true,
          duck_db: Math.round(20 * Math.log10(Math.max(0.001, depth)) * 10) / 10,
          attack_ms: 20,
          release_ms: 250,
        };
        stripTouched = true;
      }
      if (strip.normalize_loudness !== undefined) {
        strip.loudness = strip.normalize_loudness === false ? null : "StreamingMinus14Lufs";
        delete strip.normalize_loudness;
        stripTouched = true;
      }
      if (stripTouched) clip.audio_strip = strip as Clip["audio_strip"];

      // ---- stabilization / rotation / text ----
      if (clip.stabilize !== undefined) {
        clip.stabilization = {
          mode: clip.stabilize === true ? "Balanced" : "Disabled",
          smoothing: 30,
          shakiness: 5,
          accuracy: 8,
          crop: "NoClipping",
          max_zoom_pct: 10,
        } as Clip["stabilization"];
      }
      const rotation = num(clip.rotation);
      if (rotation !== undefined) {
        const composite = ((clip.composite ?? {}) as Record<string, unknown>) ?? {};
        const transform = ((composite.transform ?? {}) as Record<string, unknown>) ?? {};
        clip.composite = { ...composite, transform: { ...transform, rotation_deg: rotation } } as Clip["composite"];
      }
      if (typeof clip.text === "string" && clip.text && !clip.rich_text) {
        clip.rich_text = { content: clip.text } as Clip["rich_text"];
      }

      // Editor-only keys are consumed by the mapping above (fade_curve is
      // consumed into audio_strip.fades.fade_curve).
      for (const key of [
        "brightness", "vibrance", "temperature", "lift", "gammaWheel", "gamma",
        "gainWheel", "gain_wheel", "tone_curve", "volume", "fade_in_frames",
        "fade_out_frames", "fade_curve", "ducking", "duck_depth", "stabilize",
      ]) {
        delete c[key];
      }
    }
  }
  return next;
}

/** First playable media path inside a (possibly nested) clip, for preview. */
export function nestedFirstMediaPath(project: Project, clip: Clip, depth = 0): string | undefined {
  if (depth > 4) return undefined;
  if (typeof clip.media_path === "string" && clip.media_path) return clip.media_path;
  const timeline = clip.nested_timeline_id ? project.nested_timelines?.[clip.nested_timeline_id] : undefined;
  if (!timeline) return undefined;
  for (const track of timeline.tracks) {
    for (const inner of track.clips) {
      const found = nestedFirstMediaPath(project, inner, depth + 1);
      if (found) return found;
    }
  }
  return undefined;
}

/** Local undo/redo stack over project snapshots. */
export class EditHistory {
  private past: Project[] = [];
  private future: Project[] = [];

  push(previous: Project): void {
    this.past.push(previous);
    this.future = [];
    if (this.past.length > 50) this.past.shift();
  }

  undo(current: Project): Project | null {
    const previous = this.past.pop();
    if (!previous) return null;
    this.future.push(current);
    return previous;
  }

  redo(current: Project): Project | null {
    const next = this.future.pop();
    if (!next) return null;
    this.past.push(current);
    return next;
  }

  canUndo(): boolean {
    return this.past.length > 0;
  }

  canRedo(): boolean {
    return this.future.length > 0;
  }
}
