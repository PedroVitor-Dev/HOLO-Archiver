param([ValidateRange(3,31)][int]$Runs = 7, [switch]$LargeMemory, [string]$Binary)

$ErrorActionPreference = 'Stop'
if (!$Binary) { $Binary = Join-Path (Split-Path -Parent $PSScriptRoot) 'target/release/holo.exe' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$base = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $base ('holo-stage8-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
$root = (Resolve-Path -LiteralPath $root).Path

function Measure-Holo([string[]]$Arguments) {
    $start = [Diagnostics.ProcessStartInfo]::new($Binary)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        $peak = 0L
        do {
            try { $peak = [Math]::Max($peak, $process.PeakWorkingSet64) } catch [InvalidOperationException] {}
            if ($process.WaitForExit(10)) { break }
            $process.Refresh()
        } while ($true)
        $timer.Stop()
        if ($process.ExitCode -ne 0) { throw $stderr.GetAwaiter().GetResult() }
        return [pscustomobject]@{ Seconds = $timer.Elapsed.TotalSeconds; Peak = $peak; Output = $stdout.GetAwaiter().GetResult() }
    } finally { $process.Dispose() }
}

function Show-Summary($Name, $InputBytes, $Builds, $Reads, $Repairs, $ArchiveBytes) {
    $sorted = @($Builds.Seconds | Sort-Object)
    $p50 = $sorted[[int][Math]::Ceiling($sorted.Count * 0.5) - 1]
    $p95 = $sorted[[int][Math]::Ceiling($sorted.Count * 0.95) - 1]
    $read = @($Reads.Seconds | Sort-Object)
    $repair = @($Repairs.Seconds | Sort-Object)
    [pscustomobject]@{
        Corpus = $Name; InputBytes = $InputBytes; ArchiveBytes = $ArchiveBytes; PackP50Seconds = $p50
        PackP95Seconds = $p95; PackPeakBytes = ($Builds.Peak | Measure-Object -Maximum).Maximum
        PackMiBps = ($InputBytes / 1MB) / $p50
        VerifyP50Seconds = $read[[int][Math]::Ceiling($read.Count * 0.5) - 1]
        VerifyP95Seconds = $read[[int][Math]::Ceiling($read.Count * 0.95) - 1]
        VerifyReadMiBps = ($ArchiveBytes / 1MB) / $read[[int][Math]::Ceiling($read.Count * 0.5) - 1]
        VerifyPeakBytes = ($Reads.Peak | Measure-Object -Maximum).Maximum
        HealP50Seconds = $repair[[int][Math]::Ceiling($repair.Count * 0.5) - 1]
        HealP95Seconds = $repair[[int][Math]::Ceiling($repair.Count * 0.95) - 1]
        HealPeakBytes = ($Repairs.Peak | Measure-Object -Maximum).Maximum
    } | ConvertTo-Json -Compress
}

try {
    $random = [Random]::new(811)
    $block = [byte[]]::new(1MB)
    $text = '2026-01-01 INFO service=payments status=200 latency=15 request=example' + [char]10
    $line = [Text.Encoding]::UTF8.GetBytes($text)
    $entropy = Join-Path $root 'entropy.dat'
    $stream = [IO.File]::Create($entropy)
    try { for ($i = 0; $i -lt 100; $i++) { $random.NextBytes($block); $stream.Write($block) } }
    finally { $stream.Dispose() }

    $daily = Join-Path $root 'daily'
    $versions = Join-Path $root 'versions'
    New-Item -ItemType Directory -Path $daily,$versions | Out-Null
    $textBlock = [byte[]]::new(1MB)
    for ($offset = 0; $offset -lt $textBlock.Length; $offset += $line.Length) {
        [Array]::Copy($line, 0, $textBlock, $offset, [Math]::Min($line.Length, $textBlock.Length - $offset))
    }
    for ($i = 0; $i -lt 100; $i++) {
        $random.NextBytes($block)
        $split = 256KB + $i
        [Array]::Copy($textBlock, 0, $block, $split, $block.Length - $split)
        [IO.File]::WriteAllBytes((Join-Path $daily ('daily-{0:D3}.log' -f $i)), $block)
    }
    $random.NextBytes($block)
    for ($i = 0; $i -lt 100; $i++) {
        $block[$i * 8191] = $block[$i * 8191] -bxor 1
        [IO.File]::WriteAllBytes((Join-Path $versions ('version-{0:D3}.dat' -f $i)), $block)
    }
    foreach ($input in @($daily, $versions, $entropy)) {
        $builds = @(); $reads = @(); $repairs = @()
        for ($run = 0; $run -lt $Runs; $run++) {
            $archive = Join-Path $root 'bench.holo'
            $repaired = Join-Path $root 'repaired.holo'
            $builds += Measure-Holo @('pack', $input, $archive)
            $size = (Get-Item -LiteralPath $archive).Length
            $reads += Measure-Holo @('verify', $archive)
            $original = (Get-FileHash -LiteralPath $archive).Hash
            $stream = [IO.File]::Open($archive, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite)
            try { $stream.Position = 10; $value = $stream.ReadByte(); $stream.Position = 10; $stream.WriteByte($value -bxor 1) } finally { $stream.Dispose() }
            $repairs += Measure-Holo @('heal', $archive, $repaired)
            if ((Get-FileHash -LiteralPath $repaired).Hash -ne $original) { throw 'Repair hash mismatch.' }
            Remove-Item -LiteralPath $archive,$repaired
        }
        Show-Summary (Split-Path -Leaf $input) (100MB) $builds $reads $repairs $size
    }
    if ($LargeMemory) {
        $large = Join-Path $root 'large'
        New-Item -ItemType Directory -Path $large | Out-Null
        for ($i = 0; $i -lt 160; $i++) {
            $stream = [IO.File]::Create((Join-Path $large ('zeros-{0:D3}.dat' -f $i)))
            try { $stream.SetLength(64MB) } finally { $stream.Dispose() }
        }
        $archive = Join-Path $root 'large.holo'
        $pack = Measure-Holo @('pack', $large, $archive)
        $verify = Measure-Holo @('verify', $archive)
        [pscustomobject]@{ Corpus = 'large-zero-files'; InputBytes = 10GB
            ArchiveBytes = (Get-Item -LiteralPath $archive).Length; PackSeconds = $pack.Seconds
            VerifySeconds = $verify.Seconds; PackPeakBytes = $pack.Peak; VerifyPeakBytes = $verify.Peak
        } | ConvertTo-Json -Compress
    }
} finally {
    if ((Split-Path -Parent $root).TrimEnd('\','/') -ne $base.TrimEnd('\','/') -or
        (Split-Path -Leaf $root) -notmatch '^holo-stage8-[0-9a-f]{32}$') { throw 'Unexpected benchmark directory.' }
    Remove-Item -LiteralPath $root -Recurse
}
