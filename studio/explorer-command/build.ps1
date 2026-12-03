param([string]$Publisher = 'CN=HOLO Archiver', [switch]$BinaryOnly)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$target = Join-Path $root 'target\explorer-command'
$layout = Join-Path $target 'layout'
New-Item -ItemType Directory -Force -Path $layout | Out-Null

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$installation = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$installation) { throw 'Install the Visual Studio C++ x64 build tools and the Windows SDK.' }
$devShell = Join-Path $installation 'Common7\Tools\Launch-VsDevShell.ps1'
$source = Join-Path $PSScriptRoot 'Commands.cpp'
Push-Location $target
try {
    & $devShell -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
    & cl.exe /nologo /LD /MT /EHsc /W4 /WX /utf-8 /std:c++17 "/Fo$target\Commands.obj" $source "/Fe$layout\HoloExplorer.dll" /link /incremental:no /export:DllGetClassObject,PRIVATE /export:DllCanUnloadNow,PRIVATE "/implib:$target\HoloExplorer.lib" shlwapi.lib shell32.lib ole32.lib
    if ($LASTEXITCODE -ne 0) { throw 'HoloExplorer.dll build failed.' }
} finally {
    Pop-Location
}

if ($BinaryOnly) {
    Write-Output (Join-Path $layout 'HoloExplorer.dll')
    return
}

[xml]$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'AppxManifest.xml') -Raw
$cargo = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') { throw 'Cannot read HOLO version.' }
$manifest.Package.Identity.Version = $Matches[1] + '.0'
$manifest.Package.Identity.Publisher = $Publisher
$manifest.Save((Join-Path $layout 'AppxManifest.xml'))

Add-Type -AssemblyName System.Drawing
$logo = [Drawing.Image]::FromFile((Join-Path $root 'assets\logo\Logo branco SF.png'))
try {
    foreach ($asset in @(@('StoreLogo.png',50), @('Logo150.png',150), @('Logo44.png',44))) {
        $size = [int]$asset[1]
        $bitmap = [Drawing.Bitmap]::new($size, $size)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.Clear([Drawing.Color]::FromArgb(28, 33, 47))
            $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $scale = $size * 0.8 / [Math]::Max($logo.Width, $logo.Height)
            $width = [int]($logo.Width * $scale)
            $height = [int]($logo.Height * $scale)
            $graphics.DrawImage($logo, [Drawing.Rectangle]::new(($size - $width) / 2, ($size - $height) / 2, $width, $height))
            $bitmap.Save((Join-Path $layout $asset[0]), [Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $graphics.Dispose()
            $bitmap.Dispose()
        }
    }
} finally {
    $logo.Dispose()
}

Write-Output $layout
