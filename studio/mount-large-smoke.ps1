param([Parameter(Mandatory)][string]$Holo, [Parameter(Mandatory)][string]$Work)

$ErrorActionPreference = 'Stop'
$Holo = (Resolve-Path -LiteralPath $Holo).Path
New-Item -ItemType Directory -Path $Work | Out-Null
$source = Join-Path $Work 'large.bin'
$archive = Join-Path $Work 'large.holo'
$positions = @([long]4096, [long](25GB + 1024), [long](50GB - 4096))
[IO.File]::WriteAllBytes($source, [byte[]]::new(0))
try {
    fsutil sparse setflag $source
    if ($LASTEXITCODE -ne 0) { throw 'Could not make the test input sparse.' }
    $file = [IO.File]::OpenWrite($source)
    try {
        $file.SetLength(50GB)
        foreach ($position in $positions) {
            $file.Position = $position
            $file.WriteByte(173)
        }
    } finally { $file.Dispose() }

    & $Holo pack $source $archive
    if ($LASTEXITCODE -ne 0) { throw 'Could not pack the 50 GiB logical fixture.' }
    $before = (Get-FileHash -LiteralPath $archive).Hash
    $start = [Diagnostics.ProcessStartInfo]::new($Holo)
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in @('mount', $archive)) { $start.ArgumentList.Add($argument) }

    $clock = [Diagnostics.Stopwatch]::StartNew()
    $child = [Diagnostics.Process]::Start($start)
    try {
        $errors = $child.StandardError.ReadToEndAsync()
        $line = $child.StandardOutput.ReadLineAsync()
        if (!$line.Wait(20000)) { throw 'WinFsp did not report a drive within 20 seconds.' }
        if ($line.Result -notmatch '^mounted\t([A-Z]:)$') {
            if ($errors.IsCompleted) { throw $errors.Result }
            throw 'WinFsp did not report a drive.'
        }
        $drive = $Matches[1] + '\'
        $entry = Join-Path $drive 'large.bin'
        for ($i = 0; $i -lt 100 -and !(Test-Path -LiteralPath $entry); $i++) { Start-Sleep -Milliseconds 50 }
        Write-Output "Drive ready in $($clock.ElapsedMilliseconds) ms."
        $mounted = [IO.File]::OpenRead($entry)
        try {
            if ($mounted.Length -ne 50GB) { throw 'Unexpected virtual file size.' }
            foreach ($position in $positions) {
                $mounted.Position = $position
                if ($mounted.ReadByte() -ne 173 -or $mounted.ReadByte() -ne 0) {
                    throw "Incorrect bytes at offset $position."
                }
            }
            $mounted.Position = $mounted.Length
            if ($mounted.ReadByte() -ne -1) { throw 'Virtual EOF did not match the original.' }
        } finally { $mounted.Dispose() }
    } finally {
        if (!$child.HasExited) {
            $child.StandardInput.WriteLine('unmount')
            $child.StandardInput.Close()
            if (!$child.WaitForExit(10000)) { $child.Kill() }
        }
        $child.Dispose()
    }
    if (Test-Path -LiteralPath $drive) { throw 'The drive remained after unmount.' }
    if ((Get-FileHash -LiteralPath $archive).Hash -ne $before) { throw 'Mounting changed the archive.' }
    Write-Output '50 GiB logical file: mount, offsets, EOF and unmount passed.'
} finally {
    foreach ($path in @($source, $archive)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
}
