# Build the Larp launcher on Windows.
param(
    [switch]$Debug,
    [switch]$Run,
    [switch]$InstallShortcut
)

$ErrorActionPreference = "Stop"
Set-Location -Path $PSScriptRoot

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "cargo is not installed. Install rustup from https://rustup.rs"
}

if ($Debug) {
    cargo build
} else {
    cargo build --release
}
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$profileDir = if ($Debug) { "debug" } else { "release" }
$bin = Join-Path $PSScriptRoot "target\$profileDir\llauncher.exe"
Write-Host ""
Write-Host "built: $bin"

if ($InstallShortcut) { & $bin --install-shortcut }
if ($Run) { & $bin }
