import { useEffect, useRef } from "react";

const SIZE = 1200;

/** The light around the moon at the first start. A screen has only a few dark greys, and a gradient as wide as this one
 *  shows as rings. So every pixel rounds a little differently, which the eye takes for the greys in between. */
export function Glow({ strong }: { strong: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const on = canvas.current?.getContext("2d");
    if (!on) return;
    const picture = on.createImageData(SIZE, SIZE);
    const half = SIZE / 2;
    for (let y = 0, at = 0; y < SIZE; y++) {
      for (let x = 0; x < SIZE; x++, at += 4) {
        const far = Math.min(1, Math.hypot(x + 0.5 - half, y + 0.5 - half) / half);
        const light = 9 * (1 - far) ** 2 * (1 + 2 * far) + 24 * Math.exp(-far * far * 26);
        picture.data[at] = picture.data[at + 1] = picture.data[at + 2] = 255;
        picture.data[at + 3] = far < 1 ? light + Math.random() - 0.5 : 0;
      }
    }
    on.putImageData(picture, 0, 0);
  }, []);
  return <canvas ref={canvas} width={SIZE} height={SIZE} className="glow" style={{ opacity: strong ? 1 : 0.55 }} aria-hidden="true" />;
}
