# Recompilação híbrida

O modo Programa atual usa recompilação estática. Uma instrução desconhecida em um caminho descoberto interrompe a tradução. Em execução, um salto indireto para uma entrada não traduzida gera uma falha com o endereço do destino.

O modo híbrido proposto usa o mesmo estado de CPU e a mesma interface de memória em toda transição entre código estático e um interpretador. Uma etapa posterior pode adicionar cache de código dinâmico. A aceitação exige comparar registradores, flags, memória e retorno na fronteira, além de invalidar cache quando páginas de código mudarem. O relatório deve indicar a estratégia efetivamente usada.
