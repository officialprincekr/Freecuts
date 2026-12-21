#!/usr/bin/env python3
"""Builds tiny preview thumbnails for LUTs and generates assets/catalog/manifest.json
with SHA-256 hashes, byte sizes, licenses, and lazy-load URLs (zero duplicates).
"""

import glob
import hashlib
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CATALOG = os.path.join(ROOT, "assets", "catalog")
PREVIEWS_DIR = os.path.join(CATALOG, "previews")
LUT_PREVIEWS = os.path.join(PREVIEWS_DIR, "luts")
BASE_IMG = os.path.join(PREVIEWS_DIR, "_base.png")
CDN_BASE = "https://cdn.jsdelivr.net/gh/officialprincekr/freecuts-assets@v1.1/"


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def rel_posix(path: str) -> str:
    return os.path.relpath(path, CATALOG).replace(os.sep, "/")


def generate_lut_previews() -> dict[str, str]:
    os.makedirs(LUT_PREVIEWS, exist_ok=True)
    # Deterministic, copyright-free 160x90 synthetic reference card (sky/skin/foliage/ramps).
    subprocess.run(
        [
            "ffmpeg", "-y", "-loglevel", "error",
            "-f", "lavfi",
            "-i", "testsrc2=size=160x90:rate=1:duration=1",
            "-frames:v", "1",
            BASE_IMG,
        ],
        check=True,
    )
    previews: dict[str, str] = {}
    for cube in sorted(glob.glob(os.path.join(CATALOG, "luts", "*.cube"))):
        lut_id = os.path.splitext(os.path.basename(cube))[0]
        out_jpg = os.path.join(LUT_PREVIEWS, f"{lut_id}.jpg")
        # Escape path for ffmpeg filtergraph on Linux.
        esc = cube.replace("\\", "\\\\").replace(":", "\\:")
        subprocess.run(
            [
                "ffmpeg", "-y", "-loglevel", "error",
                "-i", BASE_IMG,
                "-vf", f"lut3d=file='{esc}'",
                "-q:v", "6",
                "-frames:v", "1",
                out_jpg,
            ],
            check=True,
        )
        previews[lut_id] = rel_posix(out_jpg)
    return previews


def main() -> int:
    if not os.path.isdir(CATALOG):
        print(f"missing catalog dir: {CATALOG}", file=sys.stderr)
        return 1

    lut_previews = generate_lut_previews()
    items = []
    seen_ids: set[str] = set()
    total_asset_bytes = 0
    total_preview_bytes = 0

    for sub in sorted(os.listdir(CATALOG)):
        sub_dir = os.path.join(CATALOG, sub)
        if not os.path.isdir(sub_dir) or sub == "previews":
            continue
        for fname in sorted(os.listdir(sub_dir)):
            if fname in ("README.md", "index.json", "catalog.json", "downloaded.json"):
                continue
            fpath = os.path.join(sub_dir, fname)
            if not os.path.isfile(fpath):
                continue
            stem = os.path.splitext(fname)[0]
            item_id = f"{sub}/{stem}"
            if item_id in seen_ids:
                raise SystemExit(f"duplicate item id: {item_id}")
            seen_ids.add(item_id)

            size_b = os.path.getsize(fpath)
            total_asset_bytes += size_b
            asset_rel = rel_posix(fpath)

            preview_rel = None
            if sub == "luts" and stem in lut_previews:
                preview_rel = lut_previews[stem]
                total_preview_bytes += os.path.getsize(os.path.join(CATALOG, preview_rel))
            elif sub == "stickers-shapes" and fname.endswith(".svg"):
                # SVGs are already tiny self-contained previews.
                preview_rel = asset_rel
                total_preview_bytes += size_b

            lic = (
                "OFL-1.1" if sub == "fonts"
                else "CC0-1.0" if sub == "audio-sfx" and fname.endswith(".wav")
                else "Apache-2.0"
            )
            items.append({
                "id": item_id,
                "category": sub,
                "file": fname,
                "license": lic,
                "size_bytes": size_b,
                "sha256": sha256_file(fpath),
                "asset_path": asset_rel,
                "asset_url": CDN_BASE + asset_rel,
                "preview_path": preview_rel,
                "preview_url": (CDN_BASE + preview_rel) if preview_rel else None,
                # Keep tiny JSON presets bundled; fetch heavy binary packs on demand.
                "bundled_by_default": fname.endswith(".json") or fname.endswith(".svg"),
            })

    manifest = {
        "schema_version": 1,
        "base_url": CDN_BASE,
        "policy": "Offline-first: zero network calls on first run. Previews lazy-load when online; full assets download only on Apply with SHA-256 verification.",
        "total_items": len(items),
        "total_asset_bytes": total_asset_bytes,
        "total_preview_bytes": total_preview_bytes,
        "duplicates": 0,
        "items": items,
    }
    out_path = os.path.join(CATALOG, "manifest.json")
    with open(out_path, "w") as f:
        json.dump(manifest, f, indent=2)

    print(
        f"OK: {len(items)} assets, {len(lut_previews)} LUT previews generated | "
        f"assets={total_asset_bytes/1024/1024:.2f} MB | previews={total_preview_bytes/1024:.1f} KB | "
        f"manifest={os.path.getsize(out_path)/1024:.1f} KB"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
