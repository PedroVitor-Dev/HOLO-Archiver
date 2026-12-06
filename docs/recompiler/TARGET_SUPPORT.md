# Plataformas de destino

| Destino | Artefatos | Evidência |
| --- | --- | --- |
| Windows x64 | C, LLVM IR com Clang, executável PE e objetos do modo de rotina | Executáveis gerados e rodados em testes locais com Clang |
| Linux e macOS | Caminhos do compilador e validação de ELF/Mach-O previstos pelo código | Execução nativa das amostras ainda requer runners |
| Android, Windows ARM64, PS5 homebrew e outros consoles | Planejados | Dependem de toolchain e testes próprios |

LLVM IR é emitido para o alvo do Clang configurado. A opção de executável verifica o cabeçalho nativo compatível com o host. No Studio, a aba Programa gera o executável do computador e pode salvar separadamente C e LLVM IR.
