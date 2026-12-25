// Scene cut detection (no AI): samples the video on a coarse grid and
// flags frames whose pixels differ sharply from the previous sample —
// a histogram-style diff that finds hard cuts in the source footage.

function seekTo(video: HTMLVideoElement, time: number): Promise<void> {
  return new Promise((resolve, reject) => {
    const timer = window.setTimeout(() => reject(new Error("seek timeout")), 10_000);
    const onSeeked = () => {
      window.clearTimeout(timer);
      video.removeEventListener("seeked", onSeeked);
      resolve();
    };
    video.addEventListener("seeked", onSeeked);
    video.currentTime = time;
  });
}

function lumaSamples(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
): Float32Array {
  const data = ctx.getImageData(0, 0, width, height).data;
  const out = new Float32Array(width * height);
  for (let i = 0; i < out.length; i++) {
    const o = i * 4;
    out[i] = (data[o] * 299 + data[o + 1] * 587 + data[o + 2] * 114) / 1000 / 255;
  }
  return out;
}

/**
 * Returns cut points in project frames (at [fps]) inside the media file,
 * sampled every [sampleSec] seconds. Pure frame-difference heuristic.
 */
export async function detectSceneCuts(
  url: string,
  fps: number,
  opts?: { threshold?: number; sampleSec?: number },
): Promise<number[]> {
  const threshold = opts?.threshold ?? 0.16;
  const sampleSec = opts?.sampleSec ?? 0.5;
  const width = 160;
  const height = 90;

  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.preload = "auto";
  video.src = url;
  try {
    await new Promise<void>((resolve, reject) => {
      const timer = window.setTimeout(() => reject(new Error("metadata timeout")), 15_000);
      video.addEventListener(
        "loadedmetadata",
        () => {
          window.clearTimeout(timer);
          resolve();
        },
        { once: true },
      );
      video.addEventListener("error", () => reject(new Error("load failed")), { once: true });
    });
    const duration = video.duration;
    if (!Number.isFinite(duration) || duration <= 0) return [];

    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) return [];

    const cuts: number[] = [];
    let prev: Float32Array | null = null;
    for (let t = sampleSec / 2; t < duration; t += sampleSec) {
      await seekTo(video, t);
      ctx.drawImage(video, 0, 0, width, height);
      const cur = lumaSamples(ctx, width, height);
      if (prev) {
        let sum = 0;
        for (let i = 0; i < cur.length; i++) sum += Math.abs(cur[i] - prev[i]);
        const diff = sum / cur.length;
        if (diff > threshold) cuts.push(Math.round(t * fps));
      }
      prev = cur;
    }
    return cuts;
  } finally {
    video.removeAttribute("src");
    video.load();
  }
}
