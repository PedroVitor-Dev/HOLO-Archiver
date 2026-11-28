# Formato experimental HOLO 0.1

Este experimento codifica os bytes de um único arquivo em um bloco RaptorQ. O contêiner é a concatenação de cápsulas de 1.102 bytes. Cada cápsula traz a identidade e os parâmetros necessários para a leitura. Os campos são escritos explicitamente pela biblioteca Rust.

| Offset | Bytes | Campo |
| ---: | ---: | --- |
| 0 | 4 | ASCII HOLO |
| 4 | 2 | Versão, bytes 00 01 |
| 6 | 4 | Tamanho original, inteiro sem sinal little-endian |
| 10 | 32 | BLAKE3 dos bytes originais, identidade do conteúdo |
| 42 | 4 | Payload ID RFC 6330, SBN de 1 byte e ESI big-endian de 3 bytes |
| 46 | 1024 | Símbolo fonte ou de reparo |
| 1070 | 32 | BLAKE3 dos bytes nos offsets 0 a 1069 |

Perfil RaptorQ: tamanho de transferência igual ao tamanho original, com mínimo de 1 byte; T=1024, Z=1, N=1, Al=8. Um arquivo vazio usa um byte zero na codificação. O leitor remove esse byte antes da validação final. Dados maiores que 256 KiB são rejeitados neste perfil. Para K símbolos fonte são gravados teto(K/3) + 4 símbolos de reparo. O SBN é zero. Os ESI fonte ocupam 0 a K−1 e os ESI de reparo ocupam os valores seguintes. A gravação é em ordem de ESI.

O leitor ignora cápsulas com versão, magic ou checksum inválidos, ignora duplicatas de ESI e rejeita cápsulas válidas com identidades mistas ou parâmetros fora dos limites. Identidade é o par tamanho original e digest. O leitor tenta reconstruir a partir das cápsulas completas e verifica o hash integral antes de entregar a saída. BLAKE3 aqui detecta divergência de conteúdo. Autenticidade pressupõe um hash esperado obtido de fonte confiável ou assinatura externa.

A leitura usa fronteiras alinhadas a 1.102 bytes. Admite substituição em posições fixas, perda de cápsulas inteiras, reordenação e truncamento final. Remover ou inserir parte de uma cápsula no meio desalinha as seguintes. A quantidade de cápsulas válidas e a decodificação do bloco determinam o resultado.

O teste de 20% cria 20 cápsulas e sobrescreve os 4.408 primeiros bytes, correspondentes a quatro cápsulas fonte completas. A validação compara o conteúdo recuperado byte a byte. Um segundo teste sobrescreve 4.408 bytes em quatro cápsulas distintas escolhidas por sorteio, repetido com 64 sementes fixas. Um terceiro teste sobrescreve um byte a cada cinco, também totalizando 4.408 bytes. Esse padrão atinge todas as cápsulas e resulta em erro de recuperação. A matriz com outros padrões de dano está prevista na etapa 3 do roadmap.

[RFC 6330](https://www.rfc-editor.org/rfc/rfc6330.html)
