# Compatibilidade por CPU

| CPU | Rotinas | Modo Programa |
| --- | --- | --- |
| PowerPC64 BE | Aritmética e lógica em dois inteiros de 32 bits | Operações selecionadas de 32/64 bits, CR0, saltos diretos, LR/CTR para chamadas, stack, loads/stores e binary64 finito |
| AArch64 LE | Aritmética e lógica em dois inteiros de 32 bits | Operações selecionadas de 32/64 bits, NZCV, saltos diretos e por registrador, stack, transferências simples ou em par e binary64 finito |
| PowerPC32, Cell SPU, Thumb, ARMv4–v7, MIPS, x86, 6502, Z80, 68000, SH e RISC-V | Planejado para decodificação conforme a plataforma | Planejado |

O suporte de programa cobre `add/sub`, operações lógicas selecionadas, fluxo de controle e loads/stores alinhados conforme cada decodificador. O ponto flutuante cobre adição, subtração e multiplicação binary64 finitas, com arredondamento ao mais próximo. Estados especiais, registradores de controle de ponto flutuante, vetores e atomics ficam para fases posteriores. [Power ISA](https://openpowerfoundation.org/specifications/isa/) · [Arm A64](https://developer.arm.com/documentation/ddi0602/latest/)
