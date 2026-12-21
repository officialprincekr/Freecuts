import { useMemo, useState } from "react";
import { useEditor } from "../store";

interface ExportPresetDef {
  id: string;
  label: string;
  width: number;
  height: number;
  fpsNum: number;
  fpsDen: number;
  codec: string;
  bitrateKbps: number;
}

const PRESETS: ExportPresetDef[] = [
  { id: "tiktok", label: "TikTok 9:16", width: 1080, height: 1920, fpsNum: 30, fpsDen: 1, codec: "H264", bitrateKbps: 12000 },
  { id: "reels", label: "Reels 9:16", width: 1080, height: 1920, fpsNum: 30, fpsDen: 1, codec: "H264", bitrateKbps: 12000 },
  { id: "shorts", label: "Shorts 9:16", width: 1080, height: 1920, fpsNum: 60, fpsDen: 1, codec: "H264", bitrateKbps: 16000 },
  { id: "uhd4k60", label: "4K60 HEVC", width: 3840, height: 2160, fpsNum: 60, fpsDen: 1, codec: "Hevc", bitrateKbps: 45000 },
  { id: "hd1080p", label: "1080p30 H.264", width: 1920, height: 1080, fpsNum: 30, fpsDen: 1, codec: "H264", bitrateKbps: 10000 },
];

const CODECS = [
  "H264",
  "Hevc",
  "Av1Svt",
  "Vp9",
  "ProRes",
  "DnxHr",
  "ImagePng",
  "ImageExr",
  "ImageTiff",
  "WavStems",
  "FlacStems",
];

const FPS_OPTIONS = [
  { label: "23.976", num: 24000, den: 1001 },
  { label: "24", num: 24, den: 1 },
  { label: "29.97", num: 30000, den: 1001 },
  { label: "30", num: 30, den: 1 },
  { label: "50", num: 50, den: 1 },
  { label: "60", num: 60, den: 1 },
];

const HW_ENCODERS = ["Software", "Nvenc", "Qsv", "VideoToolbox", "Amf"];

export function ExportDialog({ onClose }: { onClose: () => void }) {
  const { project, duration } = useEditor();
  const totalFrames = duration();

  const [presetId, setPresetId] = useState("uhd4k60");
  const [width, setWidth] = useState(3840);
  const [height, setHeight] = useState(2160);
  const [fpsIdx, setFpsIdx] = useState(5);
  const [codec, setCodec] = useState("Hevc");
  const [bitrateMbps, setBitrateMbps] = useState(45);
  const [encoder, setEncoder] = useState("Software");
  const [subtitleMode, setSubtitleMode] = useState<"None" | "BurnIn" | "Sidecar">("None");
  const [streamCopy, setStreamCopy] = useState(false);
  const [rangeStart, setRangeStart] = useState(0);
  const [rangeEnd, setRangeEnd] = useState(totalFrames);
  const [message, setMessage] = useState<string | null>(null);

  const applyPreset = (id: string) => {
    const p = PRESETS.find((x) => x.id === id);
    if (!p) return;
    setPresetId(id);
    setWidth(p.width);
    setHeight(p.height);
    setCodec(p.codec);
    setBitrateMbps(Math.round(p.bitrateKbps / 1000));
    const idx = FPS_OPTIONS.findIndex((f) => f.num === p.fpsNum && f.den === p.fpsDen);
    if (idx >= 0) setFpsIdx(idx);
  };

  const estSizeMb = useMemo(() => {
    const fps = FPS_OPTIONS[fpsIdx] ?? { label: "30", num: 30, den: 1 };
    const frames = Math.max(0, rangeEnd - rangeStart);
    const secs = (frames * fps.den) / fps.num;
    return ((bitrateMbps * secs) / 8).toFixed(1);
  }, [fpsIdx, rangeStart, rangeEnd, bitrateMbps]);

  const exportSpec = () => {
    if (rangeEnd <= rangeStart && totalFrames > 0) {
      setMessage("Error: End frame must be after start frame.");
      return;
    }
    const fps = FPS_OPTIONS[fpsIdx] ?? { label: "30", num: 30, den: 1 };
    const job = {
      schema_version: 1,
      project: project.name,
      output_path: `${project.name}.mp4`,
      preset: {
        name: presetId,
        width,
        height,
        fps: { num: fps.num, den: fps.den },
        codec,
        bitrate_kbps: bitrateMbps * 1000,
      },
      encoder,
      range: { start: rangeStart, end: rangeEnd },
      subtitle_mode: subtitleMode,
      prefer_stream_copy: streamCopy,
      watermark: false,
    };
    const blob = new Blob([JSON.stringify(job, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${project.name}.export-job.json`;
    a.click();
    URL.revokeObjectURL(url);
    setMessage("Export job spec saved — run with freecuts CLI / desktop renderer.");
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
      <div className="flex w-full max-w-lg flex-col gap-3 rounded-lg border border-zinc-700 bg-zinc-900 p-4 text-sm text-zinc-200 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="text-base font-semibold">Export (No Watermark · No 4K Cap)</h2>
          <button type="button" onClick={onClose} className="text-xs text-zinc-400 hover:text-white">
            Close
          </button>
        </div>

        <div className="flex flex-wrap gap-1">
          {PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => applyPreset(p.id)}
              className={`rounded px-2 py-1 text-xs ${
                presetId === p.id ? "bg-cyan-600 text-white" : "border border-zinc-700 bg-zinc-800"
              }`}
            >
              {p.label}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-2 gap-2 text-xs">
          <label className="flex flex-col gap-1">
            Codec
            <select
              value={codec}
              onChange={(e) => setCodec(e.target.value)}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            >
              {CODECS.map((c) => (
                <option key={c} value={c}>{c}</option>
              ))}
            </select>
          </label>
          <label className="flex flex-col gap-1">
            Hardware Encoder (auto fallback)
            <select
              value={encoder}
              onChange={(e) => setEncoder(e.target.value)}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            >
              {HW_ENCODERS.map((h) => (
                <option key={h} value={h}>{h}</option>
              ))}
            </select>
          </label>
          <label className="flex flex-col gap-1">
            Width (px)
            <input
              type="number"
              min={16}
              value={width}
              onChange={(e) => setWidth(Number(e.target.value))}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            />
          </label>
          <label className="flex flex-col gap-1">
            Height (px)
            <input
              type="number"
              min={16}
              value={height}
              onChange={(e) => setHeight(Number(e.target.value))}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            />
          </label>
          <label className="flex flex-col gap-1">
            FPS
            <select
              value={fpsIdx}
              onChange={(e) => setFpsIdx(Number(e.target.value))}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            >
              {FPS_OPTIONS.map((f, i) => (
                <option key={f.label} value={i}>{f.label} fps</option>
              ))}
            </select>
          </label>
          <label className="flex flex-col gap-1">
            Subtitles
            <select
              value={subtitleMode}
              onChange={(e) => setSubtitleMode(e.target.value as "None" | "BurnIn" | "Sidecar")}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            >
              <option value="None">None</option>
              <option value="BurnIn">Burn-in</option>
              <option value="Sidecar">Sidecar (SRT/VTT/ASS)</option>
            </select>
          </label>
          <label className="flex flex-col gap-1">
            Range Start (frame)
            <input
              type="number"
              min={0}
              max={totalFrames}
              value={rangeStart}
              onChange={(e) => setRangeStart(Number(e.target.value))}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            />
          </label>
          <label className="flex flex-col gap-1">
            Range End (frame)
            <input
              type="number"
              min={0}
              max={totalFrames}
              value={rangeEnd}
              onChange={(e) => setRangeEnd(Number(e.target.value))}
              className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1"
            />
          </label>
        </div>

        <label className="flex flex-col gap-1 text-xs">
          Bitrate: <strong>{bitrateMbps} Mbps</strong> (Est. size: ~{estSizeMb} MB)
          <input
            type="range"
            min={1}
            max={100}
            value={bitrateMbps}
            onChange={(e) => setBitrateMbps(Number(e.target.value))}
          />
        </label>

        <label className="flex items-center gap-2 text-xs text-zinc-300">
          <input
            type="checkbox"
            checked={streamCopy}
            onChange={(e) => setStreamCopy(e.target.checked)}
          />
          Prefer lossless stream copy (`-c copy`) when eligible
        </label>

        {message && (
          <div className="rounded border border-zinc-700 bg-zinc-950 px-2 py-1 text-xs text-cyan-300">
            {message}
          </div>
        )}

        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded border border-zinc-700 bg-zinc-800 px-3 py-1 text-xs hover:bg-zinc-700"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={exportSpec}
            className="rounded bg-cyan-600 px-3 py-1 text-xs font-medium text-white hover:bg-cyan-500"
          >
            Save Export Job
          </button>
        </div>
      </div>
    </div>
  );
}
