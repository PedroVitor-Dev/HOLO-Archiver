param(
    [string]$PackageDirectory = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target/studio'),
    [switch]$GameTools
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'game-payload.ps1')
$zip = Join-Path $PackageDirectory 'HOLO-Studio-Windows-x64-offline.zip'
$setup = Join-Path $PackageDirectory 'HOLO-Studio-Setup.exe'
$bundles = @($zip, $setup)
if ($GameTools) { $bundles += Join-Path $PackageDirectory 'HOLO-Reverse-Sources.zip' }
foreach ($file in $bundles) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    if ([IO.File]::ReadAllText("$file.sha256").TrimEnd() -cne "$hash  $([IO.Path]::GetFileName($file))") {
        throw "SHA-256 incompatível: $([IO.Path]::GetFileName($file))."
    }
}

$tempParent = (Resolve-Path -LiteralPath ([IO.Path]::GetTempPath())).ProviderPath
$scratch = Join-Path $tempParent ('holo-package-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
try {
    $expanded = Join-Path $scratch 'zip'
    $installed = Join-Path $scratch 'installed'
    Expand-Archive -LiteralPath $zip -DestinationPath $expanded
    & (Join-Path $expanded 'setup.ps1') -NoRegistration -InstallRoot $installed | Out-Null
    & (Join-Path $expanded 'setup.ps1') -NoRegistration -InstallRoot $installed | Out-Null

    $fromSetup = Join-Path $scratch 'exe'
    New-Item -ItemType Directory -Path $fromSetup | Out-Null
    $probeSource = Join-Path $scratch 'Extract.cs'
    $probe = Join-Path $scratch 'Extract.exe'
    @'
using System.Reflection;

internal static class Extract
{
    private static void Main(string[] args)
    {
        var assembly = Assembly.LoadFrom(args[0]);
        var installer = assembly.GetType("HoloStudio.Installer", true);
        var copy = installer.GetMethod("CopyProgramFiles", BindingFlags.Static | BindingFlags.NonPublic);
        copy.Invoke(null, new object[] { args[1] });
    }
}
'@ | Set-Content -LiteralPath $probeSource
    $csc = Join-Path $env:WINDIR 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
    & $csc /nologo /platform:x64 "/out:$probe" $probeSource
    if ($LASTEXITCODE) { throw 'Falha ao compilar a checagem do instalador.' }
    & $probe ([IO.Path]::GetFullPath($setup)) $fromSetup
    if ($LASTEXITCODE) { throw 'Falha ao extrair os recursos do instalador.' }
    & $probe ([IO.Path]::GetFullPath($setup)) $fromSetup
    if ($LASTEXITCODE) { throw 'Falha ao atualizar os recursos de uma instalação existente.' }

    $files = @('HoloStudio.exe', 'holo.exe', 'CHANGELOG.md', 'components.md')
    if ($GameTools) { $files += $gamePayload }
    foreach ($file in $files) {
        $a = (Get-FileHash -LiteralPath (Join-Path $fromSetup $file) -Algorithm SHA256).Hash
        $b = (Get-FileHash -LiteralPath (Join-Path $installed $file) -Algorithm SHA256).Hash
        if ($a -ne $b) { throw "O arquivo $file difere entre o instalador e o ZIP." }
    }

    $version = (Get-Item -LiteralPath $setup).VersionInfo.ProductVersion
    $studio = (Get-Item -LiteralPath (Join-Path $installed 'HoloStudio.exe')).VersionInfo.ProductVersion
    if ($studio -ne $version -or (& (Join-Path $installed 'holo.exe') --version) -ne "holo $version" -or $LASTEXITCODE) {
        throw 'O Studio, o instalador e o motor declaram versões diferentes.'
    }
    if ($GameTools) {
        if ((& (Join-Path $installed 'holo-gba-recomp.exe') --holo-api) -ne 'holo-gba 5' -or $LASTEXITCODE) {
            throw 'Motor GBA indisponível na instalação.'
        }
        if ((& (Join-Path $installed 'holo-n64-runtime.exe') --holo-api) -ne 'holo-n64 1' -or $LASTEXITCODE) {
            throw 'Runtime N64 indisponível na instalação.'
        }
    }
    & (Join-Path $installed 'setup.ps1') -NoRegistration -InstallRoot $installed -Uninstall | Out-Null
    foreach ($file in $files) {
        if (Test-Path -LiteralPath (Join-Path $installed $file)) { throw "A desinstalação deixou $file." }
    }
    Write-Output "HOLO Studio $version verificado nos dois pacotes."
}
finally {
    $resolved = (Resolve-Path -LiteralPath $scratch).ProviderPath
    $prefix = $tempParent.TrimEnd([IO.Path]::DirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar + 'holo-package-'
    if ($resolved -eq $scratch -and $resolved.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
