// Draws the light in the strip with the graphics card: the glass, the moon in it, the voice, and the words it turns into.
// Everything is made of the same lines: they are the moon, they run out of it and swing with the voice, and when somebody
// is done they close and are letters. voice.ts says how it moves.
//
// src-tauri/src/macos/overlay/light.metal is the same for macOS. Whoever changes one changes both.

import { N, R, type Column, type Glyphs, type Scene, type Sheet } from "./voice";

const HEAD = /* glsl */ `#version 300 es
precision highp float;
const int N = ${N};
const float THICK = .60;
// All in px, from the middle of the picture, y down.
uniform vec2 size;    // of the picture
uniform vec4 box;     // the strip: its middle, and half its size
uniform vec3 moon;    // its middle, and how large it is
uniform float arms[N]; // how far each of its lines goes to both sides. They are a moon or a star
uniform vec3 ink;     // the moon and the letters
uniform float t, px, loud;
float row(int i) { return (float(i) + .5) / float(N) * 2. - 1.; }
// A line is never quite still while somebody talks.
float hums(float dx, float s, float loud) { return sin(dx * .34 + t * 26. + s * 11.) * loud * .32 * smoothstep(-14., 2., dx); }
float edge(vec2 p) {
  float r = min(box.w, 28.);
  vec2 q = abs(p - box.xy) - box.zw + r;
  return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r;
}
float soft(float a, float b, float x) { float k = clamp((x - a) / (b - a), 0., 1.); return k * k * (3. - 2. * k); }
`;
const FULL = /* glsl */ `${HEAD}
uniform vec4 part;
in vec2 corner;
out vec2 at;
void main() {
  at = mix(part.xy, part.zw, corner);
  gl_Position = vec4(at.x / size.x * 2., -at.y / size.y * 2., 0., 1.);
}`;

const GLASS = /* glsl */ `${HEAD}
uniform vec2 shade;   // of the two shadows
uniform vec3 aura;    // the light of the star: how much of it, how far its wave has come, and how strong that is
in vec2 at;
out vec4 o;
// A shadow that much wider than the strip: what is left of it when it is blurred.
float shadow(vec2 p, float more, float blur) {
  float x = (edge(p) - more) / (blur * 1.41421356), a = abs(x), y = 1. + (.278393 + (.230389 + .078108 * a * a) * a) * a;
  y *= y;
  return .5 - .5 * sign(x) * (1. - 1. / (y * y));
}
void main() {
  vec2 p = at - box.xy;
  float d = edge(at), inside = soft(px, -px, d);
  // There is less room around it than on macOS, so the shadows are smaller.
  float dark = 1. - (1. - shade.x * shadow(at - vec2(0., 7.), -3., 8.5)) * (1. - shade.y * shadow(at - vec2(0., 2.), -1., 3.));
  dark = 1. - (1. - dark) * (1. - .55 * soft(1. + px, 1. - px, d));
  vec3 c = vec3(mix(24., 10., clamp(p.y / box.w * .5 + .5, 0., 1.)) / 255.) * inside;
  // What the light does to the glass: the nearer it is, the brighter the edge.
  vec2 n = normalize(vec2(edge(at + vec2(.5, 0.)) - edge(at - vec2(.5, 0.)), edge(at + vec2(0., .5)) - edge(at - vec2(0., .5))) + 1e-5);
  float k = (d + .62) / .52, rim = exp(-k * k), away = length(at - moon.xy) / 44.;
  float sky = .085 + .20 * pow(max(0., dot(n, normalize(vec2(-.35, -1.)))), 3.) + .06 * pow(max(0., dot(n, normalize(vec2(.35, 1.)))), 4.);
  c += mix(vec3(1.), ink, .5) * rim * (sky + exp(-away * away) * (.12 + .75 * loud)) * inside;
  // The star lights all of the edge, and from time to time a wave of its light runs over the glass.
  float far = length(at - moon.xy), behind = aura.y - far, wave = aura.z * soft(-22., 8., behind) * exp(-max(behind, 0.) / 52.);
  c += ink * inside * (rim * (.34 * aura.x + .95 * wave) + .055 * aura.x * exp(-far * far / 2600.) + .07 * wave);
  c += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - .5) / 255. * inside;
  o = vec4(max(c, 0.), max(inside, dark));
}`;

const MOON = /* glsl */ `${HEAD}
uniform float lit[N], bright[N];
uniform vec3 states;  // what isn't lit, how far it is a tick, how far it is broken
uniform vec3 stars;   // how far it is a star, and how large the two small ones are
in vec2 at;
out vec4 o;
float line(vec2 p, vec2 a, vec2 b) { vec2 q = p - a, k = b - a; return length(q - k * clamp(dot(q, k) / dot(k, k), 0., 1.)); }
// How far it is to the edge of a small star. There is no room for lines in it.
float spark(vec2 p, float big) {
  vec2 q = max(abs(p) / big, .004), k = pow(q, vec2(.62));
  float f = k.x + k.y;
  return (f - 1.) / length(.62 * k / q) * big;
}
void main() {
  float tick = states.y, core = 0., glow = 0., track = 0.;
  for (int i = 0; i < N; i++) {
    float s = row(i), wide = arms[i];
    float y = moon.y + s * moon.z + hums(moon.x - at.x, s, loud);
    float off = states.z * 5. * sin(float(i) * 2.7 + 1.) * step(.2, fract(float(i) * .41));
    float a = moon.x - wide + off, b = moon.x + wide + off, e = mix(a, b, lit[i]);
    float q = length(vec2(max(max(a - at.x, at.x - b), 0.), at.y - y)) - THICK;
    track += soft(px, -px, q) * states.x;
    float g = length(vec2(max(max(a - at.x, at.x - e), 0.), at.y - y)) - THICK;
    float on = bright[i] * soft(0., .05, lit[i]);
    core += soft(px, -px, g) * on;
    glow += exp(-max(g, 0.) / 2.6) * on;
  }
  for (int k = 0; k < 2; k++) {
    float big = k == 0 ? stars.y : stars.z;
    if (big < .02) continue;
    float q = spark(at - moon.xy - (k == 0 ? vec2(14.2, -12.6) : vec2(12.6, 13.4)), big * (k == 0 ? 5.6 : 3.8)), on = soft(0., .25, big);
    core = max(core, soft(px, -px, q) * on);
    glow += exp(-max(q, 0.) / 2.6) * on;
  }
  if (tick > 0.) {
    // One thread of it draws the tick.
    vec2 p = at - moon.xy, A = vec2(-7.4, .7), B = vec2(-2.5, 5.6), C = vec2(7.7, -5.4);
    float s = tick * 21.95, q = line(p, A, mix(A, B, clamp(s / 6.93, .001, 1.)));
    if (s > 6.93) q = min(q, line(p, B, mix(B, C, clamp((s - 6.93) / 15.02, .001, 1.))));
    core = max(core, soft(px, -px, q - 1.35));
    glow = max(glow * (1. - tick), exp(-max(q - 1.35, 0.) / 2.4) * 1.6);
  }
  float inside = soft(px, -px, edge(at));
  float w = clamp((core + glow * (.022 + .05 * loud)) * inside, 0., 1.6), away = length(at - moon.xy) / 30.;
  // Red stays red.
  vec3 c = mix(ink, vec3(1.), clamp(core, 0., 1.) * .75 * smoothstep(.3, .9, ink.b)) * w + track * inside * (1. - clamp(core, 0., 1.));
  c += ink * exp(-away * away) * (.018 + .06 * loud) * inside;
  o = vec4(c, 0.);
}`;

const VOICE_V = /* glsl */ `${HEAD}
in vec2 p;            // from the middle of the strip
in vec4 a;            // along the text, u and v in the sheet, how much it is gone
in vec4 b;            // how far it is letters, how loud, how much hiss, how bright
in float c;           // how far the middle of its line is from the middle of the strip
out vec2 at;
out vec4 A;
out vec4 B;
out float C;
void main() {
  at = box.xy + p;
  A = a;
  B = b;
  C = c;
  gl_Position = vec4(at.x / size.x * 2., -at.y / size.y * 2., 0., 1.);
}`;
const VOICE_F = /* glsl */ `${HEAD}
uniform sampler2D sheet;
uniform vec2 cell;    // how high a row of letters is: in the sheet, in px
uniform vec4 fade;    // how much goes into the dark, over how many px, and from where. w: how much thinner the voice gets
uniform vec3 far;     // the threads behind
uniform vec3 near;    // the threads in front
uniform float flow, reach, apart, letters, slim; // letters: how high they are, from their middle
in vec2 at;
in vec4 A;
in vec4 B;
in float C;
out vec4 o;
// How far the body has turned. At the moon it has not, so there each thread lies on a line of it.
float turned(float dx, float r) {
  return smoothstep(r * .95, r * 4.4, dx) * (dx * .030 + 1.15 * sin(dx * .040 - flow * 4.6) + .55 * sin(dx * .083 - flow * 7.3 + 1.3));
}
void main() {
  float r = moon.z;
  // Beyond 1, letters fall flat and are a thread again.
  float q = min(B.x, 1.), falls = smoothstep(0., 1., B.x - 1.), level = B.y, hiss = B.z;
  float X = A.x, dx = moon.x - at.x, mid = moon.y + C;
  float still = 1. - smoothstep(0., .62, q), ends = 1. - smoothstep(.25, .85, q);
  // As wide as the moon where it leaves it, then as wide as the voice was, and as high as the letters in the end.
  float way = mix(smoothstep(r * .98, r * 3., dx), 1., apart), body = (2.6 + 19.5 * level) * slim;
  float S = mix(mix(r, body, way), letters, 1. - still) * (1. - fade.w * smoothstep(0., reach, dx));
  float turn = turned(dx, r) * mix(.25, 1., still), few = mix(1., smoothstep(.5, 1., slim), way);
  float each = dFdx(at.x), dS = dFdx(S) / each, dT = dFdx(turn) / each;
  float threads = 0., glow = 0., pattern = 0.;
  vec3 tone = vec3(0.);
  for (int i = 0; i < N; i++) {
    float s = row(i), f = asin(s);
    // The moon draws its own part of the line.
    float mine = smoothstep(arms[i] - .5, arms[i] + .5, dx) * (i % 2 == 0 ? 1. : few);
    if (mine <= 0.) continue;
    float hum = hums(dx, s, mix(loud, level, way)) + hiss * level * still * way * 1.2 * sin(X * .95 + t * 47. + s * 9.);
    for (int k = 0; k < 2; k++) {
      float w = (k == 0 ? f : 3.14159265 - f) + turn, z = cos(w), y = S * sin(w) + hum;
      // How steep it is, for the same thickness everywhere.
      float up = dS * sin(w) + S * z * dT;
      float d = abs(at.y - mid - y) / sqrt(1. + min(9., up * up));
      float front = smoothstep(-1., 1., z);
      float b = mix(1., mix(.16, .95, front * front), way) * mine;
      // Both lie on the same line at the moon: it is drawn once.
      if (k == 1) b *= smoothstep(.02, .22, abs(turn));
      float c = soft(px, -px, d - mix(THICK, mix(.22, .56, front), way)) * b;
      threads = max(threads, c) + min(threads, c) * .5;
      tone += c * mix(far, near, mix(1., front, way));
      pattern += c;
      glow += exp(-d / 2.2) * b;
    }
  }
  float power = max(smoothstep(.02, .30, level), (1. - way) * smoothstep(.02, .2, level));
  float tall = mix(clamp(S / letters, .6, 2.6), 1., smoothstep(.1, .9, q)) * mix(1., .05, falls);
  float yy = (at.y - mid) / cell.y / tall, v = A.z + yy * cell.x, inrow = step(abs(yy), .5);
  float word = texture(sheet, vec2(A.y, v)).a * inrow * (1. + 1.6 * falls);
  float blur = textureLod(sheet, vec2(A.y, v), 3.2).a * inrow;
  word *= mix(min(1., pattern * .9), 1., smoothstep(.35, 1., q)) * smoothstep(.12, .5, q);
  float light = ((threads + glow * .022) * power * ends + word * .94) * min(1.25, B.w) + blur * max(0., B.w - 1.) * .5 * smoothstep(.3, .9, q);
  light *= 1. - A.w;
  // What is long ago goes into the dark.
  float left = box.x - box.z;
  light *= soft(px, -px, edge(at)) * mix(1., smoothstep(left + fade.z, left + fade.z + fade.y, at.x), fade.x);
  float w = min(1., (1. - exp(-light * 1.5)) * 1.2);
  vec3 strand = tone / max(pattern, 1e-3);
  vec3 c = mix(mix(strand, vec3(1.), .25 * smoothstep(.7, 1., w)), mix(ink, vec3(1.), .86), clamp(word * 1.4 + (1. - ends), 0., 1.)) * w;
  o = vec4(c, 0.);
}`;

/** The letters. The fonts of Linux have no weight between regular and bold more often than not. */
const font = (size: number) => `500 ${size}px -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`;
/** Those of one line, and those of a long text: how high their row in the sheet is, and where they stand in it. */
const LARGE = { font: font(17), row: 32, base: 16 + 5.9 };
const SMALL = { font: font(14), row: 24, base: 12 + 4.9 };
/** The sheet of letters: how large it is, and how much room there is around a word. */
const SHEET = [2048, 1024] as const;
const ROOM = 4;
const LEVELS = 5;
/** No more is ever sent to the graphics card at once. */
const COLUMNS = 8192;
const WIDTH = 11;

type Program = { it: WebGLProgram; at: (name: string) => WebGLUniformLocation | null };

export class Light implements Sheet {
  private gl: WebGL2RenderingContext;
  private glass: Program;
  private moon: Program;
  private voice: Program;
  private corners: WebGLVertexArrayObject;
  private ribbon: WebGLVertexArrayObject;
  private columns: WebGLBuffer;
  private data = new Float32Array(WIDTH * COLUMNS);
  private sheet: WebGLTexture;
  private kept = new Map<string, Glyphs>();
  private pen = { x: 0, y: 0, row: 0 };
  private pad = document.createElement("canvas");
  /** There are words in the sheet that are not in its smaller copies yet. */
  private fresh = false;
  private w = 0;
  private h = 0;
  private scale = 0;

  /** Throws where there is no graphics card that can do it. */
  constructor(readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, powerPreference: "low-power" });
    if (!gl) throw new Error("no WebGL");
    this.gl = gl;
    this.glass = this.program(FULL, GLASS);
    this.moon = this.program(FULL, MOON);
    this.voice = this.program(VOICE_V, VOICE_F);
    this.corners = gl.createVertexArray()!;
    gl.bindVertexArray(this.corners);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.ribbon = gl.createVertexArray()!;
    gl.bindVertexArray(this.ribbon);
    this.columns = gl.createBuffer()!;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.columns);
    gl.bufferData(gl.ARRAY_BUFFER, this.data.byteLength, gl.DYNAMIC_DRAW);
    for (const [at, n, from] of [[0, 2, 0], [1, 4, 2], [2, 4, 6], [3, 1, 10]]) {
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, n, gl.FLOAT, false, WIDTH * 4, from * 4);
    }
    this.sheet = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.sheet);
    gl.texStorage2D(gl.TEXTURE_2D, LEVELS, gl.RGBA8, ...SHEET);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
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
    (vertex === FULL ? ["corner"] : ["p", "a", "b", "c"]).forEach((name, i) => gl.bindAttribLocation(it, i, name));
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
    if (scale !== this.scale) this.forget();
    if (w === this.w && h === this.h && scale === this.scale) return;
    Object.assign(this, { w, h, scale });
    this.canvas.width = Math.round(w * scale);
    this.canvas.height = Math.round(h * scale);
  }

  private forget() {
    this.kept.clear();
    this.pen = { x: 0, y: 0, row: 0 };
  }
  /** Makes room for new words, when there is little left. */
  tidy() {
    if (this.pen.y > SHEET[1] / 2) this.forget();
  }

  wide(text: string, small: boolean) {
    const known = this.kept.get(small ? ` ${text}` : text);
    if (known) return known.w;
    const c = this.pad.getContext("2d", { willReadFrequently: true })!;
    c.font = (small ? SMALL : LARGE).font;
    return Math.min(c.measureText(text).width, (SHEET[0] / this.scale) * 0.98 - ROOM * 2);
  }

  /** A word, drawn once and kept. */
  word(text: string, small: boolean): Glyphs {
    const name = small ? ` ${text}` : text;
    const known = this.kept.get(name);
    if (known) return known;
    const { gl, scale, pad } = this;
    const { font, row, base } = small ? SMALL : LARGE;
    const w = this.wide(text, small);
    const across = Math.min(SHEET[0], Math.ceil((w + ROOM * 2) * scale));
    const down = Math.round(row * scale);
    // All in one row are as high.
    if (this.pen.x + across > SHEET[0] || (this.pen.x > 0 && this.pen.row !== down)) this.pen = { x: 0, y: this.pen.y + this.pen.row, row: down };
    if (this.pen.y + down > SHEET[1]) this.forget();
    this.pen.row = down;
    pad.width = across;
    pad.height = down;
    const c = pad.getContext("2d", { willReadFrequently: true })!;
    c.scale(scale, scale);
    c.font = font;
    c.fillStyle = "#fff";
    c.fillText(text, ROOM, base);
    const { x, y } = this.pen;
    gl.bindTexture(gl.TEXTURE_2D, this.sheet);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, gl.RGBA, gl.UNSIGNED_BYTE, pad);
    this.fresh = true;
    this.pen.x += across;
    const g = { u0: (x + ROOM * scale) / SHEET[0], u1: (x + (ROOM + w) * scale) / SHEET[0], v: (y + down / 2) / SHEET[1], w };
    this.kept.set(name, g);
    return g;
  }

  /** Draws the strip. `at` is where its middle is, from the middle of the picture, y down. */
  draw(s: Scene, at: readonly [number, number], day: boolean) {
    const { gl, scale } = this;
    // A star makes some room for the small ones beside it.
    const moon = [at[0] + s.moon[0] - 2.5 * s.star, at[1] + s.moon[1] + 1.2 * s.star];
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (this.fresh) {
      this.fresh = false;
      gl.bindTexture(gl.TEXTURE_2D, this.sheet);
      gl.generateMipmap(gl.TEXTURE_2D);
    }
    const use = (p: Program) => {
      gl.useProgram(p.it);
      gl.uniform2f(p.at("size"), this.w, this.h);
      gl.uniform4f(p.at("box"), at[0], at[1], s.w / 2, s.h / 2);
      // The star is a little larger, as there is less of it.
      gl.uniform3f(p.at("moon"), moon[0], moon[1], R * (1 + 0.08 * s.star + 0.1 * s.star * s.loud));
      gl.uniform1fv(p.at("arms"), s.arms);
      gl.uniform3fv(p.at("ink"), s.ink);
      gl.uniform1f(p.at("t"), s.t);
      gl.uniform1f(p.at("px"), 0.5 / scale + 0.05);
      gl.uniform1f(p.at("loud"), s.loud);
    };
    const part = (p: Program, x0: number, y0: number, x1: number, y1: number) => {
      gl.uniform4f(p.at("part"), x0, y0, x1, y1);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    };
    gl.bindVertexArray(this.corners);
    // The glass first, and then the light, which only makes brighter what is there.
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    use(this.glass);
    gl.uniform2f(this.glass.at("shade"), day ? 0.3 : 0.42, day ? 0.22 : 0.3);
    gl.uniform3fv(this.glass.at("aura"), s.aura);
    part(this.glass, -this.w / 2, -this.h / 2, this.w / 2, this.h / 2);
    gl.blendFunc(gl.ONE, gl.ONE);
    use(this.moon);
    gl.uniform1fv(this.moon.at("lit"), s.lit);
    gl.uniform1fv(this.moon.at("bright"), s.bright);
    gl.uniform3f(this.moon.at("states"), s.dark, s.tick, s.broken);
    gl.uniform3f(this.moon.at("stars"), s.star, ...s.sparks);
    const far = R + 44;
    part(this.moon, moon[0] - far, moon[1] - far, moon[0] + far, moon[1] + far);

    let n = 0;
    const put = (c: Column, y: number) => {
      this.data.set([c.x, c.y + y, c.along, c.u, c.v, c.gone, c.set, c.level, c.hiss, c.bright, c.y], n * WIDTH);
      n++;
    };
    const runs: [number, number][] = [];
    for (const strip of s.strips) {
      if (n + strip.length * 2 > COLUMNS) break;
      runs.push([n, strip.length * 2]);
      for (const c of strip) {
        put(c, -28);
        put(c, 28);
      }
    }
    if (!runs.length) return;
    use(this.voice);
    const { row } = s.small ? SMALL : LARGE;
    gl.uniform2f(this.voice.at("cell"), (row * scale) / SHEET[1], row);
    gl.uniform1f(this.voice.at("letters"), s.small ? 6.1 : 7.4);
    gl.uniform1f(this.voice.at("slim"), s.slim);
    gl.uniform4f(this.voice.at("fade"), ...s.fade, s.deep);
    gl.uniform1f(this.voice.at("reach"), s.reach);
    gl.uniform1f(this.voice.at("flow"), s.flow);
    gl.uniform1f(this.voice.at("apart"), s.apart);
    gl.uniform3fv(this.voice.at("near"), s.near);
    gl.uniform3fv(this.voice.at("far"), s.far);
    gl.uniform1i(this.voice.at("sheet"), 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.sheet);
    gl.bindVertexArray(this.ribbon);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.columns);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.data, 0, n * WIDTH);
    for (const [from, long] of runs) gl.drawArrays(gl.TRIANGLE_STRIP, from, long);
  }
}
