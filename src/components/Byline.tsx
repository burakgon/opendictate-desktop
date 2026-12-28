// In the bar of a page stands which models do the work of this page: what each is for, what it is called, and that another one can be
// chosen. They look like their rows in the panel they open into (src/pages/how), where everything else about the work is, too.
// Each is a button of its own, and all of them lead there.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef } from "react";
import { whenLight } from "../light/Light";
import { Cell } from "../lib/cell";
import { useBriefs, useNow, useStatus } from "../lib/live";
import { how, openHow, type Place } from "../lib/how";
import { quick } from "../lib/move";
import { calm } from "../lib/tick";
import { Sign, useDoer, type Doer } from "../pages/how/parts";
import { WAYS } from "../pages/how/ways";
import { useWorld } from "../pages/settings/parts";
import { makerOf } from "./logos";
import { called } from "./ModelPicker";
import { Swap } from "./parts";
import { cx } from "./ui";

/** Which of its models works right now, if one does. */
function useWorks(of: Place): number | null {
  const status = useStatus();
  const briefs = useBriefs();
  const records = useNow((n) => !!n && !n.paused);
  // It is written down while it is recorded, piece by piece.
  if (of === "meetings") return records || briefs?.some((b) => b.state === "transcribing") ? 0 : briefs?.some((b) => b.state === "summarizing") ? 1 : null;
  if (!status || (status.mode === "dictate") !== (of === "home")) return null;
  if (status.phase === "recording") return 0;
  return status.phase !== "processing" || status.step === "inserting" ? null : status.step === "polishing" ? 1 : 0;
}

/** Somebody points at them. Then the light above shows once more what they do. */
export const asksWho = new Cell(false);

export function Byline({ of }: { of: Place }) {
  const w = useWorld();
  const doer = useDoer();
  const works = useWorks(of);
  const open = how.use()?.of === of;
  const all = WAYS[of].steps.filter((s) => s.called).map((s) => {
    const by = doer(s.job!);
    const on = !s.on || s.on(w);
    return { job: s.job!, is: s.called!, by, on, level: on && by.works && by.can && by.level && by.level !== "default" && by.level !== "off" ? called(by.level) : "" };
  });
  // In the light above a voice becomes words, and they are put right, or a wish is done. This is who does that: the light runs
  // down over the moon, and on to here.
  const signs = useRef<(HTMLSpanElement | null)[]>([]);
  useEffect(() => {
    const shines = (i: number, delay: number) => () => {
      const el = signs.current[i];
      if (!el || calm()) return;
      const goes = { delay, duration: 1000, easing: "ease-in-out" };
      el.animate([{ scale: "1" }, { scale: "1.08", offset: 0.32 }, { scale: "1" }], goes);
      el.animate([{ opacity: 0 }, { opacity: 1, offset: 0.32 }, { opacity: 0 }], { ...goes, pseudoElement: "::after" });
    };
    if (of === "commands") return whenLight("does", shines(0, 0));
    if (of === "meetings") return;
    const ends = [whenLight("writes", shines(0, 340)), whenLight("tidies", shines(1, 60))];
    return () => ends.forEach((end) => end());
  }, [of]);
  useEffect(() => () => asksWho.set(false), []);
  return (
    <div className={cx("byline", `for-${of}`)} data-byline={of} data-lens="" onPointerEnter={() => asksWho.set(true)} onPointerLeave={() => asksWho.set(false)}>
      <div className="byline-in">
        {all.map(({ job, is, by, on, level }, i) => (
          <button
            key={job}
            type="button"
            className={cx("who-does", !on && "is-off", on && works === i && "works")}
            data-falls={i > 0 || undefined}
            aria-haspopup="dialog"
            aria-expanded={open}
            aria-label={`${is}: ${!on ? "off" : by.name || "none yet"}${level ? `, ${level}` : ""}. ${on && by.wrong ? `${by.note} ` : ""}Change`}
            onClick={(e) => openHow(of, { by: e.currentTarget })}
          >
            <span ref={(el) => void (signs.current[i] = el)} className="its-sign" data-piece={`sign-${job}`}>
              <OneSign by={by} />
            </span>
            <span className="its-says">
              <small data-piece={`does-${job}`}>{is}</small>
              <span>
                <b className={cx("its-name", on && !by.name && "to-choose")} data-piece={`name-${job}`}>
                  <Swap text={!on ? "Off" : by.name || "Choose one"} />
                </b>
                {level && (
                  <span className="its-effort">
                    <Swap text={level} />
                  </span>
                )}
              </span>
            </span>
            <svg width={13} height={13} viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="m5.2 6.3 2.8-2.8 2.8 2.8" />
              <path d="m5.2 9.7 2.8 2.8 2.8-2.8" />
            </svg>
          </button>
        ))}
      </div>
    </div>
  );
}

/** Another one comes out of the old one. */
function OneSign({ by }: { by: Doer }) {
  return (
    <AnimatePresence mode="popLayout" initial={false}>
      <motion.span key={by.coming ? "coming" : makerOf(by.model) || "nobody"} initial={{ opacity: 0, scale: 0.5 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.5, transition: { duration: 0.12 } }} transition={quick}>
        <Sign by={by} size={30} />
      </motion.span>
    </AnimatePresence>
  );
}
