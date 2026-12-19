# Builds every DebloatedXP component (WinRust plugins, DXP Files, DXP Wallpaper) and copies payload.txt into payload\.
#   powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
}
function Build([string]$dir, [string[]]$a) {
    Push-Location $dir
    try { cargo build --release @a; if ($LASTEXITCODE) { throw "cargo build failed in $dir" } } finally { Pop-Location }
}
Build $root '--workspace', '--exclude', 'debloatedxp' # the launcher embeds payload\, so it is built after the copy
Build "$root\plugins\rust-search" @()                 # outside the workspace (needs panic = unwind)
Build "$root\apps\dxp-files" '-p', 'rf-app', '-p', 'rf-dialog', '-p', 'rf-shellguard', '-p', 'rf-elevate'
Build "$root\apps\dxp-wallpaper" '-p', 'litewall-ui', '-p', 'litewall-runtime'
New-Item -ItemType Directory -Force "$root\payload" | Out-Null
foreach ($l in Get-Content "$root\payload.txt") {
    if ($l -match '^\s*(#|$)') { continue }
    $name, $src = $l -split '=', 2
    Copy-Item (Join-Path $root $src.Trim()) (Join-Path "$root\payload" $name.Trim()) -Force
}
Write-Host "payload\ refreshed"
