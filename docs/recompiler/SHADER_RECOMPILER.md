# Recompilação de shaders

Etapa futura. Cada tradutor deve preservar estágios, recursos, formatos, interpolação e regras de precisão. O cache deve incluir versão do shader convidado, backend, runtime e opções relevantes.

O primeiro marco é selecionar um shader de teste autorizado, traduzir para SPIR-V ou para o formato definido pelo backend e comparar o framebuffer com uma execução de referência. Contagens de shaders traduzidos serão separadas de compatibilidade do jogo.
