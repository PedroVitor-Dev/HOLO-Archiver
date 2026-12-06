# Compatibilidade de jogos

| Amostra | Conjunto validado | Resultado no Windows x64 |
| --- | --- | --- |
| Score Switch | CPU, chamada direta/indireta, laço, pilha e ponto flutuante | Executável nativo verificado com entradas de teste |
| Score PPU | Mesmo cálculo em código PowerPC64 big-endian com LR/CTR | Executável nativo verificado com entradas de teste |

São programas próprios sintéticos e freestanding. O marco seguinte é um homebrew completo com renderização, controle, áudio e estado persistente. Registre repositório, versão, hash, ferramenta, SO, APIs utilizadas e evidências do comportamento observado para cada novo título.

[Como repetir a validação](TESTING.md)
