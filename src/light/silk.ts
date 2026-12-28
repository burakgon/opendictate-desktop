// The voice, large: threads of light that swing with what is said and end in the lines of a moon. It is the light of the
// strip (strip/light.ts) with more threads, without glass around it, and as large as there is room for.
//
// Every thread is a thin band of triangles, so what it costs doesn't depend on how large it is. Nothing is drawn while
// nothing changes. talk.ts says how it moves.

/** Lines of the moon. Each is two threads of the voice, one in front and one behind. */
export const LINES = 19;
/** At how many places the voice is told how loud it is. */
export const PLACES = 256;
/** So many people can speak at once, each on threads of their own. */
export const VOICES = 5;
/** At how many places a thread can bend. */
const STEPS = 160;

/** Red, green and blue, 0 to 1. */
export type Tone = readonly [number, number, number];

export interface Look {
  /** Where the moon is, and how large, in px from the top left corner. */
  x: number;
  y: number;
  r: number;
  /** How far the voice goes to the left of it, and how high it gets where it is loudest. */
  long: number;
  high: number;
  /** The time of the threads, and the time. */
  flow: number;
  t: number;
  /** 0: a moon, 1: a star. */
  star: number;
  /** How loud it is right now. */
  loud: number;
  /** How far each line of the moon is lit, 0 to 1, how bright it is, and its colour. */
  lit: Float32Array;
  shine: Float32Array;
  ink: Float32Array;
  /** For each place, from the moon to the far end: which colour, and how loud. First of the one voice, then of each of
   *  the people. */
  voice: Float32Array;
  /** How far it is taken apart into the voices of several people, and for each line of the moon: where its threads begin,
   *  from the middle, in px; where they are among the others of the same voice, -1 to 1; which voice; and how far away. */
  apart: number;
  lanes: Float32Array;
  /** Where it closes and is a line of text: from there on, over how many px, how high its letters are, and where it ends. */
  shut: readonly [number, number, number, number];
  /** How bright all of it is, how bright the voice is, and how much light falls on what is behind it. */
  bright: number;
  body: number;
  ground: number;
  /** Dark lines on a light page. */
  day: boolean;
}

const HEAD = /* glsl */ `#version 300 es
precision highp float;
const float N = ${LINES}.;
const float PI = 3.14159265;
const float THIN = .0215;   // half of how thick a line of the moon is, for its size
uniform vec2 size;   // of the picture, in px
uniform vec4 moon;   // its middle, how large it is, how far it is a star
uniform vec4 body;   // how long and how high the voice is, the time of the threads, the time
uniform vec4 light;  // how bright: all, the voice, the ground. How loud it is
uniform float px;
float row(float i) { return (i + .5) / N * 2. - 1.; }
float arm(float s) { return mix(sqrt(max(0., 1. - s * s)), pow(max(0., 1. - pow(abs(s), .68)), 1. / .68) * 1.1, moon.w) * moon.z; }
vec4 at(vec2 p) { return vec4(p.x / size.x * 2. - 1., 1. - p.y / size.y * 2., 0., 1.); }
// It is lit from above, like the moon of the app's icon.
float lit_by(vec2 q) { float k = smoothstep(.34, 1.9, length(q - vec2(-.34, -.5))); return 1. - .42 * k; }
`;

const THREAD_V = /* glsl */ `${HEAD}
in vec2 c;           // which place along the voice, and which side of the thread
uniform sampler2D voice;
uniform vec4 lane[${LINES}];
uniform vec3 ink[${LINES}];
uniform float apart;
uniform vec4 shut;
uniform float wide;  // how far the light goes beside the thread
out float off;
out float half_;
out vec4 tone;
vec4 said(float dx, float of) { return texture(voice, vec2(clamp(dx / body.x, .002, .998), (of + .5) / ${VOICES + 1}.)); }
float turned(float dx, float more) {
  float u = dx / moon.z;
  return smoothstep(.95, 3.6, u) * (u * .34 + 1.05 * sin(u * .62 - body.z * .9 + more) + .5 * sin(u * 1.27 - body.z * 1.43 + 1.3 + more * 1.7));
}
// Everybody's threads swing in a way of their own.
float own(float who) { return sin(who * 2.1) * 1.3; }
// How far a place is from being one voice.
float split(float dx, float to) { return apart * smoothstep(moon.z * 1.05, max(moon.z * 1.5, to * .82), dx); }
// How high a thread is at a place, how far in front, how far it is letters, and how loud it is there.
vec4 thread(float i, float back, float dx) {
  vec4 l = lane[int(i)];
  float s = row(i), k = split(dx, l.w), way = mix(smoothstep(.98, 2.9, dx / moon.z), 1., moon.w);
  float level = mix(said(dx, 0.).a, said(dx, l.z).a, k) * mix(1., smoothstep(1.25, 2.5, dx / moon.z), moon.w);
  float S = mix(moon.z, moon.z * .05 + body.y * mix(1., .40, k) * level, way);
  // At the other end somebody says it.
  S *= 1. - k * smoothstep(.80, 1., dx / l.w);
  float a = mix(asin(s), asin(l.y), k), w = (back > .5 ? PI - a : a) + turned(dx, own(l.z) * k) * (1. - .22 * k);
  float hum = sin(dx * .11 + body.w * 26. + s * 11.) * light.w * .5 * smoothstep(-14., 2., dx);
  float q = smoothstep(shut.x - shut.y, shut.x + shut.y, dx);
  return vec4(mix(S * sin(w) + hum + l.x * k, s * shut.z, q), cos(w), q, level);
}
void main() {
  float id = float(gl_InstanceID), back = mod(id, 2.), i = floor(id / 2.), s = row(i);
  vec4 l = lane[int(i)];
  float from = mix(arm(s) + moon.z * .012, moon.z * 1.22, moon.w), dx = mix(from, mix(body.x, l.w, apart), pow(c.x, 1.18));
  vec4 here = thread(i, back, dx);
  float e = .75, up = (thread(i, back, dx + e).x - thread(i, back, dx - e).x) / (2. * e);
  vec2 n = normalize(vec2(up, 1.));
  float way = mix(smoothstep(.98, 2.9, dx / moon.z), 1., moon.w), front = smoothstep(-1., 1., here.y), k = split(dx, l.w), q = here.z;
  half_ = mix(moon.z * THIN * .62, mix(mix(.24, .56, front), .42, q), way);
  float reach = half_ + wide;
  // What is long ago goes into the dark. What people say begins with them.
  float far = 1. - smoothstep(.26, 1., dx / body.x);
  far = mix(far * far, 1. - .35 * smoothstep(.2, 1., dx / l.w), k);
  float power = smoothstep(.0, .26, here.w) * .92 + .08;
  power = mix(power, .22 + .78 * smoothstep(.06, .5, here.w), k);
  float b = mix(.5, mix(.13, .86, front * front), way) * mix(1., smoothstep(1.22, 1.9, dx / moon.z), moon.w) * mix(1., power, way) * far * light.y;
  // At the moon both lie on the same line. As letters they do so again.
  if (back > .5) b *= mix(smoothstep(.02, .3, abs(turned(dx, own(l.z) * k))), .0, q);
  // The letters take over, and beyond them there is nothing.
  b = mix(b, .9 * light.y, smoothstep(0., .5, q)) * (1. - smoothstep(.42, 1., q)) * (1. - smoothstep(shut.w - 6., shut.w + 46., dx));
  vec3 one = said(dx, 0.).rgb, own = ink[int(i)];
  tone = vec4(mix(one, own, smoothstep(0., .4, k + apart * (1. - way))) * mix(lit_by(vec2(-dx / moon.z, s)), 1., way), b);
  off = c.y * reach;
  gl_Position = at(vec2(moon.x - dx, moon.y + here.x) + n * c.y * reach);
}`;
const THREAD_F = /* glsl */ `${HEAD}
in float off;
in float half_;
in vec4 tone;
uniform float glow;
uniform float day;
out vec4 o;
void main() {
  float d = abs(off) - half_;
  float a = glow > 0. ? exp(-max(d, 0.) / 3.4) * glow * smoothstep(12., 6., d) : smoothstep(px, -px, d);
  a *= tone.a * light.x;
  o = vec4(tone.rgb * a, day > .5 ? a : a * max(tone.r, max(tone.g, tone.b)));
}`;

const LINE_V = /* glsl */ `${HEAD}
in vec2 c;
uniform float lit[${LINES}];
uniform float shine[${LINES}];
uniform vec3 ink[${LINES}];
uniform float wide;
out vec2 p;
out vec3 ends;
out vec2 q;
flat out vec4 tone;
void main() {
  int i = gl_InstanceID;
  float s = row(float(i)), a = arm(s), t = moon.z * THIN;
  ends = vec3(a, mix(-a, a, lit[i]), t);
  p = vec2(c.x * (a + t + wide), c.y * (t + wide));
  q = vec2(p.x, s * moon.z + p.y) / moon.z;
  tone = vec4(ink[i], shine[i]);
  gl_Position = at(vec2(moon.x + p.x, moon.y + s * moon.z + p.y));
}`;
const LINE_F = /* glsl */ `${HEAD}
in vec2 p;
in vec3 ends;
in vec2 q;
flat in vec4 tone;
uniform float glow;
uniform float day;
out vec4 o;
void main() {
  float a = ends.x, e = ends.y, t = ends.z;
  float all = length(vec2(max(abs(p.x) - a, 0.), p.y)) - t;
  float on = length(vec2(max(max(-a - p.x, p.x - e), 0.), p.y)) - t;
  float there = step(-a + .01, e) * min(1., tone.a) * light.x;
  vec3 c = mix(tone.rgb, vec3(1.), day > .5 ? 0. : max(0., tone.a - 1.)) * (day > .5 ? 1. : lit_by(q));
  if (glow > 0.) {
    float g = exp(-max(on, 0.) / 4.6) * glow * smoothstep(18., 8., on) * there;
    o = vec4(c * g, day > .5 ? g : g * max(c.r, max(c.g, c.b)));
    return;
  }
  float k = smoothstep(px, -px, on) * there;
  float rest = smoothstep(px, -px, all) * .1 * (1. - smoothstep(px, -px, on)) * light.x;
  o = day > .5 ? vec4(c * k, k + rest) : vec4(c * k + rest, k + rest);
}`;

const GROUND_V = /* glsl */ `${HEAD}
in vec2 c;
out vec2 p;
void main() {
  p = (c * .5 + .5) * size;
  gl_Position = at(p);
}`;
const GROUND_F = /* glsl */ `${HEAD}
in vec2 p;
uniform vec3 hue;
out vec4 o;
float noise(vec2 q) { return fract(52.9829189 * fract(dot(q, vec2(.06711056, .00583715)))); }
void main() {
  // The light of the moon on the page, and that of the voice, which is lower and wider. It has a grain, so that no steps
  // are seen in it.
  vec2 q = p - moon.xy;
  float r = moon.z, a = exp(-dot(q, q) / (r * r * 9.));
  float u = -q.x / body.x, b = exp(-q.y * q.y / (r * r * 4.)) * smoothstep(-.12, .16, u) * (1. - smoothstep(.12, .92, u));
  float edge = smoothstep(0., 110., size.y - p.y) * smoothstep(0., 60., p.x);
  float k = (a * .72 + b * .34) * light.z * edge, n = noise(gl_FragCoord.xy) - .5;
  vec3 c = max(vec3(0.), hue * k + n / 255. * smoothstep(0., .003, k));
  o = vec4(c, max(c.r, max(c.g, c.b)));
}`;

type Program = { it: WebGLProgram; at: (name: string) => WebGLUniformLocation | null };

export class Silk {
  private gl: WebGL2RenderingContext;
  private threads: Program;
  private lines: Program;
  private ground: Program;
  private band: WebGLVertexArrayObject;
  private quad: WebGLVertexArrayObject;
  private voice: WebGLTexture;
  private bytes = new Uint8Array(PLACES * (VOICES + 1) * 4);
  private w = 0;
  private h = 0;
  private scale = 0;

  /** Throws where there is no graphics card that can do it. */
  constructor(readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, powerPreference: "low-power" });
    if (!gl) throw new Error("no WebGL");
    this.gl = gl;
    this.threads = this.program(THREAD_V, THREAD_F);
    this.lines = this.program(LINE_V, LINE_F);
    this.ground = this.program(GROUND_V, GROUND_F);
    const shape = (points: number[]) => {
      const a = gl.createVertexArray()!;
      gl.bindVertexArray(a);
      gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(points), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      return a;
    };
    this.band = shape(Array.from({ length: STEPS + 1 }, (_, i) => [i / STEPS, -1, i / STEPS, 1]).flat());
    this.quad = shape([-1, -1, 1, -1, -1, 1, 1, 1]);
    this.voice = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.voice);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, PLACES, VOICES + 1);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    gl.enable(gl.BLEND);
  }

  private program(vertex: string, fragment: string): Program {
    const gl = this.gl;
    const it = gl.createProgram()!;
    for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
      const s = gl.createShader(kind)!;
      gl.shaderSource(s, text);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "a shader");
      gl.attachShader(it, s);
    }
    gl.bindAttribLocation(it, 0, "c");
    gl.linkProgram(it);
    if (!gl.getProgramParameter(it, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(it) ?? "a program");
    const known = new Map<string, WebGLUniformLocation | null>();
    return {
      it,
      at: (name) => {
        if (!known.has(name)) known.set(name, gl.getUniformLocation(it, name));
        return known.get(name)!;
      },
    };
  }

  /** How large the picture is, in px, and how many pixels one has where it is seen. */
  fit(w: number, h: number, scale: number) {
    if (w === this.w && h === this.h && scale === this.scale) return;
    Object.assign(this, { w, h, scale });
    this.canvas.width = Math.round(w * scale);
    this.canvas.height = Math.round(h * scale);
  }

  draw(k: Look) {
    const { gl } = this;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (k.bright <= 0) return;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.voice);
    for (let i = 0; i < this.bytes.length; i++) this.bytes[i] = Math.max(0, Math.min(255, k.voice[i] * 255));
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, PLACES, VOICES + 1, gl.RGBA, gl.UNSIGNED_BYTE, this.bytes);
    // Where light falls on light it gets brighter, but never another colour. On a light page they are lines of ink.
    gl.blendFuncSeparate(gl.ONE, k.day ? gl.ONE_MINUS_SRC_ALPHA : gl.ONE_MINUS_SRC_COLOR, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    const use = (p: Program, glow: number, wide: number) => {
      gl.useProgram(p.it);
      gl.uniform2f(p.at("size"), this.w, this.h);
      gl.uniform4f(p.at("moon"), k.x, k.y, k.r, k.star);
      gl.uniform4f(p.at("body"), k.long, k.high, k.flow, k.t);
      gl.uniform4f(p.at("light"), k.bright, k.body, k.ground, k.loud);
      gl.uniform1f(p.at("px"), 0.5 / this.scale + 0.08);
      gl.uniform1f(p.at("day"), k.day ? 1 : 0);
      gl.uniform1f(p.at("glow"), glow);
      gl.uniform1f(p.at("wide"), wide);
      gl.uniform1i(p.at("voice"), 0);
    };
    if (k.ground > 0 && !k.day) {
      gl.bindVertexArray(this.quad);
      use(this.ground, 0, 0);
      // It has the colour of the moon, but hardly.
      const mean = [0, 1, 2].map((c) => k.ink.reduce((n, v, i) => (i % 3 === c ? n + v : n), 0) / LINES);
      gl.uniform3f(this.ground.at("hue"), 0.7 + 0.3 * mean[0], 0.7 + 0.3 * mean[1], 0.7 + 0.3 * mean[2]);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
    const threads = (glow: number, wide: number) => {
      gl.bindVertexArray(this.band);
      use(this.threads, glow, wide);
      gl.uniform4fv(this.threads.at("lane"), k.lanes);
      gl.uniform3fv(this.threads.at("ink"), k.ink);
      gl.uniform1f(this.threads.at("apart"), k.apart);
      gl.uniform4f(this.threads.at("shut"), ...k.shut);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, (STEPS + 1) * 2, LINES * 2);
    };
    const lines = (glow: number, wide: number) => {
      gl.bindVertexArray(this.quad);
      use(this.lines, glow, wide);
      gl.uniform1fv(this.lines.at("lit"), k.lit);
      gl.uniform1fv(this.lines.at("shine"), k.shine);
      gl.uniform3fv(this.lines.at("ink"), k.ink);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, LINES);
    };
    if (!k.day) {
      threads(0.05, 12);
      lines(0.075 + 0.05 * k.loud, 18);
    }
    threads(0, 1);
    lines(0, 1);
  }
}
