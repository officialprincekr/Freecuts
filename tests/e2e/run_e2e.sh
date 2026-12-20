#!/usr/bin/env bash
# FreeCuts Opaque-Box 4-Tier E2E Test Runner
# Strict Termux environment compliance: no sudo, no /tmp, strict $TMPDIR.

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/lib/common.sh"
source "${SCRIPT_DIR}/tier1_features.sh"
source "${SCRIPT_DIR}/tier2_boundaries.sh"
source "${SCRIPT_DIR}/tier3_combinations.sh"
source "${SCRIPT_DIR}/tier4_workflows.sh"

usage() {
  cat <<'EOF'
FreeCuts 4-Tier Opaque-Box E2E Test Suite

Usage:
  ./tests/e2e/run_e2e.sh [OPTIONS]

Options:
  --tier 1|2|3|4|all    Select test tier to run (default: all)
  --cli-only            Skip Web UI cases (Area G / T4-04) with SKIP (--cli-only)
  --web-only            Run only Web UI cases (Area G, T3-03, T4-04)
  --web-url <url>       Target an already-running apps/web URL for Web UI tests
  --json-report <path>  Write structured JSON test report to <path>
  --help, -h            Show this help message and exit 0

Environment:
  TMPDIR                Required writable temp directory (never uses /tmp)
  FREECUTS_BIN          Optional override path to freecuts CLI binary
EOF
}

TIER="all"
JSON_REPORT=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --tier)
      [ "$#" -ge 2 ] || { echo "ERROR: --tier requires an argument" >&2; exit 2; }
      TIER="$2"
      shift 2
      ;;
    --cli-only)
      E2E_CLI_ONLY=1
      shift
      ;;
    --web-only)
      E2E_WEB_ONLY=1
      shift
      ;;
    --web-url)
      [ "$#" -ge 2 ] || { echo "ERROR: --web-url requires a URL" >&2; exit 2; }
      E2E_WEB_URL="$2"
      shift 2
      ;;
    --json-report)
      [ "$#" -ge 2 ] || { echo "ERROR: --json-report requires a file path" >&2; exit 2; }
      JSON_REPORT="$2"
      shift 2
      ;;
    --help|-h)
      usage
      exit 0
      ;;
    *)
      echo "ERROR: Unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "${TIER}" in
  1|2|3|4|all) ;;
  *)
    echo "ERROR: Invalid --tier '${TIER}' (expected 1|2|3|4|all)" >&2
    exit 2
    ;;
esac

if [ "${E2E_CLI_ONLY}" -eq 1 ] && [ "${E2E_WEB_ONLY}" -eq 1 ]; then
  echo "ERROR: --cli-only and --web-only are mutually exclusive" >&2
  exit 2
fi

trap cleanup_e2e_workspace EXIT
init_e2e_workspace
resolve_freecuts_bin

echo "FreeCuts E2E Runner"
echo "  Repo Root : ${REPO_ROOT}"
echo "  Binary    : ${FREECUTS_RESOLVED_BIN} (mode=${FREECUTS_MODE})"
echo "  Workspace : ${E2E_WORK}"
echo "  Tier      : ${TIER}"
echo "  Mode      : $( [ "$E2E_CLI_ONLY" -eq 1 ] && echo cli-only || ( [ "$E2E_WEB_ONLY" -eq 1 ] && echo web-only || echo full ) )"

case "${TIER}" in
  1) run_tier1 ;;
  2) run_tier2 ;;
  3) run_tier3 ;;
  4) run_tier4 ;;
  all)
    run_tier1
    run_tier2
    run_tier3
    run_tier4
    ;;
esac

MODE_LABEL="full"
[ "${E2E_CLI_ONLY}" -eq 1 ] && MODE_LABEL="cli-only"
[ "${E2E_WEB_ONLY}" -eq 1 ] && MODE_LABEL="web-only"

if [ -n "${JSON_REPORT}" ]; then
  write_json_report "${JSON_REPORT}" "${TIER}" "${MODE_LABEL}"
  echo "JSON report written to: ${JSON_REPORT}"
fi

echo "------------------------------------------------------------"
echo "E2E Summary: total=${E2E_TOTAL} pass=${E2E_PASS} fail=${E2E_FAIL} skip=${E2E_SKIP}"

if [ "${E2E_FAIL}" -gt 0 ]; then
  exit 1
fi
exit 0
