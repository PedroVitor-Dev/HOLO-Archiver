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
Copy-Item -LiteralPath (Join-Path $root 'LICENSE'), (Join-Path $root 'docs/studio.md'),
    (Join-Path $root 'docs/components.md'), (Join-Path $root 'benchmarks/components-v1.json') -Destination $package -Force
$commit = & git -C $root rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Cannot identify Studio commit.' }
[IO.File]::WriteAllText((Join-Path $package 'COMMIT'), "$commit`n")
$zip = Join-Path $output 'HOLO-Studio-Windows-x64-offline.zip'
Compress-Archive -Path (Join-Path $package '*') -DestinationPath $zip -Force
foreach ($file in @($zip, (Join-Path $output 'HOLO-Studio-Setup.exe'))) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$file.sha256", "$hash  $([IO.Path]::GetFileName($file))`n")
}
Write-Output $zip
