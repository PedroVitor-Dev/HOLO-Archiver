// Esfera em WebGL: membrana de vidro fumê com partículas suspensas e os três arquivos.
// Carregada sob demanda, só com WebGL disponível e sem preferência por movimento reduzido.
import {
  AdditiveBlending,
  BackSide,
  BufferAttribute,
  BufferGeometry,
  CanvasTexture,
  FrontSide,
  Group,
  Mesh,
  MeshBasicMaterial,
  PerspectiveCamera,
  PlaneGeometry,
  Points,
  Quaternion,
  SRGBColorSpace,
  Scene,
  ShaderMaterial,
  SphereGeometry,
  Vector3,
  WebGLRenderer,
} from 'three';
import type { DemoFileId } from '../../data/demo.ts';
import { anchor } from './anchor.ts';
import { aperture, apertureDir, density, easeInOut, itemPose, radiusScale, smoothstep, wobble } from './shape.ts';
import type { DemoRenderer, DemoView } from './shape.ts';

/** Direção da luz principal, que faz a sombra no chão e o lado escuro da esfera. */
const LIGHT = new Vector3(-0.5, 0.85, -0.2).normalize();
const FLOOR_Y = -1.0;
/** Altura do centro da esfera aberta; comprimida, ela desce até quase encostar no chão. */
const OPEN_Y = 0.16;
/** A câmera olha a esfera um pouco de cima, para o chão e a sombra aparecerem. */
const PITCH = 0.22;
const LOOK_Y = -0.2;
const ROTATE_PER_PIXEL = 0.0085;
const IDENTITY = new Quaternion();

const noise = /* glsl */ `
vec3 mod289(vec3 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec4 mod289(vec4 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec4 permute(vec4 x) { return mod289(((x * 34.0) + 1.0) * x); }
vec4 taylorInvSqrt(vec4 r) { return 1.79284291400159 - 0.85373472095314 * r; }
float snoise(vec3 v) {
  const vec2 C = vec2(1.0 / 6.0, 1.0 / 3.0);
  const vec4 D = vec4(0.0, 0.5, 1.0, 2.0);
  vec3 i = floor(v + dot(v, C.yyy));
  vec3 x0 = v - i + dot(i, C.xxx);
  vec3 g = step(x0.yzx, x0.xyz);
  vec3 l = 1.0 - g;
  vec3 i1 = min(g.xyz, l.zxy);
  vec3 i2 = max(g.xyz, l.zxy);
  vec3 x1 = x0 - i1 + C.xxx;
  vec3 x2 = x0 - i2 + C.yyy;
  vec3 x3 = x0 - D.yyy;
  i = mod289(i);
  vec4 p = permute(permute(permute(i.z + vec4(0.0, i1.z, i2.z, 1.0)) + i.y + vec4(0.0, i1.y, i2.y, 1.0)) + i.x + vec4(0.0, i1.x, i2.x, 1.0));
  float n_ = 0.142857142857;
  vec3 ns = n_ * D.wyz - D.xzx;
  vec4 j = p - 49.0 * floor(p * ns.z * ns.z);
  vec4 x_ = floor(j * ns.z);
  vec4 y_ = floor(j - 7.0 * x_);
  vec4 x = x_ * ns.x + ns.yyyy;
  vec4 y = y_ * ns.x + ns.yyyy;
  vec4 h = 1.0 - abs(x) - abs(y);
  vec4 b0 = vec4(x.xy, y.xy);
  vec4 b1 = vec4(x.zw, y.zw);
  vec4 s0 = floor(b0) * 2.0 + 1.0;
  vec4 s1 = floor(b1) * 2.0 + 1.0;
  vec4 sh = -step(h, vec4(0.0));
  vec4 a0 = b0.xzyw + s0.xzyw * sh.xxyy;
  vec4 a1 = b1.xzyw + s1.xzyw * sh.zzww;
  vec3 p0 = vec3(a0.xy, h.x);
  vec3 p1 = vec3(a0.zw, h.y);
  vec3 p2 = vec3(a1.xy, h.z);
  vec3 p3 = vec3(a1.zw, h.w);
  vec4 norm = taylorInvSqrt(vec4(dot(p0, p0), dot(p1, p1), dot(p2, p2), dot(p3, p3)));
  p0 *= norm.x; p1 *= norm.y; p2 *= norm.z; p3 *= norm.w;
  vec4 m = max(0.6 - vec4(dot(x0, x0), dot(x1, x1), dot(x2, x2), dot(x3, x3)), 0.0);
  m = m * m;
  return 42.0 * dot(m * m, vec4(dot(p0, x0), dot(p1, x1), dot(p2, x2), dot(p3, x3)));
}
`;

const membraneVertex = /* glsl */ `
uniform float uTime;
uniform float uRadius;
uniform float uWobble;
uniform float uCalm;
uniform float uFreq;
uniform float uFlatten;
uniform vec2 uPanelHalf;
uniform vec2 uPanelCenter;
varying vec3 vWorldPos;
varying vec3 vWorldNormal;
varying vec3 vDir;
${noise}
vec3 shape(vec3 dir) {
  float n = snoise(dir * uFreq + vec3(0.0, uTime * 0.21, uTime * 0.13));
  float n2 = snoise(dir * (uFreq * 2.3) - vec3(uTime * 0.17));
  // Selado, o arquivo assenta e a superfície fica lisa.
  float amp = 0.011 * (1.0 - 0.85 * uCalm) + 0.075 * uWobble;
  vec3 p = dir * uRadius * (1.0 + amp * (n * 0.85 + n2 * 0.15));
  p.y *= 1.0 - 0.1 * uWobble;
  p.xz *= 1.0 + 0.05 * uWobble;
  return p;
}
vec2 discToSquare(vec2 uv) {
  float u2 = uv.x * uv.x;
  float v2 = uv.y * uv.y;
  float k = 2.8284271247;
  float x = 0.5 * sqrt(max(0.0, 2.0 + u2 - v2 + k * uv.x)) - 0.5 * sqrt(max(0.0, 2.0 + u2 - v2 - k * uv.x));
  float y = 0.5 * sqrt(max(0.0, 2.0 - u2 + v2 + k * uv.y)) - 0.5 * sqrt(max(0.0, 2.0 - u2 + v2 - k * uv.y));
  return vec2(x, y);
}
void main() {
  vec3 dir = normalize(position);
  vec3 tangent = normalize(cross(dir, abs(dir.y) < 0.98 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0)));
  vec3 bitangent = cross(dir, tangent);
  vec3 p0 = shape(dir);
  vec3 p1 = shape(normalize(dir + tangent * 0.012));
  vec3 p2 = shape(normalize(dir + bitangent * 0.012));
  vec3 n = normalize(cross(p1 - p0, p2 - p0));
  if (dot(n, dir) < 0.0) n = -n;
  vec2 square = discToSquare(clamp(dir.xy, -1.0, 1.0) * 0.999);
  vec3 slab = vec3(uPanelCenter + square * uPanelHalf, dir.z * 0.04);
  vec3 slabNormal = vec3(0.0, 0.0, dir.z >= 0.0 ? 1.0 : -1.0);
  vec3 pos = mix(p0, slab, uFlatten);
  n = normalize(mix(n, slabNormal, uFlatten));
  vec4 world = modelMatrix * vec4(pos, 1.0);
  vWorldPos = world.xyz;
  vWorldNormal = normalize(mat3(modelMatrix) * n);
  vDir = dir;
  gl_Position = projectionMatrix * viewMatrix * world;
}
`;

const membraneFragment = /* glsl */ `
uniform float uDensity;
uniform float uApertureCos;
uniform vec3 uApertureDir;
uniform vec3 uLight;
uniform float uSide;
uniform float uFlatten;
varying vec3 vWorldPos;
varying vec3 vWorldNormal;
varying vec3 vDir;
float panelLight(vec3 R, vec3 c, vec3 right, float w, float h) {
  vec3 up = normalize(cross(right, c));
  float d = dot(R, c);
  float x = dot(R, right);
  float y = dot(R, up);
  return smoothstep(0.0, 0.2, d) * (1.0 - smoothstep(w * 0.6, w, abs(x))) * (1.0 - smoothstep(h * 0.6, h, abs(y)));
}
void main() {
  vec3 dir = normalize(vDir);
  float ap = dot(dir, uApertureDir);
  if (ap > uApertureCos) discard;
  float lip = uApertureCos < 0.9995 ? smoothstep(uApertureCos - 0.05, uApertureCos, ap) : 0.0;
  vec3 N = normalize(vWorldNormal);
  if (!gl_FrontFacing) N = -N;
  vec3 V = normalize(cameraPosition - vWorldPos);
  float ndv = clamp(dot(N, V), 0.0, 1.0);
  float fres = pow(1.0 - ndv, 2.6);
  vec3 R = reflect(-V, N);
  // Luzes de estúdio só refletem na face externa; a parede interna fica escura e fumê.
  float front = uSide;
  float key = front * panelLight(R, normalize(vec3(-0.55, 0.62, 0.56)), normalize(vec3(0.71, 0.0, 0.7)), 0.34, 0.16);
  float strip = front * panelLight(R, normalize(vec3(0.9, 0.06, 0.43)), normalize(vec3(-0.43, 0.0, 0.9)), 0.06, 0.6);
  vec3 Lspec = normalize(vec3(-0.45, 0.75, 0.5));
  float spec = front * pow(max(dot(N, normalize(Lspec + V)), 0.0), 160.0);
  // A luz principal vem do alto, à esquerda: embaixo e à direita a membrana entra na sombra,
  // e a borda de baixo recebe um pouco da luz rebatida pelo chão.
  float wrap = clamp(dot(N, uLight) * 0.5 + 0.5, 0.0, 1.0);
  float lit = smoothstep(0.08, 0.95, wrap);
  float bounce = smoothstep(0.2, 0.95, -N.y) * (1.0 - uFlatten);
  float rim = fres * (mix(0.16, 1.0, lit) + bounce * 0.24);
  vec3 col = vec3(0.05, 0.051, 0.056) * (0.25 + 1.25 * lit);
  col += vec3(rim * mix(0.35, 0.85, front) + key * 0.7 + strip * 0.5 + spec * 1.1 + lip * 0.9);
  float alpha = 0.08 + 0.5 * uDensity + rim * mix(0.35, 0.7, front) + key * 0.4 + strip * 0.35 + spec + lip * 0.7
    + (1.0 - lit) * 0.12 * front;
  col *= mix(0.55, 1.0, front);
  alpha *= mix(0.6, 1.0, front);
  alpha = mix(alpha, 0.9, uFlatten * 0.7);
  gl_FragColor = vec4(col, clamp(alpha, 0.0, 1.0));
}
`;

const particleVertex = /* glsl */ `
attribute float aSeed;
attribute float aSize;
uniform float uTime;
uniform float uRadius;
uniform float uPressure;
uniform float uAgitation;
uniform float uFlatten;
uniform float uPixelRatio;
uniform vec3 uLight;
varying float vAlpha;
void main() {
  vec3 p = position;
  float a = uTime * (0.06 + 0.1 * aSeed) * (1.0 + uPressure * 2.5);
  p.xz = mat2(cos(a), -sin(a), sin(a), cos(a)) * p.xz;
  p *= uRadius * 0.9 * (1.0 - 0.25 * uPressure * uPressure);
  p += uAgitation * 0.04 * vec3(sin(uTime * 7.0 + aSeed * 40.0), cos(uTime * 6.3 + aSeed * 31.0), sin(uTime * 8.1 + aSeed * 23.0));
  p.z *= 1.0 - uFlatten;
  vec4 mv = modelViewMatrix * vec4(p, 1.0);
  gl_PointSize = aSize * uPixelRatio * (1.0 - uPressure * 0.3) * (5.0 / -mv.z);
  gl_Position = projectionMatrix * mv;
  // O lado da nuvem longe da luz fica mais apagado, o que dá volume à esfera.
  float lit = dot(normalize(mat3(modelMatrix) * p + vec3(0.0001)), uLight) * 0.5 + 0.5;
  vAlpha = (0.3 + 0.7 * aSeed) * (0.7 - 0.32 * uPressure) * (1.0 - uFlatten) * mix(0.4, 1.0, lit);
}
`;

const particleFragment = /* glsl */ `
varying float vAlpha;
void main() {
  float d = length(gl_PointCoord - 0.5);
  float a = 1.0 - smoothstep(0.15, 0.5, d);
  gl_FragColor = vec4(vec3(1.0), a * vAlpha);
}
`;

// Chão invisível: só recebe a sombra que a esfera projeta sobre o vórtice do fundo.
const floorVertex = /* glsl */ `
varying vec3 vWorld;
void main() {
  vec4 world = modelMatrix * vec4(position, 1.0);
  vWorld = world.xyz;
  gl_Position = projectionMatrix * viewMatrix * world;
}
`;

const floorFragment = /* glsl */ `
uniform vec3 uCenter;
uniform float uRadius;
uniform float uFloorY;
uniform float uDensity;
uniform float uFade;
uniform vec3 uLight;
varying vec3 vWorld;
void main() {
  vec2 p = vWorld.xz;
  // Sombra projetada pela luz principal, mais nítida quanto mais perto do chão.
  float height = uCenter.y - uFloorY;
  float gap = max(height - uRadius, 0.0);
  vec2 shadowCenter = uCenter.xz - uLight.xz * (height / uLight.y);
  vec2 along = normalize(uLight.xz);
  vec2 q = p - shadowCenter;
  float stretch = 1.0 + 0.5 * (1.0 - uLight.y);
  float d = length(vec2(dot(q, along) / stretch, dot(q, vec2(-along.y, along.x))));
  float soft = 0.12 + gap * 0.6;
  float core = uRadius * 0.86;
  float shadow = (1.0 - smoothstep(core - soft * 0.6, core + soft, d)) * mix(0.45, 0.85, uDensity);
  // Escurecimento de contato logo abaixo da esfera.
  vec2 below = p - uCenter.xz;
  float contact = exp(-dot(below, below) / max(0.02, uRadius * uRadius * 0.3)) * (1.0 - smoothstep(0.0, 0.45, gap)) * 0.8;
  float dark = max(shadow, contact);
  // Cáustica: o vidro concentra um pouco de luz dentro da sombra.
  vec2 causticCenter = mix(shadowCenter, uCenter.xz, 0.35);
  vec2 c = p - causticCenter;
  float caustic = exp(-dot(c, c) / max(0.006, uRadius * uRadius * 0.07)) * (1.0 - uDensity * 0.8) * smoothstep(0.04, 0.35, gap) * 0.35;
  // Cor pré-multiplicada: preto que encobre a névoa, com um ponto de luz por cima.
  gl_FragColor = vec4(vec3(caustic), clamp(dark * (1.0 - caustic), 0.0, 1.0)) * uFade;
}
`;

function loadImage(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const image = new Image();
    image.decoding = 'async';
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = src;
  });
}

function drawCover(ctx: CanvasRenderingContext2D, image: HTMLImageElement, x: number, y: number, w: number, h: number) {
  const scale = Math.max(w / image.naturalWidth, h / image.naturalHeight);
  const sw = w / scale;
  const sh = h / scale;
  ctx.drawImage(image, (image.naturalWidth - sw) / 2, (image.naturalHeight - sh) / 2, sw, sh, x, y, w, h);
}

/** Desenha o cartão de um arquivo: miniatura reconhecível e nome. */
function itemCanvas(id: DemoFileId, name: string, images: Record<string, HTMLImageElement | null>): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.width = 256;
  canvas.height = 288;
  const ctx = canvas.getContext('2d')!;
  ctx.clearRect(0, 0, 256, 288);
  if (id === 'pdf') {
    const x = 72;
    const y = 30;
    const w = 112;
    const h = 146;
    ctx.fillStyle = '#e8e8e5';
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(x + w * 0.74, y);
    ctx.lineTo(x + w, y + h * 0.2);
    ctx.lineTo(x + w, y + h);
    ctx.lineTo(x, y + h);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = '#9b9b98';
    for (let row = 0; row < 5; row += 1) {
      ctx.fillRect(x + 16, y + 26 + row * 16, row === 2 ? 54 : 80, 6);
    }
    ctx.fillStyle = '#111';
    ctx.font = '600 18px "Martian Mono Variable", monospace';
    ctx.fillText('PDF', x + 16, y + h - 14);
  } else {
    const image = images[id];
    const x = 24;
    const y = 36;
    const w = 208;
    const h = 139;
    if (image) drawCover(ctx, image, x, y, w, h);
    ctx.strokeStyle = 'rgba(255,255,255,0.7)';
    ctx.lineWidth = 2;
    ctx.strokeRect(x + 1, y + 1, w - 2, h - 2);
    if (id === 'video') {
      ctx.fillStyle = 'rgba(0,0,0,0.35)';
      ctx.fillRect(x, y, w, h);
      ctx.fillStyle = '#fff';
      ctx.beginPath();
      ctx.moveTo(x + w / 2 - 16, y + h / 2 - 22);
      ctx.lineTo(x + w / 2 + 24, y + h / 2);
      ctx.lineTo(x + w / 2 - 16, y + h / 2 + 22);
      ctx.closePath();
      ctx.fill();
    }
  }
  ctx.fillStyle = '#d8d8d5';
  ctx.font = '400 21px "Martian Mono Variable", monospace';
  ctx.textAlign = 'center';
  ctx.fillText(name, 128, 238);
  return canvas;
}

export interface GlOptions {
  stage: HTMLElement;
  panel: HTMLElement;
  items: { id: DemoFileId; name: string }[];
  images: { image: string; video: string };
  onLost: () => void;
}

export class GlRenderer implements DemoRenderer {
  private renderer: WebGLRenderer;
  private scene = new Scene();
  private camera = new PerspectiveCamera(30, 1, 0.1, 50);
  private group = new Group();
  private inner: ShaderMaterial;
  private outer: ShaderMaterial;
  private particles: ShaderMaterial;
  private floor: ShaderMaterial;
  private floorMesh: Mesh;
  private itemMeshes = new Map<DemoFileId, Mesh>();
  private probe = new Vector3();
  private view: DemoView | null = null;
  private raf = 0;
  private last = 0;
  private time = 0;
  private distance = 5.6;
  private yaw = 0;
  private pitch = PITCH;
  private lookY = LOOK_Y;
  private hover = { x: 0, y: 0 };
  /** Orientação escolhida por quem arrasta a esfera, com inércia em `spin` (eixo × rad/s). */
  private orientation = new Quaternion();
  private spin = new Vector3();
  private returning = false;
  private drag: { id: number; x: number; y: number; lastX: number; lastY: number; lastT: number; active: boolean } | null =
    null;
  private axis = new Vector3();
  private right = new Vector3();
  private up = new Vector3();
  private turn = new Quaternion();
  private visible = false;
  private resizeObserver: ResizeObserver;
  private intersection: IntersectionObserver;
  private disposed = false;
  /** Falso até os shaders compilarem; antes disso nada é desenhado. */
  private ready = false;
  readonly canvas: HTMLCanvasElement;

  private constructor(private options: GlOptions, renderer: WebGLRenderer, textures: Map<DemoFileId, CanvasTexture>) {
    this.renderer = renderer;
    this.canvas = renderer.domElement;
    const small = Math.min(window.innerWidth, window.innerHeight) < 700;
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, small ? 1.75 : 2));
    this.renderer.setClearColor(0x000000, 0);

    const shared = {
      uTime: { value: 0 },
      uRadius: { value: 1 },
      uWobble: { value: 0 },
      uCalm: { value: 0 },
      uFreq: { value: 1.4 },
      uFlatten: { value: 0 },
      uPanelHalf: { value: [1, 1] },
      uPanelCenter: { value: [0, 0] },
      uDensity: { value: 0 },
      uApertureCos: { value: 1 },
      uApertureDir: { value: apertureDir },
      uLight: { value: LIGHT },
    };
    const geometry = small ? new SphereGeometry(1, 112, 80) : new SphereGeometry(1, 176, 124);
    this.inner = new ShaderMaterial({
      vertexShader: membraneVertex,
      fragmentShader: membraneFragment,
      uniforms: { ...shared, uSide: { value: 0 } },
      transparent: true,
      depthWrite: false,
      depthTest: false,
      side: BackSide,
    });
    this.outer = new ShaderMaterial({
      vertexShader: membraneVertex,
      fragmentShader: membraneFragment,
      uniforms: { ...shared, uSide: { value: 1 } },
      transparent: true,
      depthWrite: false,
      depthTest: false,
      side: FrontSide,
    });
    const innerMesh = new Mesh(geometry, this.inner);
    innerMesh.renderOrder = 1;
    const outerMesh = new Mesh(geometry, this.outer);
    outerMesh.renderOrder = 4;

    // Partículas distribuídas no volume, mais densas perto do centro.
    const count = small ? 520 : 950;
    const positions = new Float32Array(count * 3);
    const seeds = new Float32Array(count);
    const sizes = new Float32Array(count);
    let seed = 3;
    const random = () => {
      seed = (seed * 16807) % 2147483647;
      return (seed - 1) / 2147483646;
    };
    for (let i = 0; i < count; i += 1) {
      const u = random() * 2 - 1;
      const theta = random() * Math.PI * 2;
      const r = Math.cbrt(random()) * 0.95;
      const s = Math.sqrt(1 - u * u);
      positions[i * 3] = r * s * Math.cos(theta);
      positions[i * 3 + 1] = r * u;
      positions[i * 3 + 2] = r * s * Math.sin(theta);
      seeds[i] = random();
      sizes[i] = 1.2 + random() * random() * 4.2;
    }
    const particleGeometry = new BufferGeometry();
    particleGeometry.setAttribute('position', new BufferAttribute(positions, 3));
    particleGeometry.setAttribute('aSeed', new BufferAttribute(seeds, 1));
    particleGeometry.setAttribute('aSize', new BufferAttribute(sizes, 1));
    this.particles = new ShaderMaterial({
      vertexShader: particleVertex,
      fragmentShader: particleFragment,
      uniforms: {
        uTime: shared.uTime,
        uRadius: shared.uRadius,
        uPressure: { value: 0 },
        uAgitation: { value: 0 },
        uFlatten: shared.uFlatten,
        uPixelRatio: { value: this.renderer.getPixelRatio() },
        uLight: shared.uLight,
      },
      transparent: true,
      depthWrite: false,
      depthTest: false,
      blending: AdditiveBlending,
    });
    const points = new Points(particleGeometry, this.particles);
    points.renderOrder = 2;

    this.floor = new ShaderMaterial({
      vertexShader: floorVertex,
      fragmentShader: floorFragment,
      uniforms: {
        uCenter: { value: new Vector3(0, OPEN_Y, 0) },
        uRadius: { value: 1 },
        uFloorY: { value: FLOOR_Y },
        uDensity: { value: 0 },
        uFade: { value: 1 },
        uLight: shared.uLight,
      },
      transparent: true,
      premultipliedAlpha: true,
      depthWrite: false,
      depthTest: false,
    });
    this.floorMesh = new Mesh(new PlaneGeometry(8, 8), this.floor);
    this.floorMesh.rotation.x = -Math.PI / 2;
    this.floorMesh.position.y = FLOOR_Y;
    this.floorMesh.renderOrder = 0;

    const plane = new PlaneGeometry(0.62, 0.62 * (288 / 256));
    for (const item of options.items) {
      const material = new MeshBasicMaterial({
        map: textures.get(item.id) ?? null,
        transparent: true,
        depthWrite: false,
        depthTest: false,
        opacity: 0,
      });
      const mesh = new Mesh(plane, material);
      mesh.renderOrder = 3;
      this.itemMeshes.set(item.id, mesh);
      this.group.add(mesh);
    }

    this.group.add(innerMesh, points, outerMesh);
    this.group.position.y = OPEN_Y;
    this.scene.add(this.floorMesh, this.group);

    // A área 3D recebe foco para girar a esfera pelo teclado.
    this.canvas.classList.add('stage-gl');
    this.canvas.tabIndex = 0;
    this.canvas.setAttribute('role', 'img');
    this.canvas.setAttribute(
      'aria-label',
      'Esfera em 3D com os arquivos de exemplo. Arraste ou use as setas para girar; Home volta à frente.',
    );
    options.stage.prepend(this.canvas);
    this.canvas.addEventListener('webglcontextlost', this.onLost);
    this.canvas.addEventListener('keydown', this.onKeyDown);

    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(options.stage);
    this.intersection = new IntersectionObserver((entries) => {
      this.visible = entries.some((entry) => entry.isIntersecting);
      this.updateLoop();
    });
    this.intersection.observe(options.stage);
    document.addEventListener('visibilitychange', this.updateLoop);

    const stage = options.stage;
    stage.addEventListener('pointerdown', this.onPointerDown);
    window.addEventListener('pointermove', this.onPointerMove, { passive: true });
    window.addEventListener('pointerup', this.onPointerUp);
    window.addEventListener('pointercancel', this.onPointerUp);
    stage.addEventListener('pointerleave', this.onPointerLeave);
    this.resize();
  }

  static async create(options: GlOptions): Promise<GlRenderer | null> {
    let renderer: WebGLRenderer;
    try {
      renderer = new WebGLRenderer({ antialias: true, alpha: true, powerPreference: 'high-performance' });
    } catch {
      return null;
    }
    renderer.outputColorSpace = SRGBColorSpace;
    try {
      await document.fonts?.load('21px "Martian Mono Variable"');
    } catch {
      // A fonte de sistema serve.
    }
    const [image, video] = await Promise.all([loadImage(options.images.image), loadImage(options.images.video)]);
    const images = { image, video };
    const textures = new Map<DemoFileId, CanvasTexture>();
    for (const item of options.items) {
      const texture = new CanvasTexture(itemCanvas(item.id, item.name, images));
      texture.colorSpace = SRGBColorSpace;
      texture.anisotropy = 4;
      textures.set(item.id, texture);
    }
    const gl = new GlRenderer(options, renderer, textures);
    // Compila os shaders fora da thread principal antes do primeiro quadro, para a página não travar.
    try {
      await renderer.compileAsync(gl.scene, gl.camera);
    } catch {
      // Sem compilação paralela, o primeiro quadro compila como antes.
    }
    if (gl.disposed) return null;
    gl.ready = true;
    gl.renderOnce();
    return gl;
  }

  update(view: DemoView): void {
    this.view = view;
    this.updateLoop();
    if (this.visible && !this.raf) this.renderOnce();
  }

  private onLost = (event: Event) => {
    event.preventDefault();
    this.options.onLost();
  };

  /** Girar só vale com a esfera inteira; aberta como painel, ela fica de frente. */
  private get canTurn(): boolean {
    const phase = this.view?.phase;
    return phase !== 'opening' && phase !== 'open';
  }

  private onPointerDown = (event: PointerEvent) => {
    if (!event.isPrimary || !this.canTurn || (event.target as HTMLElement).closest('[data-panel]')) return;
    const now = performance.now();
    this.drag = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      lastX: event.clientX,
      lastY: event.clientY,
      lastT: now,
      active: false,
    };
  };

  private onPointerMove = (event: PointerEvent) => {
    if (event.pointerType === 'mouse') {
      const rect = this.options.stage.getBoundingClientRect();
      const inside =
        event.clientX >= rect.left && event.clientX <= rect.right && event.clientY >= rect.top && event.clientY <= rect.bottom;
      if (inside) {
        this.hover.x = ((event.clientX - rect.left) / rect.width) * 2 - 1;
        this.hover.y = ((event.clientY - rect.top) / rect.height) * 2 - 1;
      }
    }
    const drag = this.drag;
    if (!drag || event.pointerId !== drag.id) return;
    if (!drag.active && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) > 6) {
      drag.active = true;
      this.returning = false;
      this.options.stage.classList.add('is-turning');
    }
    if (!drag.active) return;
    const now = performance.now();
    const dt = Math.max(8, now - drag.lastT) / 1000;
    const angle = this.rotateBy(event.clientX - drag.lastX, event.clientY - drag.lastY);
    // A velocidade do gesto vira inércia quando o dedo ou o mouse soltam a esfera.
    if (angle > 0) this.spin.lerp(this.axis.clone().multiplyScalar(Math.min(angle / dt, 14)), 0.5);
    drag.lastX = event.clientX;
    drag.lastY = event.clientY;
    drag.lastT = now;
    this.updateLoop();
  };

  private onPointerUp = (event: PointerEvent) => {
    if (!this.drag || event.pointerId !== this.drag.id) return;
    if (this.drag.active) {
      // Um gesto parado antes de soltar não deve continuar girando.
      if (performance.now() - this.drag.lastT > 90) this.spin.set(0, 0, 0);
      this.recordRotation();
    }
    this.drag = null;
    this.options.stage.classList.remove('is-turning');
  };

  private onPointerLeave = () => {
    this.hover.x = 0;
    this.hover.y = 0;
  };

  private onKeyDown = (event: KeyboardEvent) => {
    if (!this.canTurn) return;
    this.right.set(1, 0, 0).applyQuaternion(this.camera.quaternion);
    this.up.set(0, 1, 0).applyQuaternion(this.camera.quaternion);
    const push = 1.4;
    if (event.key === 'ArrowLeft') this.spin.addScaledVector(this.up, -push);
    else if (event.key === 'ArrowRight') this.spin.addScaledVector(this.up, push);
    else if (event.key === 'ArrowUp') this.spin.addScaledVector(this.right, -push);
    else if (event.key === 'ArrowDown') this.spin.addScaledVector(this.right, push);
    else if (event.key === 'Home') this.reset();
    else return;
    event.preventDefault();
    this.returning = event.key === 'Home';
    this.updateLoop();
    window.setTimeout(() => this.recordRotation(), 600);
  };

  /** Gira a esfera em torno dos eixos da tela, como uma trackball. Devolve o ângulo aplicado. */
  private rotateBy(dx: number, dy: number): number {
    const angle = Math.hypot(dx, dy) * ROTATE_PER_PIXEL;
    if (angle < 1e-6) return 0;
    this.right.set(1, 0, 0).applyQuaternion(this.camera.quaternion);
    this.up.set(0, 1, 0).applyQuaternion(this.camera.quaternion);
    this.axis.copy(this.up).multiplyScalar(dx).addScaledVector(this.right, dy).normalize();
    this.turn.setFromAxisAngle(this.axis, angle);
    this.orientation.premultiply(this.turn).normalize();
    return angle;
  }

  /** Ângulo atual em relação à frente, em graus, para leitores de tela e testes. */
  private recordRotation() {
    const degrees = Math.round((this.orientation.angleTo(IDENTITY) * 180) / Math.PI);
    this.options.stage.dataset.rotation = String(degrees);
  }

  /** Volta a esfera de frente, sem saltos. Chamado por Reiniciar e pela tecla Home. */
  reset(): void {
    this.spin.set(0, 0, 0);
    this.returning = true;
    this.updateLoop();
  }

  private resize() {
    const { stage } = this.options;
    const width = Math.max(1, stage.clientWidth);
    const height = Math.max(1, stage.clientHeight);
    this.renderer.setSize(width, height, false);
    this.camera.aspect = width / height;
    // A esfera ocupa cerca de 60% do menor lado do palco, com espaço para o chão e a sombra.
    const fit = 2 / 0.6 / (2 * Math.tan((this.camera.fov * Math.PI) / 360));
    this.distance = this.camera.aspect < 1 ? fit / this.camera.aspect : fit;
    this.camera.updateProjectionMatrix();
    this.renderOnce();
  }

  private updateLoop = () => {
    const paused = this.view?.phase === 'open' && this.view.flatten >= 1;
    const run = this.visible && !document.hidden && !paused && !this.disposed;
    if (run && !this.raf) {
      this.last = performance.now();
      this.raf = requestAnimationFrame(this.frame);
    } else if (!run && this.raf) {
      cancelAnimationFrame(this.raf);
      this.raf = 0;
    }
  };

  private frame = (now: number) => {
    this.raf = 0;
    if (!this.ready) {
      this.updateLoop();
      return;
    }
    const dt = Math.min(0.05, (now - this.last) / 1000);
    this.last = now;
    this.time += dt;
    this.step(dt);
    this.draw();
    this.updateLoop();
  };

  private renderOnce() {
    if (!this.ready) return;
    this.step(0);
    this.draw();
  }

  /** Desenha um quadro fora do laço. Usado pelo gancho de teste do servidor de desenvolvimento. */
  forceFrame(dt: number): void {
    this.time += dt;
    this.step(dt);
    this.draw();
  }

  private step(dt: number) {
    const view = this.view;
    const flatten = view?.flatten ?? 0;

    // Inércia depois de soltar, sempre desacelerando.
    if (!this.drag?.active && dt > 0) {
      const speed = this.spin.length();
      if (speed > 1e-4) {
        this.axis.copy(this.spin).divideScalar(speed);
        this.turn.setFromAxisAngle(this.axis, speed * dt);
        this.orientation.premultiply(this.turn).normalize();
        this.spin.multiplyScalar(Math.exp(-dt * 3.2));
      } else this.spin.set(0, 0, 0);
    }
    if (this.returning && dt > 0) {
      this.orientation.slerp(IDENTITY, 1 - Math.exp(-dt * 5));
      if (this.orientation.angleTo(IDENTITY) < 0.002) {
        this.orientation.identity();
        this.returning = false;
        this.recordRotation();
      }
    }
    // Para virar painel, a esfera volta de frente antes da metade da transição.
    this.group.quaternion.slerpQuaternions(this.orientation, IDENTITY, smoothstep(0, 0.5, flatten));
    if (flatten > 0.5) {
      this.orientation.identity();
      this.spin.set(0, 0, 0);
    }

    const ease = dt ? 1 - Math.exp(-dt * 7) : 1;
    const keep = 1 - flatten;
    this.yaw += (this.hover.x * 0.07 * keep - this.yaw) * ease;
    this.pitch += ((PITCH - this.hover.y * 0.05) * keep - this.pitch) * ease;
    this.lookY += (LOOK_Y * keep - this.lookY) * ease;
    const d = this.distance;
    this.camera.position.set(
      d * Math.sin(this.yaw) * Math.cos(this.pitch),
      this.lookY + d * Math.sin(this.pitch),
      d * Math.cos(this.yaw) * Math.cos(this.pitch),
    );
    this.camera.lookAt(0, this.lookY, 0);
  }

  private draw() {
    const view = this.view;
    if (!view) return;
    const p = view.pressure;
    const radius = radiusScale(p, view.settle);
    // A membrana aberta flutua; o arquivo denso desce e assenta perto do chão, com um quique leve.
    const sink = easeInOut(smoothstep(0.3, 1, p));
    const restY = FLOOR_Y + radius + 0.06;
    this.group.position.y = OPEN_Y + (restY - OPEN_Y) * sink + Math.max(0, view.settle) * 1.2;
    const u = this.outer.uniforms;
    u.uTime.value = this.time;
    u.uRadius.value = radius;
    u.uWobble.value = wobble(p) + view.agitation * 0.35;
    u.uCalm.value = smoothstep(0.85, 1, p);
    u.uFreq.value = 1.4 + 1.6 * p;
    u.uDensity.value = density(p);
    u.uApertureCos.value = Math.cos(0.5 * aperture(p));
    u.uFlatten.value = view.flatten;
    if (view.flatten > 0) this.mapPanel();
    this.particles.uniforms.uPressure.value = p;
    this.particles.uniforms.uAgitation.value = view.agitation;

    const floor = this.floor.uniforms;
    (floor.uCenter.value as Vector3).copy(this.group.position);
    floor.uRadius.value = radius;
    floor.uDensity.value = density(p);
    floor.uFade.value = 1 - view.flatten;

    // Os cartões dos arquivos giram com a esfera, mas continuam virados para quem olha.
    this.turn.copy(this.group.quaternion).invert().multiply(this.camera.quaternion);
    for (const [id, mesh] of this.itemMeshes) {
      const pose = itemPose(id, view.presence[id], p, this.time);
      mesh.position.set(pose.x, pose.y, pose.z);
      mesh.scale.setScalar(pose.scale);
      mesh.quaternion.copy(this.turn);
      (mesh.material as MeshBasicMaterial).opacity = pose.opacity * (1 - view.flatten);
      mesh.visible = pose.opacity > 0.001;
    }
    this.renderer.render(this.scene, this.camera);
    this.updateAnchor(radius);
  }

  /** Informa ao fundo onde a esfera e o chão abaixo dela aparecem no palco. */
  private updateAnchor(radius: number) {
    const v = this.probe;
    const { x, y, z } = this.group.position;
    v.set(x, FLOOR_Y, z).project(this.camera);
    anchor.floorX = (v.x + 1) / 2;
    anchor.floorY = (1 - v.y) / 2;
    v.set(x, y, z).project(this.camera);
    anchor.orbY = (1 - v.y) / 2;
    const top = (1 - v.y) / 2;
    v.set(x, y + radius, z).project(this.camera);
    anchor.orbR = Math.abs(top - (1 - v.y) / 2);
    // Inclinação aparente: um passo para a frente no chão contra um passo para o lado.
    v.set(x, FLOOR_Y, z + 0.5).project(this.camera);
    const front = (1 - v.y) / 2 - anchor.floorY;
    const side = 0.5 / (2 * this.distance * Math.tan((this.camera.fov * Math.PI) / 360));
    anchor.tilt = Math.min(0.6, Math.max(0.1, front / side));
  }

  /** Converte o retângulo do painel em coordenadas do grupo da esfera. */
  private mapPanel() {
    const { stage, panel } = this.options;
    const stageRect = stage.getBoundingClientRect();
    const panelRect = panel.getBoundingClientRect();
    const height = 2 * this.distance * Math.tan((this.camera.fov * Math.PI) / 360);
    const scale = height / Math.max(1, stageRect.height);
    const cx = panelRect.left + panelRect.width / 2 - (stageRect.left + stageRect.width / 2);
    const cy = panelRect.top + panelRect.height / 2 - (stageRect.top + stageRect.height / 2);
    const u = this.outer.uniforms;
    u.uPanelHalf.value = [(panelRect.width / 2) * scale, (panelRect.height / 2) * scale];
    u.uPanelCenter.value = [cx * scale, -cy * scale - this.group.position.y];
  }

  destroy(): void {
    this.disposed = true;
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.resizeObserver.disconnect();
    this.intersection.disconnect();
    document.removeEventListener('visibilitychange', this.updateLoop);
    const stage = this.options.stage;
    stage.removeEventListener('pointerdown', this.onPointerDown);
    stage.removeEventListener('pointerleave', this.onPointerLeave);
    window.removeEventListener('pointermove', this.onPointerMove);
    window.removeEventListener('pointerup', this.onPointerUp);
    window.removeEventListener('pointercancel', this.onPointerUp);
    this.canvas.removeEventListener('webglcontextlost', this.onLost);
    this.canvas.removeEventListener('keydown', this.onKeyDown);
    this.options.stage.classList.remove('is-turning');
    this.scene.traverse((object) => {
      const mesh = object as Mesh;
      mesh.geometry?.dispose();
      const material = mesh.material as MeshBasicMaterial | ShaderMaterial | undefined;
      if (material && 'map' in material) material.map?.dispose();
      material?.dispose();
    });
    this.renderer.dispose();
    this.canvas.remove();
  }
}
