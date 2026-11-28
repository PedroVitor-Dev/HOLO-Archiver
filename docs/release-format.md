# Contrato de leitura da candidata

Esta revisão fixa o comportamento que será testado durante a preparação da candidata. O compromisso de compatibilidade estável será publicado com a 1.0.

| Versão em disco | Escrita | Leitura |
| --- | --- | --- |
| 0.1 | Vetores e recuperação de quadros | `holo unpack` de arquivo único experimental. |
| 0.2–0.4 | Amostras e reparo | CLI de arquivos e API de leitura. |
| 0.5 | `holo pack` | CLI de arquivos, Studio e API. |
| 0.6 | `holo index` | CLI de arquivos, Studio e API. |

O leitor valida a versão do rodapé protegido, recupera o manifesto canônico e verifica seu BLAKE3. Campos de manifesto desconhecidos, versões de contêiner desconhecidas e IDs de codec desconhecidos causam rejeição. O índice semântico é um recurso opcional do formato 0.6. Perda do grupo ou incompatibilidade do modelo afeta a busca semântica. O conteúdo permanece acessível quando os grupos de dados e o manifesto estão íntegros.

Para migrar uma cópia experimental, extraia para um destino novo, confira os bytes recuperados e execute `pack` para produzir v0.5. Use `index` se a nova cópia precisar de busca semântica. `heal` restaura uma cópia quando os dados são recuperáveis.

## Especificações

- [Cápsulas e RaptorQ](format-v0.1.md)
- [Manifesto, deduplicação e limites](format-v0.2.md) · [Intercalação e ressincronização](format-v0.3.md)
- [Codec 0 raw, 1 Zstd, 2 Zstd + .hdict, 3 aritmético](format-v0.4.md)
- [Grupos compartilhados e geometria da v0.5](format-v0.5.md) · [Codecs 4 e 5 para registros](structured-compression.md)
- [Índice opcional da v0.6](format-v0.6.md)

## Amostras de referência

| Contêiner | Bytes | SHA-256 |
| --- | ---: | --- |
| [empty-v05.holo](../benchmarks/stage9/v1/empty-v05.holo) | 13.230 | `85452a023d2206672312b796954ea5996d07e959ec440974816893dfb9888720` |
| [indexed-v06.holo](../benchmarks/stage9/v1/indexed-v06.holo) | 26.454 | `cb1c5fb792b828fb0666c9154fbe6b5453933ba3a5f22529cbbf28b6c9d216c3` |

O primeiro contém `empty.txt` com zero bytes. O segundo contém o diretório `empty` e duas entradas deduplicadas em `docs`. Cada arquivo contém `Cópias de segurança com restauração.` em UTF-8 sem BOM, seguido de LF. Alterar o bit menos significativo do byte de offset 10 no segundo contêiner produz estado `Recovered` e preserva o conteúdo restaurado. O teste também reempacota um rodapé com a versão desconhecida 0x7f e exige rejeição.

```powershell
cargo test --release --locked --test release_fixtures
```
