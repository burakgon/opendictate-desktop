// The transcript in another language. What was really said is always one click away, or stands below it.

import { AnimatePresence, motion } from "motion/react";
import { Globe, Pen, Tick } from "../../components/icons";
import { Tells } from "../../components/parts";
import { Switcher } from "../../components/Switcher";
import { cx, MenuLine, Popover } from "../../components/ui";
import { hazy, quick } from "../../lib/move";

export type Shows = "own" | "other" | "both";
export interface Tongue {
  name: string;
  /** Line by line. Nothing: it is still being translated. */
  lines: string[] | null;
  shows: Shows;
}
const LIST = ["Turkish", "Spanish", "Arabic", "Chinese", "Dutch", "French", "German", "Hindi", "Italian", "Japanese", "Korean", "Polish", "Portuguese", "Russian", "Ukrainian"];

function Translate({ now, set }: { now: Tongue | null; set: (name: string | null) => void }) {
  return (
    <Popover
      align="end"
      most={360}
      className="tongues"
      button={(p) => (
        <button type="button" className={cx("pull", p["aria-expanded"] && "on")} aria-haspopup="menu" {...p}>
          <Globe size={14} /> Translate
        </button>
      )}
    >
      {(close) => (
        <>
          <p className="group-of">Read it in</p>
          {LIST.map((name) => (
            <button key={name} type="button" role="menuitemradio" aria-checked={now?.name === name} onClick={() => (close(), set(name))}>
              <span className="ticks">{now?.name === name && <Tick size={14} />}</span>
              <span>{name}</span>
            </button>
          ))}
          {now && (
            <>
              <MenuLine />
              <button type="button" role="menuitem" onClick={() => (close(), set(null))}>
                <span className="ticks" />
                <span>Remove the translation</span>
              </button>
            </>
          )}
        </>
      )}
    </Popover>
  );
}

/** Above the words: what can be done with them, and in which language they are read. */
export function Reads({ tongue, by, set, choose, edit }: { tongue: Tongue | null; by: string; set: (s: Shows) => void; choose: (name: string | null) => void; edit: () => void }) {
  return (
    <div className="reads-in">
      <div>
        <AnimatePresence initial={false}>
          {tongue && (
            <motion.span key="reads" className="reads-which" initial={{ opacity: 0, scale: 0.9, ...hazy(4) }} animate={{ opacity: 1, scale: 1, ...hazy(0), transitionEnd: { filter: "none" } }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={quick}>
              <Switcher
                label="Language of the transcript"
                even={false}
                value={tongue.shows}
                set={set}
                options={[
                  { value: "own", name: "Original" },
                  { value: "other", name: tongue.name },
                  { value: "both", name: "Both" },
                ]}
              />
              <small>{tongue.lines ? `Translated by ${by}` : "Translating…"}</small>
            </motion.span>
          )}
        </AnimatePresence>
        <span className="does-it">
          <Translate now={tongue} set={choose} />
          <Tells text="Correct what was misheard" at="end">
            <button type="button" className="pull" onClick={edit}>
              <Pen size={14} /> Edit
            </button>
          </Tells>
        </span>
      </div>
    </div>
  );
}
