$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
$output = Join-Path $root 'target\studio'
$exe = Join-Path $output 'HoloStudio.exe'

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
        '[assembly: System.Reflection.AssemblyCopyright("GPL-3.0-only")]',
        "[assembly: System.Reflection.AssemblyVersion(""$version.0"")]",
        "[assembly: System.Reflection.AssemblyFileVersion(""$version.0"")]",
        "[assembly: System.Reflection.AssemblyInformationalVersion(""$version"")]"))
    $references = @('System.Windows.Forms.dll', 'System.Xaml.dll', 'WPF\WindowsBase.dll', 'WPF\PresentationCore.dll',
        'WPF\PresentationFramework.dll') | ForEach-Object { '/reference:' + (Join-Path $framework $_) }
    $black = Join-Path $root 'assets\logo\Logo preto SF.png'
    $white = Join-Path $root 'assets\logo\Logo branco SF.png'
    $resources = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.xaml' | Sort-Object Name |
        ForEach-Object { '/resource:' + $_.FullName + ',' + $_.Name })
    $resources += @("/resource:$black,LogoBlack.png", "/resource:$white,LogoWhite.png")
    $sources = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.cs' | Sort-Object Name | ForEach-Object FullName)
    $sources += $assembly
    $icon = Join-Path $output 'HoloStudio.ico'
    & (Join-Path $PSScriptRoot 'icon.ps1') -Logo $white -Destination $icon
    & $compiler /nologo /target:winexe /platform:x64 /codepage:65001 /warnaserror "/out:$exe" "/win32icon:$icon" `
        @references @resources @sources
    if ($LASTEXITCODE -ne 0) { throw 'Studio build failed.' }
    Copy-Item -LiteralPath (Join-Path $root 'target\release\holo.exe') -Destination $output -Force
    Write-Output $exe
}
finally { Pop-Location }
