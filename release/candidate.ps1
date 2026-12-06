[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Package','Verify')][string]$Action,
    [Parameter(Mandatory)][ValidateSet('windows','linux','macos-arm')][string]$Platform,
    [Parameter(Mandatory)][string]$Output
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$Output = [IO.Path]::GetFullPath($Output)
$stem = "holo-$Platform-candidate"
$windows = $Platform -eq 'windows'
$binary = if ($windows) { 'holo.exe' } else { 'holo' }
$bundle = Join-Path $Output ($stem + $(if ($windows) { '.zip' } else { '.tar.gz' }))
$checksum = "$bundle.sha256"
$commit = & git -C $root rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Cannot identify candidate commit.' }

# Windows PowerShell 5.1 only runs on Windows and has no $IsWindows variable.
$native = if ($PSVersionTable.PSEdition -eq 'Desktop') { $true } else { $IsWindows }
if ($Action -eq 'Package') {
    if ($windows -ne $native) { throw 'Package using the native runner.' }
    New-Item -ItemType Directory -Path $Output -Force | Out-Null
    $package = Join-Path $Output $stem
    New-Item -ItemType Directory -Path $package | Out-Null
    Copy-Item -LiteralPath (Join-Path $root "target/release/$binary") -Destination $package
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE'), (Join-Path $root 'docs/components.md'),
        (Join-Path $root 'benchmarks/components-v1.json'), (Join-Path $root 'docs/release-format.md'),
        (Join-Path $root 'docs/cli.md'), (Join-Path $root 'docs/compatibilidade.md'),
        (Join-Path $root 'docs/format-v0.8.md'), (Join-Path $root 'docs/snapshots.md'),
        (Join-Path $root 'docs/chameleon.md'), (Join-Path $root 'docs/REVERSE_ENGINE.md') -Destination $package
    [IO.File]::WriteAllText((Join-Path $package 'COMMIT'), "$commit`n")
    if ($windows) {
        Compress-Archive -Path (Join-Path $package '*') -DestinationPath $bundle -ErrorAction Stop
    } else {
        & tar -czf $bundle -C $package .
        if ($LASTEXITCODE -ne 0) { throw 'tar packaging failed.' }
    }
    $hash = (Get-FileHash -LiteralPath $bundle -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText($checksum, "$hash  $([IO.Path]::GetFileName($bundle))`n")
    return
}

$hash = (Get-FileHash -LiteralPath $bundle -Algorithm SHA256).Hash.ToLowerInvariant()
$expected = "$hash  $([IO.Path]::GetFileName($bundle))"
if ([IO.File]::ReadAllText($checksum).TrimEnd() -cne $expected) { throw 'Candidate checksum mismatch.' }
$expanded = Join-Path $Output ('verified-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $expanded | Out-Null
if ($windows) {
    Expand-Archive -LiteralPath $bundle -DestinationPath $expanded
} else {
    & tar -xzf $bundle -C $expanded
    if ($LASTEXITCODE -ne 0) { throw 'tar extraction failed.' }
}
if ([IO.File]::ReadAllText((Join-Path $expanded 'COMMIT')).Trim() -cne $commit) {
    throw 'Candidate commit mismatch.'
}
$program = Join-Path $expanded $binary
if (!(Test-Path -LiteralPath $program -PathType Leaf)) { throw 'Candidate executable missing.' }
Write-Output $program
