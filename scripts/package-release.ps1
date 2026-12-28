param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$Icon = "$PSScriptRoot/../assets/tray-icon.ico"
)
$ErrorActionPreference = 'Stop'
$exe = 'league-ready-hotkeys.exe'
$zip = 'league-ready-hotkeys-windows-x64.zip'
$reader = [IO.BinaryReader]::new([IO.File]::OpenRead((Resolve-Path -LiteralPath $Binary).Path))
try {
    $reader.BaseStream.Position = 0x3c
    $reader.BaseStream.Position = $reader.ReadUInt32()
    if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
        throw 'Expected a Windows x64 executable.'
    }
} finally { $reader.Dispose() }

$stage = Join-Path $OutputDirectory ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path "$stage/assets" -Force | Out-Null
try {
    Copy-Item -LiteralPath $Binary -Destination "$stage/$exe"
    Copy-Item -LiteralPath $Icon -Destination "$stage/assets/tray-icon.ico"
    Compress-Archive -LiteralPath "$stage/$exe","$stage/assets" -DestinationPath "$OutputDirectory/$zip" -Force
    Copy-Item -LiteralPath "$stage/$exe" -Destination "$OutputDirectory/$exe" -Force
    Expand-Archive -LiteralPath "$OutputDirectory/$zip" -DestinationPath "$stage/check"
    foreach ($file in @($exe, 'assets/tray-icon.ico')) {
        if ((Get-FileHash -LiteralPath "$stage/$file").Hash -ne (Get-FileHash -LiteralPath "$stage/check/$file").Hash) {
            throw "Archive mismatch for $file"
        }
    }
    $lines = foreach ($file in @($exe,$zip)) {
        $hash = (Get-FileHash -LiteralPath "$OutputDirectory/$file" -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $file"
    }
    $lines | Set-Content -LiteralPath "$OutputDirectory/SHA256SUMS.txt" -Encoding ascii
    $lines
} finally {
    $root = (Resolve-Path -LiteralPath $OutputDirectory).Path
    $temp = (Resolve-Path -LiteralPath $stage).Path
    if ([IO.Path]::GetDirectoryName($temp) -eq $root) {
        Remove-Item -LiteralPath $temp -Recurse -Force
    }
}
