[CmdletBinding()]
param(
    [switch]$Fetch,
    [string]$SourceDir,
    [string]$Destination = (Join-Path $env:LOCALAPPDATA 'HOLO\GBA\tools')
)

$ErrorActionPreference = 'Stop'
$repo = 'https://github.com/JRickey/gba-recomp.git'
$revision = 'de4edf59b872d887046d6a3b005e2df551b6d44c'
$target = 'x86_64-pc-windows-msvc'
$root = Split-Path -Parent $PSScriptRoot
$checkout = Join-Path $root 'target\gba-recomp-source'
$artifactDir = Join-Path $root 'target\gba-recomp-build'
$patch = Join-Path $PSScriptRoot 'gba-recomp.patch'
$destinationPath = [IO.Path]::GetFullPath($Destination)

function Invoke-Checked([string]$Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command exited with code $LASTEXITCODE." }
}

if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT -or -not [Environment]::Is64BitOperatingSystem) {
    throw 'The HOLO GBA package builder requires Windows x64.'
}

$source = if ($SourceDir) { (Resolve-Path -LiteralPath $SourceDir).ProviderPath } else { $repo }
if (-not (Test-Path -LiteralPath (Join-Path $checkout '.git'))) {
    if (-not $SourceDir -and -not $Fetch) {
        throw 'Provide a local gba-recomp checkout with -SourceDir, or use -Fetch to prepare the public source and Cargo cache.'
    }
    Invoke-Checked git @('init', '--quiet', $checkout)
}

& git -C $checkout cat-file -e "$revision^{commit}" 2>$null
if ($LASTEXITCODE -ne 0) {
    if (-not $SourceDir -and -not $Fetch) { throw 'The pinned source is missing from the cache.' }
    Invoke-Checked git @('-C', $checkout, 'fetch', '--no-tags', '--depth', '1', '--', $source, $revision)
}
$head = & git -C $checkout rev-parse --verify --quiet HEAD
if ($head -ne $revision) { Invoke-Checked git @('-C', $checkout, 'checkout', '--detach', $revision) }

& git -C $checkout apply --reverse --check $patch 2>$null
if ($LASTEXITCODE -ne 0) { Invoke-Checked git @('-C', $checkout, 'apply', '--', $patch) }

Push-Location -LiteralPath $checkout
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$previousLto = $env:CARGO_PROFILE_DIST_LTO
try {
    $env:CARGO_ENCODED_RUSTFLAGS = "-C$([char]31)target-feature=+crt-static"
    $env:CARGO_PROFILE_DIST_LTO = 'thin'
    if ($Fetch) { Invoke-Checked cargo @('fetch', '--locked', '--target', $target) }
    Invoke-Checked cargo @('build', '--offline', '--locked', '--profile', 'dist', '--target', $target,
        '--target-dir', $artifactDir, '-p', 'recomp')
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    $env:CARGO_PROFILE_DIST_LTO = $previousLto
    Pop-Location
}

$binary = Join-Path $artifactDir "$target\dist\recomp.exe"
if ((& $binary --holo-api) -ne 'holo-gba 1' -or $LASTEXITCODE -ne 0) { throw 'Invalid HOLO GBA backend.' }
[IO.Directory]::CreateDirectory($destinationPath) | Out-Null
$destinationFile = Join-Path $destinationPath 'holo-gba-recomp.exe'
$staging = Join-Path $destinationPath ('.gba-' + [Guid]::NewGuid().ToString('N') + '.tmp')
$backup = $staging + '.bak'
try {
    [IO.File]::Copy($binary, $staging)
    if ([IO.File]::Exists($destinationFile)) { [IO.File]::Replace($staging, $destinationFile, $backup) }
    else { [IO.File]::Move($staging, $destinationFile) }
}
finally {
    if ([IO.File]::Exists($staging)) { [IO.File]::Delete($staging) }
    if ([IO.File]::Exists($backup)) { [IO.File]::Delete($backup) }
}
Write-Output $destinationFile
