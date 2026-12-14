// Renders one still picture of a player: path traced on the GPU a sample at a time, then read back
// and the GPU context let go, so nothing stays behind once the picture is made.

import { MAX_LIGHTS, PARTS, RESOLVE, TRACE, VERTEX } from "./shader";
import { heldTransform, identity, invertRigid, multiply, parts, posed, translation, type Item, type Pose, type SkinModel } from "./rig";
import { buildShells } from "./voxels";

type Vec3 = [number, number, number];

export interface Light {
  /** Toward the light. */
  dir: Vec3;
  /** Linear colour times strength. */
  color: Vec3;
  /** The light's angular radius, in degrees: bigger is softer shadows. */
  spread: number;
}

export interface Lighting {
  skyTop: Vec3;
  skyHorizon: Vec3;
  skyBottom: Vec3;
  lights: Light[];
  /** What the table and ground reflect onto the player (linear). */
  surface: Vec3;
  exposure: number;
}

export interface Camera {
  eye: Vec3;
  target: Vec3;
  /** Vertical field of view, degrees. */
  fov: number;
  /** Turns the picture about the view direction, degrees, clockwise. */
  roll?: number;
  /**
   * Moves the picture across the view without turning the camera (a lens shift), so a close, wide
   * shot can be cropped to what matters without changing its perspective: in units of the view
   * direction, right and up.
   */
  shift?: [number, number];
  /** Lens radius and focus distance, in skin pixels, for a soft background. */
  aperture?: number;
  focus?: number;
}

export interface Scene {
  skin: ImageData;
  model: SkinModel;
  pose: Pose;
  /** What the pose holds, when it holds something (`pose.held` says where). */
  item?: Item;
  camera: Camera;
  lighting: Lighting;
  /** Something on the page the player is behind: left see-through, with the player's shadow on its top. */
  table?: { min: Vec3; max: Vec3 };
  ground?: boolean;
  /** How strongly shadows show on the table and ground, 0 to 1. */
  catcher?: number;
  /** Straight RGBA, 0 to 1; transparent when left out. */
  background?: [number, number, number, number];
}

export interface RenderOptions {
  width: number;
  height: number;
  samples: number;
  /** Spread the work over frames so the page keeps moving (the default). */
  chunked?: boolean;
  signal?: AbortSignal;
}

function compile(gl: WebGL2RenderingContext, vertex: string, fragment: string): WebGLProgram {
  const program = gl.createProgram() as WebGLProgram;
  for (const [type, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(type) as WebGLShader;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(`skin render shader: ${gl.getShaderInfoLog(shader)}`);
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.bindAttribLocation(program, 0, "corner");
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(`skin render program: ${gl.getProgramInfoLog(program)}`);
  return program;
}

const normalize = (v: Vec3): Vec3 => {
  const length = Math.hypot(...v) || 1;
  return [v[0] / length, v[1] / length, v[2] / length];
};
const cross = (a: Vec3, b: Vec3): Vec3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

function cameraBasis(camera: Camera) {
  const forward = normalize([camera.target[0] - camera.eye[0], camera.target[1] - camera.eye[1], camera.target[2] - camera.eye[2]]);
  let right = normalize(cross(forward, [0, 1, 0]));
  let up = cross(right, forward);
  const roll = ((camera.roll ?? 0) * Math.PI) / 180;
  if (roll) {
    const c = Math.cos(roll);
    const s = Math.sin(roll);
    const r: Vec3 = [right[0] * c - up[0] * s, right[1] * c - up[1] * s, right[2] * c - up[2] * s];
    up = [right[0] * s + up[0] * c, right[1] * s + up[1] * c, right[2] * s + up[2] * c];
    right = r;
  }
  return { forward, right, up };
}

const nextFrame = () =>
  new Promise<void>((resolve) => {
    // A hidden window gets no frames; carry on slowly rather than stopping.
    const timer = setTimeout(resolve, 100);
    requestAnimationFrame(() => {
      clearTimeout(timer);
      resolve();
    });
  });

/** Renders the scene and returns the picture as a PNG. */
export async function renderStill(scene: Scene, options: RenderOptions): Promise<Blob> {
  const { width, height, samples } = options;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const gl = canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: false, antialias: false, depth: false, preserveDrawingBuffer: true }) as WebGL2RenderingContext | null;
  if (!gl) throw new Error("skin render: no WebGL2");
  if (!gl.getExtension("EXT_color_buffer_float")) throw new Error("skin render: no float targets");

  const made: { textures: WebGLTexture[]; framebuffers: WebGLFramebuffer[]; programs: WebGLProgram[]; buffers: WebGLBuffer[] } = { textures: [], framebuffers: [], programs: [], buffers: [] };
  try {
    const trace = compile(gl, VERTEX, TRACE);
    const resolve = compile(gl, VERTEX, RESOLVE);
    made.programs.push(trace, resolve);

    const quad = gl.createBuffer() as WebGLBuffer;
    made.buffers.push(quad);
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

    const texture = () => {
      const t = gl.createTexture() as WebGLTexture;
      made.textures.push(t);
      return t;
    };
    const nearest = (target: number) => {
      gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.texParameteri(target, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(target, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    };

    // The skin (unit 0) and the outer layer's blocks (unit 1).
    const skin = texture();
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, skin);
    nearest(gl.TEXTURE_2D);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 64, 64, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(scene.skin.data.buffer, scene.skin.data.byteOffset, scene.skin.data.byteLength));

    const held = scene.item ? heldTransform(scene.pose, scene.model, scene.item) : null;
    const item = held ? scene.item : undefined;
    const atlas = buildShells(scene.skin, scene.model, item);
    const shells = texture();
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_3D, shells);
    nearest(gl.TEXTURE_3D);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_WRAP_R, gl.CLAMP_TO_EDGE);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGBA8, ...atlas.size, 0, gl.RGBA, gl.UNSIGNED_BYTE, atlas.data);

    // Two running totals, read from one while writing the other (unit 2).
    const totals = [texture(), texture()];
    const targets = totals.map((t) => {
      gl.bindTexture(gl.TEXTURE_2D, t);
      nearest(gl.TEXTURE_2D);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, width, height, 0, gl.RGBA, gl.FLOAT, null);
      const framebuffer = gl.createFramebuffer() as WebGLFramebuffer;
      made.framebuffers.push(framebuffer);
      gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      return framebuffer;
    });

    // The scene's numbers.
    gl.useProgram(trace);
    const at = (name: string) => gl.getUniformLocation(trace, name);
    gl.uniform1i(at("skin"), 0);
    gl.uniform1i(at("shells"), 1);
    gl.uniform1i(at("previous"), 2);

    const list = parts(scene.model);
    const transforms = posed(scene.pose, scene.model);
    const toPart = new Float32Array(16 * PARTS);
    const sizes = new Float32Array(3 * PARTS);
    const uvs = new Float32Array(2 * PARTS);
    const offsets = new Float32Array(3 * PARTS);
    const limbs = new Float32Array(2 * PARTS);
    list.forEach((part, i) => {
      // World to the part's grid: undo the pose, then put the shell's corner at the origin.
      const local = multiply(translation(-(part.min[0] - 0.5), -(part.min[1] - 0.5), -(part.min[2] - 0.5)), invertRigid(transforms[part.name]));
      toPart.set(local, i * 16);
      sizes.set(part.size, i * 3);
      uvs.set(part.uv, i * 2);
      offsets.set(atlas.offsets[part.name], i * 3);
      limbs.set([part.limbHeight, part.limbHeight - part.rowStart - part.size[1]], i * 2);
    });
    if (item && held && atlas.item) {
      const i = list.length;
      // Undo where it's held, then count in half cells as the parts do (a cell is one of its blocks).
      const cells = identity();
      cells[0] = cells[5] = cells[10] = 1 / (2 * item.pixel);
      toPart.set(multiply(cells, invertRigid(held)), i * 16);
      sizes.set([item.sprite.width / 2 - 1, item.sprite.height / 2 - 1, item.depth / 2 - 1], i * 3);
      offsets.set(atlas.item, i * 3);
    }
    gl.uniform1i(at("partCount"), item && held ? list.length + 1 : list.length);
    gl.uniformMatrix4fv(at("toPart"), false, toPart);
    gl.uniform3fv(at("partSize"), sizes);
    gl.uniform2fv(at("partUv"), uvs);
    gl.uniform3fv(at("partAtlas"), offsets);
    gl.uniform2fv(at("partLimb"), limbs);

    const { camera, lighting } = scene;
    const basis = cameraBasis(camera);
    gl.uniform2f(at("resolution"), width, height);
    gl.uniform3fv(at("eye"), camera.eye);
    gl.uniform3fv(at("forward"), basis.forward);
    gl.uniform3fv(at("right"), basis.right);
    gl.uniform3fv(at("up"), basis.up);
    gl.uniform1f(at("lensTan"), Math.tan((camera.fov * Math.PI) / 360));
    gl.uniform2fv(at("shift"), camera.shift ?? [0, 0]);
    gl.uniform1f(at("aperture"), camera.aperture ?? 0);
    gl.uniform1f(at("focus"), camera.focus ?? 1);

    gl.uniform3fv(at("skyTop"), lighting.skyTop);
    gl.uniform3fv(at("skyHorizon"), lighting.skyHorizon);
    gl.uniform3fv(at("skyBottom"), lighting.skyBottom);
    const lights = lighting.lights.slice(0, MAX_LIGHTS);
    gl.uniform1i(at("lightCount"), lights.length);
    const dirs = new Float32Array(MAX_LIGHTS * 3);
    const colors = new Float32Array(MAX_LIGHTS * 3);
    const spreads = new Float32Array(MAX_LIGHTS);
    lights.forEach((light, i) => {
      dirs.set(normalize(light.dir), i * 3);
      colors.set(light.color, i * 3);
      spreads[i] = (light.spread * Math.PI) / 180;
    });
    gl.uniform3fv(at("lightDir"), dirs);
    gl.uniform3fv(at("lightColor"), colors);
    gl.uniform1fv(at("lightSpread"), spreads);

    gl.uniform1i(at("hasTable"), scene.table ? 1 : 0);
    gl.uniform3fv(at("tableMin"), scene.table?.min ?? [0, 0, 0]);
    gl.uniform3fv(at("tableMax"), scene.table?.max ?? [0, 0, 0]);
    gl.uniform1i(at("hasGround"), scene.ground ? 1 : 0);
    gl.uniform1f(at("catcher"), scene.catcher ?? 0.7);
    gl.uniform3fv(at("surfaceAlbedo"), lighting.surface);
    gl.uniform4fv(at("background"), scene.background ?? [0, 0, 0, 0]);
    const seed = at("seed");

    gl.viewport(0, 0, width, height);
    gl.activeTexture(gl.TEXTURE2);
    const chunked = options.chunked !== false;
    // A few samples a frame, waiting for the GPU to finish each batch, so the page keeps its pace:
    // more while a batch is done within a frame, fewer when it isn't.
    let batch = 1;
    for (let sample = 0; sample < samples; ) {
      if (options.signal?.aborted) throw new DOMException("skin render stopped", "AbortError");
      const started = performance.now();
      const end = chunked ? Math.min(samples, sample + batch) : samples;
      for (; sample < end; sample++) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, targets[(sample + 1) % 2]);
        gl.bindTexture(gl.TEXTURE_2D, totals[sample % 2]);
        gl.uniform1ui(seed, sample + 1);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      if (!chunked) break;
      const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0) as WebGLSync;
      gl.flush();
      do await nextFrame();
      while (gl.getSyncParameter(sync, gl.SYNC_STATUS) !== gl.SIGNALED && !gl.isContextLost());
      gl.deleteSync(sync);
      const took = performance.now() - started;
      if (took < 20 && batch < 4) batch *= 2;
      else if (took > 40 && batch > 1) batch /= 2;
    }

    // Tone-map into the canvas and read it back.
    gl.useProgram(resolve);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.bindTexture(gl.TEXTURE_2D, totals[samples % 2]);
    gl.uniform1i(gl.getUniformLocation(resolve, "total"), 2);
    gl.uniform1f(gl.getUniformLocation(resolve, "samples"), samples);
    gl.uniform1f(gl.getUniformLocation(resolve, "exposure"), lighting.exposure);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    return await new Promise<Blob>((done, fail) => canvas.toBlob((blob) => (blob ? done(blob) : fail(new Error("skin render: no picture"))), "image/png"));
  } finally {
    for (const t of made.textures) gl.deleteTexture(t);
    for (const f of made.framebuffers) gl.deleteFramebuffer(f);
    for (const p of made.programs) gl.deleteProgram(p);
    for (const b of made.buffers) gl.deleteBuffer(b);
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    canvas.width = canvas.height = 1;
  }
}
