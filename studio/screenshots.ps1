param([string]$Output = (Join-Path (Split-Path -Parent $PSScriptRoot) 'docs\images'), [switch]$SkipBuild)

# Builds a sample archive and renders the HOLO Studio screenshots used in the documentation.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (!$SkipBuild) { & (Join-Path $PSScriptRoot 'build.ps1') | Out-Null }
$studio = Join-Path $root 'target\studio\HoloStudio.exe'
$holo = Join-Path $root 'target\studio\holo.exe'
# Public Documents keeps personal names out of the paths shown in the captures.
$work = Join-Path ([Environment]::GetFolderPath('CommonDocuments')) ('HOLO Studio exemplos ' + [Guid]::NewGuid().ToString('N').Substring(0, 6))
$sample = Join-Path $work 'Projeto Aurora'
New-Item -ItemType Directory -Path $Output -Force | Out-Null

function Write-Sample([string]$Path, [string]$Text) {
    $file = Join-Path $sample $Path
    New-Item -ItemType Directory -Path (Split-Path -Parent $file) -Force | Out-Null
    [IO.File]::WriteAllText($file, $Text, [Text.UTF8Encoding]::new($false))
}

function Invoke-Capture([string]$Name, [string[]]$Arguments) {
    $target = Join-Path $Output $Name
    if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target }
    $quoted = @('--screenshot', $target) + $Arguments | ForEach-Object { '"' + $_ + '"' }
    $process = Start-Process -FilePath $studio -ArgumentList ($quoted -join ' ') -PassThru
    if (!$process.WaitForExit(60000)) { $process.Kill(); throw "Screenshot $Name timed out." }
    if ($process.ExitCode -ne 0) { throw "Screenshot $Name failed: $(Get-Content -Raw -LiteralPath "$target.error.txt")" }
    Write-Output $target
}

try {
    $report = @'
# Relatório anual do Projeto Aurora

O Projeto Aurora digitalizou o acervo histórico da cooperativa e reduziu o tempo de consulta.
Cada lote passa por verificação de integridade antes de ir para o armazenamento frio.

## Resultados de 2026

- 18.400 documentos digitalizados e catalogados.
- Cópias de segurança semanais com restauração testada a cada mês.
- Consulta por conteúdo sem extrair os arquivos.

## Próximos passos

1. Ampliar o índice para as atas de 2019 a 2022.
2. Treinar a equipe de atendimento no novo fluxo de pesquisa.
3. Revisar a política de retenção com o conselho fiscal.
'@
    Write-Sample 'documentos\relatorio-anual.md' $report
    Write-Sample 'documentos\especificacao.txt' ("Especificação do catálogo`n`n" + ('Cada registro guarda título, autor, data e localização física. ' * 40))
    Write-Sample 'documentos\atas\2026-03-reuniao.txt' 'Ata da reunião de março: aprovado o cronograma de digitalização e o orçamento de armazenamento.'
    Write-Sample 'documentos\atas\2026-06-reuniao.txt' 'Ata da reunião de junho: revisão das metas de backup e do contrato de manutenção.'
    Write-Sample 'documentos\contrato-manutencao.txt' ('Contrato de manutenção dos servidores e do arquivo digital. ' * 60)
    $csv = [Text.StringBuilder]::new("data,regiao,produto,quantidade,valor`n")
    for ($i = 0; $i -lt 2400; $i++) { [void]$csv.AppendFormat("2026-{0:00}-{1:00},{2},item-{3},{4},{5}.{6:00}`n", ($i % 12) + 1, ($i % 28) + 1, @('Norte','Sul','Leste','Oeste')[$i % 4], $i % 37, ($i * 7) % 90 + 1, ($i * 13) % 900 + 50, $i % 100) }
    Write-Sample 'dados\vendas-2026.csv' $csv.ToString()
    $events = [Text.StringBuilder]::new()
    for ($i = 0; $i -lt 3000; $i++) { [void]$events.AppendFormat('{{"id":{0},"tipo":"{1}","usuario":"u{2}","duracao_ms":{3}}}' + "`n", $i, @('consulta','download','login')[$i % 3], $i % 211, ($i * 31) % 4000) }
    Write-Sample 'dados\eventos.jsonl' $events.ToString()
    $log = [Text.StringBuilder]::new()
    for ($i = 0; $i -lt 4000; $i++) { [void]$log.AppendFormat("2026-11-{0:00}T{1:00}:{2:00}:00Z INFO servidor: lote {3} verificado em {4} ms`n", ($i % 28) + 1, $i % 24, $i % 60, $i, ($i * 17) % 900) }
    Write-Sample 'registros\servidor.log' $log.ToString()
    Write-Sample 'codigo\catalogo.py' "def buscar(titulo):`n    return [r for r in registros if titulo.lower() in r.titulo.lower()]`n"
    Write-Sample 'codigo\README.md' "Scripts de apoio ao catálogo."
    Write-Sample 'LEIA-ME.txt' 'Acervo digital do Projeto Aurora. Abra no HOLO Studio para navegar e buscar.'
    $random = [Random]::new(11)
    foreach ($name in @('capa.png', 'mapa-acervo.jpg')) {
        $bytes = New-Object byte[] (180000 + $random.Next(60000))
        $random.NextBytes($bytes)
        $file = Join-Path $sample "imagens\$name"
        New-Item -ItemType Directory -Path (Split-Path -Parent $file) -Force | Out-Null
        [IO.File]::WriteAllBytes($file, $bytes)
    }
    Write-Sample 'versoes\relatorio-anual-v1.md' $report

    $archive = Join-Path $work 'Projeto Aurora.holo'
    & $holo pack $sample $archive | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Sample pack failed.' }
    $indexed = Join-Path $work 'Projeto Aurora (indexado).holo'
    & $holo index $archive $indexed | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Sample index failed.' }
    $damaged = Join-Path $work 'Projeto Aurora (danificado).holo'
    $bytes = [IO.File]::ReadAllBytes($archive)
    for ($i = 4096; $i -lt 4096 + 900; $i++) { $bytes[$i] = $bytes[$i] -bxor 0x5a }
    [IO.File]::WriteAllBytes($damaged, $bytes)

    Invoke-Capture 'studio-claro.png' @('--theme', 'light', '--archive', $archive, '--folder', 'documentos', '--select', 'documentos/relatorio-anual.md')
    Invoke-Capture 'studio-escuro.png' @('--theme', 'dark', '--archive', $indexed, '--search', 'backup e restauração', '--semantic', '--select', 'documentos/relatorio-anual.md')
    Invoke-Capture 'studio-verificacao.png' @('--theme', 'dark', '--archive', $damaged, '--verify')
    Invoke-Capture 'studio-inicio.png' @('--theme', 'light')
    Invoke-Capture 'studio-atualizacao.png' @('--theme', 'light', '--dialog', 'PromptDialog', '--update')

    Invoke-Capture 'explorer-progresso.png' @('--theme', 'light', '--task-progress', '0.62')

    # The Explorer window appears when "Extrair aqui" finds a name that is already taken.
    $target = Join-Path $Output 'explorer-conflito.png'
    New-Item -ItemType Directory -Path (Join-Path $work 'Projeto Aurora (indexado)') | Out-Null
    $env:HOLO_STUDIO_CAPTURE = $target
    try {
        $process = Start-Process -FilePath $studio -ArgumentList ('--explorer-extract-here "' + $indexed + '"') -PassThru
        if (!$process.WaitForExit(60000)) { $process.Kill(); throw 'Explorer screenshot timed out.' }
        if ($process.ExitCode -ne 2 -or !(Test-Path -LiteralPath $target)) { throw 'Explorer screenshot failed.' }
    } finally { Remove-Item Env:\HOLO_STUDIO_CAPTURE }
    Write-Output $target
} finally {
    if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
}
