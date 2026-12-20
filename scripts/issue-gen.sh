#!/usr/bin/env bash
# scripts/issue-gen.sh — FreeCuts parity‑matrix issue generator
#
# Prerequisites: gh CLI authenticated, jq installed.
# This script reads docs/parity.md and creates/updates GitHub issues
# for every non‑DROP row in the matrix.
#
# Usage: ./scripts/issue-gen.sh [--dry-run]
#
#   --dry-run  print issue titles/bodies without creating/updating

set -euo pipefail

MATRIX="docs/parity.md"
DRY_RUN=false

if [[ ${1:-} == "--dry-run" ]]; then
  DRY_RUN=true
fi

if ! command -v gh &>/dev/null; then
  echo "ERROR: GitHub CLI (gh) not found. Install from https://cli.github.com/"
  exit 1
fi

if ! command -v jq &>/dev/null; then
  echo "ERROR: jq not found. Install via 'pkg install jq' or 'apt-get install jq'"
  exit 1
fi

# Parse the matrix: skip header lines, skip DROP rows, emit issue titles
COUNTER=1

while IFS= read -r line; do
  # Skip header or separator lines
  if [[ "$line" =~ ^#|^--|^$ ]]; then
    continue
  fi

  # Skip DROP rows
  if echo "$line" | grep -q '\*\*DROP\*\*'; then
    continue
  fi

  # Matrix rows look like: | 1 | Multitrack | Feature text | ☐ | acceptance |
  # Only rows with a checkbox in the status column are issues.
  if ! echo "$line" | grep -q '☐'; then
    continue
  fi

  # Feature column is the 4th pipe-delimited field.
  FEATURE=$(echo "$line" | awk -F'|' '{gsub(/^ +| +$/, "", $4); print $4}')

  # Trim whitespace
  FEATURE=$(echo "$FEATURE" | xargs)

  if [[ -z "$FEATURE" ]]; then
    continue
  fi

  # Generate a GitHub issue title
  TITLE="FreeCuts: $FEATURE"
  BODY="Acceptance test: verify feature per §2 parity matrix row.

This issue tracks implementation and testing of the feature described in the FreeCuts
feature parity matrix (§2). See docs/parity.md for full context."

  if $DRY_RUN; then
    echo "[$COUNTER] $TITLE"
    echo "    Body: $BODY"
  else
    gh issue create --title "$TITLE" --body "$BODY" --label "parity" --milestone "v0.1.0" 2>/dev/null || \
      echo "WARN: could not create issue for: $FEATURE"
  fi

  COUNTER=$((COUNTER + 1))
done < "$MATRIX"

echo "Done. Processed $((COUNTER - 1)) non‑DROP rows."
