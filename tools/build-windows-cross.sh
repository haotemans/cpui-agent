#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

TARGET="x86_64-pc-windows-gnu"
OUT_DIR="${OUT_DIR:-dist/windows}"

if command -v x86_64-w64-mingw32-gcc-win32 >/dev/null 2>&1; then
  LINKER="x86_64-w64-mingw32-gcc-win32"
  CROSS_RUSTFLAGS="-C link-arg=-static-libgcc"
elif command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  LINKER="x86_64-w64-mingw32-gcc"
  CROSS_RUSTFLAGS="-C link-arg=-static-libgcc -C link-arg=-Wl,-Bstatic -C link-arg=-lwinpthread -C link-arg=-Wl,-Bdynamic"
else
  echo "Error: MinGW-w64 cross-compiler not found (expected x86_64-w64-mingw32-gcc)." >&2
  echo "Install on Ubuntu/Debian: sudo apt-get install -y gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64 zip" >&2
  exit 1
fi

if ! command -v x86_64-w64-mingw32-objdump >/dev/null 2>&1; then
  echo "Error: x86_64-w64-mingw32-objdump not found (install binutils-mingw-w64-x86-64)." >&2
  exit 1
fi

if ! command -v zip >/dev/null 2>&1; then
  echo "Error: zip not found (install zip)." >&2
  exit 1
fi

echo "Building yi.exe for $TARGET using linker $LINKER..."
echo "RUSTFLAGS=$CROSS_RUSTFLAGS"

WINDRES="${WINDRES:-x86_64-w64-mingw32-windres}" \
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$LINKER" \
RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }$CROSS_RUSTFLAGS" \
  cargo build --release -p cpui-agent-app --target "$TARGET"

EXE_SRC="target/$TARGET/release/yi.exe"
if [[ ! -f "$EXE_SRC" ]]; then
  echo "Error: expected binary not found at $EXE_SRC" >&2
  exit 1
fi

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"
cp "$EXE_SRC" "$OUT_DIR/yi.exe"

echo "Packaging $OUT_DIR/yi-windows-x64.zip..."
sed 's|crates/cpui-agent-app/assets/icon.png|icon.png|g' README.md > "$OUT_DIR/README.md"
zip -q -9 -j "$OUT_DIR/yi-windows-x64.zip" "$OUT_DIR/yi.exe" "$OUT_DIR/README.md" crates/cpui-agent-app/assets/icon.png
rm -f "$OUT_DIR/README.md"

(cd "$OUT_DIR" && sha256sum yi.exe yi-windows-x64.zip > SHA256SUMS.txt)

echo ""
echo "=== Binary Verification ==="
file "$OUT_DIR/yi.exe"

OBJDUMP_OUT="$(x86_64-w64-mingw32-objdump -p "$OUT_DIR/yi.exe")"
SUBSYSTEM_LINE="$(printf '%s\n' "$OBJDUMP_OUT" | grep -E '^Subsystem[[:space:]]' | head -n 1 || true)"
echo "$SUBSYSTEM_LINE"
if ! printf '%s\n' "$SUBSYSTEM_LINE" | grep -qE '00000002|Windows GUI'; then
  echo "Error: yi.exe is not marked as Windows GUI subsystem (00000002)." >&2
  exit 1
fi

DLLS="$(printf '%s\n' "$OBJDUMP_OUT" | awk '/DLL Name:/ {print $3}' | sort -u)"
echo "--- Imported DLLs ---"
printf '%s\n' "$DLLS"

BAD_DLLS="$(printf '%s\n' "$DLLS" | grep -iE '^(libgcc|libstdc\+\+|libwinpthread)' || true)"
if [[ -n "$BAD_DLLS" ]]; then
  echo "Error: unexpected non-OS MinGW runtime DLL dependencies found:" >&2
  printf '%s\n' "$BAD_DLLS" >&2
  exit 1
fi

echo "--- Sizes ---"
ls -lh "$OUT_DIR/yi.exe" "$OUT_DIR/yi-windows-x64.zip"
echo "--- SHA-256 ---"
cat "$OUT_DIR/SHA256SUMS.txt"
echo ""
echo "SUCCESS: standalone Windows GUI binary ready at $OUT_DIR/yi.exe"
