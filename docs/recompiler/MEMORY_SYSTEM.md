# Memória do convidado

Cada execução aloca 64 KiB de memória zerada a partir de `0x7fff0000`. O ponteiro de pilha começa 256 bytes abaixo do fim, alinhado a 16 bytes. Registradores começam em zero, exceto argumentos, pilha e endereço de retorno do host lógico.

Loads e stores convertem endianness em byte a byte e conferem alinhamento natural e intervalo completo. A validação cobre os dois elementos das transferências em par antes da primeira gravação. Um endereço do convidado vira um índice na arena. O estado e a memória são descartados entre chamadas. Uma região mapeada da imagem que colida com a arena faz a análise falhar.

As próximas etapas mapeiam segmentos ELF/NRO/NSO, dados, heap e permissões de página. Os testes futuros precisam cobrir relocação, layout, acesso inválido e estado compartilhado antes de habilitar perfis com memória global.
