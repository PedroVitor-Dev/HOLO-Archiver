# Suporte

| Preciso de… | Onde |
| --- | --- |
| Aprender a usar | [HOLO Studio](docs/studio.md) e [manual da CLI](docs/cli.md). |
| Tirar uma dúvida ou mostrar o que fiz | [Discussões](https://github.com/PedroVitor-Dev/HOLO-Archiver/discussions). |
| Relatar algo que não funciona | [Nova issue de defeito](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues/new?template=defeito.yml). |
| Compartilhar um resultado de compactação | [Novo resultado](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues/new?template=resultado-compactacao.yml). |
| Relatar uma falha de segurança | [Política de segurança](SECURITY.md), nunca numa issue pública. |

## Arquivo danificado?

Antes de pedir ajuda, tente nesta ordem e guarde o arquivo original:

1. `holo verify arquivo.holo` mostra se há dano e se a proteção consegue corrigi-lo.
2. `holo heal arquivo.holo reparado.holo` grava uma cópia reparada, sem mexer no original.
3. `holo salvage arquivo.holo pasta` exporta todos os arquivos que ainda estão íntegros.

No HOLO Studio, os mesmos passos são os botões **Verificar**, **Reparar** e **Resgatar**. Se nada disso funcionar, abra uma issue de defeito com a saída do `verify`. Não anexe o arquivo se ele tiver dados pessoais.

O HOLO é mantido por voluntários. As respostas podem levar alguns dias.
