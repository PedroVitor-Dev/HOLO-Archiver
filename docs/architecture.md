# Arquitetura do HOLO Archiver

## Fluxo atual

```mermaid
flowchart LR
    A["Arquivo ou pasta"] --> B["FastCDC separa blocos pelo conteúdo"]
    B --> C["BLAKE3 identifica blocos repetidos"]
    C --> D["Zstd ou armazenamento direto"]
    D --> E["RaptorQ gera símbolos de reparo"]
    E --> F["Cápsulas entrelaçadas"]
    F --> G["Contêiner .holo"]
    M["Manifesto e rodapé protegidos"] --> G
```

1. O scanner lê arquivos em fluxo e o FastCDC determina pontos de corte a partir dos dados. Blocos iguais podem ser encontrados mesmo quando uma edição desloca bytes num arquivo.
2. O BLAKE3 identifica blocos repetidos. Blocos únicos são submetidos ao Zstd e ficam em armazenamento direto quando a tentativa comprimida empata ou cresce.
3. O manifesto liga cada caminho à sequência de blocos e registra os hashes dos arquivos. O rodapé localiza o manifesto e guarda seu hash. Cada bloco tem um hash dos dados restaurados e outro do payload armazenado.
4. O RaptorQ protege cada grupo de cápsulas. Cada cápsula tem checksum próprio e, na v0.3, cápsulas de até quatro grupos de dados são intercaladas. Uma região física danificada pode afetar menos símbolos de cada grupo.
5. O leitor abre os metadados e localiza os blocos necessários. Quando há falhas de alinhamento, procura cápsulas válidas numa janela limitada. A restauração verifica os hashes antes de publicar o destino.

## Compactação, recuperação e privacidade

Deduplicação e Zstd reduzem bytes armazenados. RaptorQ, manifesto e cabeçalhos aumentam o tamanho final. Avalie os dois efeitos separadamente para diagnosticar o formato e use o tamanho final para comparar perfis equivalentes de arquivadores. O teste v0.3 mede a recuperação por grupo, pois o mesmo percentual de dano pode ter resultados diferentes conforme a distribuição. [Matriz de danos](format-v0.3.md)

Os hashes verificam a integridade entre regiões do formato. O conteúdo do arquivo e o manifesto podem ser lidos localmente, e o formato atual não oferece criptografia ou autenticação de autoria. A operação é offline depois de compilar ou obter o executável.

## Onde fica o código

| Área | Responsabilidade |
| --- | --- |
| [CLI](../src/main.rs) | Argumentos, relatórios e seleção de comandos. |
| [Núcleo de cápsulas](../src/lib.rs) | Serialização, validação e decodificação dos símbolos RaptorQ. |
| [Empacotamento](../src/archive/writer.rs) | Scanner, FastCDC, deduplicação, seleção Zstd e gravação. |
| [Manifesto](../src/archive/manifest.rs) | Esquema, ordem canônica, limites e validação de caminhos. |
| [Leitura e extração](../src/archive/mod.rs) | Leitura seletiva, verificação dos conteúdos e publicação da saída. |
| [Proteção](../src/archive/protection.rs) | Posicionamento, entrelaçamento e busca por cápsulas válidas. |
| [Diagnóstico e recuperação](../src/archive/recovery.rs) | Verificação, reparo e resgate de entradas. |
| [Testes de CLI](../tests/cli.rs) | Exercícios de ponta a ponta no executável. |

A evolução planejada introduz codecs e dicionários versionados, predição neural determinística, leitura virtual para prévias e busca, e a camada desktop. As especificações experimentais registram a revisão do formato a que se aplicam. [Roadmap](roadmap.md) · [Registro de decisões](decisions.md)
