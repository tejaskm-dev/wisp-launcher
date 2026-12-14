// The path tracer: one sample per pixel per pass, added to a running total. Everything is diffuse
// (skins are matte), lit by a sky and a few soft directional lights, with two bounces of light
// between the parts. A box can stand in for something on the page (the play box Native's player
// sits at): rays that reach it first are left see-through, except for the shadows the player casts
// on its top, so the page shows there with the shadow over it.

export const VERTEX = `#version 300 es
in vec2 corner;
void main() { gl_Position = vec4(corner, 0.0, 1.0); }
`;

export const MAX_LIGHTS = 4;
/** The player's ten blocks and a held item. */
export const PARTS = 11;

export const TRACE = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler3D;

uniform sampler2D skin;
uniform sampler3D shells;
uniform sampler2D previous;
uniform mat4 toPart[${PARTS}];
uniform vec3 partSize[${PARTS}];
uniform vec2 partUv[${PARTS}];
uniform vec3 partAtlas[${PARTS}];
// Each block's limb: its whole height, and how far up from the limb's bottom the block starts.
uniform vec2 partLimb[${PARTS}];
// How many parts there are: ten, or eleven with an item in hand. The item's grid is at most two
// cells thick, so it has no middle and every cell comes from the atlas; its cells can be any size.
uniform int partCount;

uniform vec2 resolution;
uniform vec3 eye;
uniform vec3 forward;
uniform vec3 right;
uniform vec3 up;
uniform float lensTan;
// Moves the picture across the view without turning the camera, as a crop of a wider picture would.
uniform vec2 shift;
uniform float aperture;
uniform float focus;
uniform uint seed;

uniform vec3 skyTop;
uniform vec3 skyHorizon;
uniform vec3 skyBottom;
uniform int lightCount;
uniform vec3 lightDir[${MAX_LIGHTS}];
uniform vec3 lightColor[${MAX_LIGHTS}];
uniform float lightSpread[${MAX_LIGHTS}];

uniform int hasTable;
uniform vec3 tableMin;
uniform vec3 tableMax;
uniform int hasGround;
uniform float catcher;
uniform vec3 surfaceAlbedo;
uniform vec4 background;

out vec4 total;

uint state;
uint pcg() {
  state = state * 747796405u + 2891336453u;
  uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
  return (word >> 22u) ^ word;
}
float random() { return float(pcg()) / 4294967295.0; }

vec3 linear(vec3 c) { return pow(c, vec3(2.2)); }

vec3 sky(vec3 d) {
  float y = d.y;
  return y >= 0.0 ? mix(skyHorizon, skyTop, pow(clamp(y, 0.0, 1.0), 0.6)) : mix(skyHorizon, skyBottom, clamp(-y * 2.5, 0.0, 1.0));
}

// The base layer's colour where a ray meets a block. q is the point in the block's own pixels.
vec3 baseColor(int i, vec3 q, vec3 n) {
  vec3 s = partSize[i];
  float w = s.x, d = s.z;
  float h = partLimb[i].x;
  float below = partLimb[i].y;
  vec2 uv = partUv[i];
  float x = clamp(floor(q.x), 0.0, w - 1.0);
  float y = clamp(floor(h - (q.y + below)), 0.0, h - 1.0);
  float z = clamp(floor(q.z), 0.0, d - 1.0);
  // The face a cut (an elbow or knee) opens shows the front's colour at that row.
  bool cutTop = n.y > 0.5 && below + s.y < h - 0.5;
  bool cutBottom = n.y < -0.5 && below > 0.5;
  vec2 p;
  if (n.z > 0.5 || cutTop || cutBottom) p = vec2(uv.x + d + x, uv.y + d + y);
  else if (n.z < -0.5) p = vec2(uv.x + 2.0 * d + w + (w - 1.0 - x), uv.y + d + y);
  else if (n.x < -0.5) p = vec2(uv.x + z, uv.y + d + y);
  else if (n.x > 0.5) p = vec2(uv.x + d + w + (d - 1.0 - z), uv.y + d + y);
  else if (n.y > 0.5) p = vec2(uv.x + d + x, uv.y + z);
  else p = vec2(uv.x + d + w + x, uv.y + z);
  return texelFetch(skin, ivec2(p), 0).rgb;
}

struct Hit { float t; vec3 n; vec3 color; int kind; };
// kind: 0 nothing, 1 the player, 2 the stand-in box, 3 the ground

// Walks a part's grid of half-pixel cells (in cells, so t stays in world units).
bool tracePart(int i, vec3 ro, vec3 rd, float tmax, inout Hit hit) {
  mat4 m = toPart[i];
  vec3 o = (m * vec4(ro, 1.0)).xyz * 2.0;
  vec3 d = mat3(m) * rd * 2.0;
  // No exact zeros, so every axis has a crossing to step to.
  d = mix(d, vec3(1e-7), lessThan(abs(d), vec3(1e-7)));
  vec3 g = partSize[i] * 2.0 + 2.0;
  vec3 inv = 1.0 / d;
  vec3 t0 = -o * inv;
  vec3 t1 = (g - o) * inv;
  vec3 lo = min(t0, t1);
  vec3 hi = max(t0, t1);
  float tn = max(max(lo.x, lo.y), max(lo.z, 0.0));
  float tf = min(min(hi.x, hi.y), hi.z);
  if (tn >= tf || tn >= tmax) return false;
  int axis = lo.x >= lo.y && lo.x >= lo.z ? 0 : (lo.y >= lo.z ? 1 : 2);
  vec3 p = o + d * (tn + 1e-4);
  ivec3 gi = ivec3(g);
  ivec3 c = clamp(ivec3(floor(p)), ivec3(0), gi - 1);
  ivec3 stp = ivec3(sign(d));
  vec3 delta = abs(inv);
  vec3 next = (vec3(c) + max(sign(d), 0.0) - o) * inv;
  float t = tn;
  ivec3 atlas = ivec3(partAtlas[i]);
  for (int k = 0; k < 96; k++) {
    if (t >= tmax) return false;
    bool core = all(greaterThanEqual(c, ivec3(1))) && all(lessThan(c, gi - 1));
    vec4 cell = core ? vec4(1.0) : texelFetch(shells, atlas + c, 0);
    if (cell.a > 0.5) {
      vec3 nl = vec3(0.0);
      nl[axis] = -float(stp[axis]);
      vec3 q = (o + d * t) * 0.5 - 0.5;
      hit.t = t;
      hit.n = normalize(transpose(mat3(m)) * nl);
      hit.color = core ? baseColor(i, q, nl) : cell.rgb;
      hit.kind = 1;
      return true;
    }
    if (next.x < next.y && next.x < next.z) { t = next.x; next.x += delta.x; c.x += stp.x; axis = 0; }
    else if (next.y < next.z) { t = next.y; next.y += delta.y; c.y += stp.y; axis = 1; }
    else { t = next.z; next.z += delta.z; c.z += stp.z; axis = 2; }
    if (any(lessThan(c, ivec3(0))) || any(greaterThanEqual(c, gi))) return false;
  }
  return false;
}

bool traceBox(vec3 ro, vec3 rd, vec3 bmin, vec3 bmax, float tmax, inout Hit hit) {
  vec3 inv = 1.0 / rd;
  vec3 t0 = (bmin - ro) * inv;
  vec3 t1 = (bmax - ro) * inv;
  vec3 lo = min(t0, t1);
  vec3 hi = max(t0, t1);
  float tn = max(max(lo.x, lo.y), lo.z);
  float tf = min(min(hi.x, hi.y), hi.z);
  if (tn >= tf || tn <= 1e-4 || tn >= tmax) return false;
  vec3 n = vec3(0.0);
  if (lo.x >= lo.y && lo.x >= lo.z) n.x = -sign(rd.x);
  else if (lo.y >= lo.z) n.y = -sign(rd.y);
  else n.z = -sign(rd.z);
  hit.t = tn;
  hit.n = n;
  hit.color = surfaceAlbedo;
  hit.kind = 2;
  return true;
}

Hit trace(vec3 ro, vec3 rd, bool players, float tmax) {
  Hit hit;
  hit.t = tmax;
  hit.kind = 0;
  if (players) for (int i = 0; i < ${PARTS}; i++) {
    if (i >= partCount) break;
    tracePart(i, ro, rd, hit.t, hit);
  }
  if (hasTable == 1) traceBox(ro, rd, tableMin, tableMax, hit.t, hit);
  if (hasGround == 1 && rd.y < 0.0) {
    float t = -ro.y / rd.y;
    if (t > 1e-4 && t < hit.t) { hit.t = t; hit.n = vec3(0.0, 1.0, 0.0); hit.color = surfaceAlbedo; hit.kind = 3; }
  }
  return hit;
}

bool blocked(vec3 ro, vec3 rd) { return trace(ro, rd, true, 1e6).kind != 0; }

vec3 cone(vec3 axis, float spread) {
  // A direction within spread radians of axis, uniform over the cap.
  float cosMax = cos(spread);
  float z = mix(cosMax, 1.0, random());
  float r = sqrt(max(0.0, 1.0 - z * z));
  float a = 6.2831853 * random();
  vec3 t = normalize(abs(axis.y) < 0.99 ? cross(axis, vec3(0.0, 1.0, 0.0)) : cross(axis, vec3(1.0, 0.0, 0.0)));
  vec3 b = cross(axis, t);
  return normalize(t * r * cos(a) + b * r * sin(a) + axis * z);
}

vec3 bounceDir(vec3 n) {
  float a = 6.2831853 * random();
  float r = sqrt(random());
  vec3 t = normalize(abs(n.y) < 0.99 ? cross(n, vec3(0.0, 1.0, 0.0)) : cross(n, vec3(1.0, 0.0, 0.0)));
  vec3 b = cross(n, t);
  return normalize(t * r * cos(a) + b * r * sin(a) + n * sqrt(max(0.0, 1.0 - r * r)));
}

// Direct light reaching a point (each light's irradiance, times how square-on it lands).
vec3 direct(vec3 p, vec3 n) {
  vec3 sum = vec3(0.0);
  for (int l = 0; l < ${MAX_LIGHTS}; l++) {
    if (l >= lightCount) break;
    vec3 L = cone(lightDir[l], lightSpread[l]);
    float ndl = dot(n, L);
    if (ndl <= 0.0) continue;
    if (!blocked(p + n * 2e-3, L)) sum += lightColor[l] * ndl;
  }
  return sum;
}

// How much of the light a stand-in surface loses to the player's shadow (0 none, 1 all).
float shadowAt(vec3 p, vec3 n) {
  float lit = 0.0, whole = 0.0;
  for (int l = 0; l < ${MAX_LIGHTS}; l++) {
    if (l >= lightCount) break;
    vec3 L = cone(lightDir[l], lightSpread[l]);
    float ndl = max(dot(n, L), 0.0);
    float power = dot(lightColor[l], vec3(0.333)) * ndl;
    whole += power;
    if (!blocked(p + n * 2e-3, L)) lit += power;
  }
  // The sky, one direction a sample.
  vec3 s = bounceDir(n);
  float skyPower = dot(sky(s), vec3(0.333)) * 0.6;
  whole += skyPower;
  if (!blocked(p + n * 2e-3, s)) lit += skyPower;
  return whole > 0.0 ? 1.0 - lit / whole : 0.0;
}

void main() {
  state = (uint(gl_FragCoord.x) * 1973u + uint(gl_FragCoord.y) * 9277u + seed * 26699u) | 1u;
  pcg();
  vec2 jitter = vec2(random(), random());
  vec2 ndc = ((gl_FragCoord.xy - 0.5 + jitter) / resolution) * 2.0 - 1.0;
  float aspect = resolution.x / resolution.y;
  vec3 dir = normalize(forward + right * (ndc.x * lensTan * aspect + shift.x) + up * (ndc.y * lensTan + shift.y));
  vec3 ro = eye;
  if (aperture > 0.0) {
    vec3 focal = eye + dir * focus;
    float a = 6.2831853 * random();
    float r = aperture * sqrt(random());
    ro = eye + right * r * cos(a) + up * r * sin(a);
    dir = normalize(focal - ro);
  }

  vec3 color = vec3(0.0);
  float alpha = 0.0;
  vec3 throughput = vec3(1.0);
  for (int bounce = 0; bounce < 3; bounce++) {
    Hit hit = trace(ro, dir, true, 1e6);
    if (hit.kind == 0) {
      if (bounce == 0) { color = background.rgb; alpha = background.a; }
      else color += throughput * sky(dir);
      break;
    }
    vec3 p = ro + dir * hit.t;
    if (bounce == 0 && hit.kind != 1) {
      // The page shows here; only the player's shadow (on tops and the ground) is drawn over it.
      float shade = hit.n.y > 0.5 ? shadowAt(p, hit.n) * catcher : 0.0;
      color = background.rgb * background.a;
      alpha = max(background.a, shade);
      if (background.a > 0.0) color *= 1.0 - shade;
      break;
    }
    if (bounce == 0) alpha = 1.0;
    vec3 albedo = hit.kind == 1 ? linear(hit.color) : hit.color;
    color += throughput * albedo * direct(p, hit.n);
    throughput *= albedo;
    ro = p + hit.n * 2e-3;
    dir = bounceDir(hit.n);
  }
  // Colour is kept multiplied by coverage, so edges add up right.
  total = texelFetch(previous, ivec2(gl_FragCoord.xy), 0) + vec4(color * (background.a > 0.0 ? 1.0 : alpha), alpha);
}
`;

export const RESOLVE = `#version 300 es
precision highp float;
uniform sampler2D total;
uniform float samples;
uniform float exposure;
out vec4 color;

vec3 aces(vec3 x) {
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
  ivec2 at = ivec2(gl_FragCoord.xy);
  vec4 sum = texelFetch(total, at, 0) / samples;
  float alpha = clamp(sum.a, 0.0, 1.0);
  vec3 straight = alpha > 0.0 ? sum.rgb / alpha : vec3(0.0);
  vec3 mapped = pow(aces(straight * exposure), vec3(1.0 / 2.2));
  color = vec4(mapped, alpha);
}
`;
