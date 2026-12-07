[CmdletBinding()]
param([switch]$Associate, [switch]$ExplorerMenu, [switch]$Uninstall, [switch]$NoRegistration, [string]$InstallRoot)

$ErrorActionPreference = 'Stop'
$progId = 'PedroVitor.HoloStudio'
$classes = 'HKCU:\Software\Classes'
$registered = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\HoloStudio'
$extension = Join-Path $classes '.holo\OpenWithProgids'
$fileClass = Join-Path $classes $progId
$dropId = '{A98A9FBC-91E6-4CBD-A85B-9ABE8D539716}'
$dropClass = "Software\Classes\CLSID\$dropId"
$dropHandler = "Software\Classes\$progId\shellex\DropHandler"
if (!$InstallRoot) {
    $InstallRoot = Join-Path $env:LOCALAPPDATA 'Programs\HOLO Studio'
} elseif (!$NoRegistration) {
    throw 'A custom path requires -NoRegistration.'
}
$InstallRoot = [IO.Path]::GetFullPath($InstallRoot)
$exe = Join-Path $InstallRoot 'HoloStudio.exe'
$marker = Join-Path $InstallRoot '.holo-studio-install'
$files = @('HoloStudio.exe', 'holo.exe', 'setup.ps1', 'LICENSE', 'studio.md', 'cli.md', 'compatibilidade.md', 'format-v0.8.md', 'snapshots.md', 'chameleon.md', 'REVERSE_ENGINE.md')
$releaseFiles = @('CHANGELOG.md', 'components.md')
$gameFiles = @('holo-gba-recomp.exe', 'holo-n64-runtime.exe', 'mupen64plus_next_libretro.dll', 'N64Recomp.exe', 'REVERSE-LICENSES.txt')

# Classic Explorer menu commands. They accept a selection and never replace existing files.
$verbs = [ordered]@{
    'Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloExtractHere' = @('Extrair aqui', '--explorer-extract-here')
    'Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloExtractTo' = @('Extrair para nova pasta', '--explorer-extract-to')
    'Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloSnapshot' = @('Adicionar snapshot…', '--snapshot-add')
    'Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloMount' = @('Montar como unidade', '--explorer-mount')
    'Software\Classes\SystemFileAssociations\.rar\shell\PedroVitor.HoloExtractHere' = @('Extrair aqui com HOLO', '--explorer-extract-here')
    'Software\Classes\SystemFileAssociations\.rar\shell\PedroVitor.HoloExtractTo' = @('Extrair com HOLO para nova pasta', '--explorer-extract-to')
    'Software\Classes\SystemFileAssociations\.zip\shell\PedroVitor.HoloExtractHere' = @('Extrair aqui com HOLO', '--explorer-extract-here')
    'Software\Classes\SystemFileAssociations\.zip\shell\PedroVitor.HoloExtractTo' = @('Extrair com HOLO para nova pasta', '--explorer-extract-to')
    'Software\Classes\SystemFileAssociations\.7z\shell\PedroVitor.HoloExtractHere' = @('Extrair aqui com HOLO', '--explorer-extract-here')
    'Software\Classes\SystemFileAssociations\.7z\shell\PedroVitor.HoloExtractTo' = @('Extrair com HOLO para nova pasta', '--explorer-extract-to')
    'Software\Classes\SystemFileAssociations\.gz\shell\PedroVitor.HoloExtractHere' = @('Extrair aqui com HOLO', '--explorer-extract-here')
    'Software\Classes\SystemFileAssociations\.gz\shell\PedroVitor.HoloExtractTo' = @('Extrair com HOLO para nova pasta', '--explorer-extract-to')
}
$packMenus = @('Software\Classes\*\shell\PedroVitor.Holo', 'Software\Classes\Directory\shell\PedroVitor.Holo')
$legacyVerbs = @('Software\Classes\*\shell\PedroVitor.HoloPack', 'Software\Classes\Directory\shell\PedroVitor.HoloPack',
    'Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloExtract')

function Remove-Verbs([string[]]$Paths) {
    foreach ($path in $Paths) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($path, $false) }
}

# Removes registry keys left empty by the commands and the association, innermost first.
function Remove-EmptyKeys {
    $registry = [Microsoft.Win32.Registry]::CurrentUser
    foreach ($path in @('Software\Classes\SystemFileAssociations\.holo\shell', 'Software\Classes\SystemFileAssociations\.holo',
                        'Software\Classes\SystemFileAssociations\.rar\shell', 'Software\Classes\SystemFileAssociations\.rar',
                        'Software\Classes\SystemFileAssociations\.zip\shell', 'Software\Classes\SystemFileAssociations\.zip',
                        'Software\Classes\SystemFileAssociations\.7z\shell', 'Software\Classes\SystemFileAssociations\.7z',
                        'Software\Classes\SystemFileAssociations\.gz\shell', 'Software\Classes\SystemFileAssociations\.gz',
                        'Software\Classes\.holo\OpenWithProgids', 'Software\Classes\.holo')) {
        $key = $registry.OpenSubKey($path)
        if (!$key) { continue }
        try { $empty = $key.SubKeyCount -eq 0 -and $key.ValueCount -eq 0 } finally { $key.Dispose() }
        if ($empty) { $registry.DeleteSubKey($path, $false) }
    }
}

function Add-ExplorerMenu {
    Remove-Verbs $legacyVerbs
    $registry = [Microsoft.Win32.Registry]::CurrentUser
    foreach ($path in $packMenus) {
        $menu = $registry.CreateSubKey($path)
        try {
            $menu.SetValue('MUIVerb', 'HOLO')
            $menu.SetValue('Icon', ('"' + $exe + '",0'))
            $menu.SetValue('SubCommands', '')
            foreach ($verb in @(
                @('01Options', 'Adicionar para o arquivo…', '--explorer-pack-options')
                @('02Quick', 'Adicionar para .holo', '--explorer-pack')
            )) {
                $key = $menu.CreateSubKey('shell\' + $verb[0])
                try {
                    $key.SetValue('', $verb[1])
                    $key.SetValue('Icon', ('"' + $exe + '",0'))
                    $key.SetValue('MultiSelectModel', 'Player')
                    $command = $key.CreateSubKey('command')
                    try { $command.SetValue('', ('"' + $exe + '" ' + $verb[2] + ' "%1"')) }
                    finally { $command.Dispose() }
                } finally { $key.Dispose() }
            }
        } finally { $menu.Dispose() }
    }
    foreach ($path in $verbs.Keys) {
        $key = $registry.CreateSubKey($path)
        try {
            $key.SetValue('', $verbs[$path][0])
            $key.SetValue('Icon', ('"' + $exe + '",0'))
            $key.SetValue('MultiSelectModel', $(if ($verbs[$path][1] -eq '--snapshot-add') { 'Single' } else { 'Player' }))
            if ($path.Contains('\.gz\shell\')) { $key.SetValue('AppliesTo', 'System.FileName:~"*.tar.gz"') }
            $command = $key.CreateSubKey('command')
            try { $command.SetValue('', ('"' + $exe + '" ' + $verbs[$path][1] + ' "%1"')) }
            finally { $command.Dispose() }
        } finally { $key.Dispose() }
    }
}

function Set-ExplorerDrop([string]$Library) {
    $registry = [Microsoft.Win32.Registry]::CurrentUser
    if (!$Library) {
        $registry.DeleteSubKeyTree($dropHandler, $false)
        $registry.DeleteSubKeyTree($dropClass, $false)
        return
    }
    $server = $registry.CreateSubKey("$dropClass\InprocServer32")
    try {
        $server.SetValue('', $Library)
        $server.SetValue('ThreadingModel', 'Apartment')
    } finally { $server.Dispose() }
    $handler = $registry.CreateSubKey($dropHandler)
    try { $handler.SetValue('', $dropId) } finally { $handler.Dispose() }
}

function Remove-OldDropLibraries([string]$Keep) {
    foreach ($file in (Get-ChildItem -LiteralPath $InstallRoot -File -Filter 'HoloExplorer.*.dll')) {
        if ($file.FullName -ne $Keep -and $file.Name -cmatch '^HoloExplorer\.[a-f0-9]{32}\.dll$') {
            Remove-Item -LiteralPath $file.FullName -ErrorAction SilentlyContinue
        }
    }
}

function Remove-Association {
    if (Test-Path -LiteralPath $extension) {
        Remove-ItemProperty -LiteralPath $extension -Name $progId -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $fileClass) {
        Remove-Item -LiteralPath $fileClass -Recurse
    }
}

# Asks the Explorer to reload icons and menu commands after association changes.
function Update-Shell {
    if (!('HoloSetup.Shell' -as [type])) {
        Add-Type -Namespace HoloSetup -Name Shell -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int eventId, uint flags, System.IntPtr first, System.IntPtr second);
'@
    }
    [HoloSetup.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
}

if ($Uninstall) {
    if (!(Test-Path -LiteralPath $marker -PathType Leaf)) { throw 'Studio installation not found.' }
    foreach ($name in ($files + $releaseFiles + $gameFiles)) {
        $path = Join-Path $InstallRoot $name
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    Remove-Item -LiteralPath $marker
    if (!$NoRegistration) {
        Set-ExplorerDrop
        Remove-OldDropLibraries
        Remove-Association
        Remove-Verbs (@($verbs.Keys) + $packMenus + $legacyVerbs)
        Remove-EmptyKeys
        if (Test-Path -LiteralPath $registered) { Remove-Item -LiteralPath $registered -Recurse }
        $menu = [Environment]::GetFolderPath('Programs')
        $shortcut = Join-Path $menu 'HOLO Studio.lnk'
        if (Test-Path -LiteralPath $shortcut -PathType Leaf) { Remove-Item -LiteralPath $shortcut }
        Update-Shell
    }
    if (!(Get-ChildItem -LiteralPath $InstallRoot -Force)) { Remove-Item -LiteralPath $InstallRoot }
    Write-Output 'HOLO Studio removed.'
    return
}

if (![Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -notin @('AMD64','ARM64')) {
    throw 'HOLO Studio requires Windows with x64 support.'
}
$files += @($releaseFiles | Where-Object { Test-Path -LiteralPath (Join-Path $PSScriptRoot $_) -PathType Leaf })
if (@($gameFiles | Where-Object { Test-Path -LiteralPath (Join-Path $PSScriptRoot $_) -PathType Leaf }).Count -gt 0) {
    $files += $gameFiles
}
foreach ($name in $files) {
    if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $name) -PathType Leaf)) {
        throw "Missing installer file: $name"
    }
}
if ((Test-Path -LiteralPath $InstallRoot) -and !(Test-Path -LiteralPath $marker -PathType Leaf) -and
    (Get-ChildItem -LiteralPath $InstallRoot -Force)) {
    throw 'The destination contains files from another installation.'
}
if ([IO.Path]::GetFullPath($PSScriptRoot) -eq $InstallRoot) {
    throw 'Run setup from the extracted package, outside the installation folder.'
}
$version = (Get-Item -LiteralPath (Join-Path $PSScriptRoot 'HoloStudio.exe')).VersionInfo.ProductVersion
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'The package does not carry a HOLO Studio version.' }
New-Item -ItemType Directory -Path $InstallRoot -Force | Out-Null
foreach ($name in $files) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination (Join-Path $InstallRoot $name) -Force
}
[IO.File]::WriteAllText($marker, $progId)
if (!$NoRegistration) {
    $menu = [Environment]::GetFolderPath('Programs')
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut((Join-Path $menu 'HOLO Studio.lnk'))
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $InstallRoot
    $shortcut.Save()

    New-Item -Path $registered -Force | Out-Null
    $setup = Join-Path $InstallRoot 'setup.ps1'
    $size = [int]((Get-ChildItem -LiteralPath $InstallRoot -File | Measure-Object -Property Length -Sum).Sum / 1KB)
    $entries = [ordered]@{
        DisplayName = 'HOLO Studio'; DisplayVersion = $version; Publisher = 'HOLO Archiver'; DisplayIcon = $exe
        InstallLocation = $InstallRoot
        UninstallString = 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "' + $setup + '" -Uninstall'
    }
    foreach ($name in $entries.Keys) {
        New-ItemProperty -Path $registered -Name $name -Value $entries[$name] -Force | Out-Null
    }
    foreach ($name in @('NoModify', 'NoRepair')) {
        New-ItemProperty -Path $registered -Name $name -PropertyType DWord -Value 1 -Force | Out-Null
    }
    New-ItemProperty -Path $registered -Name EstimatedSize -PropertyType DWord -Value $size -Force | Out-Null

    if ($ExplorerMenu) { Add-ExplorerMenu }
    if ($Associate) {
        New-Item -Path $fileClass -Force | Out-Null
        Set-Item -Path $fileClass -Value 'Arquivo HOLO'
        $icon = Join-Path $fileClass 'DefaultIcon'
        New-Item -Path $icon -Force | Out-Null
        Set-Item -Path $icon -Value ('"' + $exe + '",0')
        $command = Join-Path $fileClass 'shell\open\command'
        New-Item -Path $command -Force | Out-Null
        Set-Item -Path $command -Value ('"' + $exe + '" "%1"')
        New-Item -Path $extension -Force | Out-Null
        New-ItemProperty -Path $extension -Name $progId -PropertyType String -Value '' -Force | Out-Null
    }
    $library = $null
    $sourceLibrary = Join-Path $PSScriptRoot 'HoloExplorer.dll'
    $native = [Microsoft.Win32.Registry]::GetValue('HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Environment',
        'PROCESSOR_ARCHITECTURE', $null)
    if ($ExplorerMenu -and $Associate -and $native -eq 'AMD64' -and (Test-Path -LiteralPath $sourceLibrary -PathType Leaf)) {
        $hash = (Get-FileHash -LiteralPath $sourceLibrary -Algorithm SHA256).Hash.Substring(0,32).ToLowerInvariant()
        $library = Join-Path $InstallRoot "HoloExplorer.$hash.dll"
        if (!(Test-Path -LiteralPath $library -PathType Leaf)) {
            Copy-Item -LiteralPath $sourceLibrary -Destination "$library.new" -Force
            Move-Item -LiteralPath "$library.new" -Destination $library
        }
    }
    Set-ExplorerDrop $library
    Remove-OldDropLibraries $library
    Update-Shell
}
Write-Output $exe
