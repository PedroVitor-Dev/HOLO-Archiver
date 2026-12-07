[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SourceDir,
    [Parameter(Mandatory)][string]$Destination,
    [string]$Make = 'mingw32-make',
    [string]$C = 'gcc',
    [string]$Cxx = 'g++'
)

$ErrorActionPreference = 'Stop'
$repository = 'https://github.com/libretro/mupen64plus-libretro-nx.git'
$revision = '8623e490a8773fcb6c10f424cebbdb0ac44e88ea'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use PowerShell 7 no Windows x64.' }
foreach ($command in @($Make, $C, $Cxx, 'nasm', 'awk', 'git')) {
    if (!(Get-Command $command -ErrorAction SilentlyContinue)) { throw "Ferramenta ausente: $command." }
}

$SourceDir = [IO.Path]::GetFullPath($SourceDir)
$Destination = [IO.Path]::GetFullPath($Destination)
if (!(Test-Path -LiteralPath (Join-Path $SourceDir '.git'))) {
    git init --quiet $SourceDir
    if ($LASTEXITCODE) { throw 'Falha ao preparar o diretório do núcleo N64.' }
}
$head = git -C $SourceDir rev-parse --verify --quiet HEAD
if ($head -ne $revision) {
    git -C $SourceDir fetch --no-tags --depth 1 -- $repository $revision
    if ($LASTEXITCODE) { throw 'Falha ao obter a revisão do núcleo N64.' }
    git -C $SourceDir checkout --quiet --detach FETCH_HEAD
    if ($LASTEXITCODE) { throw 'Falha ao selecionar a revisão do núcleo N64.' }
}
if (git -C $SourceDir status --porcelain --untracked-files=no) {
    throw 'Use um checkout do núcleo sem alterações em arquivos rastreados.'
}

$previousSystem = $env:MSYSTEM
try {
    $env:MSYSTEM = 'MINGW64'
    # Libretro uses __declspec(dllexport) on Windows, where ELF version scripts
    # are unnecessary. Keep the C++ and thread runtimes inside the DLL.
    $makeArgs = @('-C', $SourceDir, '-j4', 'platform=win', "CC=$C", "CXX=$Cxx", "LD=$Cxx",
        'HAVE_PARALLEL_RSP=0', 'HAVE_PARALLEL_RDP=0', 'LLE=1', 'HAVE_THR_AL=1', 'LDFLAGS=-shared -static -lpthread')
    & $Make @makeArgs
    if ($LASTEXITCODE) { throw 'Falha ao compilar o Mupen64Plus-Next para Windows x64.' }
}
finally { $env:MSYSTEM = $previousSystem }

$dll = 'mupen64plus_next_libretro.dll'
New-Item -ItemType Directory -Path $Destination -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $SourceDir $dll) -Destination (Join-Path $Destination $dll) -Force
Write-Output (Join-Path $Destination $dll)
