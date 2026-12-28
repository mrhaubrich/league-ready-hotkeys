# Requires a native x64 MSVC Rust toolchain. Run with PowerShell 7.
$ErrorActionPreference = 'Stop'
function Invoke-CheckedCargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $args failed ($LASTEXITCODE)" }
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    $version = rustc -vV
    if ($LASTEXITCODE -ne 0 -or $version -notcontains 'host: x86_64-pc-windows-msvc') {
        throw 'Use the x86_64-pc-windows-msvc toolchain.'
    }
    if ($env:CARGO_BUILD_TARGET) { throw 'Clear CARGO_BUILD_TARGET for native validation.' }
    Invoke-CheckedCargo fmt --all '--' --check
    Invoke-CheckedCargo clippy --locked --all-targets '--' -D warnings
    Invoke-CheckedCargo test --locked --all-targets
    Invoke-CheckedCargo build --locked --release
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $binary = Join-Path $target 'release/league-ready-hotkeys.exe'
    & "$PSScriptRoot/package-release.ps1" -Binary $binary -OutputDirectory (Join-Path $target 'dist')
} finally {
    Pop-Location
}
