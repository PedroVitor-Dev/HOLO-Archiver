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

[IO.File]::WriteAllText((Join-Path $Work 'falso.holo'), 'not an archive')
Invoke-ExplorerAction '--explorer-extract-here' (Join-Path $Work 'falso.holo') ' --quiet' 1
if (Test-Path -LiteralPath (Join-Path $Work 'falso')) { throw 'A failed extraction left output behind.' }
if (Get-ChildItem -LiteralPath $Work -Recurse -Force -Directory -Filter '.holo-studio-*') {
    throw 'Explorer commands left staging folders behind.'
}
