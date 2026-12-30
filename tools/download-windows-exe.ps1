[CmdletBinding()]
param(
    [string]$Repo = "haotemans/cpui-agent",
    [string]$Workflow = "build-windows.yml",
    [string]$Branch = "main",
    [string]$RunId = "",
    [string]$ArtifactName = "cpui-agent-windows-x64",
    [string]$OutDir = "dist/windows"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw "GitHub CLI (gh) is required. Install from https://cli.github.com/ and run 'gh auth login'."
}

if ([string]::IsNullOrWhiteSpace($RunId)) {
    Write-Host "Looking up latest successful '$Workflow' run on branch '$Branch' in $Repo..."
    $runsJson = gh run list `
        -R $Repo `
        --workflow $Workflow `
        --branch $Branch `
        --status success `
        --limit 1 `
        --json databaseId,headSha,createdAt,url
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to list GitHub Actions runs."
    }
    $runs = $runsJson | ConvertFrom-Json
    if (-not $runs -or $runs.Count -eq 0) {
        throw "No successful '$Workflow' run found on branch '$Branch' in $Repo."
    }
    $RunId = "$($runs[0].databaseId)"
    Write-Host "Selected run #$RunId ($($runs[0].headSha.Substring(0, 7))) — $($runs[0].url)"
}

if (Test-Path $OutDir) {
    Remove-Item -Recurse -Force $OutDir
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Write-Host "Downloading artifact '$ArtifactName' from run #$RunId into '$OutDir'..."
gh run download $RunId -R $Repo -n $ArtifactName -D $OutDir
if ($LASTEXITCODE -ne 0) {
    throw "Failed to download artifact '$ArtifactName' from run #$RunId."
}

$sumsPath = Join-Path $OutDir "SHA256SUMS.txt"
if (Test-Path $sumsPath) {
    Write-Host "Verifying SHA-256 checksums..."
    foreach ($line in Get-Content $sumsPath) {
        if ([string]::IsNullOrWhiteSpace($line)) { continue }
        $parts = $line -split "\s+", 2
        if ($parts.Count -ne 2) { continue }
        $expected = $parts[0].Trim().ToUpperInvariant()
        $fileName = $parts[1].Trim()
        $filePath = Join-Path $OutDir $fileName
        if (-not (Test-Path $filePath)) {
            throw "Expected file missing from artifact: $filePath"
        }
        $actual = (Get-FileHash -Algorithm SHA256 -Path $filePath).Hash.ToUpperInvariant()
        if ($actual -ne $expected) {
            throw "SHA-256 mismatch for ${fileName}: expected $expected, got $actual"
        }
        Write-Host "  OK  $fileName"
    }
}

$exePath = Resolve-Path (Join-Path $OutDir "cpui-agent.exe")
Write-Host ""
Write-Host "Ready: $exePath"
Write-Host "Run demo with: `"$exePath`" --demo"
