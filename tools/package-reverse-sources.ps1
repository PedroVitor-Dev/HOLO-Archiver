[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$GameToolsDir,
    [Parameter(Mandatory)][string]$GbaSource,
    [Parameter(Mandatory)][string]$N64BuildDir,
    [Parameter(Mandatory)][string]$MupenSource,
    [Parameter(Mandatory)][string]$Output
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$Output = [IO.Path]::GetFullPath($Output)
$stage = Join-Path $Output 'reverse-sources'
New-Item -ItemType Directory -Path $stage -Force | Out-Null

$sdl = Join-Path $N64BuildDir 'SDL'
$n64 = Join-Path $N64BuildDir 'N64Recomp'
$header = Join-Path $N64BuildDir 'libretro/libretro.h'
$components = @(
    @{ Name = 'gba-recomp'; Path = $GbaSource; Url = 'https://github.com/JRickey/gba-recomp' },
    @{ Name = 'mupen64plus-next'; Path = $MupenSource; Url = 'https://github.com/libretro/mupen64plus-libretro-nx' },
    @{ Name = 'SDL'; Path = $sdl; Url = 'https://github.com/libsdl-org/SDL' },
    @{ Name = 'N64Recomp'; Path = $n64; Url = 'https://github.com/N64Recomp/N64Recomp' }
)
$members = [Collections.Generic.List[string]]::new()
$notices = [Collections.Generic.List[string]]::new()
$notices.Add('HOLO Reverse Engine')
$notices.Add('Os fontes e scripts de build acompanham os binários na mesma release, em HOLO-Reverse-Sources.zip.')
$notices.Add([IO.File]::ReadAllText((Join-Path $root 'tools/n64-runtime/NOTICE.txt')))
$notices.Add('A definição da API libretro.h vem do RetroArch, revisão d4131625c5c08474ba6d284f965bf1b4ec612c1b.')

foreach ($component in $components) {
    $source = $component.Path
    $revision = git -C $source rev-parse HEAD
    if ($LASTEXITCODE -or $revision -notmatch '^[0-9a-f]{40}$') { throw "Revisão inválida em $source." }
    $notices.Add("$($component.Name) $revision")
    $notices.Add("$($component.Url)/tree/$revision")
    $archive = Join-Path $stage ($component.Name + '.tar.gz')
    git -C $source archive --format=tar.gz "--output=$archive" "--prefix=$($component.Name)/" $revision
    if ($LASTEXITCODE) { throw "Falha ao empacotar os fontes de $($component.Name)." }
    $members.Add($archive)

    $licensedFiles = @(& git -C $source ls-files --recurse-submodules |
        Where-Object { $_ -match '(^|/)(LICEN[CS]E[^/]*|COPYING[^/]*|NOTICE[^/]*|THIRD-PARTY\.md)$' })
    if ($LASTEXITCODE -or $licensedFiles.Count -eq 0) { throw "Licenças ausentes em $source." }
    foreach ($relative in $licensedFiles) {
        $notices.Add('')
        $notices.Add("$($component.Name)/$relative")
        $notices.Add([IO.File]::ReadAllText((Join-Path $source $relative)))
    }
}

# N64Recomp uses submodules that git archive represents as empty directories.
$submodules = @(& git -C $n64 submodule status --recursive)
if ($LASTEXITCODE) { throw 'Falha ao consultar os submódulos do N64Recomp.' }
foreach ($submodule in $submodules) {
    if ($submodule -notmatch '^ ([0-9a-f]{40}) (\S+)') { throw "Submódulo indisponível: $submodule." }
    $hash, $subpath = $Matches[1], $Matches[2]
    $archive = Join-Path $stage ('N64Recomp-' + ($subpath -replace '/', '-') + '.tar.gz')
    git -C (Join-Path $n64 $subpath) archive --format=tar.gz "--output=$archive" "--prefix=N64Recomp/$subpath/" $hash
    if ($LASTEXITCODE) { throw "Falha ao empacotar o submódulo $subpath." }
    $members.Add($archive)
}

$notices.Add('')
$notices.Add('Licença da API Libretro')
$notices.Add(([IO.File]::ReadAllText($header) -split '\*/', 2)[0] + '*/')
$license = Join-Path $GameToolsDir 'REVERSE-LICENSES.txt'
[IO.File]::WriteAllLines($license, $notices)
$runtime = Join-Path $stage 'holo-tool-sources.tar.gz'
$sourceFiles = @('LICENSE', 'tools/n64-runtime', 'tools/setup-n64.ps1', 'tools/build-n64-core.ps1',
    'tools/setup-gba.ps1', 'tools/gba-recomp.patch')
tar -czf $runtime -C $root @sourceFiles -C (Split-Path -Parent $header) libretro.h
if ($LASTEXITCODE) { throw 'Falha ao empacotar os fontes e scripts do HOLO.' }
$members.Add($runtime)
$members.Add($license)
$bundle = Join-Path $Output 'HOLO-Reverse-Sources.zip'
Compress-Archive -LiteralPath $members.ToArray() -DestinationPath $bundle -Force
$sum = (Get-FileHash -LiteralPath $bundle -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$bundle.sha256", "$sum  $([IO.Path]::GetFileName($bundle))" + [char]10)
Write-Output $bundle
