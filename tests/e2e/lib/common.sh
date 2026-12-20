#!/usr/bin/env bash
# Common helpers for FreeCuts opaque-box E2E test suite.
# Strict Termux compliance: no sudo, no hardcoded /tmp, strict $TMPDIR usage.

set -u

E2E_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
E2E_ROOT="$(cd "${E2E_LIB_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${E2E_ROOT}/../.." && pwd)"
BUILDER_PY="${E2E_LIB_DIR}/fctsproj_builder.py"
WEB_E2E_PY="${E2E_LIB_DIR}/web_e2e.py"

# Global counters and state (initialized by init_e2e_workspace)
E2E_WORK=""
E2E_RESULTS_TSV=""
E2E_PASS=0
E2E_FAIL=0
E2E_SKIP=0
E2E_TOTAL=0

FREECUTS_MODE=""
FREECUTS_RESOLVED_BIN=""

# Background PIDs managed for cleanup
E2E_BG_PIDS=()

init_e2e_workspace() {
  if [ -z "${TMPDIR:-}" ]; then
    echo "ERROR: TMPDIR must be set (Termux rule: never use /tmp)" >&2
    exit 1
  fi
  mkdir -p "${TMPDIR}"
  E2E_WORK="$(mktemp -d "${TMPDIR}/freecuts_e2e.XXXXXX")"
  mkdir -p "${E2E_WORK}/media" "${E2E_WORK}/out" "${E2E_WORK}/logs"
  E2E_RESULTS_TSV="${E2E_WORK}/results.tsv"
  : > "${E2E_RESULTS_TSV}"
}

register_bg_pid() {
  local pid="$1"
  if [ -n "$pid" ]; then
    E2E_BG_PIDS+=("$pid")
  fi
}

cleanup_e2e_workspace() {
  local pid
  if [ "${#E2E_BG_PIDS[@]}" -gt 0 ]; then
    for pid in "${E2E_BG_PIDS[@]}"; do
      if kill -0 "$pid" 2>/dev/null; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
      fi
    done
  fi
  if [ -n "${E2E_WORK:-}" ] && [ -d "${E2E_WORK}" ]; then
    rm -rf "${E2E_WORK}"
  fi
}

resolve_freecuts_bin() {
  if [ -n "${FREECUTS_BIN:-}" ] && [ -x "${FREECUTS_BIN}" ]; then
    FREECUTS_MODE="bin"
    FREECUTS_RESOLVED_BIN="${FREECUTS_BIN}"
    return 0
  fi

  local debug_bin="${REPO_ROOT}/target/debug/freecuts"
  if [ -x "${debug_bin}" ]; then
    FREECUTS_MODE="bin"
    FREECUTS_RESOLVED_BIN="${debug_bin}"
    return 0
  fi

  if command -v cargo >/dev/null 2>&1; then
    echo "[e2e] building freecuts-cli once via cargo build -p freecuts-cli..." >&2
    if (cd "${REPO_ROOT}" && cargo build -p freecuts-cli >/dev/null 2>&1) && [ -x "${debug_bin}" ]; then
      FREECUTS_MODE="bin"
      FREECUTS_RESOLVED_BIN="${debug_bin}"
      return 0
    fi
    FREECUTS_MODE="cargo"
    FREECUTS_RESOLVED_BIN="cargo run --quiet -p freecuts-cli --"
    return 0
  fi

  echo "ERROR: freecuts binary not found and cargo unavailable" >&2
  return 1
}

run_freecuts() {
  if [ "${FREECUTS_MODE}" = "bin" ]; then
    "${FREECUTS_RESOLVED_BIN}" "$@"
  else
    (cd "${REPO_ROOT}" && cargo run --quiet -p freecuts-cli -- "$@")
  fi
}

now_ms() {
  python3 -c 'import time; print(int(time.time() * 1000))'
}

_sanitize_tsv_field() {
  printf '%s' "$1" | tr '\t\r\n' '   '
}

record_pass() {
  local id="$1" tier="$2" area="$3" detail="${4:-OK}"
  E2E_PASS=$((E2E_PASS + 1))
  E2E_TOTAL=$((E2E_TOTAL + 1))
  local clean_detail
  clean_detail="$(_sanitize_tsv_field "$detail")"
  printf '%s\t%s\t%s\tPASS\t%s\n' "$id" "$tier" "$area" "$clean_detail" >> "${E2E_RESULTS_TSV}"
  printf '[PASS] %-7s (T%s/%s) %s\n' "$id" "$tier" "$area" "$clean_detail"
}

record_fail() {
  local id="$1" tier="$2" area="$3" reason="$4"
  E2E_FAIL=$((E2E_FAIL + 1))
  E2E_TOTAL=$((E2E_TOTAL + 1))
  local clean_reason
  clean_reason="$(_sanitize_tsv_field "$reason")"
  printf '%s\t%s\t%s\tFAIL\t%s\n' "$id" "$tier" "$area" "$clean_reason" >> "${E2E_RESULTS_TSV}"
  printf '[FAIL] %-7s (T%s/%s) %s\n' "$id" "$tier" "$area" "$clean_reason"
}

record_skip() {
  local id="$1" tier="$2" area="$3" reason="$4"
  E2E_SKIP=$((E2E_SKIP + 1))
  E2E_TOTAL=$((E2E_TOTAL + 1))
  local clean_reason
  clean_reason="$(_sanitize_tsv_field "$reason")"
  printf '%s\t%s\t%s\tSKIP\t%s\n' "$id" "$tier" "$area" "$clean_reason" >> "${E2E_RESULTS_TSV}"
  printf '[SKIP] %-7s (T%s/%s) %s\n' "$id" "$tier" "$area" "$clean_reason"
}

write_json_report() {
  local out_path="$1"
  local tier_filter="$2"
  local mode_label="$3"
  python3 - "${E2E_RESULTS_TSV}" "${out_path}" "${tier_filter}" "${mode_label}" \
    "${E2E_TOTAL}" "${E2E_PASS}" "${E2E_FAIL}" "${E2E_SKIP}" <<'PY'
import datetime
import json
import sys
from pathlib import Path

tsv_path, out_path, tier_filter, mode_label, total, passed, failed, skipped = sys.argv[1:9]
cases = []
for line in Path(tsv_path).read_text(encoding="utf-8").splitlines():
    if not line.strip():
        continue
    parts = line.split("\t", 4)
    if len(parts) < 5:
        continue
    cases.append({
        "id": parts[0],
        "tier": int(parts[1]),
        "area": parts[2],
        "status": parts[3],
        "detail": parts[4],
    })

report = {
    "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "tier": tier_filter,
    "mode": mode_label,
    "summary": {
        "total": int(total),
        "passed": int(passed),
        "failed": int(failed),
        "skipped": int(skipped),
    },
    "cases": cases,
}
Path(out_path).parent.mkdir(parents=True, exist_ok=True)
Path(out_path).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
PY
}

# Detects exit code 2 + USAGE fallback from apps/cli/src/main.rs
is_cli_usage_exit() {
  local rc="$1"
  local stdout_file="$2"
  if [ "$rc" -eq 2 ] && grep -q "freecuts <command>" "$stdout_file" 2>/dev/null; then
    return 0
  fi
  return 1
}

# Probe CLI command/flag contract; records UNIMPLEMENTED_CLI_CONTRACT on usage exit 2
# Returns 0 if command succeeded (exit 0), 1 otherwise (already recorded fail).
probe_cli_contract() {
  local id="$1" tier="$2" area="$3" label="$4"
  shift 4
  local out_log="${E2E_WORK}/logs/${id}_stdout.log"
  local err_log="${E2E_WORK}/logs/${id}_stderr.log"
  local rc=0
  run_freecuts "$@" >"$out_log" 2>"$err_log" || rc=$?
  if [ "$rc" -eq 0 ]; then
    return 0
  fi
  if is_cli_usage_exit "$rc" "$out_log"; then
    record_fail "$id" "$tier" "$area" "UNIMPLEMENTED_CLI_CONTRACT: ${label} not implemented (exit 2 USAGE)"
    return 1
  fi
  local msg
  msg="$(head -n 1 "$err_log" 2>/dev/null || true)"
  [ -z "$msg" ] && msg="$(head -n 1 "$out_log" 2>/dev/null || true)"
  record_fail "$id" "$tier" "$area" "CLI command failed (${label}, exit ${rc}): ${msg}"
  return 1
}

# Probe negative CLI contract (expects rejection exit != 0 and != 2 USAGE).
# Fails with UNIMPLEMENTED_CLI_CONTRACT on exit 2 USAGE, or VALIDATION_BYPASS on exit 0.
probe_cli_negative_contract() {
  local id="$1" tier="$2" area="$3" label="$4" expected_regex="$5"
  shift 5
  local out_log="${E2E_WORK}/logs/${id}_stdout.log"
  local err_log="${E2E_WORK}/logs/${id}_stderr.log"
  local rc=0
  run_freecuts "$@" >"$out_log" 2>"$err_log" || rc=$?
  if is_cli_usage_exit "$rc" "$out_log"; then
    record_fail "$id" "$tier" "$area" "UNIMPLEMENTED_CLI_CONTRACT: ${label} not implemented (exit 2 USAGE)"
    return 1
  fi
  if [ "$rc" -eq 0 ]; then
    record_fail "$id" "$tier" "$area" "VALIDATION_BYPASS: ${label} unexpectedly exited 0"
    return 1
  fi
  if [ -n "$expected_regex" ] && ! grep -qiE "$expected_regex" "$err_log" "$out_log" 2>/dev/null; then
    local msg
    msg="$(head -n 1 "$err_log" 2>/dev/null || true)"
    record_fail "$id" "$tier" "$area" "UNEXPECTED_ERROR (${label}): expected '${expected_regex}', got '${msg}'"
    return 1
  fi
  record_pass "$id" "$tier" "$area" "${label} rejected cleanly (exit ${rc})"
  return 0
}

pick_free_port() {
  python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()'
}

# Global web session state initialized lazily by ensure_web_session
E2E_WEB_URL=""
E2E_CLI_ONLY=0
E2E_WEB_ONLY=0
E2E_WEB_READY_ERR=""

ensure_web_session() {
  if [ -n "${E2E_WEB_READY_ERR}" ]; then
    return 1
  fi
  if [ -n "${E2E_WEB_URL}" ]; then
    if curl -sf --max-time 3 "${E2E_WEB_URL}" >/dev/null 2>&1; then
      return 0
    fi
    E2E_WEB_READY_ERR="UNIMPLEMENTED_WEB_TARGET: --web-url ${E2E_WEB_URL} is unreachable"
    return 1
  fi

  if [ ! -f "${REPO_ROOT}/apps/web/package.json" ]; then
    E2E_WEB_READY_ERR="UNIMPLEMENTED_WEB_TARGET: apps/web/package.json absent and --web-url not provided"
    return 1
  fi

  if ! command -v scrapling-python >/dev/null 2>&1; then
    E2E_WEB_READY_ERR="MISSING_BROWSER_RUNTIME: scrapling-python not found on PATH"
    return 1
  fi

  # Start freecuts serve on ephemeral loopback port
  local serve_port web_port demo_proj serve_log web_log
  serve_port="$(pick_free_port)"
  web_port="$(pick_free_port)"
  demo_proj="${E2E_WORK}/web_demo.fctsproj"
  run_freecuts demo "$demo_proj" >/dev/null 2>&1 || true
  serve_log="${E2E_WORK}/logs/freecuts_serve.log"
  web_log="${E2E_WORK}/logs/apps_web.log"

  if [ "${FREECUTS_MODE}" = "bin" ]; then
    "${FREECUTS_RESOLVED_BIN}" serve --port "${serve_port}" --project "${demo_proj}" >"${serve_log}" 2>&1 &
  else
    (cd "${REPO_ROOT}" && cargo run --quiet -p freecuts-cli -- serve --port "${serve_port}" --project "${demo_proj}") >"${serve_log}" 2>&1 &
  fi
  local serve_pid=$!
  register_bg_pid "$serve_pid"

  local i=0
  while [ "$i" -lt 20 ]; do
    if ! kill -0 "$serve_pid" 2>/dev/null; then
      if grep -q "freecuts <command>" "$serve_log" 2>/dev/null; then
        E2E_WEB_READY_ERR="UNIMPLEMENTED_CLI_CONTRACT: 'freecuts serve' not implemented while starting web stack"
      else
        E2E_WEB_READY_ERR="UNIMPLEMENTED_WEB_TARGET: freecuts serve exited prematurely"
      fi
      return 1
    fi
    if curl -sf --max-time 1 "http://127.0.0.1:${serve_port}/api/project" >/dev/null 2>&1; then
      break
    fi
    sleep 0.25
    i=$((i + 1))
  done

  if command -v pnpm >/dev/null 2>&1; then
    VITE_FREECUTS_API="http://127.0.0.1:${serve_port}" \
      pnpm --dir "${REPO_ROOT}/apps/web" dev --host 127.0.0.1 --port "${web_port}" >"${web_log}" 2>&1 &
    local web_pid=$!
    register_bg_pid "$web_pid"
    local j=0
    while [ "$j" -lt 40 ]; do
      if curl -sf --max-time 1 "http://127.0.0.1:${web_port}" >/dev/null 2>&1; then
        E2E_WEB_URL="http://127.0.0.1:${web_port}"
        return 0
      fi
      if ! kill -0 "$web_pid" 2>/dev/null; then
        E2E_WEB_READY_ERR="UNIMPLEMENTED_WEB_TARGET: apps/web dev server exited prematurely (see ${web_log})"
        return 1
      fi
      sleep 0.5
      j=$((j + 1))
    done
    E2E_WEB_READY_ERR="UNIMPLEMENTED_WEB_TARGET: timed out waiting for apps/web at 127.0.0.1:${web_port}"
    return 1
  fi

  E2E_WEB_READY_ERR="UNIMPLEMENTED_WEB_TARGET: pnpm not available to start apps/web"
  return 1
}

run_web_cases() {
  local tier="$1"
  local area="$2"
  local cases_csv="$3"

  if [ "${E2E_CLI_ONLY}" -eq 1 ]; then
    local cid
    IFS=',' read -ra _ids <<< "$cases_csv"
    for cid in "${_ids[@]}"; do
      record_skip "$cid" "$tier" "$area" "SKIP (--cli-only)"
    done
    return 0
  fi

  if ! ensure_web_session; then
    local cid
    IFS=',' read -ra _ids <<< "$cases_csv"
    for cid in "${_ids[@]}"; do
      record_fail "$cid" "$tier" "$area" "${E2E_WEB_READY_ERR}"
    done
    return 0
  fi

  if ! command -v scrapling-python >/dev/null 2>&1; then
    local cid
    IFS=',' read -ra _ids <<< "$cases_csv"
    for cid in "${_ids[@]}"; do
      record_fail "$cid" "$tier" "$area" "MISSING_BROWSER_RUNTIME: scrapling-python not found"
    done
    return 0
  fi

  local report_json="${E2E_WORK}/logs/web_t${tier}_${area}.json"
  local runner_log="${E2E_WORK}/logs/web_t${tier}_${area}.log"
  (cd "${REPO_ROOT}" && scrapling-python "${WEB_E2E_PY}" \
    --url "${E2E_WEB_URL}" \
    --cases "${cases_csv}" \
    --report-json "${report_json}") >"${runner_log}" 2>&1 || true

  if [ ! -f "$report_json" ]; then
    local cid
    IFS=',' read -ra _ids <<< "$cases_csv"
    for cid in "${_ids[@]}"; do
      record_fail "$cid" "$tier" "$area" "MISSING_BROWSER_RUNTIME: web_e2e.py produced no report ($(head -n 1 "$runner_log" 2>/dev/null || echo unknown))"
    done
    return 0
  fi

  local line cid status detail
  while IFS=$'\t' read -r cid status detail; do
    if [ "$status" = "PASS" ]; then
      record_pass "$cid" "$tier" "$area" "$detail"
    else
      record_fail "$cid" "$tier" "$area" "$detail"
    fi
  done < <(python3 - "$report_json" "$cases_csv" <<'PY'
import json, sys
data = json.loads(open(sys.argv[1], encoding="utf-8").read())
res = data.get("results", {})
for cid in sys.argv[2].split(","):
    cid = cid.strip()
    if not cid:
        continue
    entry = res.get(cid, {"status": "FAIL", "detail": data.get("error", "missing result")})
    print(f"{cid}\t{entry.get('status','FAIL')}\t{entry.get('detail','')}")
PY
)
}

# Synthetic media generators (cached under $E2E_WORK/media)
ensure_colorbars_tone_mp4() {
  local dest="${E2E_WORK}/media/colorbars_tone_1s.mp4"
  if [ ! -f "$dest" ]; then
    ffmpeg -y -hide_banner -loglevel error \
      -f lavfi -i "testsrc=duration=1:size=320x180:rate=30" \
      -f lavfi -i "sine=frequency=1000:duration=1:sample_rate=48000" \
      -c:v libx264 -pix_fmt yuv420p -c:a aac -b:a 128k \
      "$dest"
  fi
  printf '%s' "$dest"
}

ensure_shake_mp4() {
  local frames="${1:-90}"
  local dur
  dur="$(python3 -c "print(${frames}/30.0)")"
  local dest="${E2E_WORK}/media/shake_${frames}f.mp4"
  if [ ! -f "$dest" ]; then
    ffmpeg -y -hide_banner -loglevel error \
      -f lavfi -i "testsrc2=duration=${dur}:size=320x180:rate=30" \
      -vf "crop=w=280:h=160:x='20+15*sin(2*PI*t*3)':y='10+8*cos(2*PI*t*2)'" \
      -c:v libx264 -pix_fmt yuv420p \
      "$dest"
  fi
  printf '%s' "$dest"
}

ensure_greenscreen_mp4() {
  local dest="${E2E_WORK}/media/greenscreen_1s.mp4"
  if [ ! -f "$dest" ]; then
    ffmpeg -y -hide_banner -loglevel error \
      -f lavfi -i "color=c=#00FF00:s=320x180:r=30:d=1" \
      -vf "drawbox=x=110:y=50:w=100:h=80:color=red@1.0:t=fill" \
      -c:v libx264 -pix_fmt yuv420p \
      "$dest"
  fi
  printf '%s' "$dest"
}

ensure_moving_box_mp4() {
  local dest="${E2E_WORK}/media/moving_box_60f.mp4"
  if [ ! -f "$dest" ]; then
    ffmpeg -y -hide_banner -loglevel error \
      -f lavfi -i "color=c=black:s=640x360:r=30:d=2" \
      -f lavfi -i "color=c=white:s=40x40:r=30:d=2" \
      -filter_complex "[0:v][1:v]overlay=x='100+200*t/2':y='100+100*t/2':shortest=1" \
      -c:v libx264 -pix_fmt yuv420p \
      "$dest"
  fi
  printf '%s' "$dest"
}

ensure_sine_wav() {
  local freq="${1:-440}"
  local dur="${2:-2}"
  local dest="${E2E_WORK}/media/sine_${freq}hz_${dur}s.wav"
  if [ ! -f "$dest" ]; then
    ffmpeg -y -hide_banner -loglevel error \
      -f lavfi -i "sine=frequency=${freq}:duration=${dur}:sample_rate=48000" \
      -c:a pcm_s16le "$dest"
  fi
  printf '%s' "$dest"
}

ensure_counter_mp4() {
  local frames="${1:-60}"
  local dur
  dur="$(python3 -c "print(${frames}/30.0)")"
  local font="${REPO_ROOT}/assets/fonts/Roboto-Regular.ttf"
  local dest="${E2E_WORK}/media/counter_${frames}f.mp4"
  if [ ! -f "$dest" ]; then
    ffmpeg -y -hide_banner -loglevel error \
      -f lavfi -i "color=c=black:s=320x180:r=30:d=${dur}" \
      -vf "drawtext=fontfile=${font}:fontsize=36:fontcolor=white:x=(w-text_w)/2:y=(h-text_h)/2:text='%{n}'" \
      -c:v libx264 -pix_fmt yuv420p "$dest"
  fi
  printf '%s' "$dest"
}

# ffprobe & verification helpers
probe_video_field() {
  local file="$1"
  local field="$2"
  ffprobe -v error -select_streams v:0 -show_entries "stream=${field}" \
    -of default=nokey=1:noprint_wrappers=1 "$file"
}

probe_frame_count() {
  local file="$1"
  ffprobe -v error -count_frames -select_streams v:0 -show_entries stream=nb_read_frames \
    -of default=nokey=1:noprint_wrappers=1 "$file"
}

probe_chapters_titles() {
  local file="$1"
  ffprobe -v error -show_chapters -print_format json "$file" | jq -r '.chapters[].tags.title // empty'
}

rawvideo_sha256() {
  local file="$1"
  ffmpeg -v error -i "$file" -f rawvideo -pix_fmt rgb24 - | sha256sum | awk '{print $1}'
}

sample_frame_rgb() {
  local file="$1"
  local frame_idx="$2"
  local x="$3"
  local y="$4"
  local width
  width="$(probe_video_field "$file" "width")"
  ffmpeg -v error -i "$file" -vf "select=eq(n\,${frame_idx})" -vframes 1 -f rawvideo -pix_fmt rgb24 - \
    | python3 -c "import sys; data=sys.stdin.buffer.read(); w=${width}; idx=(${y}*w+${x})*3; print(f'{data[idx]},{data[idx+1]},{data[idx+2]}')"
}

frame_rgb_sha256() {
  local file="$1"
  local frame_idx="$2"
  ffmpeg -v error -i "$file" -vf "select=eq(n\,${frame_idx})" -vframes 1 -f rawvideo -pix_fmt rgb24 - \
    | sha256sum | awk '{print $1}'
}

dominant_audio_freq_hz() {
  local file="$1"
  ffmpeg -v error -i "$file" -ac 1 -ar 16000 -f s16le - \
    | python3 -c '
import cmath, math, struct, sys
raw = sys.stdin.buffer.read()
samples = [s[0] for s in struct.iter_unpack("<h", raw)]
n = 4096
if len(samples) < n:
    n = 1 << (len(samples).bit_length() - 1)
seg = samples[:n]
# Hann window
win = [seg[i] * 0.5 * (1 - math.cos(2 * math.pi * i / (n - 1))) for i in range(n)]
def fft(a):
    m = len(a)
    if m <= 1:
        return a
    even = fft(a[0::2])
    odd = fft(a[1::2])
    t = [cmath.exp(-2j * math.pi * k / m) * odd[k] for k in range(m // 2)]
    return [even[k] + t[k] for k in range(m // 2)] + [even[k] - t[k] for k in range(m // 2)]
spec = fft([complex(x, 0.0) for x in win])
half = n // 2
mags = [abs(spec[k]) for k in range(1, half)]
peak_k = 1 + max(range(len(mags)), key=lambda i: mags[i])
print(f"{peak_k * 16000.0 / n:.2f}")
'
}
