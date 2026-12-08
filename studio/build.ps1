param([switch]$StudioOnly, [switch]$ExplorerDrop, [string]$GameToolsDir)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
$output = Join-Path $root 'target\studio'
$exe = Join-Path $output 'HoloStudio.exe'
. (Join-Path $PSScriptRoot 'game-payload.ps1')
$gameFiles = @(Resolve-GamePayload $GameToolsDir)

# The Studio, the engine and the installer share the version from Cargo.toml.
$manifest = [IO.File]::ReadAllText((Join-Path $root 'Cargo.toml'))
if ($manifest -notmatch '(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"') { throw 'Cannot read the package version from Cargo.toml.' }
$version = '{0}.{1}.{2}' -f $Matches[1], $Matches[2], $Matches[3]

Push-Location -LiteralPath $root
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust engine build failed.' }
    New-Item -ItemType Directory -Path $output -Force | Out-Null
    $assembly = Join-Path $output 'StudioVersion.cs'
    [IO.File]::WriteAllLines($assembly, [string[]]@(
        '[assembly: System.Reflection.AssemblyTitle("HOLO Studio")]',
        '[assembly: System.Reflection.AssemblyProduct("HOLO Studio")]',
        '[assembly: System.Reflection.AssemblyDescription("HOLO Studio")]',
        '[assembly: System.Reflection.AssemblyCopyright("AGPL-3.0-only")]',
        "[assembly: System.Reflection.AssemblyVersion(""$version.0"")]",
        "[assembly: System.Reflection.AssemblyFileVersion(""$version.0"")]",
        "[assembly: System.Reflection.AssemblyInformationalVersion(""$version"")]"))
    $references = @('System.Windows.Forms.dll', 'System.Runtime.Serialization.dll', 'System.Net.Http.dll', 'System.Xaml.dll', 'WPF\WindowsBase.dll', 'WPF\PresentationCore.dll',
        'WPF\PresentationFramework.dll') | ForEach-Object { '/reference:' + (Join-Path $framework $_) }
    $black = Join-Path $root 'assets\logo\Logo preto SF.png'
    $white = Join-Path $root 'assets\logo\Logo branco SF.png'
    $resources = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.xaml' | Sort-Object Name |
        ForEach-Object { '/resource:' + $_.FullName + ',' + $_.Name })
    $resources += @("/resource:$black,LogoBlack.png", "/resource:$white,LogoWhite.png")
    $resources += @(Get-ChildItem -LiteralPath (Join-Path $root 'assets\recompile') -Filter '*.png' -File | Sort-Object Name |
        ForEach-Object { '/resource:' + $_.FullName + ',RecompileCover/' + $_.Name })
    # Texts of the Studio in each language, and the engine catalogs that translate holo.exe messages.
    $languages = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'i18n') -Filter '*.json' -File | Sort-Object Name |
        ForEach-Object { '/resource:' + $_.FullName + ',i18n/' + $_.Name })
    $resources += $languages
    $resources += @(Get-ChildItem -LiteralPath (Join-Path $root 'src\lang') -Filter '*.json' -File | Sort-Object Name |
        ForEach-Object { '/resource:' + $_.FullName + ',engine/' + $_.Name })
    # Texts of the recompiled game menus, which the Studio previews and the engine writes into each game.
    $resources += @(Get-ChildItem -LiteralPath (Join-Path $root 'src\reverse\gba\menu-i18n') -Filter '*.json' -File |
        Sort-Object Name | ForEach-Object { '/resource:' + $_.FullName + ',game/' + $_.Name })
    $sources = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.cs' | Sort-Object Name | ForEach-Object FullName)
    $sources += $assembly
    $icon = Join-Path $output 'HoloStudio.ico'
    & (Join-Path $PSScriptRoot 'icon.ps1') -Logo $white -Destination $icon
    & $compiler /nologo /target:winexe /platform:x64 /codepage:65001 /warnaserror "/out:$exe" "/win32icon:$icon" `
        @references @resources @sources
    if ($LASTEXITCODE -ne 0) { throw 'Studio build failed.' }
    Copy-Item -LiteralPath (Join-Path $root 'target\release\holo.exe') -Destination $output -Force

    if ($ExplorerDrop) {
        $library = & (Join-Path $PSScriptRoot 'explorer-command/build.ps1') -BinaryOnly | Select-Object -Last 1
        Copy-Item -LiteralPath $library -Destination $output -Force
    }

    if ($StudioOnly) {
        Write-Output $exe
        return
    }

    # The graphical installer embeds the Studio, the engine, the license and the manual in one executable.
    $setupSources = Join-Path $PSScriptRoot 'setup'
    $setup = Join-Path $output 'HOLO-Studio-Setup.exe'
    $payload = @(
        @((Join-Path $output 'HoloStudio.exe'), 'HoloStudio.exe'), @((Join-Path $output 'holo.exe'), 'holo.exe'),
        @((Join-Path $root 'LICENSE'), 'LICENSE'), @((Join-Path $root 'docs\studio.md'), 'studio.md'),
        @((Join-Path $root 'docs\cli.md'), 'cli.md'), @((Join-Path $root 'docs\compatibilidade.md'), 'compatibilidade.md'),
        @((Join-Path $root 'docs\format-v0.8.md'), 'format-v0.8.md'), @((Join-Path $root 'docs\snapshots.md'), 'snapshots.md'),
        @((Join-Path $root 'docs\chameleon.md'), 'chameleon.md'), @((Join-Path $root 'docs\REVERSE_ENGINE.md'), 'REVERSE_ENGINE.md'),
        @((Join-Path $root 'CHANGELOG.md'), 'CHANGELOG.md'), @((Join-Path $root 'docs\components.md'), 'components.md')
    ) | ForEach-Object { '/resource:' + $_[0] + ',payload/' + $_[1] }
    $payload += @($gameFiles | ForEach-Object { '/resource:' + $_ + ',payload/' + [IO.Path]::GetFileName($_) })
    if ($ExplorerDrop) {
        $payload += "/resource:$output\HoloExplorer.dll,payload/HoloExplorer.dll"
    }
    & $compiler /nologo /target:winexe /platform:x64 /codepage:65001 /warnaserror /define:HOLO_SETUP "/out:$setup" "/win32icon:$icon" `
        @references "/resource:$PSScriptRoot\Theme.xaml,Theme.xaml" "/resource:$setupSources\SetupWindow.xaml,SetupWindow.xaml" `
        "/resource:$black,LogoBlack.png" "/resource:$white,LogoWhite.png" @payload @languages `
        (Join-Path $PSScriptRoot 'Theme.cs') (Join-Path $PSScriptRoot 'WindowCapture.cs') (Join-Path $PSScriptRoot 'Language.cs') `
        (Join-Path $setupSources 'Installer.cs') (Join-Path $setupSources 'Setup.cs') $assembly
    if ($LASTEXITCODE -ne 0) { throw 'Studio installer build failed.' }
    Write-Output $exe
}
finally { Pop-Location }
