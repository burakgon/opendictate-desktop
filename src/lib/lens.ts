// The lens that runs along the print of a meeting (macOS). It is computed as a piece of glass:
// enlarged in the middle, bent and pressed together at the rim, where the colours come apart a
// little, with light on its edge.

const VERTEX = `#version 300 es
  out vec2 p; uniform vec2 size;
  void main(){ vec2 q = vec2((gl_VertexID<<1)&2, gl_VertexID&2); p = (q-.5)*size*vec2(1,-1); gl_Position = vec4(q*2.-1.,0,1); }`;
const FRAGMENT = `#version 300 es
  precision highp float;
  in vec2 p; out vec4 o;
  uniform sampler2D print; uniform vec2 size, strip; uniform float at, zoom, night; uniform vec3 body;
  float box(vec2 q, vec2 b, float r){ q = abs(q)-b+r; return length(max(q,0.))+min(max(q.x,q.y),0.)-r; }
  vec4 see(vec2 q){ vec2 uv = vec2((at+q.x)/strip.x, .5+q.y/strip.y);
    if (uv.x<0.||uv.x>1.||uv.y<0.||uv.y>1.) return vec4(0); return texture(print, uv); }
  void main(){
    vec2 half_ = size*.5-1.; float r = min(half_.x, half_.y);
    float d = box(p, half_, r);
    float inside = smoothstep(.6,-.6,d);
    if (inside<=0.) { o = vec4(0); return; }
    // From the rim (0) to where the glass is flat (1).
    float t = clamp(-d/r, 0., 1.);
    vec2 e = vec2(.6,0);
    vec2 n = normalize(vec2(box(p+e,half_,r)-box(p-e,half_,r), box(p+e.yx,half_,r)-box(p-e.yx,half_,r))+1e-6);
    // Enlarged in the middle. The lip is steep: what lies there comes from further inside.
    float k = pow(1.-t, 3.2);
    float lip = pow(clamp(1.-(-d)/9.,0.,1.), 2.);
    vec3 z = 1./zoom + (1.-1./zoom)*k*vec3(.9,1.,1.1) - lip*vec3(.62,.7,.78);
    vec4 cr = see(p*z.r), cg = see(p*z.g), cb = see(p*z.b);
    vec3 a = vec3(cr.a,cg.a,cb.a);
    vec3 c = body*(1.-a)+vec3(cr.r,cg.g,cb.b);
    // Light from the top left; glass also gathers it on the far side.
    vec2 l = normalize(vec2(-.5,-.86));
    float edge = smoothstep(2.6,.2,-d), wide = smoothstep(11.,0.,-d);
    float near = pow(max(dot(n,l),0.),2.2), far = pow(max(dot(n,-l),0.),3.);
    float shade = wide*(.10+.10*max(dot(n,-l),0.))*(night>.5?.35:1.);
    c *= 1.-shade;
    c += (edge*(near*(night>.5?.85:.9)+far*(night>.5?.4:.65)) + wide*wide*near*.14);
    // A dome of light over the upper half, hardly to be seen.
    c += smoothstep(.1,-.9,p.y/half_.y)*.05*(night>.5?.8:.0);
    o = vec4(clamp(c,0.,1.),1.)*inside;
  }`;

export class Lens {
  private gl: WebGL2RenderingContext | null;
  private program: WebGLProgram | null = null;
  private strip: [number, number] = [1, 1];

  constructor(
    private canvas: HTMLCanvasElement,
    private w: number,
    private h: number,
  ) {
    const gl = (this.gl = canvas.getContext("webgl2", { premultipliedAlpha: true, antialias: false }));
    if (!gl) return;
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
      const shader = gl.createShader(type);
      if (!shader) return;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      console.error("the lens:", gl.getProgramInfoLog(program));
      return;
    }
    gl.useProgram(program);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    this.program = program;
  }

  /** The print the lens looks at: a canvas that shows `w` by `h` points. */
  look(source: HTMLCanvasElement, w: number, h: number) {
    this.strip = [w, h];
    if (this.program) this.gl?.texImage2D(this.gl.TEXTURE_2D, 0, this.gl.RGBA, this.gl.RGBA, this.gl.UNSIGNED_BYTE, source);
  }

  /** Draws what lies under the lens when its middle is at `x`. */
  draw(x: number, dark: boolean) {
    const { gl, program, canvas } = this;
    if (!gl || !program) return;
    const at = (name: string) => gl.getUniformLocation(program, name);
    const dpr = Math.max(2, window.devicePixelRatio || 1);
    const [w, h] = [Math.round(this.w * dpr), Math.round(this.h * dpr)];
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    gl.viewport(0, 0, w, h);
    gl.uniform2f(at("size"), this.w, this.h);
    gl.uniform2f(at("strip"), ...this.strip);
    gl.uniform1f(at("at"), x);
    gl.uniform1f(at("zoom"), 1.9);
    gl.uniform1f(at("night"), dark ? 1 : 0);
    const body = dark ? [0.204, 0.204, 0.22] : [1, 1, 1];
    gl.uniform3f(at("body"), body[0], body[1], body[2]);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /** Web views allow only a few of these at a time. */
  free() {
    this.gl?.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
