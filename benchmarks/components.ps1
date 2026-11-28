param([switch]$Check)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$destination = Join-Path $PSScriptRoot 'components-v1.json'

Push-Location -LiteralPath $root
try {
    $result = cargo metadata --format-version 1 --locked --offline
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
    $metadata = $result | ConvertFrom-Json
    $lock = [IO.File]::ReadAllText((Join-Path $root 'Cargo.lock'))
    $checksums = @{}
    foreach ($section in ($lock -split '(?m)^\[\[package\]\]\s*$')) {
        $name = [regex]::Match($section, '(?m)^name = "([^"]+)"')
        $version = [regex]::Match($section, '(?m)^version = "([^"]+)"')
        $digest = [regex]::Match($section, '(?m)^checksum = "([a-f0-9]{64})"')
        if ($digest.Success) {
            $checksums[$name.Groups[1].Value + '@' + $version.Groups[1].Value] = $digest.Groups[1].Value
        }
    }
    $packages = foreach ($item in ($metadata.packages | Sort-Object name, version)) {
        $key = $item.name + '@' + $item.version
        if (!$item.license) { throw "Missing license metadata: $key" }
        if ($item.source -and !$checksums[$key]) { throw "Missing registry checksum: $key" }
        [ordered]@{ name = $item.name; version = $item.version; license = $item.license
            source = $item.source; checksumSha256 = $checksums[$key] }
    }
    $paths = @('benchmarks/stage5/v1/manifest.json',
        'benchmarks/stage5/v1/neural-reference.bin', 'benchmarks/stage5/v1/neural-weights.bin',
        'src/archive/semantic-model.txt')
    $assets = foreach ($path in $paths) {
        $tracked = & git ls-files --eol -- $path
        if ($LASTEXITCODE -ne 0 -or !$tracked) { throw "Expected tracked file: $path" }
        if ($path -like '*.bin') {
            $bytes = [IO.File]::ReadAllBytes((Join-Path $root $path))
        } else {
            $text = [IO.File]::ReadAllText((Join-Path $root $path)).Replace("`r`n", "`n")
            $bytes = [Text.Encoding]::UTF8.GetBytes($text)
        }
        [ordered]@{ path = $path; sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant() }
    }
    $document = [ordered]@{ schema = 1; packages = @($packages); assets = @($assets) }
    $json = ($document | ConvertTo-Json -Depth 8).Replace("`r`n", "`n") + "`n"
    if ($Check) {
        if ([IO.File]::ReadAllText($destination).Replace("`r`n", "`n") -cne $json) {
            throw 'Component inventory is stale.'
        }
    } else { [IO.File]::WriteAllText($destination, $json) }
} finally { Pop-Location }
