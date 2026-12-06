# Recompilação estática

O assistente **Recompilar jogo…** e a aba avançada **Programa** do Studio usam os mesmos comandos da CLI. [Fluxo visual no Studio](../studio.md#assistente-de-recompilação) Escolha um ponto de entrada executável e informe os destinos das chamadas indiretas que o programa pode usar. Em ELF, o endereço do cabeçalho é usado quando aplicável. Um descritor ELFv1 e um executável NRO normalmente exigem informar o endereço real de código.

```powershell
holo reverse program plan .\programa.elf --address 0x10000 --target-address 0x10100 --json
holo reverse program ir .\programa.elf --address 0x10000 --target-address 0x10100
holo reverse program source .\programa.elf .\programa.c --address 0x10000 --target-address 0x10100
holo reverse program llvm .\programa.elf .\programa.ll --address 0x10000 --target-address 0x10100 --compiler clang
holo reverse program build .\programa.elf .\programa.exe --address 0x10000 --target-address 0x10100 --compiler clang
.\programa.exe 7 0x400c000000000000
```

Os endereços do exemplo correspondem à amostra de teste compilada no formato ELF. Use `--entry` para uma entrada de `.holo`. Os caminhos de saída precisam ser novos. O executável é gravado para o host e pode ser executado pelo usuário com até dois inteiros sem sinal de 64 bits. Ele imprime `result` e `steps`.

A análise segue as duas saídas de desvios condicionais, as chamadas diretas e os destinos indiretos informados. Os destinos indiretos são conferidos em execução. A geração é limitada a 4.096 instruções descobertas e 64 destinos declarados. As contagens do relatório descrevem o grafo alcançado, incluindo os pontos explicitamente informados.

O modo assume código já vinculado e opera com a [arena de memória](MEMORY_SYSTEM.md). Acrescente `--map-elf` ou marque **Mapear dados ELF** no Studio para carregar os segmentos de um ELF estático e disponibilizar seus dados globais. Dados de NRO/NSO, relocações dinâmicas, imports, threads e APIs de console exigem adaptadores adicionais. A geração de executável não inicia o programa.
