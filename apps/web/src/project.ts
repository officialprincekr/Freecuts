import { strToU8, unzipSync, strFromU8, zipSync } from "fflate";
import { CURRENT_SCHEMA, type Project, type Timeline } from "./types";

/** Parses project.json text, rejecting newer schemas with a clear message. */
export function parseProjectJson(json: string): Project {
  const raw: unknown = JSON.parse(json);
  if (typeof raw !== "object" || raw === null) {
    throw new Error("project.json is not an object");
  }
  const p = raw as Partial<Project>;
  if (typeof p.schema_version !== "number") {
    throw new Error("project has no schema_version");
  }
  if (p.schema_version > CURRENT_SCHEMA) {
    throw new Error(
      `project schema v${p.schema_version} is newer than this build supports (v${CURRENT_SCHEMA})`,
    );
  }
  if (typeof p.name !== "string" || typeof p.timeline !== "object" || p.timeline === null) {
    throw new Error("project is missing name or timeline");
  }
  return { schema_version: p.schema_version, name: p.name, timeline: p.timeline as Timeline };
}

/** Reads a zipped .fctsproj archive (project.json inside). */
export function parseProjectArchive(bytes: Uint8Array): Project {
  const files = unzipSync(bytes);
  const entry = files["project.json"];
  if (!entry) throw new Error("archive has no project.json");
  return parseProjectJson(strFromU8(entry));
}

/** A tiny in-memory demo so the editor is usable before any import. */
export function demoProject(): Project {
  return {
    schema_version: CURRENT_SCHEMA,
    name: "demo",
    timeline: {
      fps: { num: 30000, den: 1001 },
      markers: [{ frame: 45, label: "beat" }],
      tracks: [
        {
          id: 1,
          kind: "Video",
          name: "V1",
          locked: false,
          muted: false,
          hidden: false,
          clips: [
            { id: 3, name: "intro", start: 0, duration: 90, source_in: 0 },
            { id: 5, name: "main", start: 90, duration: 300, source_in: 0 },
          ],
        },
        {
          id: 2,
          kind: "Audio",
          name: "A1",
          locked: false,
          muted: false,
          hidden: false,
          clips: [{ id: 6, name: "music", start: 0, duration: 390, source_in: 0 }],
        },
      ],
    },
  };
}

/** Serializes a project back into a zipped .fctsproj archive. */
export function serializeProject(project: Project): Uint8Array {
  return zipSync({ "project.json": strToU8(JSON.stringify(project, null, 2)) });
}
