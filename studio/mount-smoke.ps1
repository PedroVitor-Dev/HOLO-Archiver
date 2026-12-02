param(
    [Parameter(Mandatory)][string]$Holo,
    [Parameter(Mandatory)][string]$Work,
    # Size of the large file in MiB; CI uses a smaller one.
    [int]$LargeMiB = 64,
    [string]$PythonPath
)

# Mounts archives with `holo mount` through WinFsp and checks that the drive is byte-identical to the
# source, read-only, safe under parallel random reads and honest about damage.
$ErrorActionPreference = 'Stop'
$Holo = (Resolve-Path -LiteralPath $Holo).Path
New-Item -ItemType Directory -Path $Work | Out-Null
$accented = 'pasta ' + [char]0xE7 + [char]0xE3 + 'o'
$hello = 'ol' + [char]0xE1 + '.txt'

function Start-Mount([string]$Archive, [switch]$Writable) {
    $arguments = 'mount "' + $Archive + '"'
    if ($Writable) { $arguments += ' --write' }
    $start = New-Object Diagnostics.ProcessStartInfo $Holo, $arguments
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($start)
    # Drain stderr so holo never waits on a full pipe.
    $errors = $process.StandardError.ReadToEndAsync()
    $line = $process.StandardOutput.ReadLineAsync()
    if (!$line.Wait(30000) -or $line.Result -notmatch '^mounted\t([D-Z]:)$') {
        if (!$process.HasExited) { $process.Kill() }
        [void]$errors.Wait(5000); throw "holo mount did not report a drive: $($errors.Result)"
    }
    $drive = $Matches[1]
    $deadline = (Get-Date).AddSeconds(20)
    while (!(Test-Path -LiteralPath "$drive\") -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100 }
    if (!(Test-Path -LiteralPath "$drive\")) { throw "Drive $drive did not appear." }
    [pscustomobject]@{ Process = $process; Drive = $drive }
}

function Stop-Mount($Mount) {
    $Mount.Process.StandardInput.WriteLine('unmount')
    $Mount.Process.StandardInput.Close()
    if (!$Mount.Process.WaitForExit(20000)) { $Mount.Process.Kill(); throw 'holo mount did not stop.' }
    if ($Mount.Process.ExitCode -ne 0) { throw "holo mount exited with $($Mount.Process.ExitCode)." }
    $deadline = (Get-Date).AddSeconds(10)
    while ((Test-Path -LiteralPath "$($Mount.Drive)\") -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100 }
    if (Test-Path -LiteralPath "$($Mount.Drive)\") { throw "Drive $($Mount.Drive) stayed after unmount." }
}

function Get-Tree([string]$Root) {
    Get-ChildItem -LiteralPath $Root -Recurse -Force | ForEach-Object {
        $relative = $_.FullName.Substring($Root.TrimEnd('\').Length).TrimStart('\')
        if ($_.PSIsContainer) { "dir`t$relative" } else { "file`t$relative`t$($_.Length)" }
    } | Sort-Object
}

# Source: a large file mixing random and repeated blocks, many small files, a database and names
# with accents and mixed case.
$source = Join-Path $Work 'source'
New-Item -ItemType Directory -Path (Join-Path $source "$accented\sub") | Out-Null
$random = New-Object Random 11
$large = Join-Path $source 'grande.bin'
$stream = [IO.File]::Create($large)
try {
    $block = New-Object byte[] (1MB)
    for ($i = 0; $i -lt $LargeMiB; $i++) {
        if ($i % 4 -eq 0) { [Array]::Clear($block, 0, $block.Length); $block[$i % $block.Length] = [byte]$i }
        else { $random.NextBytes($block) }
        $stream.Write($block, 0, $block.Length)
    }
} finally { $stream.Dispose() }
[IO.File]::WriteAllText((Join-Path $source $hello), 'HOLO montado')
[IO.File]::WriteAllText((Join-Path $source 'Leia-Me.TXT'), 'Mixed case')
[IO.File]::WriteAllBytes((Join-Path $source 'vazio.dat'), (New-Object byte[] 0))
for ($i = 0; $i -lt 1500; $i++) {
    $folder = Join-Path $source ("$accented\sub\g" + ($i % 30))
    if (!(Test-Path -LiteralPath $folder)) { New-Item -ItemType Directory -Path $folder | Out-Null }
    [IO.File]::WriteAllText((Join-Path $folder "nota-$i.txt"), "nota $i " * ($i % 50 + 1))
}
New-Item -ItemType Directory -Path (Join-Path $source 'vazia') | Out-Null
if ($PythonPath) {
    $python = (Resolve-Path -LiteralPath $PythonPath).Path
} else {
    $python = Get-Command python -All -CommandType Application -ErrorAction SilentlyContinue |
        Where-Object { $_.Source -notmatch '[\\/]Microsoft[\\/]WindowsApps[\\/]' } |
        Select-Object -First 1 -ExpandProperty Source
}
if ($python) {
    & $python -I -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('create table t(id integer primary key, v text)'); c.executemany('insert into t(v) values(?)', [('linha %d' % i,) for i in range(20000)]); c.commit(); c.close()" (Join-Path $source 'dados.sqlite')
    if ($LASTEXITCODE -ne 0) { throw 'Could not prepare the read-only SQLite fixture.' }
}
$archive = Join-Path $Work 'teste.holo'
& $Holo pack $source $archive | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'pack failed.' }
$archiveHash = (Get-FileHash -LiteralPath $archive).Hash

$mount = Start-Mount $archive
$drive = $mount.Drive
try {
    # Same names, sizes and bytes.
    $expected = Get-Tree $source
    $actual = Get-Tree "$drive\"
    if (Compare-Object $expected $actual) { throw 'The mounted tree differs from the source.' }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    foreach ($file in Get-ChildItem -LiteralPath $source -Recurse -File) {
        $mounted = Join-Path "$drive\" $file.FullName.Substring($source.Length + 1)
        if ((Get-FileHash -LiteralPath $mounted).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {
            throw "Different bytes in $mounted."
        }
    }
    $seconds = $watch.Elapsed.TotalSeconds
    Write-Output ("Hashed every file through the drive in {0:N1} s." -f $seconds)

    # Another case still opens the file, as Windows programs expect.
    if ([IO.File]::ReadAllText("$drive\LEIA-ME.txt") -cne 'Mixed case') { throw 'Case-insensitive open failed.' }
    if ([IO.File]::ReadAllText("$drive\" + $hello.ToUpperInvariant()) -cne 'HOLO montado') { throw 'Accented case-insensitive open failed.' }

    # Parallel random reads compared with the source.
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Threading.Tasks;
public static class HoloMountCheck {
    public static long RandomReads(string mounted, string original, int threads, int reads) {
        long checkedBytes = 0;
        long size = new FileInfo(original).Length;
        Parallel.For(0, threads, new ParallelOptions { MaxDegreeOfParallelism = threads }, t => {
            var random = new Random(1000 + t);
            using (var a = new FileStream(mounted, FileMode.Open, FileAccess.Read, FileShare.Read, 1, FileOptions.RandomAccess))
            using (var b = new FileStream(original, FileMode.Open, FileAccess.Read, FileShare.Read, 1, FileOptions.RandomAccess)) {
                var x = new byte[300000]; var y = new byte[300000];
                for (int i = 0; i < reads; i++) {
                    long offset = (long)(random.NextDouble() * (size + 1000));
                    int length = random.Next(1, x.Length);
                    a.Position = offset; b.Position = offset;
                    int na = ReadAll(a, x, length), nb = ReadAll(b, y, length);
                    if (na != nb) throw new Exception("Length differs at " + offset);
                    for (int j = 0; j < na; j++) if (x[j] != y[j]) throw new Exception("Byte differs at " + (offset + j));
                    System.Threading.Interlocked.Add(ref checkedBytes, na);
                }
            }
        });
        return checkedBytes;
    }
    static int ReadAll(Stream s, byte[] buffer, int length) {
        int total = 0;
        while (total < length) { int n = s.Read(buffer, total, length - total); if (n == 0) break; total += n; }
        return total;
    }
}
'@
    $watch.Restart()
    $bytes = [HoloMountCheck]::RandomReads("$drive\grande.bin", $large, 8, 150)
    Write-Output ("Compared {0:N0} MB in 1200 parallel random reads in {1:N1} s." -f ($bytes / 1MB), $watch.Elapsed.TotalSeconds)

    # SQLite reads the database straight from the drive.
    Write-Output 'Checking SQLite, case and writes.'
    if ($python) {
        $count = & $python -I -c "import sqlite3,sys; c=sqlite3.connect('file:'+sys.argv[1]+'?mode=ro', uri=True); print(c.execute('select count(*), sum(length(v)) from t').fetchone()[0])" "$drive/dados.sqlite"
        if ($LASTEXITCODE -ne 0 -or "$count".Trim() -ne '20000') { throw "SQLite could not read the mounted database: $count" }
    }

    # Every write is refused and the archive stays the same.
    $attempts = @(
        { [IO.File]::WriteAllText("$drive\novo.txt", 'x') },
        { [IO.File]::AppendAllText("$drive\Leia-Me.TXT", 'x') },
        { New-Item -ItemType Directory -Path "$drive\nova" | Out-Null },
        { Remove-Item -LiteralPath "$drive\vazio.dat" },
        { Rename-Item -LiteralPath "$drive\vazio.dat" -NewName 'outro.dat' },
        { Remove-Item -LiteralPath "$drive\vazia" },
        { [IO.File]::SetLastWriteTime("$drive\vazio.dat", [DateTime]::Now) }
    )
    foreach ($attempt in $attempts) {
        Write-Output "  write attempt: $attempt"
        $failed = $false
        try { & $attempt } catch { $failed = $true }
        if (!$failed) { throw "A write succeeded on the read-only drive: $attempt" }
    }
    if (Test-Path -LiteralPath "$drive\novo.txt") { throw 'A new file appeared on the drive.' }
} finally {
    Stop-Mount $mount
}
if ((Get-FileHash -LiteralPath $archive).Hash -ne $archiveHash) { throw 'Mounting changed the archive.' }

Write-Output 'Checking damaged archives.'
# Repairable damage is fixed on the fly; damage beyond repair fails the read instead of returning
# wrong bytes, and the other files keep working.
$bytes = [IO.File]::ReadAllBytes($archive)
$bytes[40000] = $bytes[40000] -bxor 0xFF
$repairable = Join-Path $Work 'reparavel.holo'
[IO.File]::WriteAllBytes($repairable, $bytes)
$mount = Start-Mount $repairable
try {
    if ((Get-FileHash -LiteralPath "$($mount.Drive)\grande.bin").Hash -ne (Get-FileHash -LiteralPath $large).Hash) {
        throw 'A repairable archive returned different bytes.'
    }
} finally { Stop-Mount $mount }

$bare = Join-Path $Work 'sem-protecao.holo'
& $Holo pack $source $bare --protection none | Out-Null
$bytes = [IO.File]::ReadAllBytes($bare)
# The middle of the archive falls inside the large file, which takes most of it.
$middle = [int]($bytes.Length / 2)
for ($i = $middle; $i -lt $middle + 64; $i++) { $bytes[$i] = $bytes[$i] -bxor 0xFF }
$broken = Join-Path $Work 'danificado.holo'
[IO.File]::WriteAllBytes($broken, $bytes)
$mount = Start-Mount $broken
try {
    $failed = $false
    try {
        $stream = [IO.File]::OpenRead("$($mount.Drive)\grande.bin")
        try {
            $buffer = New-Object byte[] (1MB)
            while ($stream.Read($buffer, 0, $buffer.Length) -gt 0) { }
        } finally { $stream.Dispose() }
    } catch [IO.IOException] { $failed = $true }
    if (!$failed) { throw 'Damage beyond repair did not fail the read.' }
    if ([IO.File]::ReadAllText("$($mount.Drive)\$hello") -cne 'HOLO montado') { throw 'An intact file stopped working.' }
} finally { Stop-Mount $mount }

Write-Output 'Checking that ending holo removes the drive.'
# Ending the process also removes the drive.
$mount = Start-Mount $archive
$mount.Process.Kill()
$deadline = (Get-Date).AddSeconds(15)
while ((Test-Path -LiteralPath "$($mount.Drive)\") -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100 }
if (Test-Path -LiteralPath "$($mount.Drive)\") { throw 'The drive stayed after the process ended.' }

Write-Output 'Checking positioned writes, truncation, flush and save-by-rename.'
$editSource = Join-Path $Work 'editable'
$editArchive = Join-Path $Work 'editable.holo'
[void][IO.Directory]::CreateDirectory($editSource)
[IO.File]::WriteAllText((Join-Path $editSource 'original.txt'), '0123456789')
& $Holo pack $editSource $editArchive | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Could not pack the editable test archive.' }
$mount = Start-Mount $editArchive -Writable
$applicationTest = Join-Path (Split-Path $PSScriptRoot -Parent) 'tests/mount-concurrent.py'
try {
    $path = "$($mount.Drive)\original.txt"
    $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
    $file = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, $share)
    try {
        $file.Position = 3
        $file.Write([Text.Encoding]::ASCII.GetBytes('HOLO'), 0, 4)
        $file.SetLength(16)
        $file.Position = 15
        if ($file.ReadByte() -ne 0) { throw 'Extended data is not zero-filled.' }
        $file.SetLength(9)
        $file.Flush($true)
        $flushed = Join-Path $Work 'flushed.txt'
        & $Holo extract $editArchive original.txt $flushed
        if ($LASTEXITCODE -ne 0 -or [IO.File]::ReadAllText($flushed) -cne '012HOLO78') {
            throw 'FlushFileBuffers did not publish the edited bytes.'
        }
    } finally { $file.Dispose() }
    $folder = "$($mount.Drive)\New"
    [void][IO.Directory]::CreateDirectory($folder)
    $temp = Join-Path $folder 'save.tmp'
    [IO.File]::WriteAllText($temp, 'saved through rename')
    [IO.File]::Move($temp, $path, $true)
    if ([IO.File]::Exists($temp) -or [IO.File]::ReadAllText($path) -cne 'saved through rename') {
        throw 'The replacement rename did not publish the new file.'
    }
    [IO.File]::WriteAllText((Join-Path $folder 'other.txt'), 'new entry')
    if ($python) {
        Write-Output 'Checking simultaneous positioned writes and Git commits.'
        & $python -I $applicationTest exercise "$($mount.Drive)\" $Holo $editArchive $Work
        if ($LASTEXITCODE -ne 0) { throw 'Concurrent application test failed.' }
    }
} finally { Stop-Mount $mount }

& $Holo verify $editArchive | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Edited archive failed verification.' }
# Remount under the session owner's permissions for Git's ownership checks.
$mount = Start-Mount $editArchive -Writable
try {
    if ([IO.File]::ReadAllText("$($mount.Drive)\ORIGINAL.TXT") -cne 'saved through rename' -or
        [IO.File]::ReadAllText("$($mount.Drive)\New\other.txt") -cne 'new entry') {
        throw 'Remount did not show the committed files.'
    }
    if ($python) {
        & $python -I $applicationTest verify "$($mount.Drive)\"
        if ($LASTEXITCODE -ne 0) { throw 'Remount after concurrent writes and Git failed.' }
    }
} finally { Stop-Mount $mount }

if ($python) {
    Write-Output 'Checking SQLite journals, competing processes, multi-file commit and rollback.'
    $sqliteTest = Join-Path (Split-Path $PSScriptRoot -Parent) 'tests/mount-sqlite.py'
    $sqliteSource = Join-Path $Work 'sqlite'
    $sqliteArchive = Join-Path $Work 'sqlite.holo'
    [void][IO.Directory]::CreateDirectory($sqliteSource)
    & $python -I $sqliteTest prepare $sqliteSource
    if ($LASTEXITCODE -ne 0) { throw 'Could not prepare writable SQLite fixtures.' }
    & $Holo pack $sqliteSource $sqliteArchive | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not pack the SQLite archive.' }
    $mount = Start-Mount $sqliteArchive -Writable
    try {
        & $python -I $sqliteTest exercise "$($mount.Drive)\" $Holo $sqliteArchive (Join-Path $Work 'sqlite-published')
        if ($LASTEXITCODE -ne 0) { throw 'Writable SQLite test failed.' }
    } finally { Stop-Mount $mount }
    & $Holo verify $sqliteArchive | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'The SQLite archive failed verification.' }
    $mount = Start-Mount $sqliteArchive
    try {
        & $python -I $sqliteTest verify "$($mount.Drive)\"
        if ($LASTEXITCODE -ne 0) { throw 'SQLite remount test failed.' }
    } finally { Stop-Mount $mount }
} else {
    Write-Warning 'Python 3 was not found. Pass -PythonPath to run the SQLite tests.'
}
Write-Output 'Mount checks passed.'
