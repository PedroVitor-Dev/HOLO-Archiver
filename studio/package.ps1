$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'build.ps1') | Out-Null
$root = Split-Path -Parent $PSScriptRoot
$output = Join-Path $root 'target\studio'
$package = Join-Path $output 'offline'
New-Item -ItemType Directory -Path $package -Force | Out-Null
foreach ($name in @('HoloStudio.exe', 'holo.exe')) {
    Copy-Item -LiteralPath (Join-Path $output $name) -Destination $package -Force
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'setup.ps1') -Destination $package -Force
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $package -Force
$zip = Join-Path $output 'HOLO-Studio-Windows-x64-offline.zip'
Compress-Archive -Path (Join-Path $package '*') -DestinationPath $zip -Force
Write-Output $zip
