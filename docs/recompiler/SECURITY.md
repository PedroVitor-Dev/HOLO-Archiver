# Segurança

O HOLO trata o jogo como dados. A análise usa ranges executáveis validados e recusa instruções desconhecidas com o endereço original. A compilação lança um compilador confiável escolhido pelo usuário, com argumentos fixos, arquivos temporários e timeout de 30 segundos. No Windows, o processo também fica sujeito aos limites do job do compilador. A geração publica apenas em caminhos novos.

O executável gerado inicia somente mediante ação do usuário. Seu runtime limita execução, testa endereços de branch indireto e confere alinhamento e intervalo de acesso à memória do convidado. A primeira arena dispensa imports de sistema, firmware e chaves. Para relatar um problema no HOLO, use a [política de segurança](../../SECURITY.md).
