// People. "You" is the figure from the art of BGN Research with headphones on: somebody who listens.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, type CSSProperties } from "react";
import you from "../art/you.png";
import { quick } from "../lib/move";
import { colourOf, type Cast } from "../lib/people";
import { every } from "../lib/tick";
import { Someone } from "./icons";
import { cx } from "./ui";

/** The number of a voice without a name. */
const numbered = (name: string) => /^Speaker (\d+)$/.exec(name)?.[1];
/** That, or their letter. */
const first = (name: string) => numbered(name) ?? [...name.replace(/^(Mr|Dr|Ms|Mrs|Prof)\.? /, "")][0]?.toUpperCase() ?? "";

/** `voice` tells how loud they are right now: a ring around them moves with it. */
export function Avatar({
  who,
  size = 24,
  voice,
  over,
  more,
}: {
  who: Cast;
  size?: number;
  voice?: (() => number) | false;
  /** Which of several lies on top. */
  over?: number;
  more?: object;
}) {
  const ring = useRef<HTMLElement>(null);
  const loud = useRef(voice);
  loud.current = voice;
  useEffect(() => {
    if (!voice) return;
    let now = 0;
    return every(() => {
      now += ((loud.current ? loud.current() : 0) - now) * 0.22;
      ring.current?.style.setProperty("transform", `scale(${1.06 + now * 0.3})`);
    });
  }, [!voice]);
  const nobody = !who.known && !numbered(who.name);
  return (
    <span className={cx("face", who.me && "you", nobody && "no-one", voice && "speaks")} style={{ "--s": `${size}px`, "--who": colourOf(who.hue), zIndex: over } as CSSProperties} aria-hidden="true" {...more}>
      <i ref={ring} className="ring-of" />
      <span>
        {who.me ? (
          <>
            <img src={you} alt="" draggable={false} />
            <i className="eyes" />
          </>
        ) : (
          // Somebody who gets a name gets another letter and another colour, and both are seen to change.
          <AnimatePresence initial={false}>
            <motion.i key={first(who.name)} className="initial" initial={{ opacity: 0, scale: 0.3 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.3, transition: { duration: 0.12 } }} transition={quick}>
              {nobody ? <Someone size={size * 0.62} /> : first(who.name)}
            </motion.i>
          </AnimatePresence>
        )}
      </span>
    </span>
  );
}

/** Several of them. What `points` gives is put on each. */
export function Faces({ people, size = 22, most = 6, points }: { people: Cast[]; size?: number; most?: number; points?: (n: number) => object }) {
  const shown = people.length > most ? people.slice(0, most - 1) : people;
  return (
    <span className="faces">
      {shown.map((p, n) => (
        <Avatar key={n} who={p} size={size} over={people.length - n} more={points?.(n)} />
      ))}
      {people.length > most && (
        <span className="face rest" style={{ "--s": `${size}px` } as CSSProperties} aria-hidden="true">
          <span>+{people.length - most + 1}</span>
        </span>
      )}
    </span>
  );
}
