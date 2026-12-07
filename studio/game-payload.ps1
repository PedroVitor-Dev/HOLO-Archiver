$gamePayload = @(
    'holo-gba-recomp.exe',
    'holo-n64-runtime.exe',
    'mupen64plus_next_libretro.dll',
    'N64Recomp.exe',
    'REVERSE-LICENSES.txt'
)

function Resolve-GamePayload([string]$Directory) {
    if (!$Directory) { return }
    foreach ($name in $gamePayload) {
        $path = Join-Path $Directory $name
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "Componente de jogos ausente: $name."
        }
        (Get-Item -LiteralPath $path).FullName
    }
}
