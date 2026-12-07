# Compatibilidade por console

| Origem | Entrada legível | Operação disponível |
| --- | --- | --- |
| Game Boy Advance | ROM GBA | EXE Windows x64 pelo adaptador ARM/Thumb |
| Nintendo 64 | ROM Z64, N64 ou V64 | EXE Windows x64 com recompilação dinâmica MIPS ou exportação estática com ELF ou símbolos |
| GameCube e Wii | DOL e formatos de disco | Adaptador PowerPC de 32 bits planejado |
| Xbox 360 | XEX | Identificação de assinatura e visualização de bytes |
| Nintendo Switch | ELF64 AArch64 little-endian, NRO ou NSO com `.text` sem compressão | Inspeção, rotinas e modo Programa para o subconjunto CPU |
| PS3 PPU | ELF64 PowerPC big-endian vinculado ou `EBOOT.BIN` já em ELF | Inspeção, rotinas e modo Programa para o subconjunto CPU |
| Switch NSP/PFS0 | Entradas reconhecidas no contêiner | Inspeção e exportação da entrada armazenada |
| Switch NCA/XCI, Sony SELF/PKG, NES | Assinaturas reconhecidas conforme o formato | Identificação e visualização de bytes |
| Outros consoles planejados | Imagens, ROMs e executáveis autorizados | Acompanhamento no [roteiro](ROADMAP.md) |

PS3 SPU, NSO comprimido e os serviços de Switch e PS3 ainda precisam de adaptadores e testes. A compatibilidade de jogos é medida por título, incluindo vídeo, áudio, controles e periféricos. [Fluxos de cartucho](../REVERSE_ENGINE.md)
