import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { exportText } from "./exportFile";
import { Icon } from "./icons";
import { pickTextFile } from "./importMedia";

interface AnimState {
  opacity: number;
  scale: number;
  offset: [number, number];
  visible_chars: number | null;
  rotation_deg: number;
}

const PREVIEW_TEXT = "FreeCuts";
const PREVIEW_FRAMES = 60;

/** One titled card inside the panel. */
function ToolCard({
  icon,
  title,
  hint,
  children,
}: {
  icon: string;
  title: string;
  hint: string;
  children: React.ReactNode;
}) {
  return (
    <div className="tool-card">
      <div className="tool-card-head">
        <span className="tool-card-icon" aria-hidden="true">
          <Icon name={icon} size={18} />
        </span>
        <div>
          <strong>{title}</strong>
          <p className="hint">{hint}</p>
        </div>
      </div>
      {children}
    </div>
  );
}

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

  const animations = catalog["text_animations"] ?? [];

  return (
    <section className="panel">
      <h2 className="panel-title">AI tools</h2>
      {error && <pre className="error">{error}</pre>}

      <ToolCard
        icon="text"
        title="Captions"
        hint="Paste SRT or VTT, import the cues, clean fillers, export the format you need."
      >
        <textarea
          className="textarea"
          rows={4}
          aria-label="Caption text"
          value={srt}
          onChange={(e) => setSrt(e.target.value)}
        />
        <div className="row" style={{ margin: "8px 0" }}>
          <button
            className="btn btn-accent"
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
            onClick={() => {
              void pickTextFile(".srt,.vtt,text/plain").then((picked) => {
                if (picked) setSrt(picked.text);
              });
            }}
          >
            From file…
          </button>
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
            className="btn"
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
      </ToolCard>

      <ToolCard
        icon="sparkles"
        title="Animation preview"
        hint="Tap a text animation to see it loop on the preview stage."
      >
        <div className="row" style={{ gap: 4 }}>
          {animations.map((name) => (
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
        {preview && (
          <div className="anim-stage">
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
      </ToolCard>

      <ToolCard icon="library" title="Catalog" hint="Everything the AI layer can name, by group.">
        {Object.entries(catalog)
          .filter(([group]) => group !== "text_animations")
          .map(([group, names]) => (
            <div key={group} className="catalog-row">
              <span className="catalog-group">
                <strong>{group.replaceAll("_", " ")}</strong>
                <span className="catalog-count">{names.length}</span>
              </span>
              <p className="hint" style={{ margin: "2px 0 6px" }}>
                {names.join(", ")}
              </p>
            </div>
          ))}
      </ToolCard>

      <ToolCard icon="save" title="Preset packs" hint="Load LUTs and color looks from a folder.">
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
      </ToolCard>
    </section>
  );
}
