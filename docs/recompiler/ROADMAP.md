# Roteiro do HOLO Universal Recompiler

O Reverse Engine permanece no binário `holo` e na janela WPF do Studio. As etapas abaixo têm entregas testáveis. A identificação de um formato, a compilação do objeto e a execução correta de um jogo são resultados independentes.

| Etapa | Entrega | Critério de aceitação |
| --- | --- | --- |
| 1. CPU e recompilação estática | Evoluir PowerPC64 e AArch64 com IR, análise de fluxo, pilha, memória, chamadas, ponto flutuante e saída LLVM | Executar programas de console de código conhecido no Windows e comparar seu resultado com um oráculo independente |
| 2. Loader e memória | Mapear segmentos ELF/NRO/NSO e dados iniciais, adicionar adaptadores de plataforma e separar as permissões de código e dados | Executar programas com dados globais e relocação e testar leituras inválidas, restauração de estado e artefatos reproduzíveis |
| 3. Runtime e serviços | Implementar perfis de arquivos, temporizadores, entrada, áudio e renderização e adicionar fallback opcional | Executar um homebrew completo com vídeo, áudio, controles e estado persistente, comparando a saída com uma referência |
| 4. Consoles adicionais | Priorizar o primeiro alvo de ARM, MIPS ou PowerPC32 com código de teste verificável | Portar um homebrew completo por arquitetura liberada, com versões e passos registrados |
| 5. PS3 e Switch | Ampliar formatos legíveis, módulos, serviços, CPU e tradução gráfica por console | Rodar um título de teste com entrada, áudio, renderização, saves e métricas reproduzíveis |
| 6. Outros destinos | Validar Linux, macOS, Android e destinos homebrew documentados, conforme as toolchains disponíveis | Gerar, executar e verificar um artefato em cada destino anunciado |
| 7. Fluxo de projetos | Adicionar cache incremental, perfis compartilháveis, SDK e ferramentas opcionais de diagnóstico | Reconstruir um projeto a partir de versões fixadas e reproduzir o mesmo resultado com e sem cache |

A etapa 1 já tem execução nativa dos programas CPU de teste e validação de C e LLVM IR no Windows x64. O primeiro incremento da etapa 2 mapeia as áreas inicializadas e zeradas de ELF estático, com controle de acesso por região. Os próximos incrementos ampliam instruções e formatos e introduzem os serviços de plataforma.

## Prioridade por plataforma

1. **Game Boy Advance.** O Studio já exporta um EXE offline com menu personalizado pelo adaptador ARM/Thumb. A próxima ampliação é medir a cobertura em mais ROMs, incluindo homebrews e cartuchos com periféricos. [Fluxo GBA](../REVERSE_ENGINE.md#game-boy-advance)
2. **Nintendo 64.** O Studio gera um EXE offline com recompilação dinâmica MIPS e exporta C estático pelo N64Recomp. A próxima ampliação é medir a compatibilidade em jogos e validar ports estáticos com os serviços reais do console. [Fluxo N64](../REVERSE_ENGINE.md#nintendo-64)
3. **GameCube e Wii.** Aproveitar o trabalho de PowerPC em um adaptador de 32 bits com ABI própria.
4. **Xbox 360.** Avançar de identificação XEX para um perfil Xenon, com validação de suas particularidades.
5. **Nintendo Switch.** Ampliar o recompilador AArch64 já integrado e a cobertura de módulos e serviços.
6. **PlayStation 3.** Ampliar o caminho PowerPC64 PPU e validar SPUs e RSX separadamente.

O **HOLO IR** e o **Universal Runtime** formam a infraestrutura planejada para os adaptadores nativos do HOLO. O GBA usa o runtime do seu adaptador para BIOS, vídeo, áudio e entrada. O N64 usa o Mupen64Plus-Next para gerar EXEs a partir de cartuchos. O assistente do Studio segue a ordem acima e mostra o suporte disponível. [Assistente do Studio](../studio.md#assistente-de-recompilação)

O maior bloqueio após a CPU é reproduzir o comportamento das APIs de cada console. O plano prioriza um homebrew conhecido com múltiplas funções e um runtime pequeno antes de um jogo comercial completo.

[Matriz de consoles](CONSOLE_SUPPORT.md) · [Arquiteturas](ARCHITECTURE_SUPPORT.md) · [Destinos](TARGET_SUPPORT.md) · [Testes](TESTING.md)
