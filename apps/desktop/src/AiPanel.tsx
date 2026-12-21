import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

const input =
  "w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1 font-mono text-sm text-zinc-200";
const btn =
  "rounded-md border border-zinc-700 bg-zinc-800 px-3 py-1 text-sm text-zinc-200 hover:bg-zinc-700";
const pre =
  "overflow-auto rounded bg-zinc-900 p-2 font-mono text-xs text-zinc-300 border border-zinc-800";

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
        <pre style={{ color: "#fca5a5", background: "#450a0a", padding: 8, borderRadius: 6 }}>{error}</pre>
      )}

      <h3 style={{ fontSize: 13, margin: "8px 0 4px" }}>Captions (SRT/VTT)</h3>
      <textarea className={input} rows={4} value={srt} onChange={(e) => setSrt(e.target.value)} />
      <div style={{ display: "flex", gap: 8, margin: "6px 0" }}>
        <button
          className={btn}
          onClick={() =>
            void run(async () => {
              setCues(await invoke<string>("caption_import", { text: srt, fpsNum: 30, fpsDen: 1 }));
            })
          }
        >
          Import
        </button>
        <select className={input} style={{ width: 90 }} value={format} onChange={(e) => setFormat(e.target.value)}>
          <option value="srt">srt</option>
          <option value="vtt">vtt</option>
          <option value="ass">ass</option>
        </select>
        <button
          className={btn}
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
      {cues && <pre className={pre}>{cues}</pre>}
      {exported && <pre className={pre}>{exported}</pre>}

      <h3 style={{ fontSize: 13, margin: "12px 0 4px" }}>Catalog</h3>
      {Object.entries(catalog).map(([group, names]) => (
        <p key={group} style={{ margin: "2px 0", fontSize: 13, color: "#a1a1aa" }}>
          <strong style={{ color: "#e4e4e7" }}>{group.replaceAll("_", " ")}</strong>: {names.join(", ")}
        </p>
      ))}

      <h3 style={{ fontSize: 13, margin: "12px 0 4px" }}>Preset packs</h3>
      <div style={{ display: "flex", gap: 8 }}>
        <input
          className={input}
          value={packDir}
          placeholder="/path/to/presets"
          onChange={(e) => setPackDir(e.target.value)}
        />
        <button
          className={btn}
          onClick={() =>
            void run(async () => {
              setPacks(await invoke<string>("load_preset_packs", { dir: packDir }));
            })
          }
        >
          Load
        </button>
      </div>
      {packs && <pre className={pre}>{packs}</pre>}
    </section>
  );
}
