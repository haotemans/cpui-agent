#!/usr/bin/env bash
set -euo pipefail

REPO="haotemans/cpui-agent"
WORKFLOW="build-windows.yml"
BRANCH="main"
RUN_ID=""
ARTIFACT_NAME="cpui-agent-windows-x64"
OUT_DIR="dist/windows"

usage() {
  cat <<'EOF'
Usage: download-windows-exe.sh [options]

Options:
  --repo <owner/repo>   GitHub repository (default: haotemans/cpui-agent)
  --branch <branch>     Branch to search for latest successful build (default: main)
  --run-id <id>         Specific GitHub Actions run ID
  --out <dir>           Output directory (default: dist/windows)
  -h, --help            Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --repo) REPO="$2"; shift 2 ;;
    --branch) BRANCH="$2"; shift 2 ;;
    --run-id) RUN_ID="$2"; shift 2 ;;
    --out) OUT_DIR="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 1 ;;
  esac
done

if ! command -v gh >/dev/null 2>&1; then
  echo "Error: GitHub CLI (gh) is required." >&2
  exit 1
fi

if [[ -z "$RUN_ID" ]]; then
  echo "Looking up latest successful '$WORKFLOW' run on branch '$BRANCH' in $REPO..."
  RUN_ID="$(gh run list \
    -R "$REPO" \
    --workflow "$WORKFLOW" \
    --branch "$BRANCH" \
    --status success \
    --limit 1 \
    --json databaseId \
    --jq '.[0].databaseId // empty')"
  if [[ -z "$RUN_ID" ]]; then
    echo "Error: no successful '$WORKFLOW' run found on branch '$BRANCH' in $REPO." >&2
    exit 1
  fi
  echo "Selected run #$RUN_ID"
fi

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

echo "Downloading artifact '$ARTIFACT_NAME' from run #$RUN_ID into '$OUT_DIR'..."
gh run download "$RUN_ID" -R "$REPO" -n "$ARTIFACT_NAME" -D "$OUT_DIR"

if [[ -f "$OUT_DIR/SHA256SUMS.txt" ]] && command -v sha256sum >/dev/null 2>&1; then
  echo "Verifying SHA-256 checksums..."
  (cd "$OUT_DIR" && sha256sum -c SHA256SUMS.txt)
fi

echo ""
echo "Ready: $OUT_DIR/cpui-agent.exe"
