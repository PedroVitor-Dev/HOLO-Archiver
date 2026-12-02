// Pintura do fundo em WebGL puro. Roda num worker quando o navegador permite,
// para criar o contexto e compilar o shader sem travar a página; senão, na thread principal.

const vertex = `
attribute vec2 aPos;
void main() { gl_Position = vec4(aPos, 0.0, 1.0); }
`;

const fragment = `
precision highp float;
uniform vec2 uRes;
uniform vec2 uCenter;
uniform vec2 uOrb;
uniform float uOrbR;
uniform float uUnit;
uniform float uTilt;
uniform float uSpin;
uniform float uTime;
uniform float uGlow;
uniform float uFadeX;
uniform float uStarCell;
uniform float uStarSharp;

float hash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p) {
  float v = 0.0;
  float a = 0.5;
  mat2 m = mat2(1.6, 1.2, -1.2, 1.6);
  for (int i = 0; i < 5; i++) {
    v += a * noise(p);
    p = m * p;
    a *= 0.5;
  }
  return v;
}

mat2 rot(float a) {
  float c = cos(a);
  float s = sin(a);
  return mat2(c, -s, s, c);
}

void main() {
  vec2 frag = gl_FragCoord.xy;
  // Unidade = altura do palco; y para cima; origem no chão sob a esfera.
  vec2 p = (frag - uCenter) / uUnit;
  // O disco visto de cima: desfaz a inclinação do chão.
  vec2 q = vec2(p.x, p.y / uTilt);
  // A metade da frente parece um pouco maior, como num chão em perspectiva.
  q *= 1.0 + clamp(-p.y, -0.3, 0.6) * 0.35;
  float r = length(q);

  // Braços em espiral: o giro aumenta perto do centro, como água descendo um ralo.
  float wind = 2.4 * log(r + 0.05);
  vec2 w = rot(wind + uSpin) * q;
  vec2 warp = vec2(fbm(w * 1.25 + vec2(uTime * 0.015, 0.0)), fbm(w * 1.25 + vec2(4.1, -uTime * 0.012)));
  float mist = fbm(w * 2.1 + warp * 1.7);

  // Filamentos finos, alongados ao longo do giro.
  vec2 dir = normalize(w + 1e-4);
  float ridge = 1.0 - abs(2.0 * fbm(dir * 1.7 + vec2(r * 7.5, -r * 5.0) + warp * 0.6) - 1.0);
  float threads = pow(ridge, 7.0);

  float hole = smoothstep(0.015, 0.2, r);
  float envelope = hole * exp(-pow(r / 0.95, 2.0)) + hole * exp(-r * 1.6) * 0.25;
  // Névoa rala com fiapos claros e vãos escuros entre os braços.
  float smoke = smoothstep(0.38, 0.85, mist);
  float dens = (pow(smoke, 2.0) * 0.9 + threads * smoke * 1.4) * envelope;
  // A metade da frente passa por baixo dos controles: fica mais apagada.
  dens *= mix(1.0, 0.45, smoothstep(-0.05, -0.3, p.y));

  // Brilho onde o vórtice afunila, logo abaixo da esfera, e um fio que sobe até ela.
  float pinch = exp(-dot(q, q) * 90.0) * 0.8 + exp(-dot(q, q) * 7.0) * 0.1;
  float rise = p.y / max(0.02, uOrb.y - uOrbR);
  float column = 0.0;
  if (rise > 0.0 && rise < 1.0) {
    float width = 0.012 + 0.09 * rise * rise;
    column = exp(-pow(p.x / width, 2.0)) * (1.0 - rise) * 0.35;
  }

  // Arco fino de luz na borda do disco, mais forte de um lado.
  float angle = atan(q.y, q.x);
  float side = smoothstep(0.2, 1.0, cos(angle + 0.75));
  float arc = exp(-pow((r - 1.5) * 70.0, 2.0)) * side * 0.6;
  arc += exp(-pow((r - 1.5) * 16.0, 2.0)) * side * 0.05;

  float light = (dens + pinch + column) * uGlow + arc;

  // Estrelas esparsas e miúdas, que piscam devagar.
  vec2 grid = frag / uStarCell;
  vec2 cell = floor(grid);
  float star = hash(cell);
  float stars = 0.0;
  if (star > 0.86) {
    vec2 at = vec2(hash(cell + 1.3), hash(cell + 2.7)) * 0.6 + 0.2;
    float dot2 = exp(-dot(grid - cell - at, grid - cell - at) * uStarSharp);
    float twinkle = 0.55 + 0.45 * sin(uTime * (0.6 + hash(cell + 7.0) * 1.4) + star * 40.0);
    stars = (0.15 + pow(hash(cell + 3.0), 3.0)) * twinkle * dot2 * 1.6;
  }
  float far = smoothstep(0.0, 0.5, length(p * vec2(0.5, 1.0)));
  light += stars * mix(0.35, 1.0, far);

  vec3 col = vec3(1.0 - exp(-light * 1.1));
  col *= vec3(0.94, 0.95, 0.97);
  // O lado do título fica mais calmo para o texto continuar legível.
  col *= mix(0.4, 1.0, smoothstep(uFadeX * 0.55, uFadeX * 1.05, frag.x));
  float a = clamp(max(col.r, max(col.g, col.b)), 0.0, 1.0);
  gl_FragColor = vec4(col, a);
}
`;

/** Medidas do fundo, em pixels do canvas, calculadas pela thread principal. */
export interface BackdropGeometry {
  width: number;
  height: number;
  cx: number;
  cy: number;
  orbY: number;
  orbR: number;
  unit: number;
  tilt: number;
  fadeX: number;
  starCell: number;
  starSharp: number;
}

export interface BackdropState {
  geometry?: BackdropGeometry;
  /** Fase da demonstração: muda a velocidade e o brilho do vórtice. */
  phase?: string;
  /** Falso fora da tela, com a aba escondida ou com movimento reduzido. */
  running?: boolean;
}

type Painter = (g: BackdropGeometry, spin: number, time: number, glow: number) => void;

function shader(gl: WebGLRenderingContext, type: number, source: string): WebGLShader | null {
  const item = gl.createShader(type);
  if (!item) return null;
  gl.shaderSource(item, source);
  gl.compileShader(item);
  return item;
}

/** Espera o driver terminar de compilar, sem bloquear, quando ele sabe compilar em paralelo. */
function linked(gl: WebGLRenderingContext, program: WebGLProgram): Promise<boolean> {
  const parallel = gl.getExtension('KHR_parallel_shader_compile');
  return new Promise((resolve) => {
    const check = () => {
      if (parallel && !gl.getProgramParameter(program, parallel.COMPLETION_STATUS_KHR)) {
        setTimeout(check, 16);
        return;
      }
      resolve(!!gl.getProgramParameter(program, gl.LINK_STATUS));
    };
    check();
  });
}

async function createPainter(canvas: HTMLCanvasElement | OffscreenCanvas): Promise<Painter | null> {
  const gl = canvas.getContext('webgl', {
    alpha: true,
    antialias: false,
    premultipliedAlpha: true,
    powerPreference: 'high-performance',
  }) as WebGLRenderingContext | null;
  if (!gl) return null;
  const program = gl.createProgram();
  const vs = shader(gl, gl.VERTEX_SHADER, vertex);
  const fs = shader(gl, gl.FRAGMENT_SHADER, fragment);
  if (!vs || !fs || !program) return null;
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  if (!(await linked(gl, program))) return null;
  gl.useProgram(program);

  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const pos = gl.getAttribLocation(program, 'aPos');
  gl.enableVertexAttribArray(pos);
  gl.vertexAttribPointer(pos, 2, gl.FLOAT, false, 0, 0);

  const loc = (name: string) => gl.getUniformLocation(program, name);
  const u = {
    res: loc('uRes'),
    center: loc('uCenter'),
    orb: loc('uOrb'),
    orbR: loc('uOrbR'),
    unit: loc('uUnit'),
    tilt: loc('uTilt'),
    spin: loc('uSpin'),
    time: loc('uTime'),
    glow: loc('uGlow'),
    fadeX: loc('uFadeX'),
    starCell: loc('uStarCell'),
    starSharp: loc('uStarSharp'),
  };

  return (f, spin, time, glow) => {
    if (canvas.width !== f.width || canvas.height !== f.height) {
      canvas.width = f.width;
      canvas.height = f.height;
    }
    gl.viewport(0, 0, f.width, f.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(u.res, f.width, f.height);
    gl.uniform2f(u.center, f.cx, f.cy);
    gl.uniform2f(u.orb, 0, f.orbY);
    gl.uniform1f(u.orbR, f.orbR);
    gl.uniform1f(u.unit, f.unit);
    gl.uniform1f(u.tilt, f.tilt);
    gl.uniform1f(u.spin, spin);
    gl.uniform1f(u.time, time);
    gl.uniform1f(u.glow, glow);
    gl.uniform1f(u.fadeX, f.fadeX);
    gl.uniform1f(u.starCell, f.starCell);
    gl.uniform1f(u.starSharp, f.starSharp);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

const frameRequest: (callback: (now: number) => void) => number =
  typeof requestAnimationFrame === 'function'
    ? (callback) => requestAnimationFrame(callback)
    : (callback) => setTimeout(() => callback(performance.now()), 33) as unknown as number;

/**
 * Cria a pintura e o próprio ritmo de quadros. No worker, a animação continua lisa
 * mesmo quando a thread principal está ocupada carregando a esfera.
 */
export async function createBackdrop(
  canvas: HTMLCanvasElement | OffscreenCanvas,
): Promise<((state: BackdropState) => void) | null> {
  const paint = await createPainter(canvas);
  if (!paint) return null;

  let geometry: BackdropGeometry | null = null;
  let phase = '';
  let running = false;
  let spin = 0;
  let speed = 0.03;
  let glow = 1;
  let time = 0;
  let last = 0;
  let scheduled = false;

  const draw = () => {
    if (geometry) paint(geometry, spin, time, glow);
  };
  const frame = (now: number) => {
    scheduled = false;
    if (!running) return;
    const dt = last ? Math.min(0.1, (now - last) / 1000) : 0;
    // Cerca de 30 quadros por segundo bastam para uma névoa lenta.
    if (dt && dt < 1 / 32) {
      schedule();
      return;
    }
    last = now;
    // Ao compactar, o vórtice acelera e o centro acende; aberto como painel, ele recua.
    const targetSpeed = phase === 'compressing' ? 0.32 : phase === 'sealed' ? 0.06 : 0.03;
    const targetGlow = phase === 'compressing' ? 1.35 : phase === 'open' ? 0.7 : 1;
    const ease = 1 - Math.exp(-dt * 2.5);
    speed += (targetSpeed - speed) * ease;
    glow += (targetGlow - glow) * ease;
    spin -= speed * dt;
    time += dt;
    draw();
    schedule();
  };
  const schedule = () => {
    if (scheduled || !running) return;
    scheduled = true;
    frameRequest(frame);
  };

  return (state) => {
    if (state.geometry) geometry = state.geometry;
    if (state.phase !== undefined) phase = state.phase;
    if (state.running !== undefined && state.running !== running) {
      running = state.running;
      last = 0;
    }
    if (!running) draw();
    schedule();
  };
}
