import { describe, expect, it } from "vitest";
import { zipSync, strToU8 } from "fflate";
import { demoProject, parseProjectArchive, parseProjectJson, serializeProject } from "./project";

describe("project import", () => {
  it("parses a valid project", () => {
    const p = demoProject();
    const back = parseProjectJson(JSON.stringify(p));
    expect(back.name).toBe("demo");
    expect(back.timeline.tracks).toHaveLength(2);
  });

  it("rejects a newer schema with a clear message", () => {
    const p = { ...demoProject(), schema_version: 99 };
    expect(() => parseProjectJson(JSON.stringify(p))).toThrow(/newer/);
  });

  it("rejects an archive without project.json", () => {
    const zip = zipSync({ "other.txt": strToU8("hi") });
    expect(() => parseProjectArchive(zip)).toThrow(/project.json/);
  });

  it("roundtrips through save", () => {
    const p = demoProject();
    expect(parseProjectArchive(serializeProject(p))).toEqual(p);
  });

  it("reads a zipped .fctsproj", () => {
    const p = demoProject();
    const zip = zipSync({ "project.json": strToU8(JSON.stringify(p)) });
    expect(parseProjectArchive(zip).name).toBe("demo");
  });
});
