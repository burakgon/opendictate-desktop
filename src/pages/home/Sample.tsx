// How a command goes, in three lines: what was selected, what is said, and what is there then. The light above the page says it
// (light/Light.tsx). Once it was said, a light goes over the last line, and there it is.

import { animate } from "motion/react";
import { useLayoutEffect, useRef, type ReactNode } from "react";
import { calm } from "../../lib/tick";
import { EXAMPLES, type Example } from "./examples";

/** Seconds until the light has gone over the text. */
const PASSES = 0.7;

/** As tall as the longest of them: nothing below it moves when another one is chosen. */
const Tallest = ({ of }: { of: (x: Example) => string }) => EXAMPLES.map((x) => <p key={x.id} className="holds-room" aria-hidden="true">{of(x)}</p>);

/** `said`: what is asked for was said. `children`: what can be said. */
export function Sample({ x, said, children }: { x: Example; said: boolean; children: ReactNode }) {
  const box = useRef<HTMLDListElement>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const came = (v: number) => el.style.setProperty("--came", v.toFixed(4));
    came(said && calm() ? 1 : 0);
    if (!said || calm()) return;
    const goes = animate(0, 1, { duration: PASSES, ease: [0.4, 0, 0.3, 1], onUpdate: came });
    return () => goes.stop();
  }, [x, said]);
  return (
    <dl ref={box} className="goes-so" data-said={said || undefined}>
      <div>
        <dt>You select</dt>
        <dd>
          <Tallest of={(x) => x.text} />
          <p>{x.text ? <mark>{x.text}</mark> : <span className="nothing">Nothing. Then it writes something new.</span>}</p>
        </dd>
      </div>
      <div className="is-said">
        <dt>You say</dt>
        <dd>{children}</dd>
      </div>
      <div className="is-there">
        <dt>You get</dt>
        <dd>
          <Tallest of={(x) => x.made} />
          <p className="made">{x.made}</p>
          <i className="passes" aria-hidden="true" />
        </dd>
      </div>
    </dl>
  );
}
