// The strip, drawn by the graphics card: the glass, the moon in it, the voice, and the words it turns into. Everything
// is made of the same lines: they are the moon, they run out of it and swing with the voice, and when somebody is done
// they close and are letters. `Frame` and `Column` are the same in light.rs and voice.rs.
// src/strip/light.ts is the same for Windows and Linux. Whoever changes one changes both.

#include <metal_stdlib>
using namespace metal;

constant int N = 13;
constant float THICK = .60;

// All in points, from the middle of the picture, y down.
struct Frame {
  float2 size;   // of the picture
  float2 box_at; // the strip: its middle, and half its size
  float2 box;
  float2 moon;   // its middle
  float4 ink;    // the moon and the letters. w: how large the moon is
  float4 near;   // the threads in front. w: the time
  float4 far;    // the threads behind. w: the time of the threads
  float4 fade;   // how much goes into the dark, over how many points, and from where. w: how much thinner the voice gets
  float4 cell;   // how high a row of letters is: in the sheet, in points. How far the voice goes. Half a pixel
  float4 states; // how loud, what isn't lit, how far it is a tick, how far it is broken
  float4 shade;  // of the two shadows. How far the voice has come loose from the moon. How high the letters are, from
                 // their middle
  float4 aura;   // the light of the star: how much of it, how far its wave has come, how strong that is. How much less
                 // room there is for the voice in one of several lines
  float4 stars;  // how large the two small ones are. To which side the voice runs: 1 is to the left, -1 to the right
  float4 arms[4]; // how far each line of the moon goes to both sides. They are a moon or a star
  float4 lit[4];
  float4 bright[4];
};
struct Column {
  float x, along, u, v, gone, set, level, hiss, bright, y;
};

static float row(int i) { return (float(i) + .5) / float(N) * 2. - 1.; }
// A line is never quite still while somebody talks.
static float hums(float dx, float s, float t, float loud) { return sin(dx * .34 + t * 26. + s * 11.) * loud * .32 * smoothstep(-14., 2., dx); }
static float edge(float2 p, constant Frame &f) {
  float r = min(f.box.y, 28.);
  float2 q = abs(p - f.box_at) - f.box + r;
  return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r;
}
static float smooth(float a, float b, float x) { float k = clamp((x - a) / (b - a), 0., 1.); return k * k * (3. - 2. * k); }

struct Full {
  float4 pos [[position]];
  float2 at;
};
vertex Full full_v(uint i [[vertex_id]], constant Frame &f [[buffer(0)]], constant float4 &part [[buffer(1)]]) {
  float2 at = mix(part.xy, part.zw, float2(i & 1, i >> 1));
  return {float4(at.x / f.size.x * 2., -at.y / f.size.y * 2., 0., 1.), at};
}

// The shadow of a box: what is left of it when it is blurred.
static float2 bell(float2 x) {
  float2 a = abs(x), y = 1. + (.278393 + (.230389 + .078108 * a * a) * a) * a;
  y *= y;
  return sign(x) - sign(x) / (y * y);
}
static float cast(float2 p, float2 box, float wide) {
  float2 k = bell((p + box) / (wide * 1.41421356)) - bell((p - box) / (wide * 1.41421356));
  return .25 * k.x * k.y;
}
// The one that lies close around it has its form.
static float close(float2 p, float more, float wide, constant Frame &f) {
  return .5 - .5 * bell(float2((edge(p, f) - more) / (wide * 1.41421356))).x;
}
fragment float4 glass_f(Full in [[stage_in]], constant Frame &f [[buffer(0)]]) {
  float2 at = in.at, p = at - f.box_at;
  float px = f.cell.w, loud = f.states.x;
  float d = edge(at, f), inside = smooth(px, -px, d);
  float dark = 1. - (1. - f.shade.x * cast(p - float2(0., 18.), f.box - 4., 22.)) * (1. - f.shade.y * close(at - float2(0., 5.), -2., 7., f));
  dark = 1. - (1. - dark) * (1. - .55 * smooth(1. + px, 1. - px, d));
  float3 c = float3(mix(24., 10., clamp(p.y / f.box.y * .5 + .5, 0., 1.)) / 255.) * inside;
  // What the light does to the glass: the nearer it is, the brighter the edge.
  float2 n = normalize(float2(edge(at + float2(.5, 0.), f) - edge(at - float2(.5, 0.), f), edge(at + float2(0., .5), f) - edge(at - float2(0., .5), f)) + 1e-5);
  float k = (d + .62) / .52, rim = exp(-k * k);
  float away = length(at - f.moon) / 44.;
  float sky = .085 + .20 * pow(max(0., dot(n, normalize(float2(-.35, -1.)))), 3.) + .06 * pow(max(0., dot(n, normalize(float2(.35, 1.)))), 4.);
  c += mix(float3(1.), f.ink.xyz, .5) * rim * (sky + exp(-away * away) * (.12 + .75 * loud)) * inside;
  // The star lights all of the edge, and from time to time a wave of its light runs over the glass.
  float far = length(at - f.moon), behind = f.aura.y - far, wave = f.aura.z * smooth(-22., 8., behind) * exp(-max(behind, 0.) / 52.);
  c += f.ink.xyz * inside * (rim * (.34 * f.aura.x + .95 * wave) + .055 * f.aura.x * exp(-far * far / 2600.) + .07 * wave);
  c += (fract(sin(dot(in.pos.xy, float2(12.9898, 78.233))) * 43758.5453) - .5) / 255. * inside;
  return float4(max(c, 0.), max(inside, dark));
}

static float line(float2 p, float2 a, float2 b) { float2 q = p - a, k = b - a; return length(q - k * clamp(dot(q, k) / dot(k, k), 0., 1.)); }

// How far it is to the edge of a small star. There is no room for lines in it.
static float spark(float2 p, float big) {
  float2 q = max(abs(p) / big, .004), k = pow(q, float2(.62));
  return (k.x + k.y - 1.) / length(.62 * k / q) * big;
}

fragment float4 moon_f(Full in [[stage_in]], constant Frame &f [[buffer(0)]]) {
  float2 at = in.at;
  float px = f.cell.w, loud = f.states.x, dark = f.states.y, tick = f.states.z, broken = f.states.w, r = f.ink.w, t = f.near.w;
  float core = 0., glow = 0., track = 0.;
  for (int i = 0; i < N; i++) {
    float s = row(i), half_ = f.arms[i >> 2][i & 3];
    float lit = f.lit[i >> 2][i & 3];
    float y = f.moon.y + s * r + hums((f.moon.x - at.x) * f.stars.z, s, t, loud);
    float off = broken * 5. * sin(float(i) * 2.7 + 1.) * step(.2, fract(float(i) * .41));
    float a = f.moon.x - half_ + off, b = f.moon.x + half_ + off, e = mix(a, b, lit);
    float q = length(float2(max(max(a - at.x, at.x - b), 0.), at.y - y)) - THICK;
    track += smooth(px, -px, q) * dark;
    float g = length(float2(max(max(a - at.x, at.x - e), 0.), at.y - y)) - THICK;
    float on = f.bright[i >> 2][i & 3] * smooth(0., .05, lit);
    core += smooth(px, -px, g) * on;
    glow += exp(-max(g, 0.) / 2.6) * on;
  }
  for (int k = 0; k < 2; k++) {
    float big = f.stars[k];
    if (big < .02) continue;
    float q = spark(at - f.moon - (k == 0 ? float2(14.2, -12.6) : float2(12.6, 13.4)), big * (k == 0 ? 5.6 : 3.8)), on = smooth(0., .25, big);
    core = max(core, smooth(px, -px, q) * on);
    glow += exp(-max(q, 0.) / 2.6) * on;
  }
  if (tick > 0.) {
    // One thread of it draws the tick.
    float2 p = at - f.moon, A = float2(-7.4, .7), B = float2(-2.5, 5.6), C = float2(7.7, -5.4);
    float s = tick * 21.95, q = line(p, A, mix(A, B, clamp(s / 6.93, .001, 1.)));
    if (s > 6.93) q = min(q, line(p, B, mix(B, C, clamp((s - 6.93) / 15.02, .001, 1.))));
    core = max(core, smooth(px, -px, q - 1.35));
    glow = max(glow * (1. - tick), exp(-max(q - 1.35, 0.) / 2.4) * 1.6);
  }
  float inside = smooth(px, -px, edge(at, f));
  float w = clamp((core + glow * (.022 + .05 * loud)) * inside, 0., 1.6), away = length(at - f.moon) / 30.;
  // Red stays red.
  float3 c = mix(f.ink.xyz, float3(1.), clamp(core, 0., 1.) * .75 * smoothstep(.3, .9, f.ink.z)) * w + track * inside * (1. - clamp(core, 0., 1.));
  c += f.ink.xyz * exp(-away * away) * (.018 + .06 * loud) * inside;
  return float4(c, 0.);
}

struct Ribbon {
  float4 pos [[position]];
  float2 at;
  float4 a; // along the text, u and v in the sheet, how much it is gone
  float4 b; // how far it is letters, how loud, how much hiss, how bright
  float mid; // of its line
};
vertex Ribbon voice_v(uint i [[vertex_id]], constant Frame &f [[buffer(0)]], const device Column *all [[buffer(1)]]) {
  const device Column &c = all[i >> 1];
  float2 at = f.box_at + float2(c.x, c.y + (i & 1 ? 28. : -28.));
  return {float4(at.x / f.size.x * 2., -at.y / f.size.y * 2., 0., 1.), at, float4(c.along, c.u, c.v, c.gone), float4(c.set, c.level, c.hiss, c.bright), f.moon.y + c.y};
}
// How far the body has turned. At the moon it has not, so there each thread lies on a line of it.
static float turned(float dx, float r, float flow) {
  return smoothstep(r * .95, r * 4.4, dx) * (dx * .030 + 1.15 * sin(dx * .040 - flow * 4.6) + .55 * sin(dx * .083 - flow * 7.3 + 1.3));
}
fragment float4 voice_f(Ribbon in [[stage_in]], constant Frame &f [[buffer(0)]], texture2d<float> sheet [[texture(0)]]) {
  constexpr sampler s_(filter::linear, mip_filter::linear, address::clamp_to_edge);
  float2 at = in.at;
  float px = f.cell.w, r = f.ink.w, t = f.near.w, letters = f.shade.w, slim = f.aura.w;
  // Beyond 1, letters fall flat and are a thread again.
  float q = min(in.b.x, 1.), falls = smoothstep(0., 1., in.b.x - 1.), loud = in.b.y, hiss = in.b.z;
  float X = in.a.x, dx = (f.moon.x - at.x) * f.stars.z;
  float still = 1. - smoothstep(0., .62, q), ends = 1. - smoothstep(.25, .85, q);
  // As wide as the moon where it leaves it, then as wide as the voice was, and as high as the letters in the end.
  float way = mix(smoothstep(r * .98, r * 3., dx), 1., f.shade.z), body = (2.6 + 19.5 * loud) * slim;
  float S = mix(mix(r, body, way), letters, 1. - still) * (1. - f.fade.w * smoothstep(0., f.cell.z, dx));
  // Where there is less room, there are fewer threads.
  float turn = turned(dx, r, f.far.w) * mix(.25, 1., still), few = mix(1., smoothstep(.5, 1., slim), way);
  float each = dfdx(at.x), dS = dfdx(S) / each, dT = dfdx(turn) / each;
  float threads = 0., glow = 0., pattern = 0.;
  float3 tone = 0.;
  for (int i = 0; i < N; i++) {
    float s = row(i), a = asin(s), half_ = f.arms[i >> 2][i & 3];
    // The moon draws its own part of the line.
    float mine = smoothstep(half_ - .5, half_ + .5, dx) * (i % 2 == 0 ? 1. : few);
    if (mine <= 0.) continue;
    float hum = hums(dx, s, t, mix(f.states.x, loud, way)) + hiss * loud * still * way * 1.2 * sin(X * .95 + t * 47. + s * 9.);
    for (int k = 0; k < 2; k++) {
      float w = (k == 0 ? a : M_PI_F - a) + turn, z = cos(w), y = S * sin(w) + hum;
      // How steep it is, for the same thickness everywhere.
      float up = dS * sin(w) + S * z * dT;
      float d = abs(at.y - in.mid - y) / sqrt(1. + min(9., up * up));
      float front = smoothstep(-1., 1., z);
      float b = mix(1., mix(.16, .95, front * front), way) * mine;
      // Both lie on the same line at the moon: it is drawn once.
      if (k == 1) b *= smoothstep(.02, .22, abs(turn));
      float c = smooth(px, -px, d - mix(THICK, mix(.22, .56, front), way)) * b;
      threads = max(threads, c) + min(threads, c) * .5;
      tone += c * mix(f.far.xyz, f.near.xyz, mix(1., front, way));
      pattern += c;
      glow += exp(-d / 2.2) * b;
    }
  }
  float power = max(smoothstep(.02, .30, loud), (1. - way) * smoothstep(.02, .2, loud));
  float tall = mix(clamp(S / letters, .6, 2.6), 1., smoothstep(.1, .9, q)) * mix(1., .05, falls);
  float yy = (at.y - in.mid) / f.cell.y / tall, v = in.a.z + yy * f.cell.x, inrow = step(abs(yy), .5);
  float word = sheet.sample(s_, float2(in.a.y, v)).r * inrow * (1. + 1.6 * falls);
  float blur = sheet.sample(s_, float2(in.a.y, v), level(3.2)).r * inrow;
  word *= mix(min(1., pattern * .9), 1., smoothstep(.35, 1., q)) * smoothstep(.12, .5, q);
  float light = ((threads + glow * .022) * power * ends + word * .94) * min(1.25, in.b.w) + blur * max(0., in.b.w - 1.) * .5 * smoothstep(.3, .9, q);
  light *= 1. - in.a.w;
  // What is long ago goes into the dark.
  float left = (at.x - f.box_at.x) * f.stars.z + f.box.x;
  light *= smooth(px, -px, edge(at, f)) * mix(1., smoothstep(f.fade.z, f.fade.z + f.fade.y, left), f.fade.x);
  float w = min(1., (1. - exp(-light * 1.5)) * 1.2);
  float3 strand = tone / max(pattern, 1e-3);
  float3 c = mix(mix(strand, float3(1.), .25 * smoothstep(.7, 1., w)), mix(f.ink.xyz, float3(1.), .86), clamp(word * 1.4 + (1. - ends), 0., 1.)) * w;
  return float4(c, 0.);
}

// The threads that fly to where the text was typed.
struct Knot {
  float2 at;
  float across, half_;
  float4 colour;
};
struct Thread {
  float4 pos [[position]];
  float across, half_;
  float4 colour;
};
vertex Thread thread_v(uint i [[vertex_id]], constant float2 &size [[buffer(0)]], const device Knot *all [[buffer(1)]]) {
  const device Knot &k = all[i];
  return {float4(k.at.x / size.x * 2. - 1., 1. - k.at.y / size.y * 2., 0., 1.), k.across, k.half_, k.colour};
}
fragment float4 thread_f(Thread in [[stage_in]], constant float2 &px [[buffer(0)]]) {
  return in.colour * smooth(px.x, -px.x, abs(in.across) - in.half_);
}
