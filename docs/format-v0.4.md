# Formato experimental HOLO 0.4

O marcador externo e o marcador no rodapé são ASCII HOLO seguidos de 00 04. O posicionamento das cápsulas e a recuperação seguem a [v0.3](format-v0.3.md). O leitor de v0.4 aceita os codecs legados em arquivos v0.2 e v0.3. O empacotador grava v0.4.

## Codecs por bloco

O campo codec no manifesto passa a ser um inteiro decimal sem sinal de 16 bits. Cada ID define a versão exata do decodificador. IDs desconhecidos são rejeitados na abertura com o número que o leitor recebeu.

| ID | Versão | Payload |
| ---: | --- | --- |
| 0 | raw v1 | Bytes originais. |
| 1 | zstd v1 | Quadro Zstd sem dicionário. |
| 2 | zstd-dict v1 | Quadro Zstd com o dicionário indicado pelo manifesto. |
| 3 | arithmetic-order1 v1 | Bits codificados pelo preditor estatístico especificado abaixo. |

IDs de 4 a 65535 ficam reservados. Os codecs comprimidos exigem comprimento armazenado menor que o original. Todos os blocos conservam o limite de 64 KiB, o BLAKE3 do payload e o BLAKE3 dos dados restaurados. Zstd usa janela de decodificação de até 64 KiB.

A lista de campos do objeto raiz mantém a ordem anterior e pode terminar com dictionary. Esse campo é o digest BLAKE3 hexadecimal minúsculo do pacote `.hdict`. Ele só aparece quando pelo menos um bloco usa o codec 2. A v0.4 admite um pacote externo por contêiner. O padrão produz um arquivo autocontido. Quando um pacote externo é usado, distribua-o junto do contêiner ou disponibilize-o no cache do destinatário. Os demais codecs do arquivo continuam legíveis sem o pacote.

## Roteamento automático

- O empacotador deduplica antes de comprimir. O primeiro caminho que contém um bloco único fornece o contexto da seleção. O leitor usa exclusivamente o codec gravado.
- O primeiro bloco do arquivo fornece assinaturas como ZIP, PNG, JPEG, RAR, FLAC, WebP e MP4. Para cada bloco, até 3 KiB distribuídos entre começo, meio e fim alimentam a classificação de bytes de controle, texto e concentração da distribuição. A extensão separa código, logs e tabelas dentro do conteúdo textual.
- Assinaturas de contêineres e distribuição de alta entropia em conjunto permitem gravar direto. Um contêiner de baixa entropia ainda passa pelo Zstd. Binários opacos sem dicionário compatível também podem seguir direto.
- O Zstd nível 3 compete com armazenamento direto. O dicionário compete quando seu domínio corresponde ou é general. Para texto elegível acima de 4 KiB, uma sondagem dos primeiros 4 KiB libera a tentativa aritmética completa quando ela supera Zstd no prefixo.
- Antes da sondagem e da tentativa, o empacotador calcula o comprimento exato que o preditor daria aos bytes. Cada contexto binário começa em `[1, 1]` e soma um por bit, então uma sequência com `k` uns em `m` bits recebe a probabilidade `k! (m - k)! / (m + 1)!`, em qualquer ordem. Esse cálculo vale enquanto nenhum contexto chega à reescala. Com uma margem para o arredondamento do codificador, ele é um limite inferior do resultado. Quando nem esse limite venceria a comparação, a codificação é pulada. A escolha é a mesma, e o contêiner gerado não muda. [Medições](desempenho-contra-rar.md#pack-sem-tentativas-perdidas)
- Uma substituição exige reduzir o payload e o número de bytes do quadro protegido. A primeira adoção de dicionário também reserva o custo máximo de um quadro pequeno adicional no manifesto. O tamanho do pacote externo é informado à parte. Conte-o ao avaliar a transferência ou o armazenamento de arquivos que o exigem.
- O resumo de `pack` registra quantos blocos únicos usaram cada codec, quantas tentativas aritméticas completas ocorreram e quantos blocos foram encaminhados diretamente por assinatura ou distribuição de bytes. Sondagens são heurísticas e podem deixar passar oportunidades de compressão.

## Pacote `.hdict` v1

| Região | Formato |
| --- | --- |
| Assinatura | ASCII HDICT seguido do byte 01. |
| Comprimento do JSON | Uint16 little-endian. Até 2.048 bytes. |
| JSON compacto UTF-8 | Campos na ordem architecture, domain, license, origin e size. |
| Dados | Dicionário Zstd em bytes, de 1 a 65.536 bytes. |
| Digest | 32 bytes BLAKE3 de todas as regiões anteriores. |

architecture deve ser zstd-dict-v1. domain aceita general, text, code, log, tabular ou binary. license e origin são informações de procedência declaradas, limitadas a 128 e 512 bytes UTF-8. size indica o tamanho exato dos dados. A biblioteca confirma os limites e o hash, verifica a forma canônica do JSON e valida o dicionário com Zstd. O pacote contém dados destinados ao codec. Sua procedência depende de como ele foi distribuído.

O cache local usa o nome `DIGEST.hdict`. A importação valida o pacote e pode reutilizar uma cópia existente com o mesmo digest. A leitura confirma também que o digest do conteúdo coincide com a referência do arquivo. [Comandos e exemplos](cli.md#dicionários-hdict)

## Codificação aritmética v1

O preditor é reiniciado a cada bloco. O contexto é o par formado pelo byte anterior (256 antes do primeiro byte) e pelo prefixo binário do byte atual, iniciado em 1. Os bits são consumidos do mais significativo para o menos significativo, e o prefixo recebe cada bit do lado direito. Cada contexto começa com contagens [1, 1] para bit zero e um. Depois de codificar ou decodificar um bit, a contagem correspondente aumenta em um. Se a soma chega a 4.096, ambas são divididas por dois com arredondamento para cima.

O intervalo inteiro inicial é [0, 2³²−1]. A divisão do intervalo é piso(largura × contagem de zero / total) acima do limite inferior. Zero ocupa o intervalo abaixo da divisão. O método de renormalização usa as metades e o intervalo central de um quarto a três quartos, com propagação dos bits pendentes e finalização por mais um bit pendente e escolha pelo primeiro quarto. O payload contém o número de bits significativos como uint32 little-endian, seguido de bits em ordem MSB e padding zero no último byte. O leitor conhece o tamanho original, inicia o registro de 32 bits aceitando zeros implícitos no fim e confere a relação entre o número de bits consumidos e o número declarado. O BLAKE3 verifica os bytes restaurados. [Codificação aritmética inteira](https://doi.org/10.1145/214762.214771)

| Entrada em hexadecimal | Payload em hexadecimal |
| --- | --- |
| Vazia | `02 00 00 00 40` |
| `41` | `0a 00 00 00 41 40` |

Os vetores vazios descrevem o codec isolado. O manifesto de um arquivo vazio continua com zero blocos.
