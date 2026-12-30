# Tools

Utility scripts for building, downloading cloud artifacts, and verifying **CPUI Agent**.

| Script | Platform | Purpose |
| --- | --- | --- |
| `build-windows-cross.sh` | Linux | Cross-compile standalone Windows x64 `cpui-agent.exe` (`x86_64-pc-windows-gnu`), package ZIP + `SHA256SUMS.txt` into `dist/windows/`, and verify GUI subsystem & zero MinGW DLL dependencies. |
| `download-windows-exe.ps1` | Windows (PowerShell) | Download `cpui-agent.exe` from the latest successful `build-windows.yml` Actions run (or fall back automatically to the latest GitHub Release / pre-release) and verify `SHA256SUMS.txt`. |
| `download-windows-exe.sh` | Linux / macOS / Git Bash | Bash equivalent of `download-windows-exe.ps1` using `gh`. |
| `smoke-test-linux.sh` | Linux | Launch `./target/debug/cpui-agent` under `xvfb-run` for 3 seconds and verify clean startup (exit code `124`). |

## Prerequisites

- `download-windows-exe.*` requires the [GitHub CLI (`gh`)](https://cli.github.com/) signed in with access to `haotemans/cpui-agent`.
- `build-windows-cross.sh` requires `gcc-mingw-w64-x86-64`, `binutils-mingw-w64-x86-64`, `zip`, and `rustup target add x86_64-pc-windows-gnu`.
- `smoke-test-linux.sh` requires `xvfb-run` and a built `./target/debug/cpui-agent` binary.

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
# Cross-compile standalone Windows x64 cpui-agent.exe on Linux
./tools/build-windows-cross.sh

# Download from latest Actions run or Release fallback
./tools/download-windows-exe.sh
./tools/download-windows-exe.sh --release v0.1.0-mvp
./tools/download-windows-exe.sh --branch feat/cpui-mvp

# Local Linux headless desktop launch smoke test
cargo build -p cpui-agent-app
./tools/smoke-test-linux.sh
```
