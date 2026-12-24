import { useEffect, useRef } from "react";
import { useEvent, type Now } from "../lib/api";
import { cx } from "./ui";

const BAR = 2;
const GAP = 2;

/** What is being heard, running towards a text cursor. */
export function Wave({ event, bars = 18, height = 18, className }: { event: "od://recording" | "od://level" | "od://mic-level"; bars?: number; height?: number; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const levels = useRef<number[]>([]);
  const width = bars * (BAR + GAP) + 6;

  const draw = () => {
    const c = canvas.current;
    const g = c?.getContext("2d");
    if (!c || !g) return;
    const scale = window.devicePixelRatio || 1;
    if (c.width !== Math.round(width * scale)) {
      c.width = Math.round(width * scale);
      c.height = Math.round(height * scale);
    }
    const style = getComputedStyle(c);
    g.setTransform(scale, 0, 0, scale, 0, 0);
    g.clearRect(0, 0, width, height);
    g.fillStyle = style.color;
    for (let i = 0; i < bars; i++) {
      const v = levels.current[levels.current.length - bars + i] ?? 0;
      const h = Math.max(2, Math.round((v * (height - 2)) / 2) * 2);
      g.globalAlpha = v > 0.04 ? 0.35 + 0.65 * ((i + 1) / bars) : 0.25;
      g.fillRect(i * (BAR + GAP), (height - h) / 2, BAR, h);
    }
    g.globalAlpha = 1;
    g.fillStyle = style.getPropertyValue("--red");
    const x = bars * (BAR + GAP) + 1;
    g.fillRect(x, 0, 2, height);
    g.fillRect(x - 1, 0, 4, 1.5);
    g.fillRect(x - 1, height - 1.5, 4, 1.5);
  };

  useEffect(draw, []);
  useEvent<Now | number | null>(event, (e) => {
    if (e === null) return;
    const v = typeof e === "number" ? Math.min(1, Math.sqrt(Math.max(0, e)) * 3.2) : e.paused ? 0 : Math.max(e.muted ? 0 : e.mic, e.system);
    levels.current = [...levels.current.slice(1 - bars), v];
    draw();
  });

  return <canvas ref={canvas} aria-hidden="true" className={cx("shrink-0", className)} style={{ width, height }} />;
}
