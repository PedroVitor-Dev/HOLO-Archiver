// Onde a esfera está no palco, em frações da altura e da largura dele.
// A esfera em WebGL atualiza estes valores a cada quadro; o fundo usa para centrar o vórtice.
// Os valores iniciais são os da câmera em repouso, usados também sem WebGL.
export const anchor = {
  /** Ponto do chão logo abaixo da esfera. */
  floorX: 0.5,
  floorY: 0.78,
  /** Centro e raio da esfera, com o raio em fração da altura do palco. */
  orbY: 0.4,
  orbR: 0.33,
  /** Quão inclinado o chão aparece: altura aparente de um círculo sobre a largura. */
  tilt: 0.26,
};
