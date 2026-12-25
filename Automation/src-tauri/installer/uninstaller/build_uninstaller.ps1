<#
.SYNOPSIS
  Builds the standalone two-mode FerroDesk Uninstall.exe via NSIS (makensis.exe).

.DESCRIPTION
  Compiles `uninstall.nsi` in this directory to `Uninstall.exe`. When `Uninstall.exe` exists
  prior to running `npm run tauri build`, `installer/hooks.nsh` automatically embeds it into
  the per-machine NSIS installer and registers it as the Windows Add/Remove Programs uninstaller.
#>
[CmdletBinding()]
param(
    [string]$MakeNsisPath = ""
)

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$nsiFile   = Join-Path $scriptDir "uninstall.nsi"
$outExe    = Join-Path $scriptDir "Uninstall.exe"

if (-not (Test-Path $nsiFile)) {
    Write-Error "Missing NSIS script: $nsiFile"
    exit 1
}

function Resolve-MakeNsis {
    param([string]$Hint)
    if ($Hint -and (Test-Path $Hint)) { return $Hint }

    $cmd = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $tauriNsisCandidates = @()
    $tauriCacheRoot = Join-Path $env:LOCALAPPDATA "tauri"
    if (Test-Path $tauriCacheRoot) {
        $tauriNsisCandidates = @(Get-ChildItem -Path $tauriCacheRoot -Directory -Filter "NSIS*" -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending |
            ForEach-Object { Join-Path $_.FullName "makensis.exe" })
    }

    $candidates = @(@(
        $(if ($env:NSIS_PATH) { Join-Path $env:NSIS_PATH "makensis.exe" }),
        (Join-Path $env:LOCALAPPDATA "tauri\NSIS\makensis.exe")
    ) + $tauriNsisCandidates + @(
        "C:\Program Files (x86)\NSIS\makensis.exe",
        "C:\Program Files\NSIS\makensis.exe"
    ) | Where-Object { $_ -and (Test-Path $_) })

    if ($candidates.Count -gt 0) { return $candidates[0] }
    return $null
}

$makensis = Resolve-MakeNsis -Hint $MakeNsisPath
if (-not $makensis) {
    Write-Host "[ERROR] makensis.exe (NSIS 3.x) not found." -ForegroundColor Red
    Write-Host "Install NSIS (e.g., winget install NSIS.NSIS) or run 'npm run tauri build' once so Tauri caches NSIS in %LOCALAPPDATA%\tauri\NSIS." -ForegroundColor Yellow
    exit 2
}

Write-Host "[FerroDesk] Compiling two-mode uninstaller using: $makensis" -ForegroundColor Cyan
Push-Location $scriptDir
try {
    & $makensis "/INPUTCHARSET" "UTF8" "/V3" $nsiFile
    if ($LASTEXITCODE -ne 0) {
        Write-Error "makensis failed with exit code $LASTEXITCODE"
        exit $LASTEXITCODE
    }
} finally {
    Pop-Location
}

if (-not (Test-Path $outExe)) {
    Write-Error "Expected output binary was not produced: $outExe"
    exit 1
}

$sizeKb = [math]::Round(((Get-Item $outExe).Length / 1KB), 1)
Write-Host "[OK] Built $outExe ($sizeKb KB)" -ForegroundColor Green
exit 0
