# Contexto do HOLO Archiver

- O projeto principal é um arquivador Rust com Studio WPF. O Reverse Engine integra os mesmos executáveis e os leitores de arquivo existentes.
- Preserve o modo de rotinas isoladas em `src/reverse/lift.rs`. O modo Programa usa IR, análise de fluxo e geração C em `src/reverse/program`.
- A transposição para LLVM passa pelo Clang local. Endereços do convidado são resolvidos por região. O modo Programa atual usa uma arena de pilha e rejeita instruções e destinos fora do escopo.
- Teste Windows x64 com as duas amostras próprias de PS3 PPU e Switch AArch64 antes de ampliar compatibilidade. Separe identificação, análise, compilação e execução nos relatórios.
- Comece pelo [roteiro](docs/recompiler/ROADMAP.md) e pela [validação](docs/recompiler/TESTING.md).
