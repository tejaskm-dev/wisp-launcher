// The Skins page's stage: "Lantern Shrine", a floating island at night built block by block in
// Minecraft's style (the build itself is in shrine.ts, the block engine in blocks.ts). Around it:
// a night sky with square stars and a pixel moon, will-o'-wisps drifting, a sea of clouds below,
// cherry petals falling, and the little Wisp, who lives here and plays with the player.
// Free roam swaps it all for a lit void, so every side of a skin can be seen up close.

import {
  AdditiveBlending,
  BackSide,
  BoxGeometry,
  BufferAttribute,
  BufferGeometry,
  Color,
  DirectionalLight,
  DoubleSide,
  Fog,
  FrontSide,
  Group,
  HemisphereLight,
  InstancedMesh,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  PlaneGeometry,
  PointLight,
  Points,
  RingGeometry,
  ShaderMaterial,
  SphereGeometry,
  type Sprite,
  type SpriteMaterial,
  type Material,
  type Texture,
} from "three";
import type { SkinViewer } from "skinview3d";
import { meshBuild, type Layer, type Lighting } from "./blocks";
import { makeBlockTextures } from "./blockTextures";
import { WispGhost, type Playmate } from "./ghost";
import { ParticleSystem } from "./particles";
import { TURN, buildIslet, buildShrine } from "./shrine";
import { BLOCK, GROUND, at, blobShadow, halo, paint, seeded } from "./voxel";

export { BLOCK, GROUND };
export type StageMode = "scene" | "void";

// ── Noise, for shapes that look grown rather than drawn ──

function hash(x: number, y: number, z: number, seed: number) {
  const s = Math.sin(x * 127.1 + y * 311.7 + z * 74.7 + seed * 19.19) * 43758.5453;
  return s - Math.floor(s);
}

/** Smooth value noise in 3D, about 0 to 1. */
function noise(x: number, y: number, z: number, seed = 1): number {
  const xi = Math.floor(x);
  const yi = Math.floor(y);
  const zi = Math.floor(z);
  const fx = x - xi;
  const fy = y - yi;
  const fz = z - zi;
  const u = fx * fx * (3 - 2 * fx);
  const v = fy * fy * (3 - 2 * fy);
  const w = fz * fz * (3 - 2 * fz);
  const corner = (dx: number, dy: number, dz: number) => hash(xi + dx, yi + dy, zi + dz, seed);
  const lerp = (a: number, b: number, k: number) => a + (b - a) * k;
  return lerp(
    lerp(lerp(corner(0, 0, 0), corner(1, 0, 0), u), lerp(corner(0, 1, 0), corner(1, 1, 0), u), v),
    lerp(lerp(corner(0, 0, 1), corner(1, 0, 1), u), lerp(corner(0, 1, 1), corner(1, 1, 1), u), v),
    w,
  );
}

/** How strongly the moon glows at night (the glow fades out with the island). */
const MOON_GLOW = 0.5;

/** Moonlight, lantern light and the dark between, baked into the build. */
const LIGHT: Lighting = {
  sky: [0.44, 0.48, 0.7],
  warm: [1.6, 0.96, 0.5],
  ambient: [0.05, 0.05, 0.085],
};

const SKY_VERTEX = /* glsl */ `varying vec3 vDir; void main() { vDir = normalize(position); gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`;

/** The scene around the player. */
export class StageScene {
  readonly root = new Group();
  private readonly island = new Group();
  /** The build itself, turned so the first view sees it three-quarters on. */
  private readonly turned = new Group();
  private readonly sky = new Group();
  private readonly materials: Material[] = [];
  private readonly textures: Texture[] = [];
  private readonly skyMaterial: ShaderMaterial;
  private readonly starMaterial: ShaderMaterial;
  private readonly moonMaterial: MeshBasicMaterial;
  private readonly floorMaterial: ShaderMaterial;
  private readonly waterFlow: Texture;
  private readonly water: Texture;
  private readonly wisps: { mesh: Mesh; seed: number; radius: number; height: number; speed: number }[] = [];
  private readonly clouds: InstancedMesh;
  private readonly leaves = new ParticleSystem("leaves");
  private readonly motes = new ParticleSystem("motes", 2);
  private readonly lights: { light: DirectionalLight | PointLight | HemisphereLight; scene: number; void: number }[] = [];
  private readonly fog: Fog;
  private readonly floor: Mesh;
  private readonly moonGlow: Sprite;
  private readonly playerShadow = blobShadow(26);
  private readonly ghostShadow = blobShadow(18);
  readonly ghost = new WispGhost();
  private mode: StageMode = "scene";
  /** 0 on the island, 1 in the void; eases between. */
  private amount = 0;
  private time = 0;
  /** A light the effects (aura, dance) colour and move; always in the scene so shaders never rebuild. */
  readonly effectLight = new PointLight("#ff6a3d", 0, 160, 2);

  constructor(private readonly viewer: SkinViewer) {
    const t = makeBlockTextures();
    this.textures.push(...Object.values(t));
    this.waterFlow = t.waterFlow;
    this.water = t.water;
    const keep = <T extends Material>(material: T) => {
      this.materials.push(material);
      return material;
    };
    // Every block material is unlit: the build's light is baked into its vertex colours, the way
    // the game lights its world, so only the player and the ghost take the scene's lights.
    const made = new Map<string, Material>();
    const material = (layer: Layer, texture: string) => {
      const key = `${layer}|${texture}`;
      let found = made.get(key);
      if (found) return found;
      const map = t[texture];
      if (layer === "glow") found = new MeshBasicMaterial({ map });
      else if (layer === "water") found = new MeshBasicMaterial({ map, vertexColors: true, transparent: true, opacity: 0.84, depthWrite: false });
      else found = new MeshBasicMaterial({ map, vertexColors: true, alphaTest: layer === "solid" ? 0 : 0.5, side: layer === "plant" ? DoubleSide : FrontSide });
      made.set(key, keep(found));
      return found;
    };

    // ── The shrine, and three islets far off ──
    const { build, glows } = buildShrine();
    this.turned.rotation.y = TURN;
    this.island.add(this.turned);
    meshBuild(build, this.turned, material, LIGHT);
    meshBuild(buildIslet(-36, 3, -44, 4, 51, "torii"), this.turned, material, LIGHT);
    meshBuild(buildIslet(40, -3, -54, 5, 52, "tree"), this.turned, material, LIGHT);
    meshBuild(buildIslet(27, 7, -32, 3, 53, "tree"), this.turned, material, LIGHT);

    // Soft light round everything that glows, in place of bloom.
    for (const glow of glows) {
      const [x, y, z] = at(glow.x, glow.y, glow.z);
      this.turned.add(this.glow(glow.color, glow.size, 0.42, x, y, z));
    }
    // The front lanterns light the player a little, warm from either side.
    for (const side of [-1, 1]) {
      const warm = new PointLight("#ffb070", 0, 200, 2);
      const [lx, ly, lz] = at(side * 7, 3, -1);
      warm.position.set(lx, ly, lz + 8);
      this.turned.add(warm);
      this.lights.push({ light: warm, scene: 900, void: 0 });
    }

    // ── Will-o'-wisps drifting over the island ──
    const wispGlow = keep(new MeshBasicMaterial({ color: new Color("#fffaf0"), fog: false }));
    const emberGlow = keep(new MeshBasicMaterial({ color: new Color("#ff9a7a"), fog: false }));
    const wispShape = new BoxGeometry(3, 3, 3);
    const drift = seeded(77);
    for (let index = 0; index < 11; index += 1) {
      const ember = index % 4 === 3;
      const mesh = new Mesh(wispShape, ember ? emberGlow : wispGlow);
      mesh.add(this.glow(ember ? "#ff7a5c" : "#fff2dc", 30, 0.6));
      this.wisps.push({ mesh, seed: drift() * 100, radius: 70 + drift() * 150, height: 30 + drift() * 110, speed: 0.06 + drift() * 0.1 });
      this.island.add(mesh);
    }

    this.root.add(this.island);

    // ── The sky: night over the hollow, square stars, a pixel moon ──
    this.skyMaterial = new ShaderMaterial({
      uniforms: { fade: { value: 1 } },
      vertexShader: SKY_VERTEX,
      fragmentShader: /* glsl */ `
        uniform float fade;
        varying vec3 vDir;
        void main() {
          float h = vDir.y;
          vec3 zenith = vec3(0.03, 0.035, 0.09);
          vec3 high = vec3(0.07, 0.07, 0.17);
          vec3 horizon = vec3(0.2, 0.12, 0.22);
          vec3 ember = vec3(0.32, 0.12, 0.14);
          vec3 below = vec3(0.05, 0.04, 0.08);
          vec3 color = h > 0.0 ? mix(mix(horizon, high, smoothstep(0.0, 0.25, h)), zenith, smoothstep(0.25, 0.9, h)) : mix(horizon, below, smoothstep(0.0, 0.35, -h));
          color = mix(color, ember, (1.0 - smoothstep(0.0, 0.08, abs(h))) * 0.5);
          vec3 voidColor = vec3(0.047, 0.043, 0.04);
          gl_FragColor = vec4(mix(voidColor, color, fade), 1.0);
        }`,
      side: BackSide,
      depthWrite: false,
      fog: false,
    });
    const dome = new Mesh(new SphereGeometry(1900, 32, 16), this.skyMaterial);
    dome.renderOrder = -10;
    this.root.add(dome);

    const stars = 1100;
    const random = seeded(5);
    const positions = new Float32Array(stars * 3);
    const sizes = new Float32Array(stars);
    const seeds = new Float32Array(stars);
    for (let index = 0; index < stars; index += 1) {
      const theta = random() * Math.PI * 2;
      const y = 0.06 + random() * 0.94;
      const ring = Math.sqrt(1 - y * y);
      positions.set([Math.cos(theta) * ring * 1750, y * 1750, Math.sin(theta) * ring * 1750], index * 3);
      sizes[index] = 1 + random() * random() * 3;
      seeds[index] = random() * 100;
    }
    const starGeometry = new BufferGeometry();
    starGeometry.setAttribute("position", new BufferAttribute(positions, 3));
    starGeometry.setAttribute("size", new BufferAttribute(sizes, 1));
    starGeometry.setAttribute("seed", new BufferAttribute(seeds, 1));
    this.starMaterial = new ShaderMaterial({
      uniforms: { time: { value: 0 }, fade: { value: 1 }, ratio: { value: 1 } },
      vertexShader: /* glsl */ `
        attribute float size;
        attribute float seed;
        uniform float time;
        uniform float ratio;
        varying float vTwinkle;
        void main() {
          vTwinkle = 0.6 + 0.4 * sin(time * (1.0 + fract(seed) * 2.0) + seed);
          gl_PointSize = size * ratio;
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }`,
      fragmentShader: /* glsl */ `
        uniform float fade;
        varying float vTwinkle;
        void main() {
          vec2 q = abs(gl_PointCoord - 0.5);
          float a = step(max(q.x, q.y), 0.42) * vTwinkle * fade;
          gl_FragColor = vec4(vec3(1.0, 0.97, 0.9) * a, a);
        }`,
      transparent: true,
      depthWrite: false,
      blending: AdditiveBlending,
      fog: false,
    });
    const starPoints = new Points(starGeometry, this.starMaterial);
    starPoints.renderOrder = -9;
    this.sky.add(starPoints);

    const moonTexture = paint(71, (p) =>
      p.each((x, y) => {
        const d = Math.hypot(x - 7.5, y - 7.5);
        if (d > 7.2) return p.clear(x, y);
        const crater = Math.hypot(x - 5, y - 6) < 1.6 || Math.hypot(x - 10, y - 9.5) < 1.3 || Math.hypot(x - 8, y - 3) < 0.9;
        p.px(x, y, crater ? "#d9cfbd" : d > 6.3 ? "#e8dfcf" : p.pick(["#f7f1e4", "#fbf7ee", "#f1eadc"]));
      }),
    );
    this.textures.push(moonTexture);
    this.moonMaterial = keep(new MeshBasicMaterial({ map: moonTexture, transparent: true, fog: false, depthWrite: false }));
    const moon = new Mesh(new PlaneGeometry(190, 190), this.moonMaterial);
    moon.position.set(217, 568, -1500);
    moon.lookAt(0, 0, 0);
    moon.renderOrder = -8;
    // The moon's glow, standing in for the bloom it used to get; most of it is behind the disc.
    this.moonGlow = this.glow("#e8e4ff", 640, MOON_GLOW, 217, 568, -1510);
    this.moonGlow.renderOrder = -8.5;
    this.sky.add(this.moonGlow, moon);
    this.root.add(this.sky);

    // ── A sea of clouds below, drifting ──
    const cloudMaterial = keep(new MeshLambertMaterial({ map: t.cloud, color: new Color("#b9b4d6") }));
    const cells: [number, number][] = [];
    for (let x = -36; x <= 36; x += 1) for (let z = -36; z <= 24; z += 1) if (noise(x * 0.18, 9, z * 0.18, 61) > 0.52) cells.push([x, z]);
    this.clouds = new InstancedMesh(new BoxGeometry(48, 14, 48), cloudMaterial, cells.length);
    const matrix = new Matrix4();
    cells.forEach(([x, z], index) => this.clouds.setMatrixAt(index, matrix.makeTranslation(x * 48, -300, z * 48)));
    this.island.add(this.clouds);

    // ── Free roam's floor: a faint ring at the feet, seen through from below ──
    this.floorMaterial = new ShaderMaterial({
      uniforms: { fade: { value: 0 } },
      vertexShader: /* glsl */ `varying vec2 vUv; void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
      fragmentShader: /* glsl */ `
        uniform float fade;
        varying vec2 vUv;
        void main() {
          vec2 q = vUv - 0.5;
          float d = length(q) * 2.0;
          float rings = smoothstep(0.035, 0.0, abs(fract(d * 4.0) - 0.5) - 0.46);
          float a = rings * (1.0 - smoothstep(0.55, 1.0, d)) * 0.22 * fade;
          gl_FragColor = vec4(vec3(0.96, 0.93, 0.89) * a, a);
        }`,
      transparent: true,
      depthWrite: false,
      side: DoubleSide,
      blending: AdditiveBlending,
      fog: false,
    });
    // Hidden on the island, so its shader is only compiled the first time free roam opens.
    this.floor = new Mesh(new RingGeometry(0.01, 60, 64, 1), this.floorMaterial);
    this.floor.rotation.x = -Math.PI / 2;
    this.floor.position.y = GROUND - 0.05;
    this.floor.visible = false;
    this.root.add(this.floor);

    // ── Light: moonlight, a night sky fill, studio lights for the void. No shadow maps: like the
    // game, mobs get a soft spot on the ground instead (blobShadow), and corners get shading. ──
    const moonlight = new DirectionalLight("#c4d0ff", 0);
    moonlight.position.set(-160, 280, 200);
    moonlight.target.position.set(0, GROUND, -80);
    this.root.add(moonlight, moonlight.target);
    this.lights.push({ light: moonlight, scene: 1.5, void: 0 });
    const night = new HemisphereLight("#7380c8", "#2c2430", 0);
    this.root.add(night);
    this.lights.push({ light: night, scene: 1.2, void: 0 });
    // Lantern glow from the front, so a skin reads in its own colours at night.
    const lanternFill = new DirectionalLight("#ffd2a6", 0);
    lanternFill.position.set(70, 60, 200);
    this.root.add(lanternFill);
    this.lights.push({ light: lanternFill, scene: 0.5, void: 0 });
    const studio: [string, [number, number, number], number][] = [
      ["#fff4e6", [90, 120, 140], 1.6],
      ["#d6e4ff", [-140, 40, 90], 0.8],
      ["#ffffff", [0, 120, -160], 1.0],
      // From below, so the soles and undersides show.
      ["#fff0e0", [0, -200, 40], 0.6],
    ];
    for (const [color, [x, y, z], strength] of studio) {
      const light = new DirectionalLight(color, 0);
      light.position.set(x, y, z);
      this.root.add(light);
      this.lights.push({ light, scene: 0, void: strength });
    }
    this.root.add(this.effectLight);

    this.root.add(this.ghost.object, this.playerShadow, this.ghostShadow);
    keep(this.playerShadow.material as Material);
    keep(this.ghostShadow.material as Material);
    this.leaves.attach(this.turned);
    this.motes.attach(this.island);

    this.fog = new Fog("#241a33", 500, 2100);
    viewer.scene.fog = this.fog;
    viewer.scene.add(this.root);
    // The light riding with the camera keeps the skin readable at any distance.
    viewer.cameraLight.decay = 0;
    this.applyMode(0);
  }

  /** The island, or free roam's void. The change eases in over `update`. */
  setMode(mode: StageMode) {
    this.mode = mode;
  }

  /** In free roam's void (or on the way there): nothing to bump into. */
  get roaming(): boolean {
    return this.mode === "void" || this.amount > 0;
  }

  /** Moves everything alive on, and eases between the island and the void. */
  update(dt: number, pixelsPerUnit: number, playmate: Omit<Playmate, "roaming">) {
    this.time += dt;
    const t = this.time;
    const target = this.mode === "void" ? 1 : 0;
    if (this.amount !== target) {
      const step = dt / 0.7;
      this.amount = target > this.amount ? Math.min(target, this.amount + step) : Math.max(target, this.amount - step);
      this.applyMode(this.amount);
    }
    this.starMaterial.uniforms.time.value = t;
    this.starMaterial.uniforms.ratio.value = this.viewer.renderer.getPixelRatio();

    // The waterfall pours, the pond ripples, the wisps drift in loose loops, the clouds slide by.
    this.waterFlow.offset.y = (t * 1.6) % 1;
    this.water.offset.set((t * 0.03) % 1, (t * 0.02) % 1);
    for (const wisp of this.wisps) {
      const a = t * wisp.speed + wisp.seed;
      // Loops round the shrine and the trees, never through where the player stands.
      wisp.mesh.position.set(Math.sin(a) * wisp.radius, wisp.height + Math.sin(a * 2.3 + wisp.seed) * 12, -300 + Math.cos(a * 0.8) * wisp.radius * 0.6);
      wisp.mesh.rotation.set(t * 0.7 + wisp.seed, t * 0.9, 0);
    }
    this.clouds.position.x = ((t * 3) % 48) - 24;

    this.leaves.emitting = this.amount < 0.5;
    this.motes.emitting = this.amount < 0.5;
    for (const system of [this.leaves, this.motes]) {
      system.setScale(pixelsPerUnit);
      system.update(dt);
    }
    this.ghost.update(dt, { ...playmate, roaming: this.mode === "void" });

    // Spots on the ground under the player and the ghost, smaller and fainter the higher they are.
    const head = playmate.head;
    const playerLift = Math.max(0, head.y - 12);
    this.playerShadow.position.set(head.x, GROUND + 0.05, head.z);
    this.playerShadow.scale.setScalar(Math.max(0.55, 1 - playerLift / 40));
    (this.playerShadow.material as MeshBasicMaterial).opacity = Math.max(0, 1 - playerLift / 22);
    const ghost = this.ghost.object.position;
    const ghostLift = Math.max(0, ghost.y - GROUND);
    this.ghostShadow.position.set(ghost.x, GROUND + 0.05, ghost.z);
    this.ghostShadow.scale.setScalar(Math.max(0.6, 1.25 - ghostLift / 80));
    (this.ghostShadow.material as MeshBasicMaterial).opacity = Math.max(0, 0.85 - ghostLift / 70);
  }

  /** A soft glow sprite (in place of bloom), kept for disposal; positioned if given. */
  private glow(color: string, size: number, strength: number, x = 0, y = 0, z = 0) {
    const sprite = halo(color, size, strength);
    sprite.position.set(x, y, z);
    this.materials.push(sprite.material);
    return sprite;
  }

  private applyMode(amount: number) {
    const k = amount * amount * (3 - 2 * amount);
    // The island drops away into the dark; the sky fades to the void.
    this.island.position.y = -520 * k * k;
    this.island.visible = k < 0.999;
    this.sky.visible = k < 0.999;
    this.skyMaterial.uniforms.fade.value = 1 - k;
    this.starMaterial.uniforms.fade.value = 1 - k;
    this.moonMaterial.opacity = 1 - k;
    (this.moonGlow.material as SpriteMaterial).opacity = MOON_GLOW * (1 - k);
    this.floorMaterial.uniforms.fade.value = k;
    this.floor.visible = k > 0.001;
    this.fog.near = 500 + k * 1e5;
    this.fog.far = 2100 + k * 1e5;
    for (const { light, scene, void: inVoid } of this.lights) light.intensity = scene + (inVoid - scene) * k;
    // At night the moon does the lighting; the camera's own light (it reaches everything) stays
    // faint so it doesn't flatten the island, and comes up in the void.
    this.viewer.globalLight.intensity = 0.35 + 0.75 * k;
    this.viewer.cameraLight.intensity = 0.3 + 0.4 * k;
  }

  dispose() {
    this.root.removeFromParent();
    this.viewer.scene.fog = null;
    this.ghost.dispose();
    this.leaves.dispose();
    this.motes.dispose();
    const geometries = new Set<BufferGeometry>();
    this.root.traverse((child) => {
      if (child instanceof Mesh || child instanceof Points) geometries.add(child.geometry);
    });
    for (const geometry of geometries) geometry.dispose();
    for (const material of this.materials) material.dispose();
    for (const texture of this.textures) texture.dispose();
    this.skyMaterial.dispose();
    this.starMaterial.dispose();
    this.floorMaterial.dispose();
    this.effectLight.dispose();
    for (const { light } of this.lights) light.dispose();
  }
}
