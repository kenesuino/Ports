[CmdletBinding()]
param(
    [switch]$SkipCargoBuild
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Push-Location $RepoRoot
try {
    if (-not $SkipCargoBuild) {
        Write-Host "Building release binary..." -ForegroundColor Cyan
        cargo build --release
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    }

    $ExePath = Join-Path $RepoRoot "target\release\ports-rust.exe"
    if (-not (Test-Path $ExePath)) {
        throw "Release binary not found at $ExePath"
    }

    $IcoSource = Get-ChildItem (Join-Path $RepoRoot "target\release\build") -Recurse -File -Filter "ports.ico" |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if (-not $IcoSource) {
        throw "Generated ports.ico not found under target\release\build"
    }

    $IconPath = Join-Path $RepoRoot "target\release\ports.ico"
    Copy-Item -Path $IcoSource.FullName -Destination $IconPath -Force

    $IsccCandidates = @(
        (Get-Command "ISCC.exe" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"),
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe")
    ) | Where-Object { $_ -and (Test-Path $_) }

    $Iscc = $IsccCandidates | Select-Object -First 1
    if (-not $Iscc) {
        throw "Inno Setup 6 compiler (ISCC.exe) not found. Install Inno Setup 6 and retry."
    }

    $CargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
    $AppVersion = "0.2.0"
    if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
        $AppVersion = $Matches[1]
    }

    $OutputDir = Join-Path $RepoRoot "dist"
    New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null

    $IssPath = Join-Path $PSScriptRoot "ports.iss"
    Write-Host "Compiling Windows installer with $Iscc..." -ForegroundColor Cyan
    & $Iscc `
        "/DAppVersion=$AppVersion" `
        "/DRepoRoot=$RepoRoot" `
        "/DExePath=$ExePath" `
        "/DIconPath=$IconPath" `
        "/DOutputDir=$OutputDir" `
        $IssPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE"
    }

    $SetupExe = Join-Path $OutputDir "Ports-Setup-$AppVersion.exe"
    if (-not (Test-Path $SetupExe)) {
        throw "Expected installer output not found at $SetupExe"
    }

    $Info = Get-Item $SetupExe
    Write-Host ("Installer built: {0} ({1:N2} MB)" -f $Info.FullName, ($Info.Length / 1MB)) -ForegroundColor Green

    $Hash = (Get-FileHash -Path $SetupExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $ShaPath = "$SetupExe.sha256"
    "$Hash  $($Info.Name)" | Set-Content -Path $ShaPath -Encoding ascii -NoNewline
    Write-Host ("SHA-256 checksum written: {0}" -f $ShaPath) -ForegroundColor Green
} finally {
    Pop-Location
}
