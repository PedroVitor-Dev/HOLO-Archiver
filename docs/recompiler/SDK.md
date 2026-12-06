# SDK de recompilação

A interface pública inicial é a CLI `holo reverse program`. Ela oferece relatório, IR JSON, C, LLVM IR e executável. O C exporta `holo_recompiled_program(uint64_t a, uint64_t b)` e inclui um `main` opcional. Defina `HOLO_NO_MAIN` para integrar a função ao seu próprio programa C. `HoloResult` informa valor, PC, passos e falha.

Mais tarde, um SDK pode oferecer APIs de memória, imports por perfil e testes reproduzíveis. A estabilidade do JSON e da ABI do runtime depende de versionamento antes de serem tratados como contratos externos permanentes. [Comandos e limites](STATIC_RECOMPILATION.md)
