param(
    [string]$Destination,
    [string]$BuildDir,
    [string]$SdlSource,
    [string]$LibretroInclude,
    [string]$RecompilerSource,
    [string]$Core,
    [switch]$RuntimeOnly
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$revision = '598ce2080004a5672d604dceadbda436045307b7'
if (![Environment]::Is64BitProcess -or !$IsWindows) { throw 'Use PowerShell 7 no Windows x64.' }
if (!$Destination) { $Destination = Join-Path $root 'target/studio' }
if (!$BuildDir) {
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($root))).Substring(0, 8)
    $BuildDir = Join-Path ([IO.Path]::GetTempPath()) ('holo-n64-' + $hash)
}
$BuildDir = [IO.Path]::GetFullPath($BuildDir)
$Destination = [IO.Path]::GetFullPath($Destination)
New-Item -ItemType Directory -Path $BuildDir, $Destination -Force | Out-Null

if (!$env:VSCMD_VER) {
    $finder = Join-Path ([Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (!(Test-Path -LiteralPath $finder)) { throw 'Instale o Visual Studio Build Tools com C++ para Windows.' }
    $vs = & $finder -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vs) { throw 'O compilador x64 do Visual Studio Build Tools não foi localizado.' }
    & (Join-Path $vs 'Common7/Tools/Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
    $cmakeTools = Join-Path $vs 'Common7/IDE/CommonExtensions/Microsoft/CMake'
    $env:Path = "$(Join-Path $cmakeTools 'CMake/bin');$(Join-Path $cmakeTools 'Ninja');$env:Path"
}
foreach ($name in 'cmake','ninja') {
    if (!(Get-Command $name -ErrorAction SilentlyContinue)) { throw "Ferramenta local ausente: $name." }
}

if (!$SdlSource) {
    $SdlSource = Join-Path $BuildDir 'SDL'
    if (!(Test-Path -LiteralPath (Join-Path $SdlSource 'CMakeLists.txt'))) {
        git clone --depth 1 --branch release-3.4.22 'https://github.com/libsdl-org/SDL.git' $SdlSource
        if ($LASTEXITCODE) { throw 'Falha ao preparar o SDL.' }
    }
}
if (!$LibretroInclude) {
    $LibretroInclude = Join-Path $BuildDir 'libretro'
    $header = Join-Path $LibretroInclude 'libretro.h'
    if (!(Test-Path -LiteralPath $header)) {
        New-Item -ItemType Directory -Path $LibretroInclude -Force | Out-Null
        Invoke-WebRequest -Uri 'https://raw.githubusercontent.com/libretro/RetroArch/d4131625c5c08474ba6d284f965bf1b4ec612c1b/libretro-common/include/libretro.h' -OutFile $header
    }
}

$buildArgs = @('-G','Ninja','-DCMAKE_BUILD_TYPE=Release','-DCMAKE_TRY_COMPILE_CONFIGURATION=Release','-DCMAKE_MSVC_DEBUG_INFORMATION_FORMAT=Embedded')
$runtimeBuild = Join-Path $BuildDir 'runtime'
& cmake -S (Join-Path $PSScriptRoot 'n64-runtime') -B $runtimeBuild @buildArgs "-DHOLO_SDL_SOURCE=$([IO.Path]::GetFullPath($SdlSource))" "-DHOLO_LIBRETRO_INCLUDE=$([IO.Path]::GetFullPath($LibretroInclude))"
if ($LASTEXITCODE) { throw 'Falha ao configurar o runtime N64.' }
& cmake --build $runtimeBuild --parallel 4
if ($LASTEXITCODE) { throw 'Falha ao compilar o runtime N64.' }
$runtime = Join-Path $runtimeBuild 'holo-n64-runtime.exe'
if ((& $runtime --holo-api) -ne 'holo-n64 1' -or $LASTEXITCODE) { throw 'O runtime compilado é incompatível.' }
Copy-Item -LiteralPath $runtime -Destination $Destination -Force

$coreName = 'mupen64plus_next_libretro.dll'
$installedCore = Join-Path $Destination $coreName
if ($Core) {
    $localCore = (Resolve-Path -LiteralPath $Core).Path
    if ($localCore -ne $installedCore) { Copy-Item -LiteralPath $localCore -Destination $installedCore -Force }
} elseif (!(Test-Path -LiteralPath $installedCore)) {
    $download = Join-Path $BuildDir 'mupen64plus-next.zip'
    Invoke-WebRequest -Uri ('https://buildbot.libretro.com/nightly/windows/x86_64/latest/' + $coreName + '.zip') -OutFile $download
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($download)
    try {
        $entry = $archive.GetEntry($coreName)
        if (!$entry -or $entry.Length -gt 32MB) { throw 'O arquivo oficial não contém um núcleo Windows x64 utilizável.' }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $installedCore, $false)
    } finally { $archive.Dispose() }
}

if (!$RuntimeOnly) {
    if (!$RecompilerSource) {
        $RecompilerSource = Join-Path $BuildDir 'N64Recomp'
        if (!(Test-Path -LiteralPath (Join-Path $RecompilerSource '.git'))) {
            git init $RecompilerSource
            if ($LASTEXITCODE) { throw 'Falha ao preparar diretório do N64Recomp.' }
        }
        git -C $RecompilerSource fetch --depth 1 'https://github.com/N64Recomp/N64Recomp.git' $revision
        if ($LASTEXITCODE) { throw 'Falha ao obter a revisão do N64Recomp.' }
        git -C $RecompilerSource checkout --detach FETCH_HEAD
        if ($LASTEXITCODE) { throw 'Falha ao selecionar a revisão do N64Recomp.' }
        git -C $RecompilerSource submodule update --init --recursive --depth 1
        if ($LASTEXITCODE) { throw 'Falha ao preparar as dependências do N64Recomp.' }
    }
    $staticBuild = Join-Path $BuildDir 'static'
    & cmake -S $RecompilerSource -B $staticBuild @buildArgs '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded'
    if ($LASTEXITCODE) { throw 'Falha ao configurar o N64Recomp.' }
    & cmake --build $staticBuild --target N64RecompCLI --parallel 4
    if ($LASTEXITCODE) { throw 'Falha ao compilar o N64Recomp.' }
    Copy-Item -LiteralPath (Join-Path $staticBuild 'N64Recomp.exe') -Destination $Destination -Force
}
Write-Output (Join-Path $Destination 'holo-n64-runtime.exe')
