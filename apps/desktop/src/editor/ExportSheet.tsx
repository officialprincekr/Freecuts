import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "../icons";
import { exportText } from "../exportFile";
import { toast } from "../toast";
import { expandNestedClips, fpsOf, type Project } from "./model";

const RESOLUTIONS = [480, 720, 1080, 1440, 2160];
const RATES = [24, 25, 30, 50, 60];
const ASPECTS: { id: string; name: string; ratio: number }[] = [
  { id: "9:16", name: "9:16", ratio: 9 / 16 },
  { id: "16:9", name: "16:9", ratio: 16 / 9 },
  { id: "1:1", name: "1:1", ratio: 1 },
  { id: "4:3", name: "4:3", ratio: 4 / 3 },
  { id: "2.35", name: "2.35:1", ratio: 2.35 },
  { id: "4:5", name: "4:5", ratio: 4 / 5 },
];

export function ExportSheet({
  project,
  durationFrames,
  onClose,
  onSaveProject,
  canSave,
  projectPath,
}: {
  project: Project;
  durationFrames: number;
  onClose: () => void;
  onSaveProject: () => void;
  canSave: boolean;
  projectPath: string;
}) {
  const sourceFps = fpsOf(project.timeline);
  const [resolution, setResolution] = useState(Math.min(RESOLUTIONS.length - 1, 2));
  const [rate, setRate] = useState(Math.min(RATES.length - 1, 2));
  const [quality, setQuality] = useState(1); // low, recommended, high
  const [container, setContainer] = useState<"mp4" | "mkv">("mp4");
  const [aspect, setAspect] = useState("16:9");
  const [msg, setMsg] = useState<string | null>(null);
  const initialResult =
    import.meta.env.DEV && new URLSearchParams(window.location.search).get("sheet") === "export-result";
  const [savedKind, setSavedKind] = useState<"job" | "video">("job");
  const [savedPath, setSavedPath] = useState<string | null>(
    initialResult ? "/data/app/exports/Preview project.export-job.json" : null,
  );
  const [sharedText, setSharedText] = useState<string>("");
  const [rendering, setRendering] = useState(false);

  // ---------- Audio codec presets (same as Android) ----------
  const AUDIO_CODECS: { id: string; name: string; mime: string }[] = [
    { id: "AAC", name: "AAC", mime: "audio/mp4a-latm" },
    { id: "MP3", name: "MP3", mime: "audio/mpeg" },
    { id: "FLAC", name: "FLAC", mime: "audio/flac" },
    { id: "OPUS", name: "OPUS", mime: "audio/opus" },
    { id: "VORBIS", name: "VORBIS", mime: "audio/vorbis" },
  ];

  const [audioCodec, setAudioCodec] = useState("AAC");
  const [audioSampleRate, setAudioSampleRate] = useState(44100);
  const [audioChannels, setAudioChannels] = useState(1);
  const [audioBitRate, setAudioBitRate] = useState(128_000);

  interface AudioExportPreset {
    id: string;
    name: string;
    codec: string;
    sampleRate: number;
    channelCount: number;
    bitRate: number;
  }

  const [presets, setPresets] = useState<AudioExportPreset[]>([]);
  const [selectedPresetId, setSelectedPresetId] = useState<string | null>(null);
  const [newPresetName, setNewPresetName] = useState("");
  const [showRenameDialog, setShowRenameDialog] = useState(false);
  const [renameInput, setRenameInput] = useState("");
  const [presetToRenameId, setPresetToRenameId] = useState<string | null>(null);

  const PRESET_STORAGE_KEY = `freecuts_audio_presets_${project.name}`;

  useEffect(() => {
    try {
      const raw = localStorage.getItem(PRESET_STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw) as AudioExportPreset[];
        setPresets(parsed);
        if (!selectedPresetId) {
          const aac = parsed.find((p) => p.codec === "AAC");
          if (aac) {
            setSelectedPresetId(aac.id);
            setAudioCodec(aac.codec);
            setAudioSampleRate(aac.sampleRate);
            setAudioChannels(aac.channelCount);
            setAudioBitRate(aac.bitRate);
          } else if (parsed.length > 0) {
            const first = parsed[0];
            setSelectedPresetId(first.id);
            setAudioCodec(first.codec);
            setAudioSampleRate(first.sampleRate);
            setAudioChannels(first.channelCount);
            setAudioBitRate(first.bitRate);
          }
        }
      }
    } catch {
      // ignore storage errors
    }
  }, [project.name]);

  const savePresets = (list: AudioExportPreset[]) => {
    setPresets(list);
    try {
      localStorage.setItem(PRESET_STORAGE_KEY, JSON.stringify(list));
    } catch {
      // ignore
    }
  };

  const applyPreset = (id: string) => {
    const p = presets.find((x) => x.id === id);
    if (!p) return;
    setSelectedPresetId(id);
    setAudioCodec(p.codec);
    setAudioSampleRate(p.sampleRate);
    setAudioChannels(p.channelCount);
    setAudioBitRate(p.bitRate);
  };

  const saveCurrentAsPreset = (name: string) => {
    const preset: AudioExportPreset = {
      id: crypto.randomUUID(),
      name,
      codec: audioCodec,
      sampleRate: audioSampleRate,
      channelCount: audioChannels,
      bitRate: audioBitRate,
    };
    savePresets([...presets, preset]);
    setSelectedPresetId(preset.id);
  };

  const deletePreset = (id: string) => {
    const next = presets.filter((p) => p.id !== id);
    savePresets(next);
    if (selectedPresetId === id) {
      const aac = next.find((p) => p.codec === "AAC");
      if (aac) {
        setSelectedPresetId(aac.id);
        applyPreset(aac.id);
      } else if (next.length > 0) {
        const first = next[0];
        setSelectedPresetId(first.id);
        applyPreset(first.id);
      } else {
        setSelectedPresetId(null);
      }
    }
  };

  const startRename = (id: string, currentName: string) => {
    setPresetToRenameId(id);
    setRenameInput(currentName);
    setShowRenameDialog(true);
  };

  const confirmRename = () => {
    const id = presetToRenameId;
    if (!id) return;
    savePresets(presets.map((p) => (p.id === id ? { ...p, name: renameInput } : p)));
    setShowRenameDialog(false);
    setPresetToRenameId(null);
    setRenameInput("");
  };

  const height = RESOLUTIONS[resolution];
  const ratio = ASPECTS.find((a) => a.id === aspect)?.ratio ?? 16 / 9;
  const width = Math.round((height * ratio) / 2) * 2;
  const fps = RATES[rate];
  const pixels = width * height;
  const recommendedMbps = Math.max(1, (pixels * fps * 0.1) / 1_000_000);
  const bitrateMbps = recommendedMbps * [0.5, 1, 2][quality];
  const durationSecs = durationFrames / Math.max(1, sourceFps);
  const estimatedMb = (bitrateMbps * durationSecs) / 8;

  const saveJob = async () => {
    const job = {
      schema_version: 1,
      project: project.name,
      project_path: projectPath,
      output_path: `${project.name}.${container}`,
      preset: {
        name: `custom-${height}p${fps}`,
        width,
        height,
        fps: { num: fps, den: 1 },
        codec: "H264",
        bitrate_kbps: Math.round(bitrateMbps * 1000),
        audio: {
          codec: audioCodec,
          sample_rate: audioSampleRate,
          channels: audioChannels,
          bit_rate: audioBitRate,
        },
      },
      encoder: "Software",
      prefer_stream_copy: false,
      watermark: false,
      smart_hdr: false,
    };
    try {
      const path = await exportText(
        `${project.name}.export-job.json`,
        JSON.stringify(job, null, 2),
      );
      setSavedPath(path);
      setSavedKind("job");
      setSharedText(JSON.stringify(job, null, 2));
      setMsg(`Export job saved: ${path}`);
      toast("Export job saved");
    } catch (e) {
      setMsg(`Export failed: ${e instanceof Error ? e.message : String(e)}`);
      toast("Export failed");
    }
  };

  const renderOnDevice = async () => {
    setRendering(true);
    setMsg("Rendering on this device…");
    try {
      const path = await invoke<string>("render_project", {
        projectJson: JSON.stringify(expandNestedClips(project)),
        width,
        height,
        codec: "H264",
        container,
        fps,
        crf: [28, 23, 18][quality],
        audio_codec: audioCodec,
        audio_sample_rate: audioSampleRate,
        audio_channels: audioChannels,
        audio_bit_rate: audioBitRate,
      });
      setSavedPath(path);
      setSavedKind("video");
      setMsg(`Rendered: ${path}`);
      toast("Render finished");
    } catch (e) {
      setMsg(`Render failed: ${e instanceof Error ? e.message : String(e)}`);
      toast("Render failed");
    } finally {
      setRendering(false);
    }
  };

  const slider = (label: string, hint: string, value: number, max: number, onChange: (v: number) => void) => (
    <div style={{ marginBottom: 10 }}>
      <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12 }}>
        <strong>{label}</strong>
        <span className="hint">
          {value}/{max}
        </span>
      </div>
      <input
        type="range"
        min={0}
        max={max}
        value={value}
        style={{ width: "100%" }}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      <div className="hint">{hint}</div>
    </div>
  );

  return (
    <div className="sheet-backdrop" onClick={onClose}>
      <div className="sheet" onClick={(e) => e.stopPropagation()}>
        {savedPath ? (
          <div style={{ textAlign: "center", padding: "6px 0 2px" }}>
            <div
              style={{
                width: 44,
                height: 44,
                borderRadius: 999,
                margin: "0 auto 8px",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                background: "var(--accent)",
                color: "var(--accent-text)",
                fontSize: 22,
                fontWeight: 700,
              }}
              aria-hidden="true"
            >
              ✓
            </div>
            <p style={{ margin: "0 0 8px", fontWeight: 600 }}>
              {savedKind === "video" ? "Video rendered" : "Export job saved"}
            </p>
            <pre className="pre" style={{ textAlign: "left" }}>{savedPath}</pre>
            {savedKind === "video" ? (
              <p className="hint">
                The {container.toUpperCase()} is in app storage - open or share it from the file
                manager.
              </p>
            ) : (
              <p className="hint">
                Render it on a desktop or the CLI: <code>freecuts render &lt;project&gt; &lt;out&gt;</code>
              </p>
            )}
            <div className="row" style={{ justifyContent: "center", marginTop: 8 }}>
              <button
                className="btn"
                onClick={() => {
                  navigator.clipboard
                    ?.writeText(savedPath)
                    .then(() => toast("Path copied"))
                    .catch(() => toast("Copy failed"));
                }}
              >
                <Icon name="duplicate" size={14} /> Copy path
              </button>
              {typeof navigator.share === "function" && savedKind === "job" && (
                <button
                  className="btn"
                  onClick={() => {
                    void (async () => {
                      try {
                        const file = new File([sharedText], `${project.name}.export-job.json`, {
                          type: "application/json",
                        });
                        const withFile: ShareData = { files: [file], title: project.name };
                        if (navigator.canShare?.(withFile)) {
                          await navigator.share(withFile);
                        } else {
                          await navigator.share({ title: project.name, text: sharedText });
                        }
                        setMsg("Shared");
                      } catch (e) {
                        setMsg(`Share cancelled: ${e instanceof Error ? e.message : String(e)}`);
                      }
                    })();
                  }}
                >
                  <Icon name="share" size={14} /> Share…
                </button>
              )}
              <button className="btn btn-accent" onClick={onClose}>
                <Icon name="check" size={14} /> Done
              </button>
            </div>
            {msg && <p className="hint" style={{ marginTop: 6 }}>{msg}</p>}
          </div>
        ) : (
          <>
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <strong>
            <Icon name="export" size={16} /> Export settings
          </strong>
          <div className="row" style={{ gap: 4 }}>
            {(["mp4", "mkv"] as const).map((c) => (
              <button
                key={c}
                className={`chip${container === c ? " chip-active" : ""}`}
                onClick={() => setContainer(c)}
                aria-pressed={container === c}
              >
                {c.toUpperCase()}
              </button>
            ))}
          </div>
        </div>
        <p className="hint" style={{ margin: "0 0 10px" }}>
          {project.name} · {durationSecs.toFixed(1)}s · {project.timeline.tracks.length} tracks ·{" "}
          {sourceFps.toFixed(2)} fps source
        </p>

          <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center", marginBottom: 10 }}>
            <span className="hint">Preset:</span>
            {[
              { name: "YouTube 1080p", res: 2, aspect: "16:9" },
              { name: "Shorts / Reels", res: 2, aspect: "9:16" },
              { name: "Square post", res: 2, aspect: "1:1" },
              { name: "Web 720p", res: 1, aspect: "16:9" },
            ].map((p) => (
              <button
                key={p.name}
                type="button"
                className="chip"
                onClick={() => {
                  setResolution(p.res);
                  setAspect(p.aspect);
                }}
              >
                {p.name}
              </button>
            ))}
          </div>
        {slider(
          "Resolution",
          "Higher resolution creates larger files",
          resolution,
          RESOLUTIONS.length - 1,
          setResolution,
        )}
        <div className="row" style={{ marginTop: -4, marginBottom: 8 }}>
          {ASPECTS.map((a) => (
            <button
              key={a.id}
              className={`chip${aspect === a.id ? " chip-active" : ""}`}
              aria-pressed={aspect === a.id}
              onClick={() => setAspect(a.id)}
            >
              {a.name}
            </button>
          ))}
          <span className="hint">
            {width}×{height}
          </span>
        </div>

        {slider("Frame rate", "Matches the source when possible", rate, RATES.length - 1, setRate)}
        <div className="hint" style={{ marginTop: -8, marginBottom: 8 }}>
          {fps} fps
        </div>

        {slider("Code rate", `Low · Recommended (${recommendedMbps.toFixed(1)} Mbps) · High`, quality, 2, setQuality)}
        <div className="hint" style={{ marginTop: -8, marginBottom: 8 }}>
          {bitrateMbps.toFixed(1)} Mbps
        </div>

        {/* ---------- Audio preset selection ---------- */}
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <strong>
            <Icon name="audio" size={16} /> Audio preset
          </strong>
        </div>
        <div style={{ marginBottom: 8 }}>
          {[
            { id: "default", name: "Default (AAC)", codec: "AAC", sampleRate: 44100, channels: 1, bitRate: 128_000 },
            ...presets,
          ].map((p) => {
            const isSelected =
              (selectedPresetId === null && p.id === "default") || selectedPresetId === p.id;
            return (
              <button
                key={p.id}
                className={`chip${isSelected ? " chip-active" : ""}`}
                onClick={() => {
                  if (p.id === "default") {
                    setAudioCodec("AAC");
                    setAudioSampleRate(44100);
                    setAudioChannels(1);
                    setAudioBitRate(128_000);
                    setSelectedPresetId(null);
                  } else {
                    applyPreset(p.id);
                  }
                }}
                aria-pressed={isSelected}
                style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}
              >
                <span>{p.name}</span>
                {p.id !== "default" && (
                  <div className="row" style={{ gap: 2 }}>
                    <button
                      className="chip"
                      onClick={(e) => {
                        e.stopPropagation();
                        startRename(p.id, p.name);
                      }}
                      style={{ fontSize: 10, padding: "2px 6px" }}
                    >
                      ✎
                    </button>
                    <button
                      className="chip"
                      onClick={(e) => {
                        e.stopPropagation();
                        deletePreset(p.id);
                      }}
                      style={{ fontSize: 10, padding: "2px 6px", color: "var(--accent-red)" }}
                    >
                      🗑
                    </button>
                  </div>
                )}
              </button>
            );
          })}
        </div>

        <div className="row" style={{ gap: 8, marginBottom: 8 }}>
          <input
            className="input"
            value={newPresetName}
            onChange={(e) => setNewPresetName(e.target.value)}
            placeholder="Preset name"
          />
          <button
            className="btn"
            onClick={() => {
              if (newPresetName.trim()) {
                saveCurrentAsPreset(newPresetName.trim());
                setNewPresetName("");
              }
            }}
            disabled={!newPresetName.trim()}
          >
            Save
          </button>
        </div>

        {/* ---------- Manual overrides ---------- */}
        <label className="row" style={{ fontSize: 12, margin: "6px 0", opacity: 0.7 }}>
          Audio codec
        </label>
        <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
          {AUDIO_CODECS.map((c) => {
            const isSelected = audioCodec === c.id;
            return (
              <button
                key={c.id}
                className={`chip${isSelected ? " chip-active" : ""}`}
                onClick={() => setAudioCodec(c.id)}
                aria-pressed={isSelected}
              >
                {c.name}
              </button>
            );
          })}
        </div>

        <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
          {[44100, 48000, 96000].map((sr) => {
            const isSelected = audioSampleRate === sr;
            return (
              <button
                key={sr}
                className={`chip${isSelected ? " chip-active" : ""}`}
                onClick={() => setAudioSampleRate(sr)}
                aria-pressed={isSelected}
              >
                {sr} Hz
              </button>
            );
          })}
        </div>

        <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
          {[1, 2].map((ch) => {
            const isSelected = audioChannels === ch;
            return (
              <button
                key={ch}
                className={`chip${isSelected ? " chip-active" : ""}`}
                onClick={() => setAudioChannels(ch)}
                aria-pressed={isSelected}
              >
                {ch}
              </button>
            );
          })}
        </div>

        <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
          {[64_000, 128_000, 256_000, 320_000].map((br) => {
            const isSelected = audioBitRate === br;
            return (
              <button
                key={br}
                className={`chip${isSelected ? " chip-active" : ""}`}
                onClick={() => setAudioBitRate(br)}
                aria-pressed={isSelected}
              >
                {br / 1000}k
              </button>
            );
          })}
        </div>

        <label className="row" style={{ fontSize: 12, margin: "6px 0", opacity: 0.7 }}>
          Video codec: H.264 · Audio: {audioCodec}
        </label>

        <p className="hint" style={{ textAlign: "center", margin: "12px 0" }}>
          Estimated file size: ~{estimatedMb.toFixed(1)} MB
        </p>

        {msg && <p className="hint" style={{ color: "var(--ok-text)" }}>{msg}</p>}

        <p className="hint" style={{ margin: "4px 0" }}>
          Desktop fallback: <code>freecuts render "{project.name}.fctsproj" "{project.name}.mp4"</code>
          {" "}after saving the project.
        </p>
        {savedPath && (
          <div className="row" style={{ justifyContent: "center", marginBottom: 8 }}>
            <button
              className="btn"
              onClick={() => {
                navigator.clipboard
                  ?.writeText(savedPath)
                  .then(() => toast("Path copied"))
                  .catch(() => toast("Copy failed"));
              }}
            >
              Copy path
            </button>
          </div>
        )}

        <div className="row sheet-footer" style={{ justifyContent: "space-between" }}>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <div className="row" style={{ gap: 8 }}>
            <button className="btn" disabled={!canSave} onClick={onSaveProject}>
              <Icon name="save" size={14} /> Save project
            </button>
            <button className="btn" title="Save the JSON job for the CLI/desktop renderer" onClick={() => void saveJob()}>
              <Icon name="export" size={14} /> Save job…
            </button>
            <button className="btn btn-accent" disabled={rendering} onClick={() => void renderOnDevice()}>
              {rendering ? (
                "Rendering…"
              ) : (
                <>
                  <Icon name="play" size={14} /> Render video
                </>
              )}
            </button>
          </div>
        </div>
          </>
        )}
        {showRenameDialog && presetToRenameId != null && (
          <div className="sheet-backdrop" onClick={() => setShowRenameDialog(false)}>
            <div className="sheet" onClick={(e) => e.stopPropagation()}>
              <div style={{ fontWeight: 600, marginBottom: 10 }}>Rename preset</div>
              <input
                className="input"
                value={renameInput}
                onChange={(e) => setRenameInput(e.target.value)}
                placeholder="New name"
                autoFocus
              />
              <div className="row" style={{ justifyContent: "flex-end", gap: 8, marginTop: 10 }}>
                <button className="btn" onClick={() => setShowRenameDialog(false)}>
                  Cancel
                </button>
                <button
                  className="btn btn-accent"
                  onClick={() => {
                    confirmRename();
                  }}
                >
                  Save
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
