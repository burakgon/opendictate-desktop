// The light in a card: whoever tries the microphone sees their own voice run into the moon.

import { useEffect, useRef, useState } from "react";
import { full, Moon } from "../components/Moon";
import { light } from "../lib/theme";
import { calm, every } from "../lib/tick";
import { Silk } from "./silk";
import { Talk } from "./talk";

/** `level`: how loud it is right now, 0 to 1. Without `on` nobody listens, and it only waits. */
export function Hears({ level, on }: { level: () => number; on: boolean }) {
  const day = light.use();
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const kept = useRef<{ talk: Talk; run: () => void } | null>(null);
  const [moon, setMoon] = useState({ x: 0, y: 0, r: 0 });
  const [plain, setPlain] = useState(false);

  useEffect(() => {
    const el = box.current!;
    const talk = new Talk();
    let silk: Silk | null = null;
    try {
      silk = new Silk(canvas.current!);
    } catch {
      setPlain(true);
    }
    let off: (() => void) | null = null;
    const run = () => {
      if (!silk) return;
      talk.calm = calm();
      off ??= every((_, dt) => {
        const goes = talk.step(dt);
        silk.draw(talk.seen);
        if (!goes) off = (off?.(), null);
      });
    };
    const room = () => {
      const [w, h] = [el.clientWidth, el.clientHeight];
      talk.place = { x: w - 60, y: h / 2, r: 36, long: Math.min(330, w - 190), high: 50 };
      setMoon({ x: w - 60, y: h / 2, r: 36 });
      silk?.fit(w, h, Math.min(2, window.devicePixelRatio || 1));
      run();
    };
    kept.current = { talk, run };
    talk.be("speaks");
    room();
    const seen = new ResizeObserver(room);
    seen.observe(el);
    return () => {
      off?.();
      seen.disconnect();
    };
  }, []);
  useEffect(() => {
    const { talk, run } = kept.current!;
    talk.day = day;
    talk.hears = on ? level : null;
    talk.wake();
    run();
  }, [on, day]);

  return (
    <div ref={box} className="hears-it" aria-hidden="true">
      <canvas ref={canvas} />
      {plain && (
        <span style={{ left: moon.x - moon.r, top: moon.y - moon.r }}>
          <Moon size={moon.r * 2} rows={15} goal={full()} />
        </span>
      )}
    </div>
  );
}
