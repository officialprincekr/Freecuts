import { describe, expect, it } from "vitest";
import { formatTimecode, framesToSeconds, secondsToFrames } from "./time";

const ntsc = { num: 30000, den: 1001 };

describe("time", () => {
  it("roundtrips frames through seconds at 29.97", () => {
    for (const f of [0, 1, 29, 30, 1000, 17999]) {
      expect(secondsToFrames(framesToSeconds(f, ntsc), ntsc)).toBe(f);
    }
  });

  it("formats non-drop timecode", () => {
    expect(formatTimecode(0, ntsc)).toBe("00:00:00:00");
    expect(formatTimecode(29, ntsc)).toBe("00:00:00:29");
    expect(formatTimecode(30, ntsc)).toBe("00:00:01:00");
    expect(formatTimecode(30 * 3661 + 5, ntsc)).toBe("01:01:01:05");
  });
});
