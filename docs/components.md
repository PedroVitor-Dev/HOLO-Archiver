# Componentes e licenças

O código do HOLO, o modelo bilíngue de conceitos e as amostras sintéticas próprias seguem AGPL-3.0-only. Até a versão 1.1.2 eles foram publicados sob a GPL-3.0-only, e o manifesto congelado do corpus v1 registra essa licença, a da época do congelamento. Os vetores inteiros congelados são produzidos pelas bancadas do projeto. O corpus v1 separa os snapshots do HOLO e os fontes SQLite com a dedicação upstream preservada. [Licença do projeto](../LICENSE) · [Corpus e proveniência](../benchmarks/stage5/v1/README.md) · [Declaração SQLite](../benchmarks/stage5/v1/snapshots/sqlite/LICENSE.md)

O inventário v1 contém as licenças declaradas nos metadados do Cargo para o grafo completo do lockfile, incluindo componentes de build e de plataformas alternativas. Cada checksum de pacote vem do Cargo.lock e corresponde ao pacote do registro. Arquivos de texto locais têm hash com LF. O inventário descreve o grafo completo. Os componentes efetivamente vinculados variam conforme a plataforma e o perfil. [Inventário de componentes](../benchmarks/components-v1.json)

O site em `site/` segue a mesma licença do projeto. Suas dependências do npm têm licenças próprias, registradas em `site/package-lock.json`, e as fontes Archivo e Martian Mono usam a SIL Open Font License 1.1. [Site](../site/README.md)

O Studio usa WPF e o .NET Framework fornecido pelo Windows. As ferramentas externas usadas em comparativos, como RAR e 7-Zip, executam apenas a bancada quando disponíveis. O motor, o Studio instalado e os modelos incluídos processam dados localmente. A compilação sem rede foi verificada com o cache de dependências já preenchido. O teste com o adaptador físico desligado continua pendente. [Build do Studio](studio.md) · [Medições e validação](stage-8-quality.md)
