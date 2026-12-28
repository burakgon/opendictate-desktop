// People who talk: some around a table, the others on the screen at its end. OpenDictate lies in the middle and hears all of
// them. What somebody says flies to it and becomes a line of its moon, in their colour. When they are done, the moon is
// full, and that is what their meeting looks like from then on.

import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { Avatar } from "../../components/Avatar";
import { Moon, type Goal } from "../../components/Moon";
import { cx } from "../../components/ui";
import { quick, soft } from "../../lib/move";
import { barOf, castOfNames, inkOf } from "../../lib/people";
import { light } from "../../lib/theme";
import { calm } from "../../lib/tick";
import { murmur } from "../../strip/shown";
import { Bar } from "./Bar";

export type Goes = "before" | "talks" | "done";

const [KATE, NORA, PRIYA, YOU, ARJUN] = castOfNames(["Kate", "Nora", "Priya", "Me", "Arjun"]);
const WHO = [NORA, PRIYA, YOU, KATE, ARJUN];
/** Who of them is there, and who is on the screen. */
const FAR = 3;
/** Who says something, one after the other, and how much. Each of it is a line of the moon. */
const SAYS: [who: number, long: number][] = [
  [2, 0.7],
  [0, 0.92],
  [0, 0.62],
  [3, 1],
  [3, 0.84],
  [1, 0.56],
  [4, 0.95],
  [2, 0.72],
  [0, 0.8],
];
/** Seconds that one of it takes, and how long it flies. */
const [TAKES, FLIES] = [0.43, 0.5];
const TODO = [
  { who: PRIYA, what: "Send Lena the offer", due: "tomorrow" },
  { who: NORA, what: "Buy two early tickets for Lisbon", due: "Friday" },
];

/** `small`: beside the button that begins one. There it is quiet, with a moon that is full, until somebody comes near. */
export function Gathering({ goes, small }: { goes: Goes; small?: boolean }) {
  const day = light.use();
  const box = useRef<HTMLDivElement>(null);
  const [said, setSaid] = useState(-1);
  /** Lines on their way, and how many of them have arrived. */
  const [air, setAir] = useState<{ n: number; from: [number, number]; to: [number, number]; wide: number }[]>([]);
  const [lit, setLit] = useState(small || goes === "done" ? SAYS.length : 0);
  const since = useRef(0);
  const talks = goes === "talks";

  /** From the mouth of whoever says it to the place it gets in the moon. */
  const throws = useCallback((n: number) => {
    const all = box.current?.getBoundingClientRect();
    const face = box.current?.querySelector(`.sits:nth-of-type(${SAYS[n][0] + 1})`)?.getBoundingClientRect();
    const moon = box.current?.querySelector(".hears canvas")?.getBoundingClientRect();
    if (!all || !face || !moon) return;
    const k = all.width / box.current!.offsetWidth || 1;
    const r = moon.width / k / 2;
    const y = -r + ((n + 0.5) / SAYS.length) * r * 2;
    const half = Math.sqrt(r * r - y * y);
    const at = (x: number, y: number): [number, number] => [(x - all.left) / k, (y - all.top) / k];
    setAir((l) => [...l, { n, from: at(face.left + face.width / 2, face.top + face.height / 2), to: [at(moon.left, 0)[0] + r - half, at(0, moon.top)[1] + r + y], wide: half * 2 * SAYS[n][1] }]);
  }, []);

  useEffect(() => {
    setAir([]);
    if (!talks) {
      setSaid(-1);
      return setLit(small || goes === "done" ? SAYS.length : 0);
    }
    if (calm()) return setLit(SAYS.length);
    setLit(0);
    since.current = performance.now();
    const all = SAYS.flatMap((_, n) => [
      window.setTimeout(() => setSaid(n), 180 + n * TAKES * 1000),
      window.setTimeout(() => throws(n), 180 + (n + 0.62) * TAKES * 1000),
      // The line of the moon is there when it arrives, and it only has to go out.
      window.setTimeout(() => setLit(n + 1), 180 + ((n + 0.62) * TAKES + FLIES * 0.66) * 1000),
    ]);
    all.push(window.setTimeout(() => setSaid(-1), 180 + SAYS.length * TAKES * 1000));
    return () => all.forEach((t) => window.clearTimeout(t));
  }, [goes]);

  const loud = () => murmur((performance.now() - since.current) / 1000 + 1.2).level;
  const goal = useMemo<Goal>(() => (i) => (i < lit ? { v: SAYS[i][1], colour: barOf(WHO[SAYS[i][0]].hue) } : { v: 0, colour: barOf(WHO[SAYS[i][0]].hue) }), [day, lit]);
  const done = goes === "done";
  const speaks = said >= 0 ? SAYS[said][0] : -1;
  return (
    <div ref={box} className={cx("gathering", small && "of-few", done && "is-over")} aria-hidden="true">
      {/* The people stay. They only move from their places to where it says who was there. */}
      {WHO.map((p, i) => (
        <motion.span key={p.name} layout={!small} className={cx("sits", `n${i}`, i >= FAR && "far", done && "was-there")} style={{ "--n": i, zIndex: 3 + WHO.length - i } as CSSProperties} transition={{ ...soft, delay: done ? i * 0.03 : 0 }}>
          <Avatar who={p} size={small ? 28 : done ? 24 : 46} voice={speaks === i && loud} />
        </motion.span>
      ))}
      <motion.span layout={!small} className={cx("hears", done && "was-there")} transition={soft}>
        <Moon tile size={small ? 38 : 62} rows={SAYS.length} goal={goal} of={goal} stiff={260} step={talks ? 0 : 0.04} />
      </motion.span>
      <AnimatePresence>
        {air.map((a) => (
          <motion.i
            key={a.n}
            className="flies"
            style={{ background: barOf(WHO[SAYS[a.n][0]].hue) }}
            initial={{ x: a.from[0], y: a.from[1], width: 4, opacity: 0 }}
            animate={{ x: a.to[0], y: a.to[1], width: a.wide, opacity: [0, 1, 1] }}
            exit={{ opacity: 0, transition: { duration: 0.16 } }}
            transition={{ duration: FLIES, x: { duration: FLIES, ease: [0.5, 0, 0.15, 1] }, y: { duration: FLIES, ease: [0.3, 0.1, 0.2, 1] }, width: { duration: FLIES * 0.6, delay: FLIES * 0.4, ease: "easeOut" }, opacity: { duration: FLIES, times: [0, 0.3, 1] } }}
            onAnimationComplete={() => setAir((l) => l.filter((x) => x.n !== a.n))}
          />
        ))}
      </AnimatePresence>
      <AnimatePresence initial={false}>
        {!done ? (
          <motion.div key="talk" className="talk" exit={{ opacity: 0, transition: { duration: 0.18 } }} initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
            <div className="at-table" />
            <div className="far-side">
              <i />
              <i />
            </div>
            {!small && (
              <>
                <small className="in-room">In the room</small>
                <small className="on-call">On the call</small>
              </>
            )}
          </motion.div>
        ) : (
          <motion.div key="came" className="other of-it" initial={{ opacity: 0, y: 16, scale: 0.98 }} animate={{ opacity: 1, y: 0, scale: 1 }} transition={soft}>
            <Bar title="OpenDictate" />
            <div className="came">
              <div>
                <motion.b initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ ...soft, delay: 0.1 }}>
                  Pro price, support hire, Lisbon
                </motion.b>
                <motion.small initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 0.3 }}>
                  Nora, Priya, you, Kate and Arjun · 42 min
                </motion.small>
                <motion.p initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ ...soft, delay: 0.42 }}>
                  The Pro plan goes to 15 dollars for new customers in March. Lena gets the offer for the support role.
                </motion.p>
                <ul>
                  {TODO.map((t, i) => (
                    <motion.li key={t.what} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ ...quick, delay: 0.62 + i * 0.12 }}>
                      <i /> {t.what}
                      <small>
                        <span style={{ color: inkOf(t.who.hue) }}>{t.who.name}</span>, {t.due}
                      </small>
                    </motion.li>
                  ))}
                </ul>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
