#!/usr/bin/env bash
set -euo pipefail

REPO="haotemans/cpui-agent"
WORKFLOW="build-windows.yml"
BRANCH="main"
RUN_ID=""
RELEASE_TAG=""
ARTIFACT_NAME=""
OUT_DIR="dist/windows"

usage() {
  cat <<'EOF'
Usage: download-windows-exe.sh [options]

Options:
  --repo <owner/repo>   GitHub repository (default: haotemans/cpui-agent)
  --branch <branch>     Branch to search for latest successful Actions build (default: main)
  --run-id <id>         Specific GitHub Actions run ID
  --release <tag>       Specific GitHub Release tag (or "latest", including pre-releases)
  --artifact <name>     Override the detected Actions artifact name
  --out <dir>           Output directory (default: dist/windows)
  -h, --help            Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --repo) REPO="$2"; shift 2 ;;
    --branch) BRANCH="$2"; shift 2 ;;
    --run-id) RUN_ID="$2"; shift 2 ;;
    --release) RELEASE_TAG="$2"; shift 2 ;;
    --artifact) ARTIFACT_NAME="$2"; shift 2 ;;
    --out) OUT_DIR="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 1 ;;
  esac
done

if ! command -v gh >/dev/null 2>&1; then
  echo "Error: GitHub CLI (gh) is required." >&2
  exit 1
fi

resolve_latest_release() {
  gh release list -R "$REPO" --limit 1 --json tagName --jq '.[0].tagName // empty' 2>/dev/null || true
}

MODE=""
if [[ -n "$RUN_ID" ]]; then
  MODE="run"
elif [[ -n "$RELEASE_TAG" ]]; then
  MODE="release"
  if [[ "$RELEASE_TAG" == "latest" ]]; then
    RELEASE_TAG="$(resolve_latest_release)"
    if [[ -z "$RELEASE_TAG" ]]; then
      echo "Error: no GitHub Releases found in $REPO." >&2
      exit 1
    fi
  fi
else
  echo "Looking up latest successful '$WORKFLOW' run on branch '$BRANCH' in $REPO..."
  RUN_ID="$(gh run list \
    -R "$REPO" \
    --workflow "$WORKFLOW" \
    --branch "$BRANCH" \
    --status success \
    --limit 1 \
    --json databaseId \
    --jq '.[0].databaseId // empty' 2>/dev/null || true)"
  if [[ -n "$RUN_ID" ]]; then
    MODE="run"
    echo "Selected Actions run #$RUN_ID"
  else
    echo "No successful Actions run found on '$BRANCH'; falling back to latest GitHub Release..."
    RELEASE_TAG="$(resolve_latest_release)"
    if [[ -z "$RELEASE_TAG" ]]; then
      echo "Error: neither a successful '$WORKFLOW' run on '$BRANCH' nor a GitHub Release was found in $REPO." >&2
      exit 1
    fi
    MODE="release"
    echo "Selected Release tag '$RELEASE_TAG'"
  fi
fi

mkdir -p "$OUT_DIR"
if [[ -n "$(ls -A "$OUT_DIR")" ]]; then
  echo "Error: choose a fresh --out directory to preserve the files in '$OUT_DIR'." >&2
  exit 1
fi

if [[ "$MODE" == "run" ]]; then
  if [[ -z "$ARTIFACT_NAME" ]]; then
    names="$(gh api "repos/$REPO/actions/runs/$RUN_ID/artifacts" --jq '.artifacts[].name')"
    for name in stacksail-windows-x64 cpui-agent-windows-x64; do
      if grep -Fxq "$name" <<< "$names"; then
        ARTIFACT_NAME="$name"
        break
      fi
    done
    if [[ -z "$ARTIFACT_NAME" ]]; then
      echo "Error: no Windows artifact in run #$RUN_ID." >&2
      exit 1
    fi
  fi
  echo "Downloading artifact '$ARTIFACT_NAME' from run #$RUN_ID into '$OUT_DIR'..."
  gh run download "$RUN_ID" -R "$REPO" -n "$ARTIFACT_NAME" -D "$OUT_DIR"
else
  echo "Downloading assets from release '$RELEASE_TAG' into '$OUT_DIR'..."
  gh release download "$RELEASE_TAG" -R "$REPO" -D "$OUT_DIR" --clobber
fi

echo "Verifying SHA-256 checksums..."
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$OUT_DIR" && sha256sum -c SHA256SUMS.txt)
else
  (cd "$OUT_DIR" && shasum -a 256 -c SHA256SUMS.txt)
fi

for exe in stacksail.exe cpui-agent.exe; do
  if [[ -f "$OUT_DIR/$exe" ]] && awk -v exe="$exe" '$2 == exe { found = 1 } END { exit !found }' "$OUT_DIR/SHA256SUMS.txt"; then
    echo "Ready: $OUT_DIR/$exe"
    exit 0
  fi
done
echo "Error: missing executable checksum." >&2
exit 1
