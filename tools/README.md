# Tools

Utility scripts for building, downloading cloud artifacts, and verifying **CPUI Agent**.

| Script | Platform | Purpose |
| --- | --- | --- |
| `download-windows-exe.ps1` | Windows (PowerShell) | Download the latest cloud-built `cpui-agent.exe` artifact from GitHub Actions into `dist/windows/` and verify `SHA256SUMS.txt`. |
| `download-windows-exe.sh` | Linux / macOS / Git Bash | Bash equivalent of `download-windows-exe.ps1` using `gh`. |
| `smoke-test-linux.sh` | Linux | Launch `./target/debug/cpui-agent` under `xvfb-run` for 3 seconds and verify clean startup (exit code `124`). |

## Prerequisites

- `download-windows-exe.*` requires the [GitHub CLI (`gh`)](https://cli.github.com/) signed in with access to `haotemans/cpui-agent`.
- `smoke-test-linux.sh` requires `xvfb-run` and a built `./target/debug/cpui-agent` binary.

## Usage

### Windows (PowerShell)

```powershell
# Download latest successful Windows EXE build from main
.\tools\download-windows-exe.ps1

# Download from a feature branch (e.g. feat/cpui-mvp)
.\tools\download-windows-exe.ps1 -Branch feat/cpui-mvp

# Download a specific workflow run ID to a custom folder
.\tools\download-windows-exe.ps1 -RunId 123456789 -OutDir .\dist\custom
```

### Linux / macOS / Git Bash

```bash
./tools/download-windows-exe.sh
./tools/download-windows-exe.sh --branch feat/cpui-mvp
./tools/download-windows-exe.sh --run-id 123456789 --out ./dist/custom

# Local Linux headless desktop launch smoke test
cargo build -p cpui-agent-app
./tools/smoke-test-linux.sh
```
