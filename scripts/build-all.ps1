# Full build: every component into payload\, then DebloatedXP.exe with all of them embedded (one self-contained exe).
#   powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
# Close a running DebloatedXP.exe first.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
}
& "$PSScriptRoot\build-plugins.ps1"
Push-Location $root
try { cargo build --release -p debloatedxp; if ($LASTEXITCODE) { throw 'DebloatedXP launcher build failed' } } finally { Pop-Location }
Write-Host "done: $root\target\release\DebloatedXP.exe"
