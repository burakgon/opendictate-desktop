// Recordings somebody has already. They are dropped anywhere on the window, as many as one likes, or chosen from a folder. The
// moon opens for them while they come near, and closes over them.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { meetings } from "../lib/api";
import { Cell } from "../lib/cell";
import { count } from "../lib/format";
import { soft } from "../lib/move";
import { useNav } from "../lib/nav";
import { isMac } from "../lib/platform";
import { failed, say } from "../lib/say";
import { calm, ease, every } from "../lib/tick";
import { Swap } from "./parts";
import { Button } from "./ui";

/** Somebody pressed Import. */
export const taking = new Cell(false);
/** What can be read: as in src-tauri/src/meetings/import.rs. */
const READS = /\.(m4a|mp3|wav|mp4|mov|aac|flac|ogg|opus|webm|aiff|aif|caf|m4b|mka|mkv|amr|wma)$/i;
const NO = "Only audio and video can be written down";

const N = 13;
/** Lines of light, a moon. `near`: 0 far away, 1 right above it. They make room where the pointer is. */
function Mouth({ at, swallows, no }: { at: { x: number; y: number } | null; swallows: boolean; no: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const is = useRef({ at, swallows, no });
  is.current = { at, swallows, no };
  useEffect(() => {
    const el = box.current!;
    const lines = [...el.children] as HTMLElement[];
    const now = { open: 0, x: 0, y: 0, shut: 0 };
    const shape = (i: number) => Math.sqrt(1 - (((i + 0.5) / N) * 2 - 1) ** 2);
    let t = 0;
    const draw = (_: number, dt: number) => {
      t += dt;
      const r = el.getBoundingClientRect();
      const { at, swallows, no } = is.current;
      const dx = at ? at.x - r.left - r.width / 2 : 0;
      const dy = at ? at.y - r.top - r.height / 2 : 0;
      const near = at ? 1 - Math.min(1, Math.hypot(dx, dy) / 420) : 0;
      now.open += ((swallows || no ? 0 : 0.35 + near * 0.65) - now.open) * ease(dt, swallows ? 26 : 9);
      now.x += (Math.max(-1, Math.min(1, dx / 260)) * 10 - now.x) * ease(dt, 8);
      now.y += (Math.max(-1, Math.min(1, dy / 200)) * 6 - now.y) * ease(dt, 8);
      now.shut += ((swallows ? 1 : 0) - now.shut) * ease(dt, 14);
      const mid = (N - 1) / 2;
      lines.forEach((l, i) => {
        const from = i - mid;
        // The middle gives way, the others move apart.
        const away = Math.sign(from || 1) * now.open * 15 * Math.exp(-((from / 4.2) ** 2));
        const breath = calm() ? 0 : Math.sin(t * 2.1 + i * 0.5) * 0.02;
        const wide = shape(i) * (1 + now.open * 0.16 * (1 - Math.abs(from) / N) + breath + now.shut * 0.08);
        l.style.transform = `translate(${now.x.toFixed(2)}px, ${(now.y + away).toFixed(2)}px) scaleX(${wide.toFixed(4)})`;
        l.style.opacity = `${no ? 0.25 : from === 0 ? 1 - now.open : 0.78 + 0.22 * Math.max(near, now.shut)}`;
      });
    };
    return every(draw);
  }, []);
  return (
    <div ref={box} className="mouth" aria-hidden="true">
      {Array.from({ length: N }, (_, i) => (
        <i key={i} />
      ))}
    </div>
  );
}

export function Takes() {
  const { go } = useNav();
  const asked = taking.use();
  const [over, setOver] = useState<{ x: number; y: number; n: number; no: boolean } | null>(null);
  const [swallows, setSwallows] = useState(false);
  const take = (paths: string[]) => {
    setSwallows(true);
    window.setTimeout(() => {
      setSwallows(false);
      setOver(null);
      taking.set(false);
      go({ page: "meetings" });
      meetings.take(paths).then((ids) => say(ids.length > 1 ? `${ids.length} recordings are written down, one after the other` : "It is being written down"), failed);
    }, 340);
  };
  const choose = () => void meetings.choose().then((paths) => paths.length && take(paths), failed);
  const does = useRef(take);
  does.current = take;
  useEffect(() => {
    // The files that are over the window. While they move, only their place is told.
    let good: string[] = [];
    let all = 0;
    const near = ({ x, y }: { x: number; y: number }) => {
      // On a Mac it is told in points, elsewhere in pixels of the screen.
      const by = isMac ? 1 : window.devicePixelRatio;
      setOver({ x: x / by, y: y / by, n: good.length || all, no: !good.length });
    };
    const heard = getCurrentWebview().onDragDropEvent(({ payload: p }) => {
      if (p.type === "enter") {
        good = p.paths.filter((x) => READS.test(x));
        all = p.paths.length;
        // Something else, such as a word that is moved within a text.
        if (all) near(p.position);
      } else if (p.type === "over") all && near(p.position);
      else if (p.type === "leave") (all = 0), setOver(null);
      else {
        const paths = p.paths.filter((x) => READS.test(x));
        const some = p.paths.length;
        all = 0;
        if (paths.length) return does.current(paths);
        setOver(null);
        taking.set(false);
        if (some) say(NO);
      }
    });
    return () => void heard.then((stop) => stop());
  }, []);
  const there = asked || !!over || swallows;
  const first = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!asked) return;
    const before = document.activeElement;
    // What lies behind it can't be reached with the keyboard either.
    const behind = document.querySelector<HTMLElement>("main.pane > .scroll");
    if (behind) behind.inert = true;
    first.current?.querySelector("button")?.focus({ preventScroll: true });
    const key = (e: KeyboardEvent) => e.key === "Escape" && (e.stopPropagation(), taking.set(false));
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("keydown", key, true);
      if (behind) behind.inert = false;
      if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    };
  }, [asked]);
  const pane = document.querySelector("main.pane");
  if (!pane) return null;
  const title = over ? (over.no ? "That isn’t a recording" : over.n > 1 ? `Drop ${count(over.n, "recording")}` : "Drop it here") : "Drop recordings here";
  return createPortal(
    <AnimatePresence>
      {there && (
        <motion.div
          key="takes"
          ref={first}
          className="takes-in"
          data-over={!!over || undefined}
          role="dialog"
          aria-label="Import recordings"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0, transition: { duration: 0.16 } }}
          transition={{ duration: 0.16 }}
          onClick={(e) => e.target === e.currentTarget && taking.set(false)}
        >
          <motion.div className="takes-what" initial={{ y: 14, scale: 0.96 }} animate={{ y: 0, scale: 1 }} transition={soft}>
            <Mouth at={over} swallows={swallows} no={!!over?.no} />
            <h2>
              <Swap text={title} />
            </h2>
            <p>Audio or video, as many as you like. Each becomes a meeting, with who said what and a summary.</p>
            <div className="takes-does">
              <Button onClick={choose}>Choose files…</Button>
              <Button quiet onClick={() => taking.set(false)}>
                Cancel
              </Button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>,
    pane,
  );
}
