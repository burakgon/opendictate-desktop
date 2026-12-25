// What the app does, without a word about it: voices run into the cursor, and come out as text.

import { useEffect, useRef, type CSSProperties } from "react";
import { usePaint } from "../lib/theme";
import { colour, drawBars, NOBODY, type Bar } from "../lib/voices";
import { cx, Mark } from "./ui";

interface Part {
  who: number;
  name?: string;
  text: string;
}

const SCENES: Part[][] = [
  [{ who: 0, text: "Hi Ines, the import format is attached. If you have any questions, you can book a call with me on Friday." }],
  [
    { who: 1, name: "Kate", text: "We raise the price on 1 March, and only for new customers." },
    { who: 2, name: "Nora", text: "Then I’ll write to the others this week." },
    { who: 3, name: "Arjun", text: "And the billing system is ready by the 20th." },
  ],
];
const PITCH = 7;
/** Seconds: how long someone speaks, and how long the text then stays. */
const SPOKEN = 5.4;
const SHOWN = 3.2;

/** How loud each piece is: words are louder in the middle, and between them it is quiet. */
function loudness(parts: Part[], n: number): Bar[] {
  const all = parts.map((p) => p.text).join(" ");
  let seed = 7;
  const roll = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  return Array.from({ length: n }, (_, i) => {
    let at = Math.floor((i / n) * all.length);
    const gap = all[at] === " " || /[.,]/.test(all[at]);
    let who = 0;
    for (const p of parts) {
      who = p.who;
      if ((at -= p.text.length + 1) < 0) break;
    }
    return { who, v: gap ? 0.12 + roll() * 0.1 : 0.32 + roll() * 0.68, t: 0, line: null };
  });
}

export function Hello() {
  const box = useRef<HTMLDivElement>(null);
  const at = useRef({ scene: 0, done: 1 });
  const bars = useRef<Bar[][]>([]);

  const draw = () => {
    const el = box.current;
    const canvas = el?.querySelector("canvas");
    if (!el || !canvas?.clientWidth) return;
    const w = canvas.clientWidth;
    const n = Math.floor((w + 3) / PITCH);
    if (bars.current[0]?.length !== n) bars.current = SCENES.map((s) => loudness(s, n));
    const { scene, done } = at.current;
    const until = done * n;
    // What was said last is still settling.
    const shown = bars.current[scene].map((b, i) => (i < until ? { ...b, v: b.v * Math.min(1, (until - i) / 2.5) } : { ...b, who: NOBODY }));
    drawBars(canvas, shown, { w, h: 44, pitch: PITCH, thick: 4 });
    (el.querySelector(".beam") as HTMLElement).style.translate = `${Math.min(w, until * PITCH)}px 0`;
    el.querySelectorAll<HTMLElement>("[data-scene]").forEach((s, i) => {
      s.toggleAttribute("data-on", i === scene);
      const words = s.querySelectorAll<HTMLElement>("[data-word]");
      words.forEach((word, k) => word.toggleAttribute("data-said", i === scene && done > (k + 1.4) / (words.length + 0.4)));
    });
  };

  useEffect(() => {
    draw();
    const sized = new ResizeObserver(draw);
    sized.observe(box.current!);
    let frame = 0;
    if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      const from = performance.now() + 500;
      const step = (now: number) => {
        const secs = Math.max(0, (now - from) / 1000);
        const round = secs % (SPOKEN + SHOWN);
        at.current = { scene: Math.floor(secs / (SPOKEN + SHOWN)) % SCENES.length, done: Math.min(1, round / SPOKEN) };
        draw();
        frame = requestAnimationFrame(step);
      };
      frame = requestAnimationFrame(step);
    }
    return () => {
      sized.disconnect();
      cancelAnimationFrame(frame);
    };
  }, []);
  usePaint(draw);

  return (
    <div ref={box} className="hello" aria-hidden="true">
      <canvas />
      <i className="beam" />
      <div>
        {SCENES.map((parts, i) => (
          <div key={i} data-scene={i} className={cx(parts.length > 1 && "talk")}>
            {parts.map((p) => (
              <p key={p.who} style={{ "--c": colour(p.who) } as CSSProperties}>
                {p.name && (
                  <span data-word="">
                    <Mark who={p.who} />
                    <b style={{ color: colour(p.who, "t") }}>{p.name}</b>{" "}
                  </span>
                )}
                {p.text.split(" ").map((word, k) => (
                  <span key={k} data-word="">
                    {word}{" "}
                  </span>
                ))}
              </p>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
