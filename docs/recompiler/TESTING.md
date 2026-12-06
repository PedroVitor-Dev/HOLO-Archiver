# Validação

A suíte padrão verifica descoberta do grafo, endereços da IR, leitura por intervalo dentro de um `.holo`, instrução desconhecida e alvo direto fora da área executável. A validação opcional liga e executa os programas Score em Windows x64. Cada arquitetura é comparada com um oráculo Rust em 53 pares de argumentos, incluindo casos de zero, valores negativos do ponto flutuante e variações pseudoaleatórias.

A amostra AArch64 tem 28 instruções descobertas e a PowerPC64 tem 36. Cada grafo tem oito blocos, uma chamada direta e uma indireta. Os testes exercitam leitura de stack, registros de link, desvios e a expressão `bits((x + x) * x) XOR score`. Também verificam quatro saídas de falha: memória fora da arena ou sem alinhamento, destino indireto ausente, orçamento de instruções e entrada de ponto flutuante especial.

```powershell
cargo test --release --locked
$env:HOLO_TEST_CC = 'clang'
$env:HOLO_TEST_CLANG = 'clang'
cargo test --release --locked --test reverse_program -- --include-ignored
```

O teste LLVM gera `.ll`, liga o arquivo com Clang e executa o binário. A validação local usou Clang/LLD 23.1.7 de [llvm-mingw 20261202](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261202). Os casos de rotina de 32 bits existentes continuam em `tests/reverse_cli.rs`.

## Dados globais de ELF

`cargo test --release --locked --test reverse_elf_memory -- --include-ignored` verifica o loader com o mesmo `HOLO_TEST_CC`. O executável de teste lê um valor global inicializado, lê e grava BSS e produz o resultado esperado a partir de uma entrada dentro de `.holo`. O teste confere a recusa de escrita em segmento de leitura. A suíte padrão verifica limites de tamanho, sobreposição, permissões conflitantes e dependência de loader dinâmico.

## Reproduzir as amostras

As fontes originais estão em `tests/fixtures/recompiler`. Monte a fonte em `aarch64-unknown-linux-gnu` ou `powerpc64-unknown-linux-gnu` com LLVM configurado para o alvo. Vincule com `ld.lld -m aarch64linux` ou `ld.lld -m elf64ppc`, passando `--image-base=0 -z max-page-size=4096 -Ttext=0x10000 -e _start`. Extraia só `.text` com `llvm-objcopy --only-section=.text -O binary`. Use o executável ELF vinculado para executar os exemplos da CLI.

O fixture PPC foi montado com o LLVM integrado ao Rust, que tem esse alvo disponível. Os testes normais usam os bytes congelados e dispensam compilador de console. O helper Rust empacota os bytes AArch64 em um NRO sintético, com entrada em `0x80` e destino indireto em `0x180`. Para o ELF PowerPC64 a entrada é `0x10000` e o destino indireto é `0x10100`.

Esses resultados medem a equivalência com a função de referência e as falhas do runtime. A execução original em hardware de console, gráficos, áudio, controles, saves e compatibilidade de jogos completos têm critérios próprios no [roteiro](ROADMAP.md).
