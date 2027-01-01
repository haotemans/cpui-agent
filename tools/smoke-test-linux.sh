#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-./target/debug/cpui-agent}"
if [[ ! -x "$BIN" ]]; then
  echo "Error: binary not found or not executable: $BIN" >&2
  echo "Build it first with: cargo build -p cpui-agent-app" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d /tmp/cpui-agent-smoke-XXXXXX)"
STDERR_LOG="$TMP_DIR/stderr.log"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

set +e
timeout 3s xvfb-run -a "$BIN" --data-dir "$TMP_DIR/data" 2>"$STDERR_LOG"
RC=$?
set -e

if [[ "$RC" -ne 124 ]]; then
  echo "Smoke test FAILED: expected exit code 124 (timeout), got $RC" >&2
  if [[ -s "$STDERR_LOG" ]]; then
    echo "--- stderr ---" >&2
    cat "$STDERR_LOG" >&2
  fi
  exit 1
fi

if [[ -s "$STDERR_LOG" ]]; then
  echo "Smoke test WARNING: unexpected stderr output:" >&2
  cat "$STDERR_LOG" >&2
  exit 1
fi

echo "Smoke test PASSED: $BIN stayed running cleanly under Xvfb until timeout (exit 124)."
