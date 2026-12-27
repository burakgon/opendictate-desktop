// Sound as everybody knows it.

export const BAR = 2;
export const GAP = 2;

/** Fits a canvas to its box, in sharp pixels. */
export function fitted(canvas: HTMLCanvasElement, w: number, h: number) {
  const dpr = Math.min(3, window.devicePixelRatio || 1);
  const [pw, ph] = [Math.round(w * dpr), Math.round(h * dpr)];
  if (canvas.width !== pw || canvas.height !== ph) [canvas.width, canvas.height] = [pw, ph];
  const c = canvas.getContext("2d")!;
  c.setTransform(dpr, 0, 0, dpr, 0, 0);
  c.clearRect(0, 0, w, h);
  return c;
}

export interface Drawn {
  /** How bright a bar is, 0 to 1. */
  light: (i: number) => number;
  colour?: (i: number) => string;
  /** Moves them all, in pixels. */
  shift?: number;
}
export function bars(canvas: HTMLCanvasElement, w: number, h: number, level: ArrayLike<number>, { light, colour, shift = 0 }: Drawn) {
  const c = fitted(canvas, w, h);
  c.fillStyle = "#fff";
  for (let i = 0; i < level.length; i++) {
    const x = i * (BAR + GAP) + shift;
    if (x < -BAR || x > w) continue;
    const a = light(i);
    if (a < 0.01) continue;
    const tall = Math.max(BAR, Math.min(1, level[i]) ** 1.15 * h);
    if (colour) c.fillStyle = colour(i);
    c.globalAlpha = a;
    // `roundRect` only came with Safari 16, and macOS 12 has an older one.
    const r = BAR / 2;
    c.beginPath();
    c.arc(x + r, (h - tall) / 2 + r, r, Math.PI, 0);
    c.arc(x + r, (h + tall) / 2 - r, r, 0, Math.PI);
    c.fill();
  }
  c.globalAlpha = 1;
}
