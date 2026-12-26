// Focused unit tests for the pure editor model operations.
// Run with Node's built-in test runner (type stripping, no extra deps):
//   node --test src/editor/model.test.ts
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  createNestedClip,
  EditHistory,
  prepareForRender,
  expandNestedClips,
  flattenNestedClip,
  addMarker,
  nestedFirstMediaPath,
  removeMarker,
  addKeyframe,
  applyClipTemplate,
  captureClipTemplate,
  closeGap,
  deleteClip,
  duplicateClip,
  removeRanges,
  rippleDeleteClip,
  setBrightness,
  setContrast,
  setDucking,
  setFadeIn,
  setFadeOut,
  setRotation,
  setSaturation,
  setSpeed,
  setSpeedRamp,
  setStabilize,
  setTemperature,
  setVibrance,
  setVolume,
  splitClip,
  totalFrames,
  trimClip,
  type Clip,
  type Project,
} from "./model.ts";

function baseProject(): Project {
  return {
    schema_version: 1,
    name: "Test",
    timeline: {
      fps: { num: 30, den: 1 },
      tracks: [
        {
          id: 1,
          kind: "Video",
          name: "V1",
          locked: false,
          clips: [
            {
              id: 10,
              name: "A",
              start: 0,
              duration: 90,
              source_in: 0,
              reversed: false,
              speed_milli: 1000,
              freeze_frame: null,
              media_path: "/media/a.mp4",
            } as Clip,
            {
              id: 11,
              name: "B",
              start: 90,
              duration: 60,
              source_in: 90,
              reversed: false,
              speed_milli: 1000,
              freeze_frame: null,
              media_path: "/media/b.mp4",
            } as Clip,
          ],
        },
      ],
    },
  };
}

describe("splitClip", () => {
  it("splits duration and source_in at the cut", () => {
    const next = splitClip(baseProject(), 1, 10, 30);
    assert.ok(next);
    const clips = next.timeline.tracks[0].clips;
    const left = clips.find((c) => c.id === 10)!;
    const right = clips.find((c) => c.id !== 10)!;
    assert.equal(left.duration, 30);
    assert.equal(right.start, 30);
    assert.equal(right.duration, 60);
    assert.equal(right.source_in, 30);
    assert.notEqual(right.id, left.id);
  });

  it("returns null at/outside clip edges", () => {
    assert.equal(splitClip(baseProject(), 1, 10, 0), null);
    assert.equal(splitClip(baseProject(), 1, 10, 90), null);
    assert.equal(splitClip(baseProject(), 1, 999, 10), null);
  });
});

describe("speed", () => {
  it("setSpeed 2x halves the timeline duration", () => {
    const next = setSpeed(baseProject(), 1, 10, 2000);
    assert.ok(next);
    const clip = next.timeline.tracks[0].clips[0];
    assert.equal(clip.speed_milli, 2000);
    assert.equal(clip.duration, 45);
  });

  it("setSpeedRamp writes monotonic points and clears with null", () => {
    const next = setSpeedRamp(baseProject(), 1, 10, "Montage");
    assert.ok(next);
    const ramp = next.timeline.tracks[0].clips[0].speed_ramp!;
    assert.ok(ramp.points.length >= 3);
    for (let i = 1; i < ramp.points.length; i++) {
      assert.ok(ramp.points[i].frame > ramp.points[i - 1].frame, "frames increase");
    }
    const cleared = setSpeedRamp(next, 1, 10, null);
    assert.equal(cleared!.timeline.tracks[0].clips[0].speed_ramp, null);
  });
});

describe("adjustments clamp", () => {
  it("volume/fades clamp to valid ranges", () => {
    const p = baseProject();
    assert.equal(setVolume(p, 1, 10, 5)!.timeline.tracks[0].clips[0].volume, 2);
    assert.equal(setVolume(p, 1, 10, -1)!.timeline.tracks[0].clips[0].volume, 0);
    assert.equal(setFadeIn(p, 1, 10, -5)!.timeline.tracks[0].clips[0].fade_in_frames, 0);
    assert.equal(setFadeOut(p, 1, 10, 12)!.timeline.tracks[0].clips[0].fade_out_frames, 12);
  });

  it("brightness/contrast/saturation/rotation normalize", () => {
    const p = baseProject();
    assert.equal(setBrightness(p, 1, 10, 2)!.timeline.tracks[0].clips[0].brightness, 0.5);
    assert.equal(setContrast(p, 1, 10, 0)!.timeline.tracks[0].clips[0].contrast, 0.5);
    assert.equal(setSaturation(p, 1, 10, 9)!.timeline.tracks[0].clips[0].saturation, 2);
    assert.equal(setRotation(p, 1, 10, 450)!.timeline.tracks[0].clips[0].rotation, 90);
    assert.equal(setRotation(p, 1, 10, -90)!.timeline.tracks[0].clips[0].rotation, 270);
  });

  it("vibrance/temperature/stabilize/ducking apply and clamp", () => {
    const p = baseProject();
    assert.equal(setVibrance(p, 1, 10, 2)!.timeline.tracks[0].clips[0].vibrance, 1);
    assert.equal(setTemperature(p, 1, 10, -2)!.timeline.tracks[0].clips[0].temperature, -1);
    assert.equal(setStabilize(p, 1, 10, true)!.timeline.tracks[0].clips[0].stabilize, true);
    const ducked = setDucking(p, 1, 10, true, 0.5)!;
    assert.equal(ducked.timeline.tracks[0].clips[0].ducking, true);
    assert.equal(ducked.timeline.tracks[0].clips[0].duck_depth, 0.5);
    assert.equal(setDucking(p, 1, 10, true, 2)!.timeline.tracks[0].clips[0].duck_depth, 1);
  });
});

describe("trim and gaps", () => {
  it("trimClip shifts start/source_in and keeps >= 1 frame", () => {
    const next = trimClip(baseProject(), 1, 10, 10, -20);
    assert.ok(next);
    const clip = next.timeline.tracks[0].clips[0];
    assert.equal(clip.start, 10);
    assert.equal(clip.source_in, 10);
    assert.equal(clip.duration, 60);
    const min = trimClip(baseProject(), 1, 10, 89, -1000);
    assert.equal(min!.timeline.tracks[0].clips[0].duration, 1);
  });

  it("rippleDeleteClip pulls following clips back", () => {
    const next = rippleDeleteClip(baseProject(), 1, 10);
    assert.ok(next);
    const clips = next.timeline.tracks[0].clips;
    assert.equal(clips.length, 1);
    assert.equal(clips[0].start, 0);
  });

  it("closeGap pulls the next clip to the end of this one", () => {
    const p = baseProject();
    p.timeline.tracks[0].clips[1].start = 200;
    const next = closeGap(p, 1, 10);
    assert.ok(next);
    assert.equal(next.timeline.tracks[0].clips[1].start, 90);
  });

  it("deleteClip/duplicates behave and totalFrames tracks the end", () => {
    const p = baseProject();
    assert.equal(totalFrames(p), 150);
    const dup = duplicateClip(p, 1, 10)!;
    const copy = dup.timeline.tracks[0].clips.find((c) => c.start === 90 && c.id !== 10 && c.id !== 11);
    assert.ok(copy);
    assert.equal(deleteClip(p, 1, 999), null);
  });
});

describe("removeRanges (silence removal)", () => {
  it("deletes a middle range and closes the gap", () => {
    const next = removeRanges(baseProject(), 1, [{ startFrame: 30, endFrame: 60 }]);
    const clips = next.timeline.tracks[0].clips;
    const total = clips.reduce((s, c) => s + c.duration, 0);
    assert.equal(total, 150 - 30);
    const sorted = [...clips].sort((a, b) => a.start - b.start);
    for (let i = 1; i < sorted.length; i++) {
      assert.ok(sorted[i].start >= sorted[i - 1].start + sorted[i - 1].duration - 0);
    }
  });

  it("removing a whole clip range equals ripple delete", () => {
    const next = removeRanges(baseProject(), 1, [{ startFrame: 0, endFrame: 90 }]);
    assert.equal(next.timeline.tracks[0].clips.length, 1);
    assert.equal(next.timeline.tracks[0].clips[0].start, 0);
  });
});

describe("markers", () => {
  it("add/replace/remove markers sorted by frame", () => {
    const p = baseProject();
    const withTwo = addMarker(addMarker(p, 60, "B"), 30, "A");
    assert.deepEqual((withTwo.markers ?? []).map((m) => m.frame), [30, 60]);
    const replaced = addMarker(withTwo, 30, "A2");
    assert.equal(replaced.markers?.length, 2);
    assert.equal(replaced.markers?.[0].label, "A2");
    const removed = removeMarker(replaced, 30);
    assert.deepEqual((removed.markers ?? []).map((m) => m.frame), [60]);
  });
});

describe("keyframes and templates", () => {
  it("addKeyframe replaces same-frame keys and keeps order", () => {
    const p = baseProject();
    const a = addKeyframe(p, 1, 10, "opacity", 10, 0.5)!;
    const b = addKeyframe(a, 1, 10, "opacity", 10, 0.9)!;
    const keys = (b.timeline.tracks[0].clips[0].animations as any).opacity.keys;
    assert.equal(keys.length, 1);
    assert.equal(keys[0].value, 0.9);
  });

  it("template capture/apply round-trips style fields", () => {
    let p = baseProject();
    p = setBrightness(p, 1, 10, 0.2)!;
    p = setVolume(p, 1, 10, 0.5)!;
    p = setStabilize(p, 1, 10, true)!;
    const clip = p.timeline.tracks[0].clips[0];
    const tpl = captureClipTemplate(clip, "Warm");
    assert.equal(tpl.brightness, 0.2);
    assert.equal(tpl.volume, 0.5);
    assert.equal(tpl.stabilize, true);
    const applied = applyClipTemplate(baseProject(), 1, 11, tpl)!;
    const target = applied.timeline.tracks[0].clips.find((c) => c.id === 11)!;
    assert.equal(target.brightness, 0.2);
    assert.equal(target.volume, 0.5);
    assert.equal(target.stabilize, true);
  });
});

describe("nested (compound) clips", () => {
  it("createNestedClip wraps the clip into a sub-timeline", () => {
    const next = createNestedClip(baseProject(), 1, 10)!;
    const clip = next.timeline.tracks[0].clips.find((c) => c.id === 10)!;
    assert.ok(clip.nested_timeline_id);
    assert.equal(clip.media_path, undefined);
    const inner = next.nested_timelines![clip.nested_timeline_id!];
    assert.equal(inner.tracks.length, 1);
    assert.equal(inner.tracks[0].clips.length, 1);
    assert.equal(inner.tracks[0].clips[0].start, 0);
    assert.equal(inner.tracks[0].clips[0].media_path, "/media/a.mp4");
    // Double-nesting is rejected.
    assert.equal(createNestedClip(next, 1, 10), null);
  });

  it("nestedFirstMediaPath resolves media through nesting", () => {
    const next = createNestedClip(baseProject(), 1, 10)!;
    const clip = next.timeline.tracks[0].clips.find((c) => c.id === 10)!;
    assert.equal(nestedFirstMediaPath(next, clip), "/media/a.mp4");
  });

  it("flattenNestedClip expands back to a playable clip", () => {
    const nested = createNestedClip(baseProject(), 1, 10)!;
    const flat = flattenNestedClip(nested, 1, 10)!;
    const clips = flat.timeline.tracks[0].clips;
    assert.equal(clips.length, 2); // inner clip replaces the nested wrapper
    const restored = clips.find((c) => c.media_path === "/media/a.mp4");
    assert.ok(restored);
    assert.equal(restored!.start, 0);
    assert.equal(flat.nested_timelines?.[Object.keys(nested.nested_timelines ?? {})[0]] ?? undefined, undefined);
  });
});

describe("expandNestedClips (export flattening)", () => {
  it("replaces a nested clip with its inner clips at the wrapper offset", () => {
    const nested = createNestedClip(baseProject(), 1, 10)!;
    const expanded = expandNestedClips(nested);
    const clips = expanded.timeline.tracks[0].clips;
    const inner = clips.find((c) => c.media_path === "/media/a.mp4")!;
    assert.ok(inner);
    assert.equal(inner.start, 0); // wrapper was at frame 0
    assert.notEqual(inner.id, 10);
    assert.equal(clips.some((c) => c.nested_timeline_id), false);
    assert.deepEqual(expanded.nested_timelines, {});
  });

  it("offsets inner clips by a moved wrapper and merges volume", () => {
    let p = createNestedClip(baseProject(), 1, 11)!; // B at frame 90
    p = setVolume(p, 1, 11, 0.5)!;
    const expanded = expandNestedClips(p);
    const inner = expanded.timeline.tracks[0].clips.find((c) => c.media_path === "/media/b.mp4")!;
    assert.equal(inner.start, 90);
    assert.equal(inner.volume, 0.5);
  });

  it("expands recursively nested clips and keeps ids unique", () => {
    const p = createNestedClip(baseProject(), 1, 10)!;
    // Manually nest the inner clip inside its own timeline (recursive case):
    const outer = p.timeline.tracks[0].clips.find((c) => c.id === 10)!;
    const tlId = outer.nested_timeline_id!;
    const innerTl = p.nested_timelines![tlId];
    const innerClip = innerTl.tracks[0].clips[0];
    const deeper: Clip = { ...innerClip, media_path: undefined, nested_timeline_id: "nested_deep" };
    p.nested_timelines![tlId] = {
      fps: innerTl.fps,
      tracks: [{ ...innerTl.tracks[0], clips: [deeper] }],
    };
    p.nested_timelines!["nested_deep"] = {
      fps: innerTl.fps,
      tracks: [{ ...innerTl.tracks[0], clips: [{ ...innerClip, id: 999 }] }],
    };
    const expanded = expandNestedClips(p);
    const ids = expanded.timeline.tracks[0].clips.map((c) => c.id);
    assert.equal(new Set(ids).size, ids.length);
    assert.ok(expanded.timeline.tracks[0].clips.some((c) => c.media_path === "/media/a.mp4"));
  });

  it("leaves plain projects untouched", () => {
    const expanded = expandNestedClips(baseProject());
    assert.deepEqual(expanded.timeline.tracks[0].clips.map((c) => c.id), [10, 11]);
  });
});

describe("prepareForRender (core schema mapping)", () => {
  it("maps brightness/volume/ducking/stabilize onto core fields", () => {
    let p = baseProject();
    p = setBrightness(p, 1, 10, 0.2)!;
    p = setVolume(p, 1, 10, 0.5)!;
    p = setStabilize(p, 1, 10, true)!;
    p = setDucking(p, 1, 10, true, 0.5)!;
    const out = prepareForRender(p);
    const clip = out.timeline.tracks[0].clips[0] as any;
    assert.equal(clip.color_grade.wheels.lift[0], 0.2);
    assert.ok(Math.abs(clip.audio_strip.gain_db - -6.02) < 0.05, `gain_db=${clip.audio_strip.gain_db}`);
    assert.equal(clip.audio_strip.ducking.enabled, true);
    assert.ok(Math.abs(clip.audio_strip.ducking.duck_db - -6.0) < 0.15);
    assert.equal(clip.stabilization.mode, "Balanced");
    // Editor-only keys consumed:
    assert.equal(clip.brightness, undefined);
    assert.equal(clip.volume, undefined);
    assert.equal(clip.stabilize, undefined);
  });

  it("moves markers into timeline.markers with color field", () => {
    const p = addMarker(baseProject(), 42, "Intro");
    const out = prepareForRender(p);
    const markers = (out.timeline as any).markers;
    assert.deepEqual(markers, [{ frame: 42, label: "Intro", color: null }]);
    assert.equal((out as any).markers, undefined);
  });

  it("maps saturation/vibrance/temperature/tone curve", () => {
    let p = baseProject();
    p = setSaturation(p, 1, 10, 1.5)!;
    p = setVibrance(p, 1, 10, 0.4)!;
    p = setTemperature(p, 1, 10, 0.5)!;
    p = { ...p, timeline: { ...p.timeline, tracks: p.timeline.tracks.map((t) => ({ ...t, clips: t.clips.map((c) => (c.id === 10 ? { ...c, tone_curve: 0.5 } : c)) })) } };
    const out = prepareForRender(p);
    const clip = out.timeline.tracks[0].clips[0] as any;
    assert.ok(Math.abs(clip.color_grade.hsl.saturation - 0.7) < 1e-9);
    assert.equal(clip.color_grade.white_balance.temperature_k, 7500);
    assert.equal(clip.color_grade.curves.luma.length, 9);
  });

  it("maps fade curve shape to audio_strip.fades.fade_curve", () => {
    const withCurve = (shape: string) => {
      const base = baseProject();
      return {
        ...base,
        timeline: {
          ...base.timeline,
          tracks: base.timeline.tracks.map((t) => ({
            ...t,
            clips: t.clips.map((c) => (c.id === 10 ? { ...c, fade_in_frames: 24, fade_curve: shape } : c)),
          })),
        },
      };
    };
    const equal = prepareForRender(withCurve("equal")).timeline.tracks[0].clips[0] as any;
    assert.equal(equal.audio_strip.fades.fade_curve, 1);
    assert.equal(equal.audio_strip.fades.fade_in, 24);
    assert.equal(equal.fade_curve, undefined);
    const smooth = prepareForRender(withCurve("smooth")).timeline.tracks[0].clips[0] as any;
    assert.equal(smooth.audio_strip.fades.fade_curve, 2);
    const linear = prepareForRender(withCurve("linear")).timeline.tracks[0].clips[0] as any;
    assert.equal(linear.audio_strip.fades.fade_curve, 0);
  });
});

describe("EditHistory", () => {
  it("undo/redo round-trips and caps at 50", () => {
    const h = new EditHistory();
    const p0 = baseProject();
    h.push(p0);
    const p1 = p0;
    const back = h.undo(p1);
    assert.equal(back, p0);
    assert.equal(h.canUndo(), false);
    const fwd = h.redo(back!);
    assert.equal(fwd, p1);

    const h2 = new EditHistory();
    for (let i = 0; i < 60; i++) h2.push(baseProject());
    assert.equal(h2.canUndo(), true);
    let count = 0;
    let cur: Project | null = baseProject();
    while (cur) {
      cur = h2.undo(baseProject());
      if (cur) count++;
    }
    assert.equal(count, 50);
  });
});
