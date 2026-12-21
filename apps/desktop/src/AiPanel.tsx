import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { buttonStyle, errorStyle, inputStyle, preStyle } from "./ui";


export function AiPanel() {
  const [catalog, setCatalog] = useState<Record<string, string[]>>({});
  const [srt, setSrt] = useState("1\n00:00:01,000 --> 00:00:02,000\nHello world\n");
  const [cues, setCues] = useState("");
  const [format, setFormat] = useState("vtt");
  const [exported, setExported] = useState("");
  const [packDir, setPackDir] = useState("");
  const [packs, setPacks] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<string>("ai_catalog")
      .then((json) => setCatalog(JSON.parse(json) as Record<string, string[]>))
      .catch((e) => setError(String(e)));
  }, []);

  const run = async (fn: () => Promise<void>) => {
    try {
      await fn();
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <section style={{ marginTop: 16 }}>
      <h2 style={{ fontSize: 14, marginBottom: 8 }}>AI tools</h2>
      {error && (
        <pre style={errorStyle}>{error}</pre>
      )}

      <h3 style={{ fontSize: 13, margin: "8px 0 4px" }}>Captions (SRT/VTT)</h3>
      <textarea style={inputStyle} rows={4} value={srt} onChange={(e) => setSrt(e.target.value)} />
      <div style={{ display: "flex", gap: 8, margin: "6px 0" }}>
        <button
          style={buttonStyle}
          onClick={() =>
            void run(async () => {
              setCues(await invoke<string>("caption_import", { text: srt, fpsNum: 30, fpsDen: 1 }));
            })
          }
        >
          Import
        </button>
        <select style={{ ...inputStyle, width: 90 }} value={format} onChange={(e) => setFormat(e.target.value)}>
          <option value="srt">srt</option>
          <option value="vtt">vtt</option>
          <option value="ass">ass</option>
        </select>
        <button
          style={buttonStyle}
          disabled={!cues}
          onClick={() =>
            void run(async () => {
              setExported(
                await invoke<string>("caption_export", { cuesJson: cues, format, fpsNum: 30, fpsDen: 1 }),
              );
            })
          }
        >
          Export
        </button>
      </div>
      {cues && <pre style={preStyle}>{cues}</pre>}
      {exported && <pre style={preStyle}>{exported}</pre>}

      <h3 style={{ fontSize: 13, margin: "12px 0 4px" }}>Catalog</h3>
      {Object.entries(catalog).map(([group, names]) => (
        <p key={group} style={{ margin: "2px 0", fontSize: 13, color: "var(--muted)" }}>
          <strong style={{ color: "var(--text)" }}>{group.replaceAll("_", " ")}</strong>: {names.join(", ")}
        </p>
      ))}

      <h3 style={{ fontSize: 13, margin: "12px 0 4px" }}>Preset packs</h3>
      <div style={{ display: "flex", gap: 8 }}>
        <input
          style={inputStyle}
          value={packDir}
          placeholder="/path/to/presets"
          onChange={(e) => setPackDir(e.target.value)}
        />
        <button
          style={buttonStyle}
          onClick={() =>
            void run(async () => {
              setPacks(await invoke<string>("load_preset_packs", { dir: packDir }));
            })
          }
        >
          Load
        </button>
      </div>
      {packs && <pre style={preStyle}>{packs}</pre>}
    </section>
  );
}
