import type { Rational } from "./types";

/** Display-only float value of an exact rational. */
export function rationalToNumber(r: Rational): number {
  if (r.den === 0) return 0;
  return r.num / r.den;
}

/** Seconds for a frame position (display only; identity stays integer). */
export function framesToSeconds(frames: number, fps: Rational): number {
  return (frames * fps.den) / fps.num;
}

/** Nearest integer frame for a timestamp. */
export function secondsToFrames(seconds: number, fps: Rational): number {
  return Math.round((seconds * fps.num) / fps.den);
}

function pad(n: number, width = 2): string {
  return Math.abs(n).toString().padStart(width, "0");
}

/** Non-drop timecode HH:MM:SS:FF at an exact rational rate. */
export function formatTimecode(frames: number, fps: Rational): string {
  const rate = Math.max(1, Math.round(rationalToNumber(fps)));
  const sign = frames < 0 ? "-" : "";
  const f = Math.abs(frames);
  const ff = f % rate;
  const secs = Math.floor(f / rate);
  const ss = secs % 60;
  const mm = Math.floor(secs / 60) % 60;
  const hh = Math.floor(secs / 3600);
  return `${sign}${pad(hh)}:${pad(mm)}:${pad(ss)}:${pad(ff)}`;
}
