import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export function AiPanel() {
  const [catalog, setCatalog] = useState<Record<string, string[]>>({});
  const [srt, setSrt] = useState("1\n00:00:01,000 --> 00:00:02,000\nHello world\n");
  const [cues, setCues] = useState("");
  const [format, setFormat] = useState("vtt");
  const [exported, setExported] = useState("");
  const [packDir, setPackDir] = useState("");
  const [packs, setPacks] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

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
          className="btn btn-accent"
          disabled={!cues || busy === "export"}
          onClick={() =>
            void run("export", async () => {
              setExported(
                await invoke<string>("caption_export", {
                  cuesJson: cues,
                  format,
                  fpsNum: 30,
                  fpsDen: 1,
                }),
              );
            })
          }
        >
          {busy === "export" ? "Exporting…" : "Export"}
        </button>
      </div>
      {cues && <pre className="pre">{cues}</pre>}
      {exported && <pre className="pre">{exported}</pre>}

      <h3 className="section-title">Catalog</h3>
      {Object.entries(catalog).map(([group, names]) => (
        <p key={group} className="catalog-group">
          <strong>{group.replaceAll("_", " ")}</strong>: {names.join(", ")}
        </p>
      ))}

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
