# Arquitetura do HOLO Archiver

## Fluxo atual

```mermaid
flowchart LR
    A["Arquivo ou pasta"] --> B["FastCDC separa blocos pelo conteúdo"]
    B --> C["BLAKE3 identifica blocos repetidos"]
    C --> D["Roteador seleciona o codec do bloco"]
    D --> E["RaptorQ gera símbolos de reparo"]
    E --> F["Cápsulas em grupos compartilhados"]
    F --> G["Contêiner .holo"]
    M["Manifesto e rodapé protegidos"] --> G
```

1. O scanner lê arquivos em fluxo e o FastCDC determina pontos de corte a partir dos dados. Blocos iguais podem ser encontrados mesmo quando uma edição desloca bytes num arquivo.
2. O BLAKE3 identifica blocos repetidos. Blocos únicos passam por uma sondagem de conteúdo. O roteador pode escolher armazenamento direto, Zstd, Zstd com dicionário ou o preditor estatístico com codificação aritmética. A comparação inclui o custo do quadro protegido.
3. O manifesto liga cada caminho à sequência de blocos e registra os hashes dos arquivos. O rodapé localiza o manifesto e guarda seu hash. Cada bloco tem um hash dos dados restaurados e outro do payload armazenado.
4. O RaptorQ protege cada grupo de cápsulas. Cada cápsula tem checksum próprio. Na v0.5, payloads de vários blocos dividem o mesmo grupo de proteção de até 256 KiB. A compactação padrão grava 0.7 com grupos de até 2 MiB, deltas e metadados em duas cópias. As v0.3 e v0.4 mantêm o layout entrelaçado anterior.
5. O leitor abre os metadados e localiza os blocos necessários. Quando há falhas de alinhamento, procura cápsulas válidas numa janela limitada. A restauração verifica os hashes antes de publicar o destino. Na extração de pastas, threads auxiliares criam, gravam e sincronizam os arquivos já verificados, e a pasta só é publicada depois que todos chegam ao disco.

## Edição pela unidade e arquivos externos

WinFsp e FUSE apresentam uma árvore de arquivos sem extrair o .holo. A sessão gravável agrupa operações e publica a nova geração quando recebe uma confirmação. O formato 0.8 preserva os grupos anteriores e acrescenta os blocos alterados, a proteção afetada e duas cópias da atualização do manifesto. [Formato 0.8](format-v0.8.md)

A CLI e o Studio usam src/compat para formatos externos. O adaptador libarchive fornece metadados e um fluxo de leitura. O adaptador 7-Zip permite abrir volumes, exportar ZIP e 7z e ler métodos compatíveis com a ferramenta disponível. O HOLO valida os caminhos, grava a saída em uma área temporária e publica o destino após a operação. [Cobertura por formato](compatibilidade.md)

## Compactação, recuperação e privacidade

Deduplicação e Zstd reduzem bytes armazenados. RaptorQ, manifesto e cabeçalhos aumentam o tamanho final. Avalie os dois efeitos separadamente para diagnosticar o formato e use o tamanho final para comparar perfis equivalentes de arquivadores. O teste v0.3 mede a recuperação por grupo, pois o mesmo percentual de dano pode ter resultados diferentes conforme a distribuição. [Matriz de danos](format-v0.3.md)

Os hashes verificam a integridade entre regiões do formato. O conteúdo do arquivo e o manifesto podem ser lidos localmente, e o formato atual não oferece criptografia ou autenticação de autoria. A operação é offline depois de compilar ou obter o executável.

## Onde fica o código

| Área | Responsabilidade |
| --- | --- |
| [CLI](../src/main.rs) | Argumentos, relatórios e seleção de comandos. |
| [Núcleo de cápsulas](../src/lib.rs) | Serialização, validação e decodificação dos símbolos RaptorQ. |
| [Empacotamento](../src/archive/writer.rs) | Scanner, FastCDC, deduplicação, roteamento e gravação. |
| [Codecs e roteador](../src/archive/codec/mod.rs) | Seleção por bloco, IDs, preditor e resolução de dicionários. |
| [Manifesto](../src/archive/manifest.rs) | Esquema, ordem canônica, limites e validação de caminhos. |
| [Leitura e extração](../src/archive/mod.rs) | Leitura seletiva, verificação dos conteúdos e publicação da saída. |
| [Gravação das saídas](../src/archive/output.rs) | Threads que criam, gravam e sincronizam os arquivos restaurados, com fila limitada. |
| [Tempos por fase](../src/profile.rs) | Medição opcional das fases do motor com `HOLO_PROFILE`. |
| [Acesso aleatório](../src/archive/random.rs) | Leitura de qualquer posição de um arquivo, com busca binária pelo bloco e caches entre chamadas, para a unidade montada. |
| [Montagem](../src/mount/mod.rs) | Árvore de pastas, montagem e edição com WinFsp e FUSE. |
| [Gerações](../src/archive/split/generations.rs) | Gravação incremental, publicação e recuperação da última geração completa. |
| [Compatibilidade](../src/compat) | Leitura, teste, extração e exportação de formatos externos. |
| [Proteção](../src/archive/protection.rs) | Posicionamento, entrelaçamento legado e busca por cápsulas válidas. |
| [Proteção compartilhada](../src/archive/shared.rs) | Mapeamento de grupos e leitura direta na v0.5. |
| [Diagnóstico e recuperação](../src/archive/recovery.rs) | Verificação, reparo e resgate de entradas. |
| [Testes de CLI](../tests/cli.rs) | Exercícios de ponta a ponta no executável. |

A evolução planejada aproveita a interface de predição para avaliar um modelo neural determinístico. O roadmap registra o que já está disponível na leitura virtual, no Studio e na integração com o sistema. As especificações experimentais registram a revisão do formato a que se aplicam. [Roadmap](roadmap.md) · [Registro de decisões](decisions.md)
