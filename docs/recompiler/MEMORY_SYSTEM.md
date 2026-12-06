# Memória do convidado

Cada execução aloca 64 KiB de memória zerada a partir de `0x7fff0000`. O ponteiro de pilha começa 256 bytes abaixo do fim, alinhado a 16 bytes. Registradores começam em zero, exceto argumentos, pilha e endereço de retorno do host lógico.

Loads e stores convertem endianness em byte a byte e conferem alinhamento natural e intervalo completo. A validação cobre os dois elementos das transferências em par antes da primeira gravação. Um endereço do convidado vira um índice na arena. O estado e a memória são descartados entre chamadas. Uma região mapeada da imagem que colida com a arena faz a análise falhar.

O modo opcional `--map-elf` carrega `PT_LOAD` de ELFs estáticos PowerPC64 ou AArch64. A memória começa zerada, é inicializada com os bytes de arquivo e conserva em zero a diferença entre os tamanhos em memória e em disco. Cada faixa mantém suas permissões de leitura e escrita. Transferências devem caber em uma única faixa. O HOLO recusa sobreposição, segmentos graváveis e executáveis, executáveis dinâmicos e imagens acima de 64 segmentos, 1 MiB mapeado ou 128 KiB inicializados.

O loader preserva o endereço virtual do segmento e reinicializa a memória a cada execução. Relocações em tempo de execução, layouts NRO/NSO, heap, páginas protegidas e memória compartilhada são etapas futuras. [Testes do loader](TESTING.md)
