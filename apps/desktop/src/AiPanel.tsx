import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { exportText } from "./exportFile";

interface AnimState {
  opacity: number;
  scale: number;
  offset: [number, number];
  visible_chars: number | null;
  rotation_deg: number;
}

const PREVIEW_TEXT = "FreeCuts";
const PREVIEW_FRAMES = 60;

export function AiPanel() {
  const [catalog, setCatalog] = useState<Record<string, string[]>>({});
  const [srt, setSrt] = useState("1\n00:00:01,000 --> 00:00:02,000\nHello world\n");
  const [cues, setCues] = useState("");
  const [format, setFormat] = useState("vtt");
  const [exported, setExported] = useState("");
  const [fillers, setFillers] = useState("");
  const [packDir, setPackDir] = useState("");
  const [packs, setPacks] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [preview, setPreview] = useState<{ name: string; states: AnimState[] } | null>(null);
  const [previewFrame, setPreviewFrame] = useState(0);
  const rafRef = useRef(0);

  const startPreview = async (name: string) => {
    const states: AnimState[] = [];
    for (let frame = 0; frame <= PREVIEW_FRAMES; frame += 2) {
      const json = await invoke<string>("sample_text_animation", {
        name,
        frame,
        duration: PREVIEW_FRAMES,
        charCount: PREVIEW_TEXT.length,
      });
      states.push(JSON.parse(json) as AnimState);
    }
    setPreview({ name, states });
  };

  // Loop the sampled animation in real time.
  useEffect(() => {
    if (!preview) return;
    const started = performance.now();
    const loop = (now: number) => {
      const t = ((now - started) % 2200) / 2200;
      setPreviewFrame(Math.min(preview.states.length - 1, Math.floor(t * preview.states.length)));
      rafRef.current = requestAnimationFrame(loop);
    };
    rafRef.current = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(rafRef.current);
  }, [preview]);

  useEffect(() => {
    invoke<string>("ai_catalog")
      .then((json) => setCatalog(JSON.parse(json) as Record<string, string[]>))
      .catch((e) => setError(String(e)));
  }, []);

  const run = async (label: string, fn: () => Promise<void>) => {
    setBusy(label);
    try {
      await fn();
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className="panel">
      <h2 className="panel-title">AI tools</h2>
      {error && <pre className="error">{error}</pre>}

      <h3 className="section-title">Captions (SRT/VTT)</h3>
      <textarea
        className="textarea"
        rows={4}
        aria-label="Caption text"
        value={srt}
        onChange={(e) => setSrt(e.target.value)}
      />
      <div className="row" style={{ margin: "6px 0" }}>
        <button
          className="btn"
          disabled={busy === "import"}
          onClick={() =>
            void run("import", async () => {
              setCues(await invoke<string>("caption_import", { text: srt, fpsNum: 30, fpsDen: 1 }));
            })
          }
        >
          {busy === "import" ? "Importing…" : "Import"}
        </button>
        <select
          className="select"
          aria-label="Caption export format"
          value={format}
          onChange={(e) => setFormat(e.target.value)}
        >
          <option value="srt">srt</option>
          <option value="vtt">vtt</option>
          <option value="ass">ass</option>
        </select>
        <button
          className="btn"
          disabled={!cues || busy === "fillers"}
          onClick={() =>
            void run("fillers", async () => {
              const json = await invoke<string>("find_filler_cuts", { cuesJson: cues });
              const cuts = JSON.parse(json) as { start: number; end: number }[];
              setFillers(
                cuts.length === 0
                  ? "No filler words found."
                  : `${cuts.length} filler cut(s): ` +
                    cuts.map((c) => `[${c.start}-${c.end}]`).join(", "),
              );
            })
          }
        >
          {busy === "fillers" ? "Scanning…" : "Fillers"}
        </button>
        <button
          className="btn btn-accent"
          disabled={!cues || busy === "export"}
          onClick={() =>
            void run("export", async () => {
              const text = await invoke<string>("caption_export", {
                cuesJson: cues,
                format,
                fpsNum: 30,
                fpsDen: 1,
              });
              const path = await exportText(`captions.${format}`, text);
              setExported(`${text}\n\n--- saved: ${path}`);
            })
          }
        >
          {busy === "export" ? "Exporting…" : "Export"}
        </button>
      </div>
      {fillers && <p className="hint">{fillers}</p>}
      {cues && <pre className="pre">{cues}</pre>}
      {exported && <pre className="pre">{exported}</pre>}

      <h3 className="section-title">Catalog</h3>
      {Object.entries(catalog).map(([group, names]) => (
        <div key={group} style={{ margin: "4px 0" }}>
          <span className="catalog-group">
            <strong>{group.replaceAll("_", " ")}</strong>
            {group !== "text_animations" && `: ${names.join(", ")}`}
          </span>
          {group === "text_animations" && (
            <div className="row" style={{ gap: 4, marginTop: 4 }}>
              {names.map((name) => (
                <button
                  key={name}
                  className={`chip${preview?.name === name ? " chip-active" : ""}`}
                  aria-pressed={preview?.name === name}
                  onClick={() => void startPreview(name)}
                >
                  {name}
                </button>
              ))}
            </div>
          )}
        </div>
      ))}

      {preview && (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            height: 96,
            marginTop: 6,
            borderRadius: 8,
            border: "1px solid var(--border)",
            background: "var(--bg)",
            overflow: "hidden",
          }}
        >
          {(() => {
            const state = preview.states[previewFrame];
            const text =
              state.visible_chars === null
                ? PREVIEW_TEXT
                : PREVIEW_TEXT.slice(0, state.visible_chars);
            return (
              <span
                style={{
                  display: "inline-block",
                  fontSize: 28,
                  fontWeight: 600,
                  color: "var(--accent)",
                  opacity: state.opacity,
                  transform: `translate(${state.offset[0]}px, ${state.offset[1]}px) scale(${state.scale}) rotate(${state.rotation_deg}deg)`,
                }}
              >
                {text || " "}
              </span>
            );
          })()}
        </div>
      )}

      <h3 className="section-title">Preset packs</h3>
      <div className="row">
        <input
          className="input grow"
          value={packDir}
          placeholder="/path/to/presets"
          aria-label="Preset pack directory"
          onChange={(e) => setPackDir(e.target.value)}
        />
        <button
          className="btn"
          disabled={busy === "packs"}
          onClick={() =>
            void run("packs", async () => {
              setPacks(await invoke<string>("load_preset_packs", { dir: packDir }));
            })
          }
        >
          {busy === "packs" ? "Loading…" : "Load"}
        </button>
      </div>
      {packs && <pre className="pre">{packs}</pre>}
    </section>
  );
}
