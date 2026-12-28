$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '..'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root/target" }
$dist = Join-Path $target 'dist'
$work = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    $files = @('league-ready-hotkeys.exe','league-ready-hotkeys-windows-x64.zip')
    $sums = Get-Content -LiteralPath "$dist/SHA256SUMS.txt"
    foreach ($name in $files) {
        $hash = (Get-FileHash -LiteralPath "$dist/$name" -Algorithm SHA256).Hash
        if ("$hash  $name" -notin $sums) { throw "Invalid checksum for $name" }
    }
    Expand-Archive -LiteralPath "$dist/$($files[1])" -DestinationPath "$work/bundle"
    foreach ($name in @('league-ready-hotkeys.exe','assets/tray-icon.ico')) {
        if (!(Test-Path -LiteralPath "$work/bundle/$name" -PathType Leaf)) { throw "Missing $name" }
    }
    Push-Location $work
    try {
        & "$work/bundle/league-ready-hotkeys.exe" --check-binding F1
        if ($LASTEXITCODE) { throw 'Extracted executable failed' }
    } finally { Pop-Location }

    $rejected = $false
    try {
        & "$PSScriptRoot/package-release.ps1" -Binary "$dist/league-ready-hotkeys.exe" -OutputDirectory "$work/bad" -Icon "$work/missing.ico"
    } catch [System.Management.Automation.ItemNotFoundException] { $rejected = $true }
    if (!$rejected -or (Test-Path "$work/bad/SHA256SUMS.txt")) { throw 'Missing icon was accepted' }

    # Simulate a failing native command in a child scope. No real build runs.
    & {
        function cargo { $global:LASTEXITCODE = 19 }
        try { & "$PSScriptRoot/validate-release.ps1" }
        catch {
            if ($_.Exception.Message -like 'cargo fmt*failed (19)') { return }
            throw
        }
        throw 'Cargo error was ignored'
    }
    $global:LASTEXITCODE = 0
    Write-Output 'Release checks passed including missing asset and failed Cargo command.'
} finally {
    $dir = (Resolve-Path -LiteralPath $work).Path
    if ([IO.Path]::GetDirectoryName($dir) -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath())) {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
}
