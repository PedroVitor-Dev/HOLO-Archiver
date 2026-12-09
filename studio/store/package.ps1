param(
    # Product identity from Partner Center: Package/Identity/Name, Package/Identity/Publisher and
    # Package/Properties/PublisherDisplayName. The defaults only build a local, unsigned test package.
    [string]$Name = 'PedroVitor.HoloStudio',
    [string]$Publisher = 'CN=HOLO Archiver',
    [string]$PublisherDisplayName = 'HOLO Archiver',
    # The app name reserved in Partner Center; the Store rejects any other Package/Properties/DisplayName.
    [string]$DisplayName = 'HOLO Studio',
    # The extracted HOLO-Studio-Windows-x64-offline.zip of the release being published. Its engine, Explorer
    # extension, game components and documents go into the package as they were released.
    [Parameter(Mandatory)][string]$Release,
    [string[]]$Languages = @('pt-BR', 'en-US', 'es-ES', 'fr-FR', 'ar', 'bn', 'hi', 'zh-Hans'),
    [switch]$SkipBuild
)

# Builds HOLO Studio as an MSIX for the Microsoft Store: the same files as HOLO-Studio-Setup.exe, the .holo file
# association, the Explorer verbs and the Windows 11 context menu. Only HoloStudio.exe is built here, from the
# release commit, because a packaged Studio leaves updates to the Store. The Store signs the package on upload.
$ErrorActionPreference = 'Stop'
$studio = Split-Path -Parent $PSScriptRoot
$root = Split-Path -Parent $studio
$output = Join-Path $root 'target\studio'
$layout = Join-Path $root 'target\store\layout'
$Release = (Resolve-Path -LiteralPath $Release).Path
. (Join-Path $studio 'game-payload.ps1')
$released = @('holo.exe', 'HoloExplorer.dll', 'LICENSE', 'CHANGELOG.md', 'studio.md', 'cli.md', 'compatibilidade.md',
    'format-v0.8.md', 'snapshots.md', 'chameleon.md', 'REVERSE_ENGINE.md', 'components.md') + $gamePayload
foreach ($file in $released) {
    if (!(Test-Path -LiteralPath (Join-Path $Release $file) -PathType Leaf)) { throw "The release lacks $file." }
}
$commit = (Get-Content -LiteralPath (Join-Path $Release 'COMMIT') -Raw).Trim()
# The released engine and extension join a Studio built here, so neither may have changed since the release.
git -C $root merge-base --is-ancestor $commit HEAD
if ($LASTEXITCODE -ne 0) { throw "The release commit $commit is not part of this checkout." }
$changed = @(git -C $root diff --name-only $commit HEAD -- src Cargo.toml Cargo.lock studio/explorer-command)
if ($changed.Count -gt 0) { throw "The engine or the Explorer extension changed since the release: $($changed -join ', ')." }

$cargo = [IO.File]::ReadAllText((Join-Path $root 'Cargo.toml'))
if ($cargo -notmatch '(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"') { throw 'Cannot read the package version from Cargo.toml.' }
# The Store reserves the fourth number, so it stays zero.
$version = '{0}.{1}.{2}.0' -f $Matches[1], $Matches[2], $Matches[3]

$kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$makeAppx = Get-ChildItem -LiteralPath $kits -Filter makeappx.exe -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.Directory.Name -eq 'x64' } | Sort-Object FullName -Descending | Select-Object -First 1
if (!$makeAppx) { throw 'Install the Windows SDK: MakeAppx.exe was not found.' }

if (!$SkipBuild) { & (Join-Path $studio 'build.ps1') -StudioOnly | Out-Null }

if (Test-Path -LiteralPath $layout) { Remove-Item -LiteralPath $layout -Recurse -Force }
$assets = Join-Path $layout 'Assets'
New-Item -ItemType Directory -Path $assets -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $output 'HoloStudio.exe') -Destination $layout
foreach ($file in $released) { Copy-Item -LiteralPath (Join-Path $Release $file) -Destination $layout }

[xml]$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'AppxManifest.xml') -Raw -Encoding UTF8
$package = $manifest.Package
$package.Identity.Name = $Name
$package.Identity.Publisher = $Publisher
$package.Identity.Version = $version
$package.Properties.PublisherDisplayName = $PublisherDisplayName
$package.Properties.DisplayName = $DisplayName
$visual = $package.GetElementsByTagName('VisualElements', 'http://schemas.microsoft.com/appx/manifest/uap/windows10')[0]
$visual.SetAttribute('DisplayName', $DisplayName)
$resources = $package.GetElementsByTagName('Resources')[0]
foreach ($language in $Languages) {
    $element = $manifest.CreateElement('Resource', $package.NamespaceURI)
    $element.SetAttribute('Language', $language)
    [void]$resources.AppendChild($element)
}
$manifest.Save((Join-Path $layout 'AppxManifest.xml'))

# The white HOLO mark on the dark tile color of the manifest, with the mark at a share of the shorter side.
Add-Type -AssemblyName System.Drawing
$logo = [Drawing.Image]::FromFile((Join-Path $root 'assets\logo\Logo branco SF.png'))
function Save-Tile([string]$File, [int]$Width, [int]$Height, [double]$Share) {
    $bitmap = [Drawing.Bitmap]::new($Width, $Height, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $graphics.Clear([Drawing.Color]::FromArgb(28, 33, 47))
        $scale = [Math]::Min($Width, $Height) * $Share / [Math]::Max($logo.Width, $logo.Height)
        $w = [int]($logo.Width * $scale); $h = [int]($logo.Height * $scale)
        $graphics.DrawImage($logo, [Drawing.Rectangle]::new([int](($Width - $w) / 2), [int](($Height - $h) / 2), $w, $h))
        $bitmap.Save((Join-Path $assets $File), [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}
try {
    foreach ($scale in @(100, 200)) {
        $factor = $scale / 100
        Save-Tile "Square150x150Logo.scale-$scale.png" (150 * $factor) (150 * $factor) 0.55
        Save-Tile "Wide310x150Logo.scale-$scale.png" (310 * $factor) (150 * $factor) 0.55
        Save-Tile "SmallTile.scale-$scale.png" (71 * $factor) (71 * $factor) 0.6
        Save-Tile "Square44x44Logo.scale-$scale.png" (44 * $factor) (44 * $factor) 0.75
        Save-Tile "StoreLogo.scale-$scale.png" (50 * $factor) (50 * $factor) 0.75
        Save-Tile "FileLogo.scale-$scale.png" (44 * $factor) (44 * $factor) 0.75
    }
    # Taskbar, Start list and file icon sizes. The dark tile stays, as in HoloStudio.ico, because the white
    # mark alone would vanish on a light taskbar.
    foreach ($size in @(16, 24, 32, 48, 256)) {
        Save-Tile "Square44x44Logo.targetsize-$size.png" $size $size 0.8
        Save-Tile "FileLogo.targetsize-$size.png" $size $size 0.8
    }
} finally {
    $logo.Dispose()
}

# resources.pri maps the scale and size variants above to the names in the manifest.
$makePri = Join-Path $makeAppx.DirectoryName 'makepri.exe'
$config = Join-Path $root 'target\store\priconfig.xml'
& $makePri createconfig /cf $config /dq $Languages[0] /pv 10.0.0 /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'MakePri createconfig failed.' }
& $makePri new /pr $layout /cf $config /mn (Join-Path $layout 'AppxManifest.xml') /of (Join-Path $layout 'resources.pri') /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'MakePri failed.' }

$target = Join-Path $root "target\store\HOLO-Studio-$version-x64.msix"
if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target }
& $makeAppx.FullName pack /d $layout /p $target /o | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'MakeAppx failed.' }
Write-Output $target
