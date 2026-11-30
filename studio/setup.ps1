[CmdletBinding()]
param([switch]$Associate, [switch]$ExplorerMenu, [switch]$Uninstall, [switch]$NoRegistration, [string]$InstallRoot)

$ErrorActionPreference = 'Stop'
$progId = 'PedroVitor.HoloStudio'
$classes = 'HKCU:\Software\Classes'
$registered = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\HoloStudio'
$extension = Join-Path $classes '.holo\OpenWithProgids'
$fileClass = Join-Path $classes $progId
if (!$InstallRoot) {
    $InstallRoot = Join-Path $env:LOCALAPPDATA 'Programs\HOLO Studio'
} elseif (!$NoRegistration) {
    throw 'A custom path requires -NoRegistration.'
}
$InstallRoot = [IO.Path]::GetFullPath($InstallRoot)
$exe = Join-Path $InstallRoot 'HoloStudio.exe'
$marker = Join-Path $InstallRoot '.holo-studio-install'
$files = @('HoloStudio.exe', 'holo.exe', 'setup.ps1', 'LICENSE', 'studio.md')

$verbs = [ordered]@{
    'Software\Classes\*\shell\PedroVitor.HoloPack' = @('Compactar com HOLO', '--explorer-pack')
    'Software\Classes\Directory\shell\PedroVitor.HoloPack' = @('Compactar com HOLO', '--explorer-pack')
    'Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloExtract' = @('Extrair com HOLO', '--explorer-extract')
}

function Add-ExplorerMenu {
    $registry = [Microsoft.Win32.Registry]::CurrentUser
    foreach ($path in $verbs.Keys) {
        $key = $registry.CreateSubKey($path)
        try {
            $key.SetValue('', $verbs[$path][0])
            $key.SetValue('Icon', ('"' + $exe + '",0'))
            $key.SetValue('MultiSelectModel', 'Single')
            $command = $key.CreateSubKey('command')
            try { $command.SetValue('', ('"' + $exe + '" ' + $verbs[$path][1] + ' "%1"')) }
            finally { $command.Dispose() }
        } finally { $key.Dispose() }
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

if ($Uninstall) {
    if (!(Test-Path -LiteralPath $marker -PathType Leaf)) { throw 'Studio installation not found.' }
    foreach ($name in $files) {
        $path = Join-Path $InstallRoot $name
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    Remove-Item -LiteralPath $marker
    if (!$NoRegistration) {
        Remove-Association
        foreach ($path in $verbs.Keys) {
            [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($path, $false)
        }
        if (Test-Path -LiteralPath $registered) { Remove-Item -LiteralPath $registered -Recurse }
        $menu = [Environment]::GetFolderPath('Programs')
        $shortcut = Join-Path $menu 'HOLO Studio.lnk'
        if (Test-Path -LiteralPath $shortcut -PathType Leaf) { Remove-Item -LiteralPath $shortcut }
    }
    if (!(Get-ChildItem -LiteralPath $InstallRoot -Force)) { Remove-Item -LiteralPath $InstallRoot }
    Write-Output 'HOLO Studio removed.'
    return
}

if (![Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -notin @('AMD64','ARM64')) {
    throw 'HOLO Studio requires Windows with x64 support.'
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
    New-ItemProperty -Path $registered -Name DisplayName -Value 'HOLO Studio' -Force | Out-Null
    New-ItemProperty -Path $registered -Name DisplayIcon -Value $exe -Force | Out-Null
    New-ItemProperty -Path $registered -Name UninstallString -Value ('powershell.exe -NoProfile -File "' + $setup + '" -Uninstall') -Force | Out-Null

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
}
Write-Output $exe
