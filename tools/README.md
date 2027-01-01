# Tools

Utility scripts for building, downloading cloud artifacts, and verifying **易 (Yi)**.

Run all compilation and build-dependent checks in the cloud. For local debugging, [download the build for your commit](../README.md#quick-start) and run the verified executable directly. Use a fresh output directory. Both downloaders also recognize the legacy `cpui-agent-windows-x64` artifact and display the verified executable path for the selected build.

| Script | Platform | Purpose |
| --- | --- | --- |
| `build-windows-cross.sh` | Linux cloud runner | Cross-compile standalone Windows x64 `yi.exe` (`x86_64-pc-windows-gnu`), package ZIP + `SHA256SUMS.txt` into `dist/windows/`, and verify GUI subsystem & zero MinGW DLL dependencies. |
| `download-windows-exe.ps1` | Windows (PowerShell) | Download `yi.exe` from the latest successful `build-windows.yml` Actions run (or fall back automatically to the latest GitHub Release / pre-release) and verify `SHA256SUMS.txt`. |
| `download-windows-exe.sh` | Linux / macOS / Git Bash | Bash equivalent of `download-windows-exe.ps1` using `gh`. |
| `smoke-test-linux.sh` | Linux cloud runner | Launch `./target/debug/yi` under `xvfb-run` for 3 seconds and verify clean startup (exit code `124`). |

## Prerequisites

- `download-windows-exe.*` requires the [GitHub CLI (`gh`)](https://cli.github.com/) signed in with access to `haotemans/cpui-agent`.
- `build-windows-cross.sh` requires `gcc-mingw-w64-x86-64`, `binutils-mingw-w64-x86-64`, `zip`, and `rustup target add x86_64-pc-windows-gnu`.
- `smoke-test-linux.sh` requires `xvfb`, `libxkbcommon-x11-0` (Ubuntu package names), and a built `./target/debug/yi` binary on the cloud runner.

## Usage

### Windows (PowerShell)

```powershell
# Download latest successful Actions build on main (auto-falls back to latest Release)
.\tools\download-windows-exe.ps1

# Download directly from a GitHub Release tag (or "latest")
.\tools\download-windows-exe.ps1 -Release v0.1.0-mvp

# Download from a feature branch or specific workflow run ID
.\tools\download-windows-exe.ps1 -Branch feat/cpui-mvp
.\tools\download-windows-exe.ps1 -RunId 123456789 -OutDir .\dist\custom
```

### Linux / macOS / Git Bash

```bash
# Download a specific Actions build for local debugging
./tools/download-windows-exe.sh --run-id 123456789 --out dist/windows-123456789

# Download from latest Actions run or Release fallback
./tools/download-windows-exe.sh
./tools/download-windows-exe.sh --release v0.1.0-mvp
./tools/download-windows-exe.sh --branch feat/cpui-mvp
```

### Windows desktop resources

The editable Yi mark is `crates/cpui-agent-app/assets/yi.svg`. The fish share one SVG group. Rotate it a half turn about (128, 128) and swap black and white for the second fish. Keep the outer rim visible on light and dark backgrounds. The CPUI window and workspace use the 256 px `icon.png`. The toolbar caches quarter turns of this bitmap for worker and reviewer handoffs. The Windows cloud build embeds the corresponding multi-size `icon.ico` and the Cargo package version in the executable via `assets/windows.rc`. MSVC uses the Windows SDK resource compiler. The Linux cross-build script sets `WINDRES` to the MinGW-w64 resource compiler by default.

### Linux cloud runner only

```bash
# Cross-compile standalone Windows x64 yi.exe
./tools/build-windows-cross.sh

# Headless desktop launch smoke test
cargo build -p cpui-agent-app
./tools/smoke-test-linux.sh
```
