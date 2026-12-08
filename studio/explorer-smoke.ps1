param([Parameter(Mandatory)][string]$Executable, [Parameter(Mandatory)][string]$Work)

# Runs the Explorer menu commands exactly as the registry starts them and checks what lands on disk.
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path $Work | Out-Null
function Invoke-ExplorerAction([string]$Mode, [string]$Path, [string]$Extra = '', [int]$Expected = 0) {
    $process = Start-Process -FilePath $Executable -ArgumentList ($Mode + ' "' + $Path + '"' + $Extra) -WindowStyle Hidden -PassThru
    if (!$process.WaitForExit(30000)) { $process.Kill(); throw "Explorer action $Mode timed out." }
    if ($process.ExitCode -ne $Expected) { throw "Explorer action $Mode returned $($process.ExitCode), expected $Expected." }
}
function Assert-Text([string]$Path, [string]$Text) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf) -or [IO.File]::ReadAllText($Path) -cne $Text) {
        throw "Unexpected content at $Path."
    }
}

$text = 'HOLO Explorer'
$file = Join-Path $Work 'memo com espaco.txt'
[IO.File]::WriteAllText($file, $text)
Invoke-ExplorerAction '--explorer-pack' $file
$archive = Join-Path $Work 'memo com espaco.holo'
if (!(Test-Path -LiteralPath $archive -PathType Leaf)) { throw 'Compress did not create memo com espaco.holo.' }
$first = (Get-FileHash -LiteralPath $archive).Hash
Invoke-ExplorerAction '--explorer-pack' $file
if (!(Test-Path -LiteralPath (Join-Path $Work 'memo com espaco (2).holo')) -or (Get-FileHash -LiteralPath $archive).Hash -ne $first) {
    throw 'Compressing again must create a numbered archive and keep the first one.'
}

Invoke-ExplorerAction '--explorer-extract-to' $archive
Assert-Text (Join-Path $Work 'memo com espaco\memo com espaco.txt') $text
Invoke-ExplorerAction '--explorer-extract-here' $archive ' --on-conflict cancel' 2
if (Test-Path -LiteralPath (Join-Path $Work 'memo com espaco (2).txt')) { throw 'A cancelled extraction wrote a file.' }
Invoke-ExplorerAction '--explorer-extract-here' $archive ' --on-conflict keep-both'
Assert-Text (Join-Path $Work 'memo com espaco (2).txt') $text
Assert-Text $file $text
$alone = Join-Path $Work 'sozinho'
New-Item -ItemType Directory -Path $alone | Out-Null
Copy-Item -LiteralPath $archive -Destination $alone
Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $alone 'memo com espaco.holo')
Assert-Text (Join-Path $alone 'memo com espaco.txt') $text

$folder = Join-Path $Work 'projeto com espaco'
New-Item -ItemType Directory -Path (Join-Path $folder 'docs') | Out-Null
[IO.File]::WriteAllText((Join-Path $folder 'docs\note.txt'), $text)
Invoke-ExplorerAction '--explorer-pack' $folder
$folderArchive = "$folder.holo"
Invoke-ExplorerAction '--explorer-extract-here' $folderArchive ' --on-conflict keep-both'
Assert-Text (Join-Path $Work 'projeto com espaco (2)\docs\note.txt') $text
Invoke-ExplorerAction '--explorer-extract-to' $folderArchive
Assert-Text (Join-Path $Work 'projeto com espaco (3)\docs\note.txt') $text
Assert-Text (Join-Path $folder 'docs\note.txt') $text

$clean = Join-Path $Work 'limpo'
New-Item -ItemType Directory -Path $clean | Out-Null
Copy-Item -LiteralPath $folderArchive -Destination $clean
Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $clean 'projeto com espaco.holo')
Assert-Text (Join-Path $clean 'projeto com espaco\docs\note.txt') $text
Invoke-ExplorerAction '--explorer-extract' (Join-Path $clean 'projeto com espaco.holo')
Assert-Text (Join-Path $clean 'projeto com espaco (2)\docs\note.txt') $text

# A selection of several items becomes one archive named after their folder.
$selection = Join-Path $Work 'selecao'
New-Item -ItemType Directory -Path (Join-Path $selection 'sub') | Out-Null
[IO.File]::WriteAllText((Join-Path $selection 'um.txt'), $text)
[IO.File]::WriteAllText((Join-Path $selection 'sub\dois.txt'), $text)
$started = foreach ($item in @((Join-Path $selection 'um.txt'), (Join-Path $selection 'sub'))) {
    Start-Process -FilePath $Executable -ArgumentList ('--explorer-pack "' + $item + '"') -WindowStyle Hidden -PassThru
}
foreach ($process in $started) {
    if (!$process.WaitForExit(30000)) { $process.Kill(); throw 'Selection pack timed out.' }
    if ($process.ExitCode -ne 0) { throw "Selection pack returned $($process.ExitCode)." }
}
$bundle = Join-Path $selection 'selecao.holo'
if (!(Test-Path -LiteralPath $bundle)) { throw 'A selection did not become one archive.' }
Invoke-ExplorerAction '--explorer-extract-to' $bundle
Assert-Text (Join-Path $selection 'selecao\um.txt') $text
Assert-Text (Join-Path $selection 'selecao\sub\dois.txt') $text

# .rar files are extracted with the tar.exe that ships with Windows.
$rarFixtures = Join-Path $PSScriptRoot 'fixtures'
$tar = Join-Path $env:SystemRoot 'System32\tar.exe'
& $tar -tf (Join-Path $rarFixtures 'amostra.rar') *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Warning 'This Windows tar.exe does not read RAR5; skipping the .rar checks.'
} else {
    $rarWork = Join-Path $Work 'rar'
    New-Item -ItemType Directory -Path $rarWork | Out-Null
    foreach ($name in @('amostra.rar', 'unico.rar', 'senha.rar')) { Copy-Item -LiteralPath (Join-Path $rarFixtures $name) -Destination $rarWork }
    $rarText = 'HOLO RAR'
    $accented = 'pasta ' + [char]0xE7 + [char]0xE3 + 'o'  # ASCII source for Windows PowerShell 5.1
    # Several top-level items go into a folder named after the .rar.
    Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $rarWork 'amostra.rar')
    Assert-Text (Join-Path $rarWork 'amostra\notas.txt') $rarText
    Assert-Text (Join-Path (Join-Path $rarWork (Join-Path 'amostra' $accented)) 'sub\dois.txt') $rarText
    Invoke-ExplorerAction '--explorer-extract-to' (Join-Path $rarWork 'amostra.rar')
    Assert-Text (Join-Path (Join-Path $rarWork (Join-Path 'amostra (2)' $accented)) 'sub\dois.txt') $rarText
    # A single item lands next to the .rar and is never replaced.
    Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $rarWork 'unico.rar')
    Assert-Text (Join-Path $rarWork 'notas.txt') $rarText
    Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $rarWork 'unico.rar') ' --on-conflict cancel' 2
    Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $rarWork 'unico.rar') ' --on-conflict keep-both'
    Assert-Text (Join-Path $rarWork 'notas (2).txt') $rarText
    # Encrypted archives fail cleanly.
    Invoke-ExplorerAction '--explorer-extract-to' (Join-Path $rarWork 'senha.rar') ' --quiet' 1
    if (Test-Path -LiteralPath (Join-Path $rarWork 'senha')) { throw 'A failed .rar extraction left output behind.' }
    # tar.exe never returns on a RAR5 file cut short, so the Studio must refuse it first.
    $whole = [IO.File]::ReadAllBytes((Join-Path $rarFixtures 'amostra.rar'))
    [IO.File]::WriteAllBytes((Join-Path $rarWork 'cortado.rar'), $whole[0..([int]($whole.Length / 2))])
    Invoke-ExplorerAction '--explorer-extract-to' (Join-Path $rarWork 'cortado.rar') ' --quiet' 1
    if (Test-Path -LiteralPath (Join-Path $rarWork 'cortado')) { throw 'A truncated .rar left output behind.' }
}

# Create fresh samples with the system extractor's matching archive writer.
$externalSource = Join-Path $Work 'external-source'
New-Item -ItemType Directory -Path $externalSource | Out-Null
[IO.File]::WriteAllText((Join-Path $externalSource 'nota.txt'), $text)
foreach ($ext in @('zip', '7z', 'tar.gz')) {
    $case = Join-Path $Work ('format-' + $ext)
    New-Item -ItemType Directory -Path $case | Out-Null
    $fixture = Join-Path $case "amostra com espaco.$ext"
    switch ($ext) {
        'zip' { & $tar --format=zip -cf $fixture -C $externalSource nota.txt }
        '7z' { & $tar --format=7zip -cf $fixture -C $externalSource nota.txt }
        'tar.gz' { & $tar -czf $fixture -C $externalSource nota.txt }
    }
    if ($LASTEXITCODE -ne 0) { throw "Could not generate .$ext fixture." }
    Invoke-ExplorerAction '--explorer-extract-to' $fixture
    Assert-Text (Join-Path $case 'amostra com espaco/nota.txt') $text
    Invoke-ExplorerAction '--explorer-extract-here' $fixture
    Assert-Text (Join-Path $case 'nota.txt') $text
}

# Extracting while freeing space deletes the .holo, so automation must confirm it with --yes.
$freeing = Join-Path $Work 'liberar'
New-Item -ItemType Directory -Path (Join-Path $freeing 'origem\docs') | Out-Null
[IO.File]::WriteAllText((Join-Path $freeing 'origem\docs\nota.txt'), $text)
# Large enough that freeing space as it goes needs less room than keeping the archive.
$noise = New-Object byte[] (1MB)
$random = New-Object Random 9
$large = [IO.File]::Create((Join-Path $freeing 'origem\grande.bin'))
try { for ($i = 0; $i -lt 160; $i++) { $random.NextBytes($noise); $large.Write($noise, 0, $noise.Length) } } finally { $large.Dispose() }
$holo = Join-Path (Split-Path -Parent $Executable) 'holo.exe'
$consumable = Join-Path $freeing 'origem.holo'
& $holo pack (Join-Path $freeing 'origem') $consumable | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'pack failed.' }
Invoke-ExplorerAction '--explorer-extract-free' $consumable ' --quiet' 1
if (!(Test-Path -LiteralPath $consumable)) { throw 'An unconfirmed extraction deleted the archive.' }
Invoke-ExplorerAction '--explorer-extract-free' $consumable ' --quiet --yes'
Assert-Text (Join-Path $freeing 'origem (2)\docs\nota.txt') $text
if ((Test-Path -LiteralPath $consumable) -or (Test-Path -LiteralPath "$consumable.unpacking")) {
    throw 'The archive or its journal remained after extracting while freeing space.'
}
# With too little room to keep the .holo, Extrair para nova pasta extracts while freeing space once confirmed.
& $holo pack (Join-Path $freeing 'origem') $consumable | Out-Null
$env:HOLO_TEST_FREE_BYTES = '1'
try {
    Invoke-ExplorerAction '--explorer-extract-to' $consumable ' --quiet' 1
    if (!(Test-Path -LiteralPath $consumable)) { throw 'A failed extraction deleted the archive.' }
} finally { Remove-Item Env:\HOLO_TEST_FREE_BYTES }
$space = & $holo space $consumable (Join-Path $freeing 'origem (3)')
$plan = @{}; foreach ($line in $space) { $key, $value = $line -split "`t"; $number = 0L; if ([long]::TryParse($value, [ref]$number)) { $plan[$key] = $number } }
$env:HOLO_TEST_FREE_BYTES = [string]($plan.consume + $plan.reserve)
try {
    if ($plan.consume -lt $plan.keep) {
        Invoke-ExplorerAction '--explorer-extract-to' $consumable ' --quiet --yes'
        Assert-Text (Join-Path $freeing 'origem (3)\docs\nota.txt') $text
        if (Test-Path -LiteralPath $consumable) { throw 'The suggested extraction kept the archive.' }
    }
} finally { Remove-Item Env:\HOLO_TEST_FREE_BYTES }

# Mounting needs WinFsp; --quiet mounts, checks the drive and unmounts at once.
$winfsp = Get-ItemProperty -Path 'HKLM:\SOFTWARE\WOW6432Node\WinFsp' -Name InstallDir -ErrorAction SilentlyContinue
if ($winfsp) {
    Invoke-ExplorerAction '--explorer-mount' $folderArchive ' --quiet'
} else {
    Write-Warning 'WinFsp is not installed; skipping the mount check.'
    Invoke-ExplorerAction '--explorer-mount' $folderArchive ' --quiet' 1
}

[IO.File]::WriteAllText((Join-Path $Work 'falso.holo'), 'not an archive')
Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $Work 'falso.holo') ' --quiet' 1
if (Test-Path -LiteralPath (Join-Path $Work 'falso')) { throw 'A failed extraction left output behind.' }
if (Get-ChildItem -LiteralPath $Work -Recurse -Force -Directory -Filter '.holo-studio-*') {
    throw 'Explorer commands left staging folders behind.'
}
