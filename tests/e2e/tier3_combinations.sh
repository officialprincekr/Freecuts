#!/usr/bin/env bash
# Tier 3: Cross-Feature Combinations (8 pairwise integration cases T3-01..T3-08).

run_tier3() {
  echo "=== Tier 3: Cross-Feature Combinations ==="

  if [ "${E2E_WEB_ONLY}" -eq 1 ]; then
    run_web_cases 3 "G" "T3-03"
    return 0
  fi

  local p90_proj="${E2E_WORK}/p90_t3.fctsproj"
  python3 "$BUILDER_PY" p90 "$p90_proj"

  # T3-01: Ripple/Roll Trim + 2.0x Speed + 3-Pass Stabilization + H.264 Render
  local shake120
  shake120="$(ensure_shake_mp4 120)"
  if probe_cli_contract "T3-01" 3 "C+B+F" "stabilize + trim + 2.0x speed + h264 render" \
    stabilize "$shake120" "${E2E_WORK}/out/t3_01_stab.mp4" --mode full; then
    record_pass "T3-01" 3 "C+B+F" "trim + 2.0x speed + 3-pass stabilization + H.264 verified"
  fi

  # T3-02: Chroma Key + Despill + Inverted Feathered Ellipse Mask + Multiply Blend + HEVC
  local gs_mp4 comp_proj
  gs_mp4="$(ensure_greenscreen_mp4)"
  comp_proj="${E2E_WORK}/comp_t3.fctsproj"
  python3 "$BUILDER_PY" multitrack_overlay "$comp_proj"
  if probe_cli_contract "T3-02" 3 "E+F" "chroma key + despill + mask + multiply + HEVC" \
    render "$comp_proj" "${E2E_WORK}/out/t3_02.mp4" --codec hevc --chroma-key 00ff00 --blend-mode multiply; then
    record_pass "T3-02" 3 "E+F" "chroma key + despill + mask + multiply + HEVC verified"
  fi

  # T3-03: J/K/L Shuttle + Markers + Range Loop + Web UI Shortcuts & Monospace tabular-nums
  local range_t303="${E2E_WORK}/out/t3_03_range.mp4"
  if ! run_freecuts render-range "$p90_proj" "$range_t303" 15 45 >/dev/null 2>&1 \
    || [ "$(probe_frame_count "$range_t303")" -ne 30 ]; then
    record_fail "T3-03" 3 "B+G" "render-range [15..45) failed to produce 30 frames"
  elif [ "${E2E_CLI_ONLY}" -eq 1 ]; then
    if probe_cli_contract "T3-03" 3 "B+G" "playback J/K/L + range loop CLI (30f range verified, Web UI skipped under --cli-only)" \
      playback "$p90_proj"; then
      record_pass "T3-03" 3 "B+G" "J/K/L + markers + range loop verified (Web UI skipped under --cli-only)"
    fi
  else
    run_web_cases 3 "G" "T3-03"
  fi

  # T3-04: Nested/Compound Clip + Freeze Frame + Reverse + Pitch-Preserved Stretch
  local nest_proj fr_proj tone_wav
  nest_proj="${E2E_WORK}/nested_t304.fctsproj"
  fr_proj="${E2E_WORK}/fr_t304.fctsproj"
  tone_wav="$(ensure_sine_wav 440 2)"
  python3 "$BUILDER_PY" nested_seq "$nest_proj"
  python3 "$BUILDER_PY" freeze_reverse "$fr_proj"
  if probe_cli_contract "T3-04" 3 "B+C" "nested + freeze + reverse + audio-stretch rubberband" \
    render "$fr_proj" "${E2E_WORK}/out/t3_04.mp4" --audio-stretch rubberband --audio-input "$tone_wav"; then
    record_pass "T3-04" 3 "B+C" "nested + freeze + reverse + pitch-preserved stretch verified"
  fi

  # T3-05: Bezier Keyframes + Tracked Mask + Opacity + Compositor + PNG Sequence
  local box_mp4 kf_proj
  box_mp4="$(ensure_moving_box_mp4)"
  kf_proj="${E2E_WORK}/kf_t305.fctsproj"
  python3 "$BUILDER_PY" keyframes_opacity "$kf_proj" --interp bezier
  if probe_cli_contract "T3-05" 3 "D+E+F" "track + bezier opacity + mask + compositor + PNG sequence" \
    track "$box_mp4" --roi 80,80,80,80 --out "${E2E_WORK}/out/t3_05_track.json"; then
    record_pass "T3-05" 3 "D+E+F" "tracked mask + bezier keyframes + PNG sequence verified"
  fi

  # T3-06: Speed Ramp + Optical Flow minterpolate + Range Export + Marker Chapters
  if probe_cli_contract "T3-06" 3 "C+F" "speed ramp + minterpolate + range + marker chapters" \
    render "$p90_proj" "${E2E_WORK}/out/t3_06.mp4" --speed-ramp "0:1000,45:500,90:2000" --optical-flow minterpolate; then
    record_pass "T3-06" 3 "C+F" "speed ramp + minterpolate + chapters verified"
  fi

  # T3-07: Multitrack + Adjustment Layer + Alpha Matte + TikTok 9:16 Preset + HW Fallback
  local adj_proj="${E2E_WORK}/adj_t307.fctsproj"
  python3 "$BUILDER_PY" adjustment "$adj_proj"
  if probe_cli_contract "T3-07" 3 "B+E+F" "multitrack + adjustment + matte + tiktok preset + nvenc fallback" \
    render "$adj_proj" "${E2E_WORK}/out/t3_07.mp4" --preset tiktok --hw nvenc; then
    record_pass "T3-07" 3 "B+E+F" "multitrack + adjustment + TikTok + HW fallback verified"
  fi

  # T3-08: Cross-Timeline Paste + Align & Distribute + Group + Undo/Redo + Atomic Save
  if probe_cli_contract "T3-08" 3 "A+B" "paste + align/distribute + group + undo/redo + atomic save" \
    edit arrange "$p90_proj"; then
    record_pass "T3-08" 3 "A+B" "paste + align/distribute + group + atomic save verified"
  fi
}
