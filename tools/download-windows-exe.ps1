[CmdletBinding()]
param(
    [string]$Repo = "haotemans/cpui-agent",
    [string]$Workflow = "build-windows.yml",
    [string]$Branch = "main",
    [string]$RunId = "",
    [string]$Release = "",
    [string]$ArtifactName = "",
    [string]$OutDir = "dist/windows"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw "GitHub CLI (gh) is required. Install from https://cli.github.com/ and run 'gh auth login'."
}

function Resolve-LatestReleaseTag {
    param([string]$TargetRepo)
    $relJson = gh release list -R $TargetRepo --limit 1 --json tagName
    if ($LASTEXITCODE -ne 0) {
        return ""
    }
    $rels = $relJson | ConvertFrom-Json
    if ($rels -and $rels.Count -gt 0) {
        return "$($rels[0].tagName)"
    }
    return ""
}

$mode = ""
$selectedRelease = ""

if (-not [string]::IsNullOrWhiteSpace($RunId)) {
    $mode = "run"
} elseif (-not [string]::IsNullOrWhiteSpace($Release)) {
    $mode = "release"
    if ($Release -eq "latest") {
        $selectedRelease = Resolve-LatestReleaseTag -TargetRepo $Repo
        if ([string]::IsNullOrWhiteSpace($selectedRelease)) {
            throw "No GitHub Releases found in $Repo."
        }
    } else {
        $selectedRelease = $Release
    }
} else {
    Write-Host "Looking up latest successful '$Workflow' run on branch '$Branch' in $Repo..."
    $runsJson = gh run list `
        -R $Repo `
        --workflow $Workflow `
        --branch $Branch `
        --status success `
        --limit 1 `
        --json databaseId,headSha,createdAt,url
    if ($LASTEXITCODE -eq 0) {
        $runs = $runsJson | ConvertFrom-Json
        if ($runs -and $runs.Count -gt 0) {
            $RunId = "$($runs[0].databaseId)"
            $mode = "run"
            Write-Host "Selected Actions run #$RunId ($($runs[0].headSha.Substring(0, 7))) — $($runs[0].url)"
        }
    }
    if ([string]::IsNullOrWhiteSpace($mode)) {
        Write-Host "No successful Actions run found on branch '$Branch'; falling back to latest GitHub Release..."
        $selectedRelease = Resolve-LatestReleaseTag -TargetRepo $Repo
        if ([string]::IsNullOrWhiteSpace($selectedRelease)) {
            throw "Neither a successful '$Workflow' run on '$Branch' nor a GitHub Release was found in $Repo."
        }
        $mode = "release"
        Write-Host "Selected Release tag '$selectedRelease'"
    }
}

if (Test-Path -LiteralPath $OutDir) {
    if (!(Test-Path -LiteralPath $OutDir -PathType Container) -or
        (Get-ChildItem -LiteralPath $OutDir -Force | Select-Object -First 1)) {
        throw "Choose a fresh -OutDir to preserve the existing files in '$OutDir'."
    }
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

if ($mode -eq "run") {
    if (!$ArtifactName) {
        # Resolve the name within the selected run, including builds before the rename.
        $names = @(gh api "repos/$Repo/actions/runs/$RunId/artifacts" --jq '.artifacts[].name')
        if ($LASTEXITCODE -ne 0) { throw "Could not list artifacts for run #$RunId." }
        $ArtifactName = "stacksail-windows-x64", "cpui-agent-windows-x64" |
            Where-Object { $_ -in $names } | Select-Object -First 1
        if (!$ArtifactName) { throw "No Windows artifact in run #$RunId." }
    }
    Write-Host "Downloading artifact '$ArtifactName' from run #$RunId into '$OutDir'..."
    gh run download $RunId -R $Repo -n $ArtifactName -D $OutDir
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to download artifact '$ArtifactName' from run #$RunId."
    }
} else {
    Write-Host "Downloading assets from release '$selectedRelease' into '$OutDir'..."
    gh release download $selectedRelease -R $Repo -D $OutDir --clobber
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to download release '$selectedRelease' from $Repo."
    }
}

$sumsPath = Join-Path $OutDir "SHA256SUMS.txt"
if (!(Test-Path -LiteralPath $sumsPath -PathType Leaf)) { throw "Missing SHA256SUMS.txt" }
$verifiedExe = $null
Write-Host "Verifying SHA-256 checksums..."
foreach ($line in Get-Content $sumsPath) {
    if ([string]::IsNullOrWhiteSpace($line)) { continue }
    $parts = $line -split "\s+", 2
    if ($parts.Count -ne 2) { continue }
    $expected = $parts[0].Trim().ToUpperInvariant()
    $fileName = $parts[1].Trim()
    if ($fileName -match '[/\\:]') { throw "Unexpected checksum path: $fileName" }
    $filePath = Join-Path $OutDir $fileName
    if (-not (Test-Path $filePath)) {
        throw "Expected file missing: $filePath"
    }
    $actual = (Get-FileHash -Algorithm SHA256 -Path $filePath).Hash.ToUpperInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch for ${fileName}: expected $expected, got $actual"
    }
    if ($fileName -in "stacksail.exe", "cpui-agent.exe") { $verifiedExe = $fileName }
    Write-Host "  OK  $fileName"
}

if (!$verifiedExe) { throw "Missing executable checksum" }
$exePath = Resolve-Path -LiteralPath (Join-Path $OutDir $verifiedExe)
Write-Host ""
Write-Host "Ready: $exePath"
Write-Host "Run demo with: `"$exePath`" --demo"
