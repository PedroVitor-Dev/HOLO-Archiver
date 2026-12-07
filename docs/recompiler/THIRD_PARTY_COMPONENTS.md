# Componentes externos

| Componente | Uso nesta etapa |
| --- | --- |
| Clang e LLD do llvm-mingw | Toolchain portátil usada nos testes de LLVM IR e linkedeição Windows x64 |
| MSVC | Opção de compilador local para objetos e executáveis quando configurado |
| LLVM integrado ao Rust | Assembler do fixture PowerPC64 usado na validação |
| Recompiler Studio e seu runtime | Referência para a integração de preparação e runtime |
| N64Recomp | Recompilador MIPS usado na exportação estática de fontes |
| Mupen64Plus-Next e SDL3 | Recompilação dinâmica MIPS e dispositivos de jogo no EXE de Nintendo 64 |
| XenonRecomp | Referência para separação entre tradução, perfis e runtime de plataforma |

A compilação e a inspeção funcionam localmente com as ferramentas já disponíveis. O usuário seleciona sua instalação. O HOLO não redistribui esses compiladores neste recurso.

[llvm-mingw](https://github.com/mstorsjo/llvm-mingw) · [MSVC](https://learn.microsoft.com/en-us/cpp/build/reference/compiler-options) · [N64Recomp](https://github.com/N64Recomp/N64Recomp) · [Mupen64Plus-Next](https://github.com/libretro/mupen64plus-libretro-nx) · [SDL](https://github.com/libsdl-org/SDL) · [XenonRecomp](https://github.com/hedge-dev/XenonRecomp)
