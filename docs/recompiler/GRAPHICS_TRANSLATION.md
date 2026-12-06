# Tradução gráfica

Etapa futura. O primeiro objetivo é um framebuffer simples em um homebrew, com comparação por imagem. A partir desse caso, um perfil de console pode descrever alvos de renderização, texturas, buffers, sincronização, draw calls e regras de profundidade.

A escolha de Vulkan, Direct3D ou outro backend deve seguir a semântica comprovada da plataforma convidada. O primeiro teste de aceitação é reproduzir o mesmo frame com posições, cores e blending conhecidos. PS3 RSX, Switch Maxwell, GameCube GX e demais GPUs precisam de validadores próprios.
