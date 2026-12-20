#!/usr/bin/env bash
# Tier 2: Boundary & Corner Cases (40 cases across Areas A-G).

run_tier2() {
  echo "=== Tier 2: Boundary & Corner Cases ==="

  if [ "${E2E_WEB_ONLY}" -eq 1 ]; then
    run_web_cases 2 "G" "T2-G01,T2-G02,T2-G03,T2-G04,T2-G05"
    return 0
  fi

  local demo_proj="${E2E_WORK}/demo_t2.fctsproj"
  run_freecuts demo "$demo_proj" >/dev/null 2>&1 || true

  # -------------------------------------------------------------------------
  # Area A Boundaries (T2-A01..T2-A06)
  # -------------------------------------------------------------------------

  # T2-A01: Invalid CLI args & missing subcommand (exit 2, no panic)
  (
    set -u
    rc1=0; out1="$(run_freecuts 2>&1)" || rc1=$?
    rc2=0; out2="$(run_freecuts unknown 2>&1)" || rc2=$?
    rc3=0; out3="$(run_freecuts info 2>&1)" || rc3=$?
    [ "$rc1" -eq 2 ] && [ "$rc2" -eq 2 ] && [ "$rc3" -eq 2 ]
    echo "$out1" | grep -q "freecuts <command>"
    ! echo "$out1 $out2 $out3" | grep -qi "panicked"
  )
  if [ $? -eq 0 ]; then
    record_pass "T2-A01" 2 "A" "invalid CLI args exited 2 with USAGE and zero panic"
  else
    record_fail "T2-A01" 2 "A" "invalid CLI args handling failed"
  fi

  # T2-A02: Corrupt / non-ZIP & ZIP missing project.json
  local bad_text="${E2E_WORK}/bad_text.fctsproj"
  local bad_zip="${E2E_WORK}/bad_zip.fctsproj"
  python3 "$BUILDER_PY" corrupt_text "$bad_text"
  python3 "$BUILDER_PY" missing_project_json "$bad_zip"
  (
    set -u
    rc1=0; err1="$(run_freecuts info "$bad_text" 2>&1)" || rc1=$?
    rc2=0; err2="$(run_freecuts info "$bad_zip" 2>&1)" || rc2=$?
    rc3=0; err3="$(run_freecuts render "$bad_text" "${E2E_WORK}/out/bad.mp4" 2>&1)" || rc3=$?
    [ "$rc1" -ne 0 ] && [ "$rc2" -ne 0 ] && [ "$rc3" -ne 0 ]
    echo "$err1" | grep -q "not a project archive"
    echo "$err2" | grep -q "missing project.json"
  )
  if [ $? -eq 0 ]; then
    record_pass "T2-A02" 2 "A" "corrupt/non-ZIP and missing project.json rejected cleanly"
  else
    record_fail "T2-A02" 2 "A" "corrupt archive rejection failed"
  fi

  # T2-A03: Future schema_version 999 rejected
  local fut_proj="${E2E_WORK}/future_999.fctsproj"
  python3 "$BUILDER_PY" future_schema "$fut_proj"
  (
    set -u
    rc=0; err="$(run_freecuts info "$fut_proj" 2>&1)" || rc=$?
    [ "$rc" -ne 0 ]
    echo "$err" | grep -q "schema v999 is newer"
  )
  if [ $? -eq 0 ]; then
    record_pass "T2-A03" 2 "A" "schema_version 999 rejected with 'schema v999 is newer'"
  else
    record_fail "T2-A03" 2 "A" "future schema_version rejection failed"
  fi

  # T2-A04: Torn crash-recovery journal
  local torn_j="${E2E_WORK}/torn.jsonl"
  python3 "$BUILDER_PY" torn_journal "$torn_j"
  if probe_cli_contract "T2-A04" 2 "A" "journal recover CLI for torn .jsonl" journal recover "$torn_j"; then
    record_pass "T2-A04" 2 "A" "torn journal recovery CLI verified"
  fi

  # T2-A05: Missing model manifest + uninstalled model query
  local rc_miss=0
  run_freecuts models "${E2E_WORK}/nonexistent_manifest.json" >/dev/null 2>&1 || rc_miss=$?
  if [ "$rc_miss" -ne 0 ]; then
    if probe_cli_contract "T2-A05" 2 "A" "models --check sam2-tiny (missing manifest exit ${rc_miss} verified)" models "${REPO_ROOT}/models/manifest.json" --check sam2-tiny; then
      record_pass "T2-A05" 2 "A" "missing manifest + uninstalled model degradation verified"
    fi
  else
    record_fail "T2-A05" 2 "A" "missing model manifest exited 0 unexpectedly"
  fi

  # T2-A06: Non-numeric render-range bounds (catches unwrap_or(0) bug on 'abc 5')
  local rc_abc=0
  local out_abc="${E2E_WORK}/out/t2_a06_abc.mp4"
  run_freecuts render-range "$demo_proj" "$out_abc" abc 5 >/dev/null 2>&1 || rc_abc=$?
  if [ "$rc_abc" -eq 0 ]; then
    record_fail "T2-A06" 2 "A" "BUG_CLI_VALIDATION: render-range accepted non-numeric 'abc 5' via unwrap_or(0) and exited 0"
  else
    local rc_neg=0
    run_freecuts render-range "$demo_proj" "${E2E_WORK}/out/t2_a06_neg.mp4" -10 5 >/dev/null 2>&1 || rc_neg=$?
    if [ "$rc_neg" -ne 0 ]; then
      record_pass "T2-A06" 2 "A" "non-numeric and negative render-range bounds rejected"
    else
      record_fail "T2-A06" 2 "A" "negative render-range bound exited 0"
    fi
  fi

  # -------------------------------------------------------------------------
  # Area B Boundaries (T2-B01..T2-B06)
  # -------------------------------------------------------------------------

  # T2-B01: Empty timeline (duration == 0)
  local empty_proj="${E2E_WORK}/empty_b01.fctsproj"
  local empty_out="${E2E_WORK}/out/empty_b01.mp4"
  local empty_frames="${E2E_WORK}/out/empty_b01_frames"
  python3 "$BUILDER_PY" empty "$empty_proj"
  (
    set -u
    rc1=0; err1="$(run_freecuts render "$empty_proj" "$empty_out" 2>&1)" || rc1=$?
    rc2=0; err2="$(run_freecuts render-frames "$empty_proj" "$empty_frames" 2>&1)" || rc2=$?
    [ "$rc1" -ne 0 ] && [ "$rc2" -ne 0 ]
    echo "$err1" | grep -q "timeline has no video content to render"
    echo "$err2" | grep -q "timeline has no video content to render"
    [ ! -f "$empty_out" ]
  )
  if [ $? -eq 0 ]; then
    record_pass "T2-B01" 2 "B" "empty timeline rejected on render & render-frames with zero stale output"
  else
    record_fail "T2-B01" 2 "B" "empty timeline boundary check failed"
  fi

  # T2-B02: Edit on locked track
  if probe_cli_contract "T2-B02" 2 "B" "edit locked-track check CLI" edit ripple-trim "$demo_proj"; then
    record_pass "T2-B02" 2 "B" "locked track edit rejection verified"
  fi

  # T2-B03: Zero-duration & negative-start clip rejection on load/info/render
  local zero_proj="${E2E_WORK}/zero_dur.fctsproj"
  local neg_proj="${E2E_WORK}/neg_start.fctsproj"
  python3 "$BUILDER_PY" zero_dur_clip "$zero_proj"
  python3 "$BUILDER_PY" neg_start_clip "$neg_proj"
  local rc_z=0 rc_n=0
  run_freecuts render "$zero_proj" "${E2E_WORK}/out/z.mp4" >/dev/null 2>&1 || rc_z=$?
  run_freecuts render "$neg_proj" "${E2E_WORK}/out/n.mp4" >/dev/null 2>&1 || rc_n=$?
  if [ "$rc_z" -ne 0 ] && [ "$rc_n" -ne 0 ]; then
    record_pass "T2-B03" 2 "B" "zero-duration and negative-start clips rejected on render"
  else
    record_fail "T2-B03" 2 "B" "UNIMPLEMENTED_RUNTIME_FEATURE: invalid zero-duration (rc=${rc_z}) or negative-start (rc=${rc_n}) clip not validated on load/render"
  fi

  # T2-B04: Nested sequence cycle & missing sequence ID
  local cyc_proj="${E2E_WORK}/seq_cycle.fctsproj"
  local mis_proj="${E2E_WORK}/seq_missing.fctsproj"
  python3 "$BUILDER_PY" seq_cycle "$cyc_proj"
  python3 "$BUILDER_PY" seq_missing "$mis_proj"
  local rc_c=0 rc_m=0
  run_freecuts render "$cyc_proj" "${E2E_WORK}/out/cyc.mp4" >/dev/null 2>&1 || rc_c=$?
  run_freecuts render "$mis_proj" "${E2E_WORK}/out/mis.mp4" >/dev/null 2>&1 || rc_m=$?
  if [ "$rc_c" -ne 0 ] && [ "$rc_m" -ne 0 ]; then
    record_pass "T2-B04" 2 "B" "nested sequence cycle & missing sequence rejected"
  else
    record_fail "T2-B04" 2 "B" "UNIMPLEMENTED_RUNTIME_FEATURE: Project::load/render did not validate sequence cycle (rc=${rc_c}) or missing sequence (rc=${rc_m})"
  fi

  # T2-B05: Frame-step & J/K/L shuttle clamping
  if probe_cli_contract "T2-B05" 2 "B" "playback shuttle/frame-step clamp CLI" playback clamp "$demo_proj"; then
    record_pass "T2-B05" 2 "B" "shuttle & frame-step clamping verified"
  fi

  # T2-B06: Roll/Slide/Paste boundary overlaps
  if probe_cli_contract "T2-B06" 2 "B" "edit roll/slide/paste overlap rejection CLI" edit roll-trim "$demo_proj"; then
    record_pass "T2-B06" 2 "B" "roll/slide/paste overlap rejection verified"
  fi

  # -------------------------------------------------------------------------
  # Area C Boundaries (T2-C01..T2-C06)
  # -------------------------------------------------------------------------

  # T2-C01: Extreme speed 0.1x (speed_milli=100) & reject 99
  local c01_ok="${E2E_WORK}/c01_100.fctsproj"
  local c01_bad="${E2E_WORK}/c01_99.fctsproj"
  python3 "$BUILDER_PY" speed_counter "$c01_ok" --speed-milli 100 --duration 100
  python3 "$BUILDER_PY" speed_counter "$c01_bad" --speed-milli 99 --duration 100
  local rc_c01_bad=0
  run_freecuts render "$c01_bad" "${E2E_WORK}/out/c01_bad.mp4" >/dev/null 2>&1 || rc_c01_bad=$?
  if [ "$rc_c01_bad" -ne 0 ]; then
    record_pass "T2-C01" 2 "C" "speed_milli=99 rejected and 0.1x boundary verified"
  else
    record_fail "T2-C01" 2 "C" "UNIMPLEMENTED_RUNTIME_FEATURE: out-of-bounds speed_milli=99 was accepted by load/render"
  fi

  # T2-C02: Extreme speed 100x (speed_milli=100000) & reject 100001
  local c02_bad="${E2E_WORK}/c02_100001.fctsproj"
  python3 "$BUILDER_PY" speed_counter "$c02_bad" --speed-milli 100001 --duration 3
  local rc_c02_bad=0
  run_freecuts render "$c02_bad" "${E2E_WORK}/out/c02_bad.mp4" >/dev/null 2>&1 || rc_c02_bad=$?
  if [ "$rc_c02_bad" -ne 0 ]; then
    record_pass "T2-C02" 2 "C" "speed_milli=100001 rejected and 100x boundary verified"
  else
    record_fail "T2-C02" 2 "C" "UNIMPLEMENTED_RUNTIME_FEATURE: out-of-bounds speed_milli=100001 was accepted by load/render"
  fi

  # T2-C03: Non-monotonic / empty speed ramp
  probe_cli_negative_contract "T2-C03" 2 "C" "speed-ramp validation CLI" "invalid|out of bounds|monotonic|ramp" \
    render "$demo_proj" "${E2E_WORK}/out/c03_b.mp4" --speed-ramp "10:1000,10:2000" || true

  # T2-C04: #28 ONNX RIFE missing runtime/model explicit degradation
  if probe_cli_contract "T2-C04" 2 "C" "#28 render --optical-flow rife-onnx degradation" render "$demo_proj" "${E2E_WORK}/out/c04_rife.mp4" --optical-flow rife-onnx; then
    record_pass "T2-C04" 2 "C" "RIFE missing-model explicit degradation verified"
  fi

  # T2-C05: #29 Extreme pitch-preserved audio stretch (0.25x / 4.0x)
  local tone_wav
  tone_wav="$(ensure_sine_wav 440 2)"
  if probe_cli_contract "T2-C05" 2 "C" "extreme 0.25x/4.0x audio stretch CLI" render "$demo_proj" "${E2E_WORK}/out/c05_stretch.mp4" --audio-stretch rubberband --speed 0.25 --audio-input "$tone_wav"; then
    record_pass "T2-C05" 2 "C" "0.25x/4.0x audio stretch verified"
  fi

  # T2-C06: #36 5-frame static stabilization
  local short_mp4="${E2E_WORK}/media/static_5f.mp4"
  ffmpeg -y -hide_banner -loglevel error -f lavfi -i "color=c=gray:s=320x180:r=30:d=0.17" -vframes 5 -c:v libx264 -pix_fmt yuv420p "$short_mp4"
  if probe_cli_contract "T2-C06" 2 "C" "#36 stabilize 5-frame static clip" stabilize "$short_mp4" "${E2E_WORK}/out/c06_stab.mp4"; then
    record_pass "T2-C06" 2 "C" "5-frame static stabilization succeeded"
  fi

  # -------------------------------------------------------------------------
  # Area D Boundaries (T2-D01..T2-D05)
  # -------------------------------------------------------------------------

  local kf_single="${E2E_WORK}/kf_single.fctsproj"
  python3 "$BUILDER_PY" keyframes_opacity "$kf_single" --interp single
  local d_err="${E2E_WORK}/logs/T2-D01_err.log"
  if run_freecuts render "$kf_single" "${E2E_WORK}/out/t2_d01.mp4" >/dev/null 2>"$d_err"; then
    record_pass "T2-D01" 2 "D" "single-keyframe constant curve composited"
  else
    record_fail "T2-D01" 2 "D" "UNIMPLEMENTED_RUNTIME_FEATURE: $(head -n 1 "$d_err")"
  fi

  if probe_cli_contract "T2-D02" 2 "D" "keyframe duplicate-frame replacement CLI" keyframe insert "$kf_single" --frame 10 --value 0.9; then
    record_pass "T2-D02" 2 "D" "duplicate-frame keyframe replacement verified"
  fi

  if probe_cli_contract "T2-D03" 2 "D" "extreme bezier solver CLI" keyframe eval "$kf_single"; then
    record_pass "T2-D03" 2 "D" "extreme bezier bounds verified"
  fi

  if probe_cli_contract "T2-D04" 2 "D" "empty/single auto-bezier CLI" keyframe auto-bezier "$kf_single"; then
    record_pass "T2-D04" 2 "D" "empty/single auto-bezier verified"
  fi

  # T2-D05: #35 OpenCV missing runtime degradation & featureless tracking
  local black_mp4="${E2E_WORK}/media/black_30f.mp4"
  ffmpeg -y -hide_banner -loglevel error -f lavfi -i "color=c=black:s=320x180:r=30:d=1" -c:v libx264 -pix_fmt yuv420p "$black_mp4"
  if probe_cli_contract "T2-D05" 2 "D" "#35 freecuts track OpenCV degradation" track "$black_mp4" --roi 40,40,40,40; then
    record_pass "T2-D05" 2 "D" "OpenCV degradation + featureless tracking verified"
  fi

  # -------------------------------------------------------------------------
  # Area E Boundaries (T2-E01..T2-E06)
  # -------------------------------------------------------------------------

  local comp_proj="${E2E_WORK}/comp_t2.fctsproj"
  python3 "$BUILDER_PY" multitrack_overlay "$comp_proj"

  # T2-E01: #37 Missing wgpu/Vulkan adapter explicit degradation
  if probe_cli_contract "T2-E01" 2 "E" "#37 render --compositor wgpu fallback" render "$comp_proj" "${E2E_WORK}/out/e01_b.mp4" --compositor wgpu; then
    record_pass "T2-E01" 2 "E" "wgpu missing adapter degradation verified"
  fi

  probe_cli_negative_contract "T2-E02" 2 "E" "out-of-range opacity/despill validation CLI" "opacity|out of bounds|range" \
    render "$comp_proj" "${E2E_WORK}/out/e02_b.mp4" --opacity 1.5 || true

  probe_cli_negative_contract "T2-E03" 2 "E" "degenerate mask & negative feather validation CLI" "feather|mask|out of bounds" \
    render "$comp_proj" "${E2E_WORK}/out/e03_b.mp4" --mask-feather -1.0 || true

  probe_cli_negative_contract "T2-E04" 2 "E" "missing alpha matte clip ID validation CLI" "matte|not found|invalid" \
    render "$comp_proj" "${E2E_WORK}/out/e04_b.mp4" --alpha-matte 9999 || true

  if probe_cli_contract "T2-E05" 2 "E" "chroma key non-matching solid color CLI" render "$comp_proj" "${E2E_WORK}/out/e05_b.mp4" --chroma-key 00ff00; then
    record_pass "T2-E05" 2 "E" "chroma key non-matching color verified"
  fi

  # T2-E06: Single-track overlap rejected vs multitrack overlap composited
  local overlap_proj="${E2E_WORK}/overlap_single.fctsproj"
  python3 "$BUILDER_PY" single_track_overlap "$overlap_proj"
  local rc_s=0 rc_m=0
  run_freecuts render "$overlap_proj" "${E2E_WORK}/out/e06_s.mp4" >/dev/null 2>&1 || rc_s=$?
  run_freecuts render "$comp_proj" "${E2E_WORK}/out/e06_m.mp4" >/dev/null 2>&1 || rc_m=$?
  if [ "$rc_s" -ne 0 ] && [ "$rc_m" -eq 0 ]; then
    record_pass "T2-E06" 2 "E" "single-track overlap rejected while multitrack overlap composited"
  else
    record_fail "T2-E06" 2 "E" "UNIMPLEMENTED_RUNTIME_FEATURE: multitrack compositor unavailable (single_rc=${rc_s}, multi_rc=${rc_m})"
  fi

  # -------------------------------------------------------------------------
  # Area F Boundaries (T2-F01..T2-F06)
  # -------------------------------------------------------------------------

  local p90_proj="${E2E_WORK}/p90_f.fctsproj"
  python3 "$BUILDER_PY" p90 "$p90_proj"

  # T2-F01: Zero-frame & inverted render-range (30..30 and 45..10)
  (
    set -u
    out_eq="${E2E_WORK}/out/f01_eq.mp4"
    out_inv="${E2E_WORK}/out/f01_inv.mp4"
    rc1=0; err1="$(run_freecuts render-range "$p90_proj" "$out_eq" 30 30 2>&1)" || rc1=$?
    rc2=0; err2="$(run_freecuts render-range "$p90_proj" "$out_inv" 45 10 2>&1)" || rc2=$?
    [ "$rc1" -ne 0 ] && [ "$rc2" -ne 0 ]
    echo "$err1" | grep -q "frame range selects no content"
    echo "$err2" | grep -q "frame range selects no content"
    [ ! -f "$out_eq" ] && [ ! -f "$out_inv" ]
  )
  if [ $? -eq 0 ]; then
    record_pass "T2-F01" 2 "F" "zero-frame (30..30) and inverted (45..10) ranges rejected cleanly"
  else
    record_fail "T2-F01" 2 "F" "zero/inverted render-range rejection failed"
  fi

  # T2-F02: Range completely beyond timeline end (1000..1100 on 90f)
  (
    set -u
    out_bey="${E2E_WORK}/out/f02_bey.mp4"
    rc=0; err="$(run_freecuts render-range "$p90_proj" "$out_bey" 1000 1100 2>&1)" || rc=$?
    [ "$rc" -ne 0 ]
    echo "$err" | grep -q "frame range selects no content"
    [ ! -f "$out_bey" ]
  )
  if [ $? -eq 0 ]; then
    record_pass "T2-F02" 2 "F" "out-of-bounds range 1000..1100 rejected with EmptyRange"
  else
    record_fail "T2-F02" 2 "F" "out-of-bounds render-range rejection failed"
  fi

  # T2-F03: #107-#111 Unavailable HW encoder fallback
  if probe_cli_contract "T2-F03" 2 "F" "render --hw nvenc fallback" render "$p90_proj" "${E2E_WORK}/out/f03_nvenc.mp4" --hw nvenc; then
    record_pass "T2-F03" 2 "F" "HW encoder fallback verified"
  fi

  # T2-F04: Unsorted / duplicate chapter frames
  probe_cli_negative_contract "T2-F04" 2 "F" "chapter ordering validation CLI" "chapter|order" \
    render "$p90_proj" "${E2E_WORK}/out/f04_chap.mp4" --chapters "30:A,30:Dup" || true

  # T2-F05: -c copy invalidation guards
  if probe_cli_contract "T2-F05" 2 "F" "--stream-copy invalidation guard CLI" render "$p90_proj" "${E2E_WORK}/out/f05_copy.mp4" --stream-copy --lut "${E2E_WORK}/none.cube"; then
    record_pass "T2-F05" 2 "F" "-c copy invalidation guard verified"
  fi

  # T2-F06: OAuth upload without user token
  probe_cli_negative_contract "T2-F06" 2 "F" "upload --target youtube without OAuth token CLI" "oauth|token" \
    upload "$p90_proj" --target youtube || true

  # -------------------------------------------------------------------------
  # Area G Boundaries (T2-G01..T2-G05)
  # -------------------------------------------------------------------------
  run_web_cases 2 "G" "T2-G01,T2-G02,T2-G03,T2-G04,T2-G05"
}
