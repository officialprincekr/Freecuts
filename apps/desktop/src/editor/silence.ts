// Silence detection for a clip's audio: decodes the media with WebAudio,
// scans short RMS windows, and returns silent ranges in files frames
// (seconds * fps, relative to the start of the media file).

export interface SilenceRange {
  startFrame: number;
  endFrame: number;
}

export async function detectSilence(
  url: string,
  fps: number,
  opts?: { threshold?: number; minSilenceMs?: number; windowMs?: number },
): Promise<SilenceRange[]> {
  const threshold = opts?.threshold ?? 0.015;
  const minSilenceMs = opts?.minSilenceMs ?? 300;
  const windowMs = opts?.windowMs ?? 50;

  const res = await fetch(url);
  const buf = await res.arrayBuffer();
  const ctx = new AudioContext();
  try {
    const audio = await ctx.decodeAudioData(buf);
    const sr = audio.sampleRate;
    const frames = Math.ceil(audio.duration * fps);
    if (frames <= 0) return [];

    // Mono mixdown.
    const mono = new Float32Array(Math.ceil(audio.duration * sr));
    for (let ch = 0; ch < audio.numberOfChannels; ch++) {
      const data = audio.getChannelData(ch);
      for (let i = 0; i < Math.min(data.length, mono.length); i++) mono[i] += data[i];
    }
    if (audio.numberOfChannels > 1) {
      for (let i = 0; i < mono.length; i++) mono[i] /= audio.numberOfChannels;
    }

    const winSamples = Math.max(64, Math.round((windowMs / 1000) * sr));
    const windows = Math.ceil(mono.length / winSamples);
    const silent: boolean[] = new Array(windows).fill(false);
    for (let w = 0; w < windows; w++) {
      let sum = 0;
      const start = w * winSamples;
      const end = Math.min(mono.length, start + winSamples);
      for (let i = start; i < end; i++) sum += mono[i] * mono[i];
      const rms = Math.sqrt(sum / Math.max(1, end - start));
      silent[w] = rms < threshold;
    }

    const minWindows = Math.max(1, Math.round(minSilenceMs / windowMs));
    const padSec = 0.08;
    const ranges: SilenceRange[] = [];
    let w = 0;
    while (w < windows) {
      if (!silent[w]) {
        w++;
        continue;
      }
      let end = w;
      while (end < windows && silent[end]) end++;
      if (end - w >= minWindows) {
        const startSec = Math.max(0, (w * winSamples) / sr + padSec);
        const endSec = Math.min(audio.duration, (end * winSamples) / sr - padSec);
        const startFrame = Math.round(startSec * fps);
        const endFrame = Math.round(endSec * fps);
        if (endFrame > startFrame) ranges.push({ startFrame, endFrame });
      }
      w = end;
    }
    return ranges;
  } finally {
    void ctx.close().catch(() => {});
  }
}
