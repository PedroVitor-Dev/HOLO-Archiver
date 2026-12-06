# Compatibilidade por console

| Origem | Entrada legível | Operação disponível |
| --- | --- | --- |
| PS3 PPU | ELF64 PowerPC big-endian vinculado ou `EBOOT.BIN` já em ELF | Inspeção, rotinas e modo Programa para o subconjunto CPU |
| Nintendo Switch | ELF64 AArch64 little-endian, NRO ou NSO com `.text` sem compressão | Inspeção, rotinas e modo Programa para o subconjunto CPU |
| Switch NSP/PFS0 | Entradas reconhecidas no contêiner | Inspeção e exportação da entrada armazenada |
| Switch NCA/XCI, Sony SELF/PKG, Xbox 360 XEX, NES | Assinaturas reconhecidas conforme o formato | Identificação e visualização de bytes |
| Outros consoles planejados | Imagens, ROMs e executáveis autorizados | Acompanhamento no [roteiro](ROADMAP.md) |

PS3 SPU, NSO comprimido, serviços de console, renderização, áudio, controles e jogos distribuídos comercialmente ainda precisam de adaptadores e testes. Compatibilidade de arquitetura permite investigar uma entrada e não determina a compatibilidade de um título.
