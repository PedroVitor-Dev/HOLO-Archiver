param([switch]$SkipExplorerDrop, [string]$GameToolsDir)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'game-payload.ps1')
$gameFiles = @(Resolve-GamePayload $GameToolsDir)
& (Join-Path $PSScriptRoot 'build.ps1') -ExplorerDrop:(-not $SkipExplorerDrop) -GameToolsDir $GameToolsDir | Out-Null
$root = Split-Path -Parent $PSScriptRoot
$output = Join-Path $root 'target\studio'
$package = Join-Path $output 'offline'
New-Item -ItemType Directory -Path $package -Force | Out-Null
foreach ($name in @('HoloStudio.exe', 'holo.exe')) {
    Copy-Item -LiteralPath (Join-Path $output $name) -Destination $package -Force
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'setup.ps1') -Destination $package -Force
Copy-Item -LiteralPath (Join-Path $root 'LICENSE'), (Join-Path $root 'docs/studio.md'),
    (Join-Path $root 'docs/cli.md'), (Join-Path $root 'docs/compatibilidade.md'), (Join-Path $root 'docs/format-v0.8.md'), (Join-Path $root 'docs/snapshots.md'),
    (Join-Path $root 'docs/chameleon.md'), (Join-Path $root 'docs/REVERSE_ENGINE.md'),
    (Join-Path $root 'docs/components.md'), (Join-Path $root 'benchmarks/components-v1.json'),
    (Join-Path $root 'CHANGELOG.md') -Destination $package -Force
$gameFiles | ForEach-Object { Copy-Item -LiteralPath $_ -Destination $package -Force }
$commit = & git -C $root rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Cannot identify Studio commit.' }
[IO.File]::WriteAllText((Join-Path $package 'COMMIT'), "$commit`n")
$zip = Join-Path $output 'HOLO-Studio-Windows-x64-offline.zip'
$members = @('HoloStudio.exe', 'holo.exe', 'setup.ps1', 'LICENSE', 'COMMIT', 'studio.md', 'cli.md',
    'compatibilidade.md', 'format-v0.8.md', 'snapshots.md', 'chameleon.md', 'REVERSE_ENGINE.md',
    'components.md', 'components-v1.json', 'CHANGELOG.md')
$members += @($gameFiles | ForEach-Object { [IO.Path]::GetFileName($_) })
if (!$SkipExplorerDrop) {
    Copy-Item -LiteralPath (Join-Path $output 'HoloExplorer.dll') -Destination $package -Force
    $members += 'HoloExplorer.dll'
}
Compress-Archive -LiteralPath ($members | ForEach-Object { Join-Path $package $_ }) -DestinationPath $zip -Force
foreach ($file in @($zip, (Join-Path $output 'HOLO-Studio-Setup.exe'))) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$file.sha256", "$hash  $([IO.Path]::GetFileName($file))`n")
}
Write-Output $zip
