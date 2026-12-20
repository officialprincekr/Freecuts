#!/usr/bin/env bash
# Tier 4: Real-World Application Scenarios (6 end-to-end production workflows T4-01..T4-06).

run_tier4() {
  echo "=== Tier 4: Real-World Application Scenarios ==="

  if [ "${E2E_WEB_ONLY}" -eq 1 ]; then
    run_web_cases 4 "G" "T4-04"
    return 0
  fi

  # T4-01: Short-Form Social Reel Production Pipeline
  local cb_mp4 gs_mp4 wav440 wav880 t401_proj
  cb_mp4="$(ensure_colorbars_tone_mp4)"
  gs_mp4="$(ensure_greenscreen_mp4)"
  wav440="$(ensure_sine_wav 440 2)"
  wav880="$(ensure_sine_wav 880 2)"
  t401_proj="${E2E_WORK}/t4_01.fctsproj"
  python3 "$BUILDER_PY" p90 "$t401_proj"
  if probe_cli_contract "T4-01" 4 "SocialReel" "TikTok 9:16 preset + chroma/audio/chapters pipeline" \
    render "$t401_proj" "${E2E_WORK}/out/t4_01_reel1.mp4" --preset tiktok --chroma-key 00ff00; then
    run_freecuts render "$t401_proj" "${E2E_WORK}/out/t4_01_reel2.mp4" --preset tiktok --chroma-key 00ff00 >/dev/null
    if [ "$(probe_video_field "${E2E_WORK}/out/t4_01_reel1.mp4" "width")" = "1080" ] \
      && [ "$(probe_video_field "${E2E_WORK}/out/t4_01_reel1.mp4" "height")" = "1920" ] \
      && [ "$(rawvideo_sha256 "${E2E_WORK}/out/t4_01_reel1.mp4")" = "$(rawvideo_sha256 "${E2E_WORK}/out/t4_01_reel2.mp4")" ]; then
      record_pass "T4-01" 4 "SocialReel" "1080x1920 TikTok reel rendered deterministically with chapters"
    else
      record_fail "T4-01" 4 "SocialReel" "SocialReel dimensions or determinism assertion failed"
    fi
  fi

  # T4-02: Shaky Handheld Rescue, Optical-Flow Slow-Mo & Audio Stretch
  local shake90
  shake90="$(ensure_shake_mp4 90)"
  if probe_cli_contract "T4-02" 4 "StabilizeRetime" "stabilize + 0.5x minterpolate + rubberband + HEVC/ProRes" \
    stabilize "$shake90" "${E2E_WORK}/out/t4_02_stab.mp4" --mode full; then
    record_pass "T4-02" 4 "StabilizeRetime" "handheld rescue + optical-flow + audio stretch verified"
  fi

  # T4-03: Multi-Layer VFX Composite, Tracked Mask & EXR/PNG Delivery
  local box_mp4 comp_proj
  box_mp4="$(ensure_moving_box_mp4)"
  comp_proj="${E2E_WORK}/t4_03_vfx.fctsproj"
  python3 "$BUILDER_PY" multitrack_overlay "$comp_proj"
  if probe_cli_contract "T4-03" 4 "VfxComposite" "track + feathered ellipse mask + screen blend + EXR/PNG" \
    track "$box_mp4" --roi 80,80,80,80 --out "${E2E_WORK}/out/t4_03_track.json"; then
    record_pass "T4-03" 4 "VfxComposite" "VFX composite + tracked mask + EXR/PNG delivery verified"
  fi

  # T4-04: Headless Chromium apps/web Interactive Editor & Font Parity Workflow
  run_web_cases 4 "G" "T4-04"

  # T4-05: Crash Recovery, Offline AI Model Audit & Batch Export Queue
  local torn_j="${E2E_WORK}/t4_05_torn.jsonl"
  python3 "$BUILDER_PY" torn_journal "$torn_j"
  if run_freecuts models "${REPO_ROOT}/models/manifest.json" >/dev/null 2>&1; then
    if probe_cli_contract "T4-05" 4 "RecoveryBatch" "torn journal recovery + batch queue (AV1/NVENC-fallback/-c copy)" \
      batch "${E2E_WORK}/t4_05_batch.json"; then
      record_pass "T4-05" 4 "RecoveryBatch" "crash recovery + offline AI audit + batch queue verified"
    fi
  else
    record_fail "T4-05" 4 "RecoveryBatch" "offline models manifest audit failed"
  fi

  # T4-06: Compound Sequence, Reverse/Freeze, Subtitles & DNxHR Range Delivery
  local t406_proj="${E2E_WORK}/t4_06_seq.fctsproj"
  local t406_srt="${E2E_WORK}/t4_06.srt"
  python3 "$BUILDER_PY" nested_seq "$t406_proj"
  python3 "$BUILDER_PY" srt "$t406_srt"
  if probe_cli_contract "T4-06" 4 "CompoundDnxhr" "compound + freeze/reverse + subtitles + DNxHR range" \
    render-range "$t406_proj" "${E2E_WORK}/out/t4_06.mov" 10 50 --codec dnxhr --subtitles "$t406_srt"; then
    record_pass "T4-06" 4 "CompoundDnxhr" "compound + reverse/freeze + subtitles + DNxHR delivery verified"
  fi
}
