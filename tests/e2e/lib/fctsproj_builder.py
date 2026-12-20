#!/usr/bin/env python3
"""Opaque-box .fctsproj, .cube LUT, .srt, and .jsonl fixture builder for E2E tests.

Generates archives strictly conforming to crates/freecuts-core/src/{project,model,generator,keyframe}.rs
(schema_version: 1) plus intentional corrupt/boundary fixtures for Tier 2 tests.
"""

import argparse
import json
from pathlib import Path
import zipfile


def make_clip(
    clip_id: int,
    name: str,
    start: int,
    duration: int,
    source_in: int = 0,
    speed_milli: int = 1000,
    reversed_: bool = False,
    freeze_frame: int | None = None,
    group_id: int | None = None,
    source: str | dict = "Media",
    generator: str | dict | None = None,
    animations: dict | None = None,
    extra: dict | None = None,
) -> dict:
    clip = {
        "id": clip_id,
        "name": name,
        "start": start,
        "duration": duration,
        "source_in": source_in,
        "animations": animations or {},
        "reversed": reversed_,
        "speed_milli": speed_milli,
        "freeze_frame": freeze_frame,
        "group_id": group_id,
        "source": source,
        "generator": generator,
    }
    if extra:
        clip.update(extra)
    return clip


def make_track(
    track_id: int,
    kind: str,
    name: str,
    clips: list[dict] | None = None,
    locked: bool = False,
    muted: bool = False,
    hidden: bool = False,
) -> dict:
    return {
        "id": track_id,
        "kind": kind,
        "name": name,
        "locked": locked,
        "muted": muted,
        "hidden": hidden,
        "clips": clips or [],
    }


def make_timeline(
    fps_num: int = 30,
    fps_den: int = 1,
    tracks: list[dict] | None = None,
    markers: list[dict] | None = None,
    sequences: list[dict] | None = None,
    next_id: int = 100,
) -> dict:
    return {
        "fps": {"num": fps_num, "den": fps_den},
        "tracks": tracks or [],
        "markers": markers or [],
        "sequences": sequences or [],
        "next_id": next_id,
    }


def make_project(name: str, timeline: dict, schema_version: int = 1) -> dict:
    return {
        "schema_version": schema_version,
        "name": name,
        "timeline": timeline,
    }


def write_fctsproj(out_path: Path, project: dict) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(project, indent=2).encode("utf-8")
    with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("project.json", payload)


def build_fixture(preset: str, out_path: Path, **opts) -> None:
    if preset == "p30":
        clip = make_clip(
            2,
            "solid30",
            start=0,
            duration=30,
            generator={"Solid": {"r": 42, "g": 157, "b": 143}},
        )
        tl = make_timeline(30, 1, tracks=[make_track(1, "Video", "V1", [clip])], next_id=10)
        write_fctsproj(out_path, make_project("p30", tl))

    elif preset == "p15":
        clip = make_clip(
            2,
            "bars15",
            start=0,
            duration=15,
            generator="Bars",
        )
        tl = make_timeline(30, 1, tracks=[make_track(1, "Video", "V1", [clip])], next_id=10)
        write_fctsproj(out_path, make_project("p15", tl))

    elif preset == "p90":
        clip = make_clip(
            2,
            "bars90",
            start=0,
            duration=90,
            generator="Bars",
        )
        tl = make_timeline(
            30,
            1,
            tracks=[make_track(1, "Video", "V1", [clip])],
            markers=[
                {"frame": 0, "label": "Intro", "color": None},
                {"frame": 45, "label": "Part2", "color": "#FF9900"},
            ],
            next_id=10,
        )
        write_fctsproj(out_path, make_project("p90", tl))

    elif preset == "multitrack12":
        kinds = ["Video", "Audio", "Text", "Sticker", "Effect"]
        tracks = []
        nid = 1
        for i in range(12):
            tid = nid
            nid += 1
            cid = nid
            nid += 1
            kind = kinds[i % len(kinds)]
            clip = make_clip(
                cid,
                f"c{i+1}",
                start=i * 5,
                duration=5,
                generator={"Solid": {"r": (i * 20) % 255, "g": 120, "b": 200}} if kind == "Video" else None,
            )
            tracks.append(make_track(tid, kind, f"T{i+1}", [clip]))
        tl = make_timeline(30, 1, tracks=tracks, next_id=nid)
        write_fctsproj(out_path, make_project("multitrack12", tl))

    elif preset == "nested_seq":
        inner_tl = make_timeline(
            30,
            1,
            tracks=[
                make_track(
                    11,
                    "Video",
                    "InnerV1",
                    [
                        make_clip(12, "inner_red", 0, 30, generator={"Solid": {"r": 255, "g": 0, "b": 0}}),
                        make_clip(13, "inner_blue", 30, 30, generator={"Solid": {"r": 0, "g": 0, "b": 255}}),
                    ],
                )
            ],
            next_id=20,
        )
        outer_clip = make_clip(2, "compound", 0, 60, source={"Sequence": 10})
        tl = make_timeline(
            30,
            1,
            tracks=[make_track(1, "Video", "V1", [outer_clip])],
            sequences=[{"id": 10, "name": "InnerSeq", "timeline": inner_tl}],
            next_id=30,
        )
        write_fctsproj(out_path, make_project("nested_seq", tl))

    elif preset == "adjustment":
        v1 = make_track(
            1,
            "Video",
            "V1",
            [make_clip(2, "base", 0, 60, generator={"Solid": {"r": 200, "g": 200, "b": 200}})],
        )
        e1 = make_track(
            3,
            "Effect",
            "E1",
            [make_clip(4, "adj_tint", 15, 30)],
        )
        tl = make_timeline(30, 1, tracks=[v1, e1], next_id=10)
        write_fctsproj(out_path, make_project("adjustment", tl))

    elif preset == "freeze_reverse":
        c1 = make_clip(
            2,
            "frozen",
            start=0,
            duration=30,
            freeze_frame=10,
            generator={"Counter": {"start": 0, "step": 1}},
        )
        c2 = make_clip(
            3,
            "rev",
            start=30,
            duration=60,
            reversed_=True,
            generator={"Counter": {"start": 0, "step": 1}},
        )
        tl = make_timeline(30, 1, tracks=[make_track(1, "Video", "V1", [c1, c2])], next_id=10)
        write_fctsproj(out_path, make_project("freeze_reverse", tl))

    elif preset == "speed_counter":
        speed_milli = int(opts.get("speed_milli", 2000))
        duration = int(opts.get("duration", 30))
        c = make_clip(
            2,
            f"spd_{speed_milli}",
            start=0,
            duration=duration,
            speed_milli=speed_milli,
            generator={"Counter": {"start": 0, "step": 1}},
        )
        tl = make_timeline(30, 1, tracks=[make_track(1, "Video", "V1", [c])], next_id=10)
        write_fctsproj(out_path, make_project(f"speed_{speed_milli}", tl))

    elif preset == "keyframes_opacity":
        mode = opts.get("interp", "bezier")
        if mode == "hold":
            keys = [
                {"frame": 0, "value": 0.2, "interp": "Hold"},
                {"frame": 30, "value": 1.0, "interp": "Hold"},
            ]
        elif mode == "ease_in":
            keys = [
                {"frame": 0, "value": 0.0, "interp": {"Bezier": {"x1": 0.42, "y1": 0.0, "x2": 1.0, "y2": 1.0}}},
                {"frame": 60, "value": 1.0, "interp": "Linear"},
            ]
        elif mode == "ease_out":
            keys = [
                {"frame": 0, "value": 0.0, "interp": {"Bezier": {"x1": 0.0, "y1": 0.0, "x2": 0.58, "y2": 1.0}}},
                {"frame": 60, "value": 1.0, "interp": "Linear"},
            ]
        elif mode == "single":
            keys = [{"frame": 30, "value": 0.4, "interp": "Linear"}]
        else:
            keys = [
                {"frame": 0, "value": 0.0, "interp": {"Bezier": {"x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0}}},
                {"frame": 60, "value": 1.0, "interp": "Linear"},
            ]
        v1 = make_track(
            1,
            "Video",
            "V1",
            [make_clip(2, "bg_black", 0, 60, generator={"Solid": {"r": 0, "g": 0, "b": 0}})],
        )
        v2 = make_track(
            3,
            "Video",
            "V2",
            [
                make_clip(
                    4,
                    "fg_white",
                    0,
                    60,
                    generator={"Solid": {"r": 255, "g": 255, "b": 255}},
                    animations={"opacity": {"keys": keys}},
                )
            ],
        )
        tl = make_timeline(30, 1, tracks=[v1, v2], next_id=10)
        write_fctsproj(out_path, make_project("keyframes_opacity", tl))

    elif preset == "multitrack_overlay":
        v1 = make_track(
            1,
            "Video",
            "V1",
            [make_clip(2, "bg_blue", 0, 30, generator={"Solid": {"r": 0, "g": 0, "b": 255}})],
        )
        v2 = make_track(
            3,
            "Video",
            "V2",
            [
                make_clip(
                    4,
                    "fg_red",
                    0,
                    30,
                    generator={"Solid": {"r": 255, "g": 0, "b": 0}},
                    animations={"opacity": {"keys": [{"frame": 0, "value": 0.5, "interp": "Hold"}]}},
                )
            ],
        )
        tl = make_timeline(30, 1, tracks=[v1, v2], next_id=10)
        write_fctsproj(out_path, make_project("multitrack_overlay", tl))

    elif preset == "generators_all":
        clips = [
            make_clip(2, "g_solid", 0, 5, generator={"Solid": {"r": 10, "g": 200, "b": 30}}),
            make_clip(3, "g_grad", 5, 5, generator={"Gradient": {"from": [0, 0, 0], "to": [255, 255, 255], "angle_deg": 90}}),
            make_clip(4, "g_noise", 10, 5, generator={"Noise": {"seed": 42, "strength": 60}}),
            make_clip(5, "g_bars", 15, 5, generator="Bars"),
            make_clip(6, "g_tc", 20, 5, generator="Timecode"),
            make_clip(7, "g_cnt", 25, 5, generator={"Counter": {"start": 10, "step": 1}}),
        ]
        tl = make_timeline(30, 1, tracks=[make_track(1, "Video", "V1", clips)], next_id=20)
        write_fctsproj(out_path, make_project("generators_all", tl))

    elif preset == "empty":
        tl = make_timeline(30, 1, tracks=[], next_id=1)
        write_fctsproj(out_path, make_project("empty", tl))

    elif preset == "corrupt_text":
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text("not a valid freecuts zip archive\n", encoding="utf-8")

    elif preset == "missing_project_json":
        out_path.parent.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
            zf.writestr("other.txt", b"hello")

    elif preset == "future_schema":
        tl = make_timeline(30, 1, tracks=[], next_id=1)
        write_fctsproj(out_path, make_project("future", tl, schema_version=999))

    elif preset == "seq_cycle":
        inner_tl = make_timeline(
            30,
            1,
            tracks=[make_track(11, "Video", "V", [make_clip(12, "c", 0, 10, source={"Sequence": 10})])],
            sequences=[{"id": 10, "name": "loop", "timeline": make_timeline(30, 1)}],
            next_id=20,
        )
        tl = make_timeline(
            30,
            1,
            tracks=[make_track(1, "Video", "V1", [make_clip(2, "root", 0, 10, source={"Sequence": 10})])],
            sequences=[{"id": 10, "name": "loop", "timeline": inner_tl}],
            next_id=30,
        )
        write_fctsproj(out_path, make_project("seq_cycle", tl))

    elif preset == "seq_missing":
        tl = make_timeline(
            30,
            1,
            tracks=[make_track(1, "Video", "V1", [make_clip(2, "orphan", 0, 10, source={"Sequence": 999})])],
            next_id=10,
        )
        write_fctsproj(out_path, make_project("seq_missing", tl))

    elif preset == "zero_dur_clip":
        tl = make_timeline(
            30,
            1,
            tracks=[
                make_track(
                    1,
                    "Video",
                    "V1",
                    [
                        make_clip(2, "zero", 0, 0),
                        make_clip(3, "valid", 10, 10, generator={"Solid": {"r": 100, "g": 100, "b": 100}}),
                    ],
                )
            ],
            next_id=10,
        )
        write_fctsproj(out_path, make_project("zero_dur", tl))

    elif preset == "neg_start_clip":
        tl = make_timeline(
            30,
            1,
            tracks=[make_track(1, "Video", "V1", [make_clip(2, "neg", -1, 10)])],
            next_id=10,
        )
        write_fctsproj(out_path, make_project("neg_start", tl))

    elif preset == "single_track_overlap":
        tl = make_timeline(
            30,
            1,
            tracks=[
                make_track(
                    1,
                    "Video",
                    "V1",
                    [make_clip(2, "a", 0, 20), make_clip(3, "b", 10, 20)],
                )
            ],
            next_id=10,
        )
        write_fctsproj(out_path, make_project("overlap", tl))

    elif preset == "cube_lut":
        out_path.parent.mkdir(parents=True, exist_ok=True)
        # 2x2x2 channel-swap LUT (R->G, G->B, B->R)
        lut = "\n".join(
            [
                "TITLE \"E2E Channel Swap\"",
                "LUT_3D_SIZE 2",
                "0.0 0.0 0.0",
                "0.0 1.0 0.0",
                "0.0 0.0 1.0",
                "0.0 1.0 1.0",
                "1.0 0.0 0.0",
                "1.0 1.0 0.0",
                "1.0 0.0 1.0",
                "1.0 1.0 1.0",
                "",
            ]
        )
        out_path.write_text(lut, encoding="utf-8")

    elif preset == "srt":
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(
            "1\n00:00:00,000 --> 00:00:01,500\nHELLO\n",
            encoding="utf-8",
        )

    elif preset == "torn_journal":
        out_path.parent.mkdir(parents=True, exist_ok=True)
        p1 = make_project("snap1", make_timeline(30, 1))
        p2 = make_project("snap2", make_timeline(30, 1))
        lines = [
            json.dumps(p1),
            json.dumps(p2),
            '{"schema_version":1,"name":"tor',
        ]
        out_path.write_text("\n".join(lines), encoding="utf-8")

    else:
        raise ValueError(f"Unknown preset: {preset}")


def main() -> None:
    parser = argparse.ArgumentParser(description="FreeCuts E2E .fctsproj fixture builder")
    parser.add_argument("preset", help="Preset fixture name")
    parser.add_argument("output", type=Path, help="Output file path")
    parser.add_argument("--speed-milli", type=int, default=2000)
    parser.add_argument("--duration", type=int, default=30)
    parser.add_argument("--interp", default="bezier")
    args = parser.parse_args()
    build_fixture(
        args.preset,
        args.output,
        speed_milli=args.speed_milli,
        duration=args.duration,
        interp=args.interp,
    )


if __name__ == "__main__":
    main()
