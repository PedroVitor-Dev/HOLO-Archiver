# Runtime universal

O primeiro runtime é incorporado ao C gerado. Ele inicializa o estado do convidado, configura pilha e vínculo de retorno, aplica limites e publica o resultado da execução. O executável nativo pode ser iniciado sem o HOLO.

O primeiro loader mapeia segmentos de ELFs estáticos. Os próximos perfis ampliarão os formatos mapeados e descreverão serviços permitidos para cada console. Importe funcionalidades como arquivos, temporizadores, entrada e áudio por interfaces explícitas. Para aceitar a primeira API do console, valide entradas e saídas e compare o comportamento em um homebrew de código conhecido. Chamadas fora do perfil devem ter diagnóstico específico.

[Memória](MEMORY_SYSTEM.md) · [Compatibilidade de jogos](GAME_COMPATIBILITY.md)
