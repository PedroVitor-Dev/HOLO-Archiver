$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
$output = Join-Path $root 'target\studio'
$exe = Join-Path $output 'HoloStudio.exe'

Push-Location -LiteralPath $root
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust engine build failed.' }
    New-Item -ItemType Directory -Path $output -Force | Out-Null
    $references = @('System.Windows.Forms.dll', 'System.Xaml.dll', 'WPF\WindowsBase.dll', 'WPF\PresentationCore.dll',
        'WPF\PresentationFramework.dll') | ForEach-Object { '/reference:' + (Join-Path $framework $_) }
    $logo = Join-Path $root 'assets\logo\Logo preto SF.png'
    $icon = Join-Path $output 'HoloStudio.ico'
    & (Join-Path $PSScriptRoot 'icon.ps1') -Logo $logo -Destination $icon
    & $compiler /nologo /target:winexe /platform:x64 /codepage:65001 /warnaserror "/out:$exe" "/win32icon:$icon" `
        @references "/resource:$PSScriptRoot\MainWindow.xaml,MainWindow.xaml" "/resource:$logo,Logo.png" `
        "$PSScriptRoot\Engine.cs" "$PSScriptRoot\Studio.cs" "$PSScriptRoot\Actions.cs"
    if ($LASTEXITCODE -ne 0) { throw 'Studio build failed.' }
    Copy-Item -LiteralPath (Join-Path $root 'target\release\holo.exe') -Destination $output -Force
    Write-Output $exe
}
finally { Pop-Location }
