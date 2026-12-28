// What goes on right now is always in the same place, wherever one is: the meeting that is being recorded. On its own page
// the page shows it itself.

import { AnimatePresence, motion } from "motion/react";
import { clock } from "../lib/format";
import { useBriefs, useNow } from "../lib/live";
import { soft } from "../lib/move";
import { useNav } from "../lib/nav";
import { titleOf } from "./Side";
import { Recorder } from "../pages/meeting/Live";

export function Capsule() {
  const { route, go } = useNav();
  const id = useNow((n) => n?.id ?? null);
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const brief = useBriefs()?.find((b) => b.id === id);
  const here = !!id && !(route.page === "meeting" && route.id === id);
  return (
    <AnimatePresence>
      {here && (
        <motion.div key="runs" className="player runs" initial={{ opacity: 0, y: 30, x: "-50%", scale: 0.96 }} animate={{ opacity: 1, y: 0, x: "-50%", scale: 1 }} exit={{ opacity: 0, y: 24, x: "-50%", transition: { duration: 0.14 } }} transition={soft}>
          <div className="inner">
            <button type="button" className="to-it" onClick={() => go({ page: "meeting", id })}>
              <b>{brief ? titleOf(brief) : "New meeting"}</b>
              <small className="is-live">Recording · {clock(secs)}</small>
            </button>
            <Recorder small />
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
