$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$ReleaseExe = Join-Path $RepoRoot "target\release\wattpeek.exe"
$InstallDir = Join-Path $env:LOCALAPPDATA "WattPeek"
$TargetExe = Join-Path $InstallDir "wattpeek.exe"

if (-not (Test-Path $ReleaseExe)) {
    Write-Host "Building WattPeek (release)..."
    Push-Location $RepoRoot
    try {
        cargo build --release -p wattpeek
    } finally {
        Pop-Location
    }
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Force $ReleaseExe $TargetExe

$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenuDir "WattPeek.lnk"
$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut($ShortcutPath)
$Shortcut.TargetPath = $TargetExe
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.Description = "WattPeek — монитор заряда беспроводных устройств"
$Shortcut.Save()

Write-Host "Installed: $TargetExe"
Write-Host "Start Menu shortcut created: $ShortcutPath"
