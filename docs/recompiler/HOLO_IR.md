# HOLO IR

`holo reverse program ir` exporta JSON com arquitetura, ponto de entrada, entradas de funções, inícios de blocos e instruções. Cada instrução tem `address`, `encoding` e um objeto `op`. O tipo da operação fica em `op.operation` e os demais campos descrevem seus operandos e efeitos.

A representação distingue registradores gerais e de ponto flutuante, link, contador e zero. Ela registra larguras inteiras, comparações, flags, transferências com atualização de endereço, saltos diretos e indiretos e operações binary64. A fase inicial usa registradores do convidado em vez de SSA. A validação de fluxo exige palavras alinhadas, regiões executáveis inequívocas e codificações conhecidas.

O C gerado usa inteiros sem sinal para aritmética modular. Clang pode baixar o C para LLVM IR, no alvo do computador, com otimizações e sem contração de ponto flutuante. O JSON do HOLO e o LLVM IR são artefatos diferentes. A validação compara resultados de execução em vez de depender da forma do IR. [Referência do LLVM IR](https://llvm.org/docs/LangRef.html)
