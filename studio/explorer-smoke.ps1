param([Parameter(Mandatory)][string]$Executable, [Parameter(Mandatory)][string]$Work)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path $Work | Out-Null
function Invoke-ExplorerAction([string]$Mode, [string]$Path) {
    $process = Start-Process -FilePath $Executable -ArgumentList ($Mode + ' "' + $Path + '"') -WindowStyle Hidden -PassThru
    if (!$process.WaitForExit(20000)) { $process.Kill(); throw "Explorer action $Mode timed out." }
    if ($process.ExitCode -ne 0) { throw "Explorer action $Mode failed: $($process.ExitCode)." }
}

$file = Join-Path $Work 'memo com espaco.txt'
$text = 'HOLO Explorer'
[IO.File]::WriteAllText($file, $text)
Invoke-ExplorerAction '--explorer-pack' $file
Invoke-ExplorerAction '--explorer-extract' "$file.holo"
$restored = Join-Path $Work 'memo com espaco.txt.extraido/memo com espaco.txt'
if ([IO.File]::ReadAllText($restored) -cne $text) { throw 'File restoration mismatch.' }

$folder = Join-Path $Work 'projeto com espaco'
New-Item -ItemType Directory -Path $folder | Out-Null
[IO.File]::WriteAllText((Join-Path $folder 'note.txt'), $text)
Invoke-ExplorerAction '--explorer-pack' $folder
Invoke-ExplorerAction '--explorer-extract' "$folder.holo"
if ([IO.File]::ReadAllText((Join-Path $Work 'projeto com espaco.extraido/note.txt')) -cne $text) {
    throw 'Folder restoration mismatch.'
}
