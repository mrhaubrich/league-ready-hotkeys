$ErrorActionPreference = 'Stop'
$docs = Join-Path $PSScriptRoot '../docs'
$page = Get-Content -Raw -LiteralPath (Join-Path $docs 'index.html')
foreach ($literal in @('league-ready-hotkeys-windows-x64.zip', 'Configure hotkeys', 'Live picks and bans are disabled', 'not endorsed by Riot Games', 'actions/workflows/ci.yml', 'releases')) {
    if (!$page.Contains($literal)) { throw "Missing website information: $literal" }
}
foreach ($anchor in [regex]::Matches($page, 'href="#([^"]+)"')) {
    if (!$page.Contains('id="' + $anchor.Groups[1].Value + '"')) { throw 'Invalid section link' }
}
foreach ($name in 'settings.png','picker.png') {
    if (!$page.Contains('src="' + $name + '"') -or !$page.Contains('href="' + $name + '"')) { throw "Missing image link $name" }
    $image = [IO.File]::ReadAllBytes((Join-Path $docs $name))
    if ([Convert]::ToHexString($image[0..7]) -ne '89504E470D0A1A0A') { throw "Invalid PNG $name" }
}
if ((Get-FileHash (Join-Path $docs 'settings.png')).Hash -eq (Get-FileHash (Join-Path $docs 'picker.png')).Hash) { throw 'Screenshots must be distinct' }
if (!(Test-Path -LiteralPath (Join-Path $docs 'riot.txt') -PathType Leaf)) { throw 'Missing Riot verification file' }
Write-Output 'Installation guide, navigation, images and verification file checked.'
