# Run in an interactive Windows desktop session. No registry writes.
param([switch]$Screenshots)
$ErrorActionPreference = 'Stop'
$previous = $env:LRH_CAPTURE_SETTINGS
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $env:LRH_CAPTURE_SETTINGS = if ($Screenshots) { '1' } else { $null }
    cargo test --locked --offline --lib windows::settings::tests::settings_ui_regression -- --ignored --exact --nocapture
    if ($LASTEXITCODE -ne 0) { throw "Settings regression failed ($LASTEXITCODE)" }
} finally {
    $env:LRH_CAPTURE_SETTINGS = $previous
    Pop-Location
}
