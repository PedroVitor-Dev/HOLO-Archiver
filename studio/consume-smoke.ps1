param(
    [Parameter(Mandatory)][string]$Holo,
    [Parameter(Mandatory)][string]$Work,
    # Size of the sample in MiB; most of it is one large file.
    [int]$SizeMiB = 512
)

# Extracts an archive while freeing its space with `holo unpack-consume`. It kills the process in the
# middle, resumes, checks every byte against the source and measures how much disk the run took at
# its peak compared with the archive and the extracted files.
$ErrorActionPreference = 'Stop'
$Holo = (Resolve-Path -LiteralPath $Holo).Path
New-Item -ItemType Directory -Path $Work | Out-Null
$source = Join-Path $Work 'origem'
New-Item -ItemType Directory -Path (Join-Path $source 'pequenos') | Out-Null
$random = New-Object Random 5
$block = New-Object byte[] (1MB)
$stream = [IO.File]::Create((Join-Path $source 'grande.bin'))
try {
    for ($i = 0; $i -lt $SizeMiB; $i++) {
        # Mostly random data, so the archive is about as large as its content.
        if ($i % 8 -eq 0) { [Array]::Clear($block, 0, $block.Length) } else { $random.NextBytes($block) }
        $stream.Write($block, 0, $block.Length)
    }
} finally { $stream.Dispose() }
for ($i = 0; $i -lt 300; $i++) {
    [IO.File]::WriteAllText((Join-Path $source "pequenos\nota-$i.txt"), ("nota $i " * (50 + $i)))
}
$archive = Join-Path $Work 'dados.holo'
& $Holo pack $source $archive | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'pack failed.' }
$archiveBytes = (Get-Item -LiteralPath $archive).Length
$outputBytes = (Get-ChildItem -LiteralPath $source -Recurse -File | Measure-Object -Property Length -Sum).Sum
$destination = Join-Path $Work 'saida'
$space = & $Holo space $archive $destination
if ($LASTEXITCODE -ne 0) { throw 'space failed.' }
$plan = @{}; foreach ($line in $space) { $key, $value = $line -split "`t"; $plan[$key] = $value }
Write-Output ("Archive {0:N0} MB, files {1:N0} MB; a normal extraction needs {2:N0} MB free, this one {3:N0} MB (holes: {4})." -f `
    ($archiveBytes / 1MB), ($outputBytes / 1MB), ([double]$plan.keep / 1MB), ([double]$plan.consume / 1MB), $plan.holes)

$drive = (Get-Item -LiteralPath $Work).PSDrive.Name
function Get-Free { (Get-PSDrive -Name $drive).Free }

# First run, killed in the middle.
$process = Start-Process -FilePath $Holo -ArgumentList ('unpack-consume "' + $archive + '" "' + $destination + '"') -PassThru -WindowStyle Hidden
$deadline = (Get-Date).AddSeconds(120)
while (!$process.HasExited -and (Get-Item -LiteralPath $archive).Length -gt $archiveBytes / 2 -and (Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 20
}
if ($process.HasExited) { throw "The first run ended before it could be stopped (exit $($process.ExitCode))." }
$process.Kill(); $process.WaitForExit()
$left = (Get-Item -LiteralPath $archive).Length
if (!(Test-Path -LiteralPath "$archive.unpacking")) { throw 'The journal is missing after the kill.' }
Write-Output ("Killed with the archive at {0:N0} MB of {1:N0} MB." -f ($left / 1MB), ($archiveBytes / 1MB))

# Resume, sampling the free space to find the peak use.
$before = Get-Free
$lowest = $before
$process = Start-Process -FilePath $Holo -ArgumentList ('unpack-consume "' + $archive + '" "' + $destination + '"') -PassThru -WindowStyle Hidden
while (!$process.HasExited) { $lowest = [Math]::Min($lowest, (Get-Free)); Start-Sleep -Milliseconds 10 }
if ($process.ExitCode -ne 0) { throw "The resumed run failed with exit $($process.ExitCode)." }
Write-Output ("Resumed run took at most {0:N0} MB more than before it started." -f (($before - $lowest) / 1MB))
if ((Test-Path -LiteralPath $archive) -or (Test-Path -LiteralPath "$archive.unpacking")) { throw 'The archive or its journal is still there.' }

foreach ($file in Get-ChildItem -LiteralPath $source -Recurse -File) {
    $copy = Join-Path $destination $file.FullName.Substring($source.Length + 1)
    if ((Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) { throw "Different bytes in $copy." }
}
$leftovers = Get-ChildItem -LiteralPath $Work -Force -Filter '.*'
if ($leftovers) { throw "Leftover staging items: $($leftovers.Name -join ', ')" }
Write-Output 'Consuming extraction checks passed.'
