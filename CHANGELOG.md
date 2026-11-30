# Histórico de mudanças

As versões abaixo são marcos experimentais registrados no repositório. A especificação 1.0 vai definir o compromisso de compatibilidade estável.

## Em desenvolvimento

- A CLI e a compactação pelo Explorador avaliam automaticamente a transformação estruturada. O perfil rápido continua disponível no Studio e com `--no-structured`.
- Novo visual do HOLO Studio: barra de ferramentas com Compactar, Extrair para, Verificar, Reparar, Resgatar e Ver, barra de caminho com busca, lista em colunas com tamanho comprimido e tipo, árvore de pastas, painel de detalhes com prévia e barra de status. Temas claro, escuro e de alto contraste, escala de 125% e 150%, e diálogos de compactação e extração que nunca substituem arquivos. [Manual e capturas](docs/studio.md)
- Explorador de Arquivos: **Extrair aqui** e **Extrair para nova pasta** em arquivos `.holo`, ao lado de **Compactar com HOLO**, que agora cria `nome.holo` sem a extensão original e numera nomes repetidos. A atualização remove o antigo **Extrair com HOLO**.
- CLI: `list --long` mostra o resumo do contêiner e os bytes comprimidos e o BLAKE3 de cada entrada, `--version` mostra a versão, e a prévia preserva CRLF. O Studio passa a exigir a versão 2 do protocolo.

## 0.6.0

- Leitura seletiva cancelável, prévia de texto e busca exata dentro do arquivo.
- Índice semântico bilíngue offline em grupo RaptorQ opcional, com extração disponível após perda do grupo.
- [Especificação, limites e validação](docs/format-v0.6.md).
## 0.5.2

- A opção estruturada separa variantes de esquema em janelas de 1.024 linhas, preserva registros raros como literais e suporta RLE em colunas categóricas.
- Novo codec opcional de esquema variável, com compatibilidade de leitura de arquivos anteriores.
- [Medições de esquema variável, modo sólido e geometria RaptorQ](docs/schema-drift-and-solid.md).

## 0.5.1

- Opção experimental `pack --structured` para JSONL, NDJSON, logs e SQL com registros regulares.
- Codec colunar reversível com Zstd e fallback por benefício mínimo no payload.
- [Especificação e medições](docs/structured-compression.md).

## 0.5.0

- Grupos de proteção RaptorQ compartilhados de até 256 KiB ao gravar novos arquivos.
- Leitura direta dos símbolos fonte para extração seletiva, reconstrução por grupo sob demanda e diagnóstico de reparos danificados.
- Resgate de entradas completas em grupos irrecuperáveis quando os próprios símbolos fonte estão íntegros.
- Compatibilidade de leitura com v0.4 e versões anteriores já suportadas.
- [Especificação e matriz de recuperação v0.5](docs/format-v0.5.md).

## 0.4.0

- Roteamento por assinatura, amostra de conteúdo, domínio e ganho no quadro protegido.
- IDs de codec versionados, preditor estatístico e codificação aritmética inteira.
- Pacotes Zstd .hdict opcionais, cache por BLAKE3 e diagnóstico de dependências na CLI.
- [Especificação v0.4](docs/format-v0.4.md) e [avaliação do modelo próprio](docs/model-evaluation.md).

## 0.3.0

- Entrelaçamento das cápsulas de dados e busca local por símbolos deslocados.
- Diagnóstico por grupo e arquivo com `verify`, reparo em cópia com `heal` e resgate de arquivos completos com `salvage`.
- Leitura de contêineres v0.2 e manutenção do `unpack` experimental v0.1.
- [Especificação e matriz de recuperação v0.3](docs/format-v0.3.md).

## 0.2.0

- Empacotamento de arquivos e pastas com manifesto, nomes Unicode e diretórios vazios.
- FastCDC, deduplicação BLAKE3 e Zstd com fallback para armazenamento direto.
- Listagem e extração seletiva pela CLI.
- [Especificação v0.2](docs/format-v0.2.md).

## 0.1.0

- Prova de conceito de arquivo único com até 256 KiB, cápsulas RaptorQ e verificação BLAKE3.
- Testes de recuperação com cápsulas contíguas e sorteadas, além do caso irrecuperável com dano esparso.
- [Especificação v0.1](docs/format-v0.1.md).
