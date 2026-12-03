# Contrato de compatibilidade da série 1.x

A 1.0.0 congelou o contêiner 0.5 e a cópia 0.6 com índice semântico opcional. A 1.1.0 acrescenta o contêiner [0.7](format-v0.7.md), com proteção escolhível e delta, que o `holo pack` grava por padrão. Toda versão a partir da 1.1 lê, verifica, repara e resgata 0.5, 0.6 e 0.7 como descrito nas especificações [0.5](format-v0.5.md), [0.6](format-v0.6.md) e [0.7](format-v0.7.md). A 1.0.x lê só 0.5 e 0.6. A 1.2.0 acrescenta o [contêiner 0.8](format-v0.8.md) para salvamentos incrementais. O comando pack continua gravando 0.7 por padrão. Correções da série 1.x preservam as especificações em disco. Arquivos 0.8 com o catálogo opcional de snapshots exigem um leitor que reconheça o catálogo. [Snapshots](snapshots.md) [ADR-008](decisions.md#adr-008--formato-estável-da-10)

| Versão em disco | Escrita na 1.2 | Leitura |
| --- | --- | --- |
| 0.1 | Vetores e recuperação de quadros | `holo unpack` de arquivo único experimental. |
| 0.2–0.4 | Amostras e reparo | CLI de arquivos e API de leitura. |
| 0.5 | `holo pack --format 0.5` | Formato estável na série 1.x. CLI de arquivos, Studio e API. |
| 0.6 | `holo index` de um 0.5 | Formato estável na série 1.x. CLI de arquivos, Studio e API. |
| 0.7 | `holo pack` e `holo index` de um 0.7 | Formato estável a partir da 1.1. CLI de arquivos, Studio e API. |
| 0.8 | `holo pack --format 0.8` ou salvamento incremental pela unidade | Disponível a partir da 1.2. Para abrir uma geração 0.8, use um leitor com suporte ao formato. |

O leitor valida a versão do rodapé protegido, recupera o manifesto canônico e verifica seu BLAKE3. Campos de manifesto desconhecidos, versões de contêiner desconhecidas e IDs de codec desconhecidos causam rejeição. O índice semântico é opcional nos contêineres 0.6 e 0.7. Perda do grupo ou incompatibilidade do modelo afeta a busca semântica. O conteúdo permanece acessível quando os grupos de dados e o manifesto estão íntegros.

O formato estável inclui os codecs 0 a 5, os limites de blocos, nomes e manifesto, a geometria dos grupos RaptorQ e o pacote `.hdict` v1. Ficam fora dele:

- Datas de modificação e atributos por entrada. A extração nativa grava arquivos com a data atual. A data e as permissões ajustadas durante uma montagem gravável valem durante a sessão.

A 1.0 rejeita um arquivo 0.7 com erro, sem leitura parcial. Para compartilhar com quem usa a 1.0, grave com `holo pack ... --format 0.5` ou marque o formato 0.5 no Studio. Para leitores da 1.1, mantenha o contêiner em 0.7. Se o original estiver em 0.8, extraia e reempacote em 0.7 para compartilhar.

Para migrar uma cópia experimental, extraia para um destino novo, confira os bytes recuperados e execute `pack` para produzir v0.7, ou v0.5 com `--format 0.5`. Use `index` se a nova cópia precisar de busca semântica. `heal` restaura uma cópia quando os dados são recuperáveis.

## Especificações

- [Cápsulas e RaptorQ](format-v0.1.md)
- [Manifesto, deduplicação e limites](format-v0.2.md) · [Intercalação e ressincronização](format-v0.3.md)
- [Codec 0 raw, 1 Zstd, 2 Zstd + .hdict, 3 aritmético](format-v0.4.md)
- [Grupos compartilhados e geometria da v0.5](format-v0.5.md) · [Codecs 4 e 5 para registros](structured-compression.md)
- [Índice opcional da v0.6](format-v0.6.md) · [Regiões e deltas em 0.7](format-v0.7.md) · [Gerações incrementais em 0.8](format-v0.8.md)

## Amostras de referência

| Contêiner | Bytes | SHA-256 |
| --- | ---: | --- |
| [empty-v05.holo](../benchmarks/stage9/v1/empty-v05.holo) | 13.230 | `85452a023d2206672312b796954ea5996d07e959ec440974816893dfb9888720` |
| [indexed-v06.holo](../benchmarks/stage9/v1/indexed-v06.holo) | 26.454 | `cb1c5fb792b828fb0666c9154fbe6b5453933ba3a5f22529cbbf28b6c9d216c3` |
| [indexed-v07.holo](../benchmarks/stage9/v1/indexed-v07.holo) | 12.929 | `cee6b91833e44ee2a163de3669453da589199d859d5d4bdc918b5c26663d0fd2` |

O primeiro contém `empty.txt` com zero bytes. O segundo contém o diretório `empty` e duas entradas deduplicadas em `docs`. Cada arquivo contém `Cópias de segurança com restauração.` em UTF-8 sem BOM, seguido de LF. Alterar o bit menos significativo do byte de offset 10 no segundo contêiner produz estado `Recovered` e preserva o conteúdo restaurado. O teste também reempacota um rodapé com a versão desconhecida 0x7f e exige rejeição.

```powershell
cargo test --release --locked --test release_fixtures
```
