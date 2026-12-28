// Meetings that were deleted. They wait below the list for 30 days, and come back with one click.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { api, meetings, useEvent, type Gone } from "../lib/api";
import { Cell } from "../lib/cell";
import { count, day } from "../lib/format";
import { failed, say } from "../lib/say";
import { Cover } from "./Cover";
import { Down, Trash } from "./icons";
import { titleOf } from "./Side";
import { Button, cx } from "./ui";

/** Whoever has just deleted one can look where it went. */
export const showsDeleted = new Cell(false);

/** One or more go there. Nobody is asked before, because all of it can be taken back. */
export async function remove(ids: string[], after?: () => void) {
  try {
    for (const id of ids) await meetings.delete(id);
    after?.();
    say(ids.length > 1 ? `${ids.length} meetings deleted` : "Meeting deleted", false, { name: "Undo", does: () => void Promise.all(ids.map(meetings.restore)).catch(failed) });
  } catch (e) {
    failed(e);
  }
}

export function Deleted() {
  const [all, setAll] = useState<Gone[]>([]);
  const open = showsDeleted.use();
  const load = () => void meetings.deleted().then((l) => setAll(l ?? []), console.error);
  useEffect(load, []);
  useEvent("od://meeting", load);
  const back = (g: Gone) => meetings.restore(g.brief.id).then(() => (load(), say(`“${titleOf(g.brief)}” is back`)), failed);
  const forget = async (g: Gone | null) => {
    const yes = await api.confirm(g ? `Delete “${titleOf(g.brief)}” for good?` : `Delete ${count(all.length, "meeting")} for good?`, "The summary, transcript, notes and sound can’t be brought back after that.", "Delete");
    if (yes) meetings.forget(g?.brief.id ?? null).then(load, failed);
  };
  if (!all.length) return null;
  return (
    <section className="gone-ones">
      <div className="gone-head">
        <button type="button" className="pull" aria-expanded={open} onClick={() => showsDeleted.set(!open)}>
          <Trash size={14} />
          Recently deleted
          <small>{all.length}</small>
          <Down size={14} />
        </button>
        {open && (
          <button type="button" className="text-button" onClick={() => forget(null)}>
            Delete all for good…
          </button>
        )}
      </div>
      <AnimatePresence initial={false}>
        {open && (
          <motion.ul initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 380, damping: 38, opacity: { duration: 0.16 } }}>
            <AnimatePresence initial={false}>
              {all.map((g) => (
                <motion.li key={g.brief.id} initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 420, damping: 40, opacity: { duration: 0.14 } }}>
                  <div className="gone-one">
                    <Cover b={g.brief} size={40} />
                    <span>
                      <b>{titleOf(g.brief)}</b>
                      <small>{`${day(g.brief.started)} · gone for good in ${count(g.days, "day")}`}</small>
                    </span>
                    <Button quiet className={cx("gone-now")} onClick={() => forget(g)}>
                      Delete now…
                    </Button>
                    <Button onClick={() => back(g)}>Restore</Button>
                  </div>
                </motion.li>
              ))}
            </AnimatePresence>
          </motion.ul>
        )}
      </AnimatePresence>
    </section>
  );
}
