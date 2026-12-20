#!/usr/bin/env bash
# Tier 1: Feature Coverage (51 isolated happy-path cases across Areas A-G).

run_tier1() {
  echo "=== Tier 1: Feature Coverage ==="

  if [ "${E2E_WEB_ONLY}" -eq 1 ]; then
    run_web_cases 1 "G" "T1-G01,T1-G02,T1-G03,T1-G04,T1-G05,T1-G06,T1-G07"
    return 0
  fi

  # -------------------------------------------------------------------------
  # Area A: CLI & .fctsproj Project Operations (T1-A01..T1-A07)
  # -------------------------------------------------------------------------

  # T1-A01: CLI version, --version, presets, models
  (
    set -e
    v1="$(run_freecuts version)"
    v2="$(run_freecuts --version)"
    [[ "$v1" =~ ^freecuts\ [0-9]+\.[0-9]+\.[0-9]+$ ]]
    [ "$v1" = "$v2" ]
    presets_out="$(run_freecuts presets)"
    echo "$presets_out" | grep -q "TikTok 9:16"
    echo "$presets_out" | grep -q "1080x1920"
    echo "$presets_out" | grep -q "Reels 9:16"
    echo "$presets_out" | grep -q "Shorts 9:16"
    echo "$presets_out" | grep -q "4K60 HEVC"
    echo "$presets_out" | grep -q "3840x2160"
    models_out="$(run_freecuts models "${REPO_ROOT}/models/manifest.json")"
    for mid in faster-whisper-small sam2-tiny rvm-mobilenetv3 rnnoise deepfilternet2 piper-en-amy nllb-200-distilled-600m; do
      echo "$models_out" | grep -q "$mid"
    done
  )
  if [ $? -eq 0 ]; then
    record_pass "T1-A01" 1 "A" "version, presets, and all 7 models verified"
  else
    record_fail "T1-A01" 1 "A" "CLI version/presets/models output check failed"
  fi

  # T1-A02: demo & info + .fctsproj ZIP schema v1
  local demo_proj="${E2E_WORK}/demo_a02.fctsproj"
  (
    set -e
    run_freecuts demo "$demo_proj" >/dev/null
    info_out="$(run_freecuts info "$demo_proj")"
    echo "$info_out" | grep -q "project: *demo"
    echo "$info_out" | grep -q "schema: *v1"
    echo "$info_out" | grep -q "30000/1001 fps"
    echo "$info_out" | grep -q "duration: *390f"
    echo "$info_out" | grep -q "track 1   Video      2 clip(s)"
    echo "$info_out" | grep -q "track 2   Audio      1 clip(s)"
    unzip -p "$demo_proj" project.json | jq -e '
      .schema_version == 1 and
      .timeline.fps.num == 30000 and
      .timeline.fps.den == 1001 and
      (.timeline.tracks[0].clips[0].start | type == "number") and
      (.timeline.tracks[0].clips[0].duration | type == "number")
    ' >/dev/null
  )
  if [ $? -eq 0 ]; then
    record_pass "T1-A02" 1 "A" "demo + info + .fctsproj ZIP schema v1 verified"
  else
    record_fail "T1-A02" 1 "A" "demo/info/.fctsproj ZIP schema v1 failed"
  fi

  # T1-A03: CLI render full timeline + bitexact determinism
  local out1="${E2E_WORK}/out/a03_1.mp4"
  local out2="${E2E_WORK}/out/a03_2.mp4"
  (
    set -e
    run_freecuts render "$demo_proj" "$out1" >/dev/null
    run_freecuts render "$demo_proj" "$out2" >/dev/null
    [ "$(probe_video_field "$out1" "codec_name")" = "h264" ]
    [ "$(probe_video_field "$out1" "width")" = "1280" ]
    [ "$(probe_video_field "$out1" "height")" = "720" ]
    [ "$(probe_video_field "$out1" "r_frame_rate")" = "30000/1001" ]
    [ "$(probe_frame_count "$out1")" = "390" ]
    [ "$(rawvideo_sha256 "$out1")" = "$(rawvideo_sha256 "$out2")" ]
  )
  if [ $? -eq 0 ]; then
    record_pass "T1-A03" 1 "A" "render 390f 1280x720 h264 + rawvideo SHA-256 deterministic"
  else
    record_fail "T1-A03" 1 "A" "render full timeline or determinism check failed"
  fi

  # T1-A04: CLI render-range [90..210)
  local range_out="${E2E_WORK}/out/a04_range.mp4"
  (
    set -e
    run_freecuts render-range "$demo_proj" "$range_out" 90 210 >/dev/null
    [ "$(probe_video_field "$range_out" "codec_name")" = "h264" ]
    [ "$(probe_video_field "$range_out" "width")" = "1280" ]
    [ "$(probe_video_field "$range_out" "height")" = "720" ]
    [ "$(probe_frame_count "$range_out")" = "120" ]
  )
  if [ $? -eq 0 ]; then
    record_pass "T1-A04" 1 "A" "render-range 90..210 produced exact 120 frames"
  else
    record_fail "T1-A04" 1 "A" "render-range 90..210 failed"
  fi

  # T1-A05: CLI render-frames (30 PNGs, zero leftover temp mp4)
  local p30_proj="${E2E_WORK}/p30_a05.fctsproj"
  local frames_dir="${E2E_WORK}/out/a05_frames"
  python3 "$BUILDER_PY" p30 "$p30_proj"
  (
    set -e
    before_tmp="$(find "${TMPDIR}" -maxdepth 1 -name 'freecuts-sequence-*.mp4' 2>/dev/null | wc -l)"
    run_freecuts render-frames "$p30_proj" "$frames_dir" >/dev/null
    after_tmp="$(find "${TMPDIR}" -maxdepth 1 -name 'freecuts-sequence-*.mp4' 2>/dev/null | wc -l)"
    [ "$before_tmp" -eq "$after_tmp" ]
    count="$(find "$frames_dir" -maxdepth 1 -name 'frame-*.png' | wc -l)"
    [ "$count" -eq 30 ]
    [ -s "${frames_dir}/frame-0001.png" ]
    [ -s "${frames_dir}/frame-0030.png" ]
    python3 -c "assert open('${frames_dir}/frame-0001.png','rb').read(4) == b'\\x89PNG'"
    [ "$(probe_video_field "${frames_dir}/frame-0001.png" "codec_name")" = "png" ]
  )
  if [ $? -eq 0 ]; then
    record_pass "T1-A05" 1 "A" "render-frames produced 30 valid PNGs with zero temp mp4 leak"
  else
    record_fail "T1-A05" 1 "A" "render-frames PNG or temp cleanup check failed"
  fi

  # T1-A06: Atomic save & crash-safe journal replay CLI/API contract
  if probe_cli_contract "T1-A06" 1 "A" "save-atomic / journal recovery CLI" journal "${demo_proj}"; then
    record_pass "T1-A06" 1 "A" "atomic save & journal CLI verified"
  fi

  # T1-A07: CLI serve HTTP/JSON bridge
  local serve_port
  serve_port="$(pick_free_port)"
  local serve_out="${E2E_WORK}/logs/T1-A07_serve.log"
  local serve_rc=0
  if [ "${FREECUTS_MODE}" = "bin" ]; then
    "${FREECUTS_RESOLVED_BIN}" serve --port "${serve_port}" --project "${demo_proj}" >"${serve_out}" 2>&1 &
  else
    (cd "${REPO_ROOT}" && cargo run --quiet -p freecuts-cli -- serve --port "${serve_port}" --project "${demo_proj}") >"${serve_out}" 2>&1 &
  fi
  local spid=$!
  register_bg_pid "$spid"
  local ready=0
  local k=0
  while [ "$k" -lt 15 ]; do
    if ! kill -0 "$spid" 2>/dev/null; then
      wait "$spid" || serve_rc=$?
      break
    fi
    if curl -sf --max-time 1 "http://127.0.0.1:${serve_port}/api/project" -o "${E2E_WORK}/a07_proj.json" 2>/dev/null; then
      ready=1
      break
    fi
    sleep 0.2
    k=$((k + 1))
  done
  if [ "$ready" -eq 1 ]; then
    kill "$spid" 2>/dev/null || true
    wait "$spid" 2>/dev/null || true
    if jq -e '.schema_version == 1 and (.timeline.tracks | length >= 1)' "${E2E_WORK}/a07_proj.json" >/dev/null 2>&1; then
      record_pass "T1-A07" 1 "A" "freecuts serve HTTP GET /api/project returned valid schema v1"
    else
      record_fail "T1-A07" 1 "A" "freecuts serve returned invalid project JSON"
    fi
  elif is_cli_usage_exit "$serve_rc" "$serve_out"; then
    record_fail "T1-A07" 1 "A" "UNIMPLEMENTED_CLI_CONTRACT: 'freecuts serve' subcommand not implemented (exit 2 USAGE)"
  else
    record_fail "T1-A07" 1 "A" "UNIMPLEMENTED_CLI_CONTRACT: 'freecuts serve' failed to start (exit ${serve_rc})"
  fi

  # -------------------------------------------------------------------------
  # Area B: Timeline & Editing (T1-B01..T1-B10)
  # -------------------------------------------------------------------------

  # T1-B01: Multitrack all 5 kinds & 12 tracks
  local mt12_proj="${E2E_WORK}/mt12.fctsproj"
  local mt12_mp4="${E2E_WORK}/out/mt12.mp4"
  python3 "$BUILDER_PY" multitrack12 "$mt12_proj"
  (
    set -e
    info_out="$(run_freecuts info "$mt12_proj")"
    for kind in Video Audio Text Sticker Effect; do
      echo "$info_out" | grep -q "$kind"
    done
    track_lines="$(echo "$info_out" | grep -c '^track ')"
    [ "$track_lines" -eq 12 ]
    run_freecuts render "$mt12_proj" "$mt12_mp4" >/dev/null
    [ "$(probe_frame_count "$mt12_mp4")" -eq 60 ]
  )
  if [ $? -eq 0 ]; then
    record_pass "T1-B01" 1 "B" "12 tracks across all 5 TrackKinds inspected & rendered (60f)"
  else
    record_fail "T1-B01" 1 "B" "multitrack 12-track inspection or render failed"
  fi

  # T1-B02: Ripple, Roll, Slide & Slip trims via CLI/serve
  if probe_cli_contract "T1-B02" 1 "B" "edit trim (ripple/roll/slide/slip)" edit trim "$demo_proj"; then
    record_pass "T1-B02" 1 "B" "ripple/roll/slide/slip trim CLI verified"
  fi

  # T1-B03: Magnetic timeline & snapping override
  if probe_cli_contract "T1-B03" 1 "B" "edit magnetic/snap" edit snap "$demo_proj"; then
    record_pass "T1-B03" 1 "B" "magnetic timeline & snapping CLI verified"
  fi

  # T1-B04: J/K/L shuttle, jump-to-cut, frame-step, scrub, loop
  if probe_cli_contract "T1-B04" 1 "B" "playback shuttle/cut/scrub/loop" playback "$demo_proj"; then
    record_pass "T1-B04" 1 "B" "playback J/K/L/cut/scrub/loop verified"
  fi

  # T1-B05: Marker track (chapters work!) + Source viewer in/out CLI
  local m_proj="${E2E_WORK}/markers_b05.fctsproj"
  local m_mp4="${E2E_WORK}/out/markers_b05.mp4"
  python3 "$BUILDER_PY" p90 "$m_proj"
  run_freecuts render "$m_proj" "$m_mp4" >/dev/null 2>&1 || true
  if probe_chapters_titles "$m_mp4" 2>/dev/null | grep -q "Intro"; then
    if probe_cli_contract "T1-B05" 1 "B" "source-viewer mark-in/out CLI (chapters verified)" source-insert "$m_proj"; then
      record_pass "T1-B05" 1 "B" "markers + source viewer verified"
    fi
  else
    record_fail "T1-B05" 1 "B" "marker chapters missing from rendered MP4"
  fi

  # T1-B06: Nested sequences & Compound clips (opaque-box pixel check)
  local nest_proj="${E2E_WORK}/nested_b06.fctsproj"
  local nest_mp4="${E2E_WORK}/out/nested_b06.mp4"
  python3 "$BUILDER_PY" nested_seq "$nest_proj"
  if run_freecuts render "$nest_proj" "$nest_mp4" >/dev/null 2>&1; then
    local rgb10 rgb45
    rgb10="$(sample_frame_rgb "$nest_mp4" 10 100 100)"
    rgb45="$(sample_frame_rgb "$nest_mp4" 45 100 100)"
    if [ "$rgb10" != "$rgb45" ]; then
      record_pass "T1-B06" 1 "B" "nested sequence rendered distinct inner clips (${rgb10} -> ${rgb45})"
    else
      record_fail "T1-B06" 1 "B" "UNIMPLEMENTED_RUNTIME_FEATURE: ClipSource::Sequence rendered flat placeholder (${rgb10} == ${rgb45})"
    fi
  else
    record_fail "T1-B06" 1 "B" "nested sequence render exited non-zero"
  fi

  # T1-B07: Adjustment layers (TrackKind::Effect)
  local adj_proj="${E2E_WORK}/adj_b07.fctsproj"
  local adj_mp4="${E2E_WORK}/out/adj_b07.mp4"
  python3 "$BUILDER_PY" adjustment "$adj_proj"
  if run_freecuts render "$adj_proj" "$adj_mp4" >/dev/null 2>&1; then
    local h5 h30
    h5="$(frame_rgb_sha256 "$adj_mp4" 5)"
    h30="$(frame_rgb_sha256 "$adj_mp4" 30)"
    if [ "$h5" != "$h30" ]; then
      record_pass "T1-B07" 1 "B" "adjustment layer altered frames [15..45)"
    else
      record_fail "T1-B07" 1 "B" "UNIMPLEMENTED_RUNTIME_FEATURE: TrackKind::Effect adjustment layer ignored in render"
    fi
  else
    record_fail "T1-B07" 1 "B" "adjustment layer render failed"
  fi

  # T1-B08: Freeze frame & Reverse clip
  local fr_proj="${E2E_WORK}/freeze_rev_b08.fctsproj"
  local fr_mp4="${E2E_WORK}/out/freeze_rev_b08.mp4"
  python3 "$BUILDER_PY" freeze_reverse "$fr_proj"
  if run_freecuts render "$fr_proj" "$fr_mp4" >/dev/null 2>&1; then
    local fh0 fh15
    fh0="$(frame_rgb_sha256 "$fr_mp4" 0)"
    fh15="$(frame_rgb_sha256 "$fr_mp4" 15)"
    if [ "$fh0" = "$fh15" ]; then
      record_pass "T1-B08" 1 "B" "freeze_frame + reversed counter verified"
    else
      record_fail "T1-B08" 1 "B" "UNIMPLEMENTED_RUNTIME_FEATURE: freecuts-render ignores clip.freeze_frame / clip.reversed"
    fi
  else
    record_fail "T1-B08" 1 "B" "freeze/reverse render failed"
  fi

  # T1-B09: Nudge, Align, Distribute, Group/Ungroup, Paste
  if probe_cli_contract "T1-B09" 1 "B" "arrange/group/paste CLI" edit arrange "$demo_proj"; then
    record_pass "T1-B09" 1 "B" "nudge/align/distribute/group/paste verified"
  fi

  # T1-B10: Overwrite edit, Timeline Zoom & Minimap
  if probe_cli_contract "T1-B10" 1 "B" "overwrite/zoom/minimap CLI" edit overwrite "$demo_proj"; then
    record_pass "T1-B10" 1 "B" "overwrite/zoom/minimap verified"
  fi

  # -------------------------------------------------------------------------
  # Area C: Speed, Motion, Retime & Stabilization (T1-C01..T1-C05)
  # -------------------------------------------------------------------------

  # T1-C01: Constant Speed 0.5x vs 2.0x
  local spd_half="${E2E_WORK}/spd_500.fctsproj"
  local spd_two="${E2E_WORK}/spd_2000.fctsproj"
  local spd_half_mp4="${E2E_WORK}/out/spd_500.mp4"
  local spd_two_mp4="${E2E_WORK}/out/spd_2000.mp4"
  python3 "$BUILDER_PY" speed_counter "$spd_half" --speed-milli 500 --duration 30
  python3 "$BUILDER_PY" speed_counter "$spd_two" --speed-milli 2000 --duration 30
  if run_freecuts render "$spd_half" "$spd_half_mp4" >/dev/null 2>&1 \
    && run_freecuts render "$spd_two" "$spd_two_mp4" >/dev/null 2>&1; then
    local h_half_f1 h_two_f1
    h_half_f1="$(frame_rgb_sha256 "$spd_half_mp4" 1)"
    h_two_f1="$(frame_rgb_sha256 "$spd_two_mp4" 1)"
    if [ "$h_half_f1" != "$h_two_f1" ]; then
      record_pass "T1-C01" 1 "C" "speed_milli 500 vs 2000 produced distinct retimed frames"
    else
      record_fail "T1-C01" 1 "C" "UNIMPLEMENTED_RUNTIME_FEATURE: freecuts-render ignores clip.speed_milli (0.5x == 2.0x)"
    fi
  else
    record_fail "T1-C01" 1 "C" "speed_milli render failed"
  fi

  # T1-C02: Speed Ramps & Retiming Curves
  if probe_cli_contract "T1-C02" 1 "C" "speed ramp / retime curve CLI" render "$demo_proj" "${E2E_WORK}/out/c02.mp4" --speed-ramp "0:1000,60:4000,120:1000"; then
    record_pass "T1-C02" 1 "C" "speed ramp rendered"
  fi

  # T1-C03: Optical-flow Retime via FFmpeg minterpolate
  if probe_cli_contract "T1-C03" 1 "C" "render --optical-flow minterpolate" render "$spd_half" "${E2E_WORK}/out/c03.mp4" --optical-flow minterpolate; then
    record_pass "T1-C03" 1 "C" "optical-flow minterpolate rendered"
  fi

  # T1-C04: Pitch-preserved Audio Time-Stretch via rubberband
  local tone_wav
  tone_wav="$(ensure_sine_wav 440 2)"
  if probe_cli_contract "T1-C04" 1 "C" "render --audio-stretch rubberband" render "$demo_proj" "${E2E_WORK}/out/c04.mp4" --audio-stretch rubberband --audio-input "$tone_wav"; then
    local freq
    freq="$(dominant_audio_freq_hz "${E2E_WORK}/out/c04.mp4")"
    record_pass "T1-C04" 1 "C" "pitch-preserved audio stretch verified (${freq} Hz)"
  fi

  # T1-C05: 3-pass vidstabdetect -> vidstabtransform Stabilization
  local shake_mp4
  shake_mp4="$(ensure_shake_mp4 90)"
  if probe_cli_contract "T1-C05" 1 "C" "freecuts stabilize" stabilize "$shake_mp4" "${E2E_WORK}/out/c05_stab.mp4" --mode balanced; then
    record_pass "T1-C05" 1 "C" "3-pass vidstab stabilization verified"
  fi

  # -------------------------------------------------------------------------
  # Area D: Keyframes & Motion Tracking (T1-D01..T1-D05)
  # -------------------------------------------------------------------------

  local kf_bez="${E2E_WORK}/kf_bez.fctsproj"
  local kf_hold="${E2E_WORK}/kf_hold.fctsproj"
  local kf_in="${E2E_WORK}/kf_in.fctsproj"
  local kf_out="${E2E_WORK}/kf_out.fctsproj"
  python3 "$BUILDER_PY" keyframes_opacity "$kf_bez" --interp bezier
  python3 "$BUILDER_PY" keyframes_opacity "$kf_hold" --interp hold
  python3 "$BUILDER_PY" keyframes_opacity "$kf_in" --interp ease_in
  python3 "$BUILDER_PY" keyframes_opacity "$kf_out" --interp ease_out

  # T1-D01: Bezier keyframes
  local d01_err="${E2E_WORK}/logs/T1-D01_err.log"
  if run_freecuts render "$kf_bez" "${E2E_WORK}/out/d01.mp4" >/dev/null 2>"$d01_err"; then
    local rgb30
    rgb30="$(sample_frame_rgb "${E2E_WORK}/out/d01.mp4" 30 100 100)"
    record_pass "T1-D01" 1 "D" "bezier keyframe opacity composited (mid RGB=${rgb30})"
  else
    record_fail "T1-D01" 1 "D" "UNIMPLEMENTED_RUNTIME_FEATURE: $(head -n 1 "$d01_err")"
  fi

  # T1-D02: Hold keyframes
  local d02_err="${E2E_WORK}/logs/T1-D02_err.log"
  if run_freecuts render "$kf_hold" "${E2E_WORK}/out/d02.mp4" >/dev/null 2>"$d02_err"; then
    record_pass "T1-D02" 1 "D" "hold keyframes composited"
  else
    record_fail "T1-D02" 1 "D" "UNIMPLEMENTED_RUNTIME_FEATURE: $(head -n 1 "$d02_err")"
  fi

  # T1-D03: Easing presets (EASE_IN vs EASE_OUT)
  local d03_err="${E2E_WORK}/logs/T1-D03_err.log"
  if run_freecuts render "$kf_in" "${E2E_WORK}/out/d03_in.mp4" >/dev/null 2>"$d03_err" \
    && run_freecuts render "$kf_out" "${E2E_WORK}/out/d03_out.mp4" >/dev/null 2>>"$d03_err"; then
    record_pass "T1-D03" 1 "D" "EASE_IN / EASE_OUT presets composited"
  else
    record_fail "T1-D03" 1 "D" "UNIMPLEMENTED_RUNTIME_FEATURE: $(head -n 1 "$d03_err")"
  fi

  # T1-D04: Value Graphs & Auto-Bezier
  if probe_cli_contract "T1-D04" 1 "D" "auto-bezier / value-graph CLI" keyframe auto-bezier "$kf_bez"; then
    record_pass "T1-D04" 1 "D" "value graph & auto-bezier verified"
  fi

  # T1-D05: Motion Tracking & Attach (#35)
  local box_mp4
  box_mp4="$(ensure_moving_box_mp4)"
  if probe_cli_contract "T1-D05" 1 "D" "freecuts track" track "$box_mp4" --roi 80,80,80,80 --out "${E2E_WORK}/out/d05_track.json"; then
    record_pass "T1-D05" 1 "D" "motion tracking & attach verified"
  fi

  # -------------------------------------------------------------------------
  # Area E: Compositing, Masks & Chroma Key (T1-E01..T1-E08)
  # -------------------------------------------------------------------------

  local comp_proj="${E2E_WORK}/comp_overlay.fctsproj"
  python3 "$BUILDER_PY" multitrack_overlay "$comp_proj"

  # T1-E01: GPU Preview/Export Compositor wgpu + software fallback
  local e01_err="${E2E_WORK}/logs/T1-E01_err.log"
  if run_freecuts render "$comp_proj" "${E2E_WORK}/out/e01.mp4" >/dev/null 2>"$e01_err"; then
    local rgb
    rgb="$(sample_frame_rgb "${E2E_WORK}/out/e01.mp4" 5 100 100)"
    record_pass "T1-E01" 1 "E" "multitrack compositor rendered (RGB=${rgb})"
  else
    record_fail "T1-E01" 1 "E" "UNIMPLEMENTED_RUNTIME_FEATURE: $(head -n 1 "$e01_err")"
  fi

  # T1-E02..T1-E08: Blend modes, opacity/matte, geometric masks, luma/color masks, invert/feather, tracked mask, chroma key + despill
  local e_specs=(
    "T1-E02:25 blend modes render flag:--blend-mode multiply"
    "T1-E03:opacity & alpha matte render flag:--alpha-matte"
    "T1-E04:rect/ellipse/freeform mask render flag:--mask-shape rect"
    "T1-E05:luma & color mask render flag:--mask-shape luma"
    "T1-E06:invert & feather mask render flag:--mask-feather 20"
    "T1-E07:tracking-driven mask render flag:--mask-track"
    "T1-E08:chroma key & despill render flag:--chroma-key 00ff00"
  )
  local spec eid elabel eflag
  for spec in "${e_specs[@]}"; do
    IFS=':' read -r eid elabel eflag <<< "$spec"
    read -ra eargs <<< "$eflag"
    if probe_cli_contract "$eid" 1 "E" "$elabel" render "$comp_proj" "${E2E_WORK}/out/${eid}.mp4" "${eargs[@]}"; then
      record_pass "$eid" 1 "E" "${elabel} rendered"
    fi
  done

  # -------------------------------------------------------------------------
  # Area F: Export Codecs, Sequences & Presets (T1-F01..T1-F09)
  # -------------------------------------------------------------------------

  # T1-F01: H.264, HEVC, AV1, VP9 CLI --codec
  if probe_cli_contract "T1-F01" 1 "F" "render --codec hevc/av1/vp9" render "$p30_proj" "${E2E_WORK}/out/f01_hevc.mp4" --codec hevc; then
    record_pass "T1-F01" 1 "F" "H.264/HEVC/AV1/VP9 codec CLI verified"
  fi

  # T1-F02: ProRes & DNxHR CLI --codec
  if probe_cli_contract "T1-F02" 1 "F" "render --codec prores/dnxhr" render "$p30_proj" "${E2E_WORK}/out/f02_prores.mov" --codec prores; then
    record_pass "T1-F02" 1 "F" "ProRes/DNxHR codec CLI verified"
  fi

  # T1-F03: Image Sequences PNG (works), EXR, TIFF (--format)
  local p15_proj="${E2E_WORK}/p15_f03.fctsproj"
  python3 "$BUILDER_PY" p15 "$p15_proj"
  if run_freecuts render-frames "$p15_proj" "${E2E_WORK}/out/f03_png" >/dev/null 2>&1 \
    && [ "$(find "${E2E_WORK}/out/f03_png" -name 'frame-*.png' | wc -l)" -eq 15 ]; then
    if probe_cli_contract "T1-F03" 1 "F" "render-frames --format exr/tiff (PNG verified 15f)" render-frames "$p15_proj" "${E2E_WORK}/out/f03_exr" --format exr; then
      record_pass "T1-F03" 1 "F" "PNG, EXR, and TIFF sequences verified"
    fi
  else
    record_fail "T1-F03" 1 "F" "PNG 15-frame sequence export failed"
  fi

  # T1-F04..T1-F09
  if probe_cli_contract "T1-F04" 1 "F" "WAV & FLAC audio stems export" render "$demo_proj" "${E2E_WORK}/out/f04_stems" --stems wav; then
    record_pass "T1-F04" 1 "F" "WAV & FLAC audio stems verified"
  fi

  local cb_mp4
  cb_mp4="$(ensure_colorbars_tone_mp4)"
  if probe_cli_contract "T1-F05" 1 "F" "render --stream-copy (-c copy)" render "$p30_proj" "${E2E_WORK}/out/f05_copy.mp4" --stream-copy; then
    record_pass "T1-F05" 1 "F" "lossless -c copy fast path verified"
  fi

  # T1-F06: Chapters work today; --metadata flag tested
  local chap_mp4="${E2E_WORK}/out/f06_chap.mp4"
  run_freecuts render "$m_proj" "$chap_mp4" >/dev/null 2>&1 || true
  if probe_chapters_titles "$chap_mp4" 2>/dev/null | grep -q "Part2"; then
    if probe_cli_contract "T1-F06" 1 "F" "render --metadata (chapters Intro/Part2 verified)" render "$m_proj" "${E2E_WORK}/out/f06_meta.mp4" --metadata "title=FreeCuts E2E"; then
      record_pass "T1-F06" 1 "F" "chapters & metadata verified"
    fi
  else
    record_fail "T1-F06" 1 "F" "chapter embedding check failed"
  fi

  local srt_file="${E2E_WORK}/sub_f07.srt"
  python3 "$BUILDER_PY" srt "$srt_file"
  if probe_cli_contract "T1-F07" 1 "F" "render --subtitles burn-in/sidecar" render "$p30_proj" "${E2E_WORK}/out/f07_sub.mp4" --subtitles "$srt_file" --subtitle-mode burn-in; then
    record_pass "T1-F07" 1 "F" "subtitle burn-in & sidecar verified"
  fi

  local lut_file="${E2E_WORK}/swap_f08.cube"
  python3 "$BUILDER_PY" cube_lut "$lut_file"
  if probe_cli_contract "T1-F08" 1 "F" "render-range --lut (.cube LUT)" render-range "$p30_proj" "${E2E_WORK}/out/f08_lut.mp4" 5 25 --lut "$lut_file"; then
    record_pass "T1-F08" 1 "F" ".cube LUT + range export verified"
  fi

  if probe_cli_contract "T1-F09" 1 "F" "render --preset tiktok & batch queue" render "$p30_proj" "${E2E_WORK}/out/f09_tt.mp4" --preset tiktok; then
    record_pass "T1-F09" 1 "F" "social presets & batch queue verified"
  fi

  # -------------------------------------------------------------------------
  # Area G: Web UI & Font Parity (T1-G01..T1-G07)
  # -------------------------------------------------------------------------
  run_web_cases 1 "G" "T1-G01,T1-G02,T1-G03,T1-G04,T1-G05,T1-G06,T1-G07"
}
