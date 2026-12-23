import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { exportText } from "../exportFile";
import { toast } from "../toast";
import { fpsOf, type Project } from "./model";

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
  const [format, setFormat] = useState<"video" | "gif">("video");
  const [container, setContainer] = useState<"mp4" | "mkv">("mp4");
  const [aspect, setAspect] = useState("16:9");
  const [smartHdr, setSmartHdr] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const initialResult =
    import.meta.env.DEV && new URLSearchParams(window.location.search).get("sheet") === "export-result";
  const [savedKind, setSavedKind] = useState<"job" | "video">("job");
  const [savedPath, setSavedPath] = useState<string | null>(
    initialResult ? "/data/app/exports/Preview project.export-job.json" : null,
  );
  const [sharedText, setSharedText] = useState<string>("");
  const [rendering, setRendering] = useState(false);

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
      output_path: `${project.name}.${format === "gif" ? "gif" : "mp4"}`,
      preset: {
        name: `custom-${height}p${fps}`,
        width,
        height,
        fps: { num: fps, den: 1 },
        codec: format === "gif" ? "Gif" : "H264",
        bitrate_kbps: Math.round(bitrateMbps * 1000),
      },
      encoder: "Software",
      prefer_stream_copy: false,
      watermark: false,
      smart_hdr: smartHdr,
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
        projectJson: JSON.stringify(project),
        width,
        height,
        codec: "H264",
        container,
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
                Copy path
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
                  Share…
                </button>
              )}
              <button className="btn btn-accent" onClick={onClose}>
                Done
              </button>
            </div>
            {msg && <p className="hint" style={{ marginTop: 6 }}>{msg}</p>}
          </div>
        ) : (
          <>
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <strong>Export settings</strong>
          <div className="row" style={{ gap: 4 }}>
            {(["video", "gif"] as const).map((f) => (
              <button
                key={f}
                className={`chip${format === f ? " chip-active" : ""}`}
                onClick={() => setFormat(f)}
                aria-pressed={format === f}
              >
                {f.toUpperCase()}
              </button>
            ))}
            {format === "video" &&
              (["mp4", "mkv"] as const).map((c) => (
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

        <label className="row" style={{ fontSize: 12, margin: "6px 0" }}>
          <input type="checkbox" checked={smartHdr} onChange={(e) => setSmartHdr(e.target.checked)} />
          Smart HDR (if the device supports it)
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
              Save project
            </button>
            <button className="btn" title="Save the JSON job for the CLI/desktop renderer" onClick={() => void saveJob()}>
              Save job…
            </button>
            <button className="btn btn-accent" disabled={rendering} onClick={() => void renderOnDevice()}>
              {rendering ? "Rendering…" : "Render video"}
            </button>
          </div>
        </div>
          </>
        )}
      </div>
    </div>
  );
}
