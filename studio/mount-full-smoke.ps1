param(
    [Parameter(Mandatory)][string]$Holo,
    [Parameter(Mandatory)][string]$Work,
    [string]$Memfs
)

$ErrorActionPreference = 'Stop'
$Holo = (Resolve-Path -LiteralPath $Holo).Path
if (!$Memfs) {
    $Memfs = Get-ChildItem (Join-Path ${env:ProgramFiles(x86)} 'WinFsp') -Recurse -Filter 'memfs-x64.exe' |
        Select-Object -First 1 -ExpandProperty FullName
}
if (!$Memfs) { throw 'WinFsp memfs-x64.exe is required for the constrained-filesystem test.' }

function Start-Child([string]$Executable, [string[]]$Arguments) {
    $start = [Diagnostics.ProcessStartInfo]::new($Executable)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $child = [Diagnostics.Process]::Start($start)
    @{ Process = $child; Errors = $child.StandardError.ReadToEndAsync() }
}

function Wait-Path([string]$Path, $Child) {
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    while (!(Test-Path -LiteralPath $Path) -and !$Child.Process.HasExited -and
        [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 40 }
    if (!(Test-Path -LiteralPath $Path)) { throw "The virtual path $Path did not appear." }
}

function Stop-Child($Child, [switch]$Graceful) {
    try {
        if (!$Child.Process.HasExited) {
            if ($Graceful) {
                $Child.Process.StandardInput.WriteLine('unmount')
                $Child.Process.StandardInput.Close()
                if (!$Child.Process.WaitForExit(20000)) { throw 'HOLO did not unmount.' }
            } else {
                $Child.Process.Kill()
                $Child.Process.WaitForExit()
            }
        }
        if ($Graceful -and $Child.Process.ExitCode -ne 0) {
            throw "HOLO unmount failed: $($Child.Errors.Result)"
        }
    } finally {
        if (!$Child.Process.HasExited) { $Child.Process.Kill(); $Child.Process.WaitForExit() }
        $Child.Process.Dispose()
    }
}

function Start-Holo([string]$Archive, [switch]$Writable) {
    $arguments = @('mount', $Archive)
    if ($Writable) { $arguments += '--write' }
    $child = Start-Child $Holo $arguments
    try {
        $line = $child.Process.StandardOutput.ReadLineAsync()
        if (!$line.Wait(20000) -or $line.Result -notmatch '^mounted\t([D-Z]:)$') {
            $detail = if ($child.Errors.IsCompleted) { $child.Errors.Result }
            throw "HOLO did not report a mounted drive. $detail"
        }
        $child.Entry = "$($Matches[1])\data.bin"
        Wait-Path $child.Entry $child
        $child
    } catch {
        Stop-Child $child
        throw
    }
}

function New-DeletionFixture([int]$Limit) {
    $directory = Join-Path $Work 'deletion-fixture'
    New-Item -ItemType Directory -Path $directory | Out-Null
    $entrySource = Join-Path $directory 'data.bin'
    $random = [byte[]]::new($Limit)
    [Random]::new(389).NextBytes($random)
    $size = $Limit - 4KB
    $target = $Limit - 16
    for ($attempt = 0; $attempt -lt 10; $attempt++) {
        $stream = [IO.File]::Create($entrySource)
        try { $stream.Write($random, 0, $size) } finally { $stream.Dispose() }
        $candidate = Join-Path $directory "$attempt.holo"
        & $Holo pack $entrySource $candidate --format 0.8 --protection none --no-structured | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'Could not build the deletion fixture.' }
        $length = (Get-Item -LiteralPath $candidate).Length
        if ($length -le $Limit -and $length -gt $Limit - 64) { return $candidate }
        $size = [int]($size + $target - $length)
    }
    throw 'Could not produce a fixture with less than 64 bytes available for publication.'
}

New-Item -ItemType Directory -Path $Work | Out-Null
$source = Join-Path $Work 'data.bin'
$base = Join-Path $Work 'base.holo'
$old = [byte[]]::new(96KB)
[Random]::new(134).NextBytes($old)
[IO.File]::WriteAllBytes($source, $old)
& $Holo pack $source $base --format 0.8 --protection normal --no-structured | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Could not create the test archive.' }
$baseHash = (Get-FileHash -LiteralPath $base).Hash
$limit = 128KB
if ((Get-Item -LiteralPath $base).Length -ge $limit) { throw 'The fixture exceeds the RAM file limit.' }

$used = [IO.DriveInfo]::GetDrives().Name
$ram = @('T:', 'U:', 'V:', 'W:', 'X:', 'Y:', 'Z:') |
    Where-Object { $used -notcontains "$_\" } | Select-Object -First 1
if (!$ram) { throw 'No free drive letter for the RAM filesystem.' }

$filesystem = Start-Child $Memfs @('-i', '-F', 'NTFS', '-s', "$limit", '-m', $ram)
try {
    Wait-Path "$ram\" $filesystem
    $archive = "$ram\limited.holo"
    Copy-Item -LiteralPath $base -Destination $archive
    $mount = Start-Holo $archive -Writable
    $exerciseFailure = $false
    try {
        $stream = [IO.File]::Open($mount.Entry, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::ReadWrite)
        try {
            $largeEdit = [byte[]]::new(64KB)
            [Random]::new(237).NextBytes($largeEdit)
            $stream.Write($largeEdit, 0, $largeEdit.Length)
            try {
                $stream.Flush($true)
                throw 'A publication beyond the filesystem limit was accepted.'
            } catch [IO.IOException] {
                $win32 = $_.Exception.HResult -band 0xffff
                if ($win32 -notin @(39, 112)) { throw }
                Write-Output "Flush reported filesystem exhaustion (Win32 $win32)."
            }
            $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
            $backing = [IO.File]::Open($archive, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share)
            try { $unchanged = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($backing)) }
            finally { $backing.Dispose() }
            if ($unchanged -cne $baseHash) {
                throw 'Failed publication changed the last committed archive.'
            }
            $read = [byte[]]::new($largeEdit.Length)
            $stream.Position = 0
            $stream.ReadExactly($read)
            if ([Convert]::ToHexString($read) -cne [Convert]::ToHexString($largeEdit)) {
                throw 'The mounted writer lost its pending edit.'
            }

            # A smaller, compressible edit fits in the same filesystem and uses the same handle.
            $smaller = [byte[]]::new(64KB)
            $stream.Position = 0
            $stream.Write($smaller, 0, $smaller.Length)
            $stream.Flush($true)
            Write-Output 'A smaller retry committed while the same writable handle remained open.'
        } finally { $stream.Dispose() }
    } catch {
        $exerciseFailure = $true
        throw
    } finally {
        try { Stop-Child $mount -Graceful }
        catch {
            if (!$exerciseFailure) { throw }
            Write-Warning $_.Exception.Message
        }
    }

    & $Holo verify $archive | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'The retried archive did not verify.' }
    $mount = Start-Holo $archive
    try {
        [Array]::Clear($old, 0, 64KB)
        $bytes = [IO.File]::ReadAllBytes($mount.Entry)
        if ([Convert]::ToHexString($bytes) -cne [Convert]::ToHexString($old)) {
            throw 'Remount returned different bytes after the retry.'
        }
    } finally { Stop-Child $mount -Graceful }
    Write-Output 'Disk-full recovery, retry and remount passed.'

    $base = New-DeletionFixture $limit
    $archive = "$ram\deletion.holo"
    Copy-Item -LiteralPath $base -Destination $archive
    $baseHash = (Get-FileHash -LiteralPath $base).Hash
    $mount = Start-Holo $archive -Writable
    $unmountFailure = $null
    try {
        try { [IO.File]::Delete($mount.Entry) }
        catch [IO.IOException] {
            if (($_.Exception.HResult -band 0xffff) -notin @(39, 112)) { throw }
        }
        Wait-Path $mount.Entry $mount
        $stream = [IO.File]::Open($mount.Entry, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::ReadWrite)
        try {
            try {
                $stream.Flush($true)
                throw 'Sync failed to report the unpublished deletion.'
            } catch [IO.IOException] {
                if (($_.Exception.HResult -band 0xffff) -notin @(39, 112)) { throw }
            }
        } finally { $stream.Dispose() }
    } finally {
        try { Stop-Child $mount -Graceful }
        catch { $unmountFailure = $_.Exception.Message }
    }
    if ($unmountFailure -notmatch "deletion of 'data\.bin' was not published") {
        throw "Unmount omitted the failed deletion. $unmountFailure"
    }
    if ((Get-FileHash -LiteralPath $archive).Hash -cne $baseHash) {
        throw 'Failed deletion changed the committed archive.'
    }
    Write-Output 'An unpublished deletion was reported by sync and unmount, and the archive stayed byte-identical.'
} finally { Stop-Child $filesystem }
