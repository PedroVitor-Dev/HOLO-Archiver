# Arquitetura do Universal Recompiler

O modo Programa convive com o tradutor de rotinas isoladas. Ambos reutilizam `Source`, os parsers de formato e o leitor por intervalos do `.holo`.

1. `Source::program` resolve endereços em regiões executáveis validadas e lê páginas sob demanda. O modo opcional de imagem reúne segmentos ELF estáticos, permissões, bytes iniciais e áreas zeradas.
2. O descobridor segue o fluxo conhecido, registra entradas de funções e blocos e traduz as instruções em HOLO IR.
3. O gerador emite C com operações e saltos explícitos, apoiado por um runtime pequeno de memória e estado do convidado.
4. O compilador local gera o executável ou o LLVM IR. A CLI e o Studio apresentam erros com o endereço da instrução.

Clang foi escolhido para a validação inicial de LLVM. A representação de máquina fica no HOLO para preservar endereços, registradores, largura, endianness, saltos e efeitos sobre o convidado. O C é o backend comum para MSVC e Clang. O formato `.holo` continua fornecendo leitura verificada sem mudanças no contêiner.

O Recompiler Studio de referência usa um runtime derivado do RPCS3. N64Recomp e XenonRecomp motivam separar tradução, perfil do jogo e runtime por plataforma. No fluxo de cartucho, o exportador MIPS pode chamar o N64Recomp local para gerar C ou empacotar o runtime com Mupen64Plus-Next para recompilar durante o jogo. [Recompiler Studio](https://github.com/Michele-M-Media/PS3-TO-PS5-RECOMPILER-STUDIO) · [N64Recomp](https://github.com/N64Recomp/N64Recomp) · [Mupen64Plus-Next](https://github.com/libretro/mupen64plus-libretro-nx) · [XenonRecomp](https://github.com/hedge-dev/XenonRecomp)

[HOLO IR](HOLO_IR.md) · [Recompilação estática](STATIC_RECOMPILATION.md) · [Roteiro](ROADMAP.md)
