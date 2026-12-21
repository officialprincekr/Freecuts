import { useState } from "react";

const PRESETS = [
  { id: "tiktok", label: "TikTok 9:16", w: 1080, h: 1920, fps: 30, codec: "H264", mbps: 12 },
  { id: "reels", label: "Reels 9:16", w: 1080, h: 1920, fps: 30, codec: "H264", mbps: 12 },
  { id: "shorts", label: "Shorts 9:16", w: 1080, h: 1920, fps: 60, codec: "H264", mbps: 16 },
  { id: "uhd4k60", label: "4K60 HEVC", w: 3840, h: 2160, fps: 60, codec: "Hevc", mbps: 45 },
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

const HW = ["Software", "Nvenc", "Qsv", "VideoToolbox", "Amf"];

export function ExportDialog({
  projectName,
  onClose,
}: {
  projectName: string;
  onClose: () => void;
}) {
  const [preset, setPreset] = useState("uhd4k60");
  const [width, setWidth] = useState(3840);
  const [height, setHeight] = useState(2160);
  const [fps, setFps] = useState(60);
  const [codec, setCodec] = useState("Hevc");
  const [bitrateMbps, setBitrateMbps] = useState(45);
  const [encoder, setEncoder] = useState("Software");
  const [streamCopy, setStreamCopy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  const applyPreset = (id: string) => {
    const p = PRESETS.find((x) => x.id === id);
    if (!p) return;
    setPreset(id);
    setWidth(p.w);
    setHeight(p.h);
    setFps(p.fps);
    setCodec(p.codec);
    setBitrateMbps(p.mbps);
  };

  const saveSpec = () => {
    const job = {
      schema_version: 1,
      project: projectName,
      output_path: `${projectName}.mp4`,
      preset: {
        name: preset,
        width,
        height,
        fps: { num: fps, den: 1 },
        codec,
        bitrate_kbps: bitrateMbps * 1000,
      },
      encoder,
      prefer_stream_copy: streamCopy,
      watermark: false,
    };
    const url = URL.createObjectURL(
      new Blob([JSON.stringify(job, null, 2)], { type: "application/json" }),
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = `${projectName}.export-job.json`;
    a.click();
    URL.revokeObjectURL(url);
    setMsg("Saved export job spec (no watermark, no 4K cap).");
  };

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(0,0,0,0.7)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: 16,
        zIndex: 50,
      }}
    >
      <div
        className="panel"
        style={{ width: "100%", maxWidth: 460, margin: 0, padding: 16 }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 10 }}>
          <strong>Export (No Watermark · No 4K Cap)</strong>
          <button type="button" onClick={onClose} className="btn btn-ghost">
            Close
          </button>
        </div>
        <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginBottom: 10 }}>
          {PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => applyPreset(p.id)}
              className={`chip${preset === p.id ? " chip-active" : ""}`}
              aria-pressed={preset === p.id}
            >
              {p.label}
            </button>
          ))}
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8, marginBottom: 10, fontSize: 12 }}>
          <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            Codec
            <select value={codec} onChange={(e) => setCodec(e.target.value)} className="input">
              {CODECS.map((c) => (
                <option key={c} value={c}>{c}</option>
              ))}
            </select>
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            HW Encoder
            <select value={encoder} onChange={(e) => setEncoder(e.target.value)} className="input">
              {HW.map((h) => (
                <option key={h} value={h}>{h}</option>
              ))}
            </select>
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            Width
            <input type="number" value={width} onChange={(e) => setWidth(Number(e.target.value))} className="input" />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            Height
            <input type="number" value={height} onChange={(e) => setHeight(Number(e.target.value))} className="input" />
          </label>
        </div>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, marginBottom: 8 }}>
          Bitrate: {bitrateMbps} Mbps · {fps} fps
          <input type="range" min={1} max={100} value={bitrateMbps} onChange={(e) => setBitrateMbps(Number(e.target.value))} />
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, marginBottom: 10 }}>
          <input type="checkbox" checked={streamCopy} onChange={(e) => setStreamCopy(e.target.checked)} />
          Prefer lossless -c copy when eligible
        </label>
        {msg && <div style={{ fontSize: 12, color: "var(--ok-text)", marginBottom: 8 }}>{msg}</div>}
        <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
          <button type="button" onClick={onClose} className="btn">
            Cancel
          </button>
          <button type="button" onClick={saveSpec} className="btn btn-accent">
            Save Export Job
          </button>
        </div>
      </div>
    </div>
  );
}
