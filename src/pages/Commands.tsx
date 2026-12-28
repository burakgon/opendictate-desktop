// What can be done with a text by saying it, and what is asked for so often that it was given a name.

import { AnimatePresence, motion } from "motion/react";
import { useCallback, useRef, useState } from "react";
import { Issues } from "../components/Issues";
import { Page } from "../components/Page";
import { Pen, Plus } from "../components/icons";
import { useLess } from "../components/parts";
import { Rows } from "../components/Rows";
import { Switcher } from "../components/Switcher";
import { Top } from "../components/Top";
import { Area, Button, cx, Dialog, Keys, Notice, Text } from "../components/ui";
import type { QuickAction } from "../lib/api";
import { quick, rise } from "../lib/move";
import { useNav } from "../lib/nav";
import { trayName } from "../lib/platform";
import { useStore } from "../lib/store";
import { TILES, tileOf } from "../lib/tiles";
import { EXAMPLES } from "./home/examples";
import { Sample } from "./home/Sample";
import { shares } from "./settings/Keys";

export function CommandsPage() {
  const { settings: s, system, update } = useStore();
  const { go } = useNav();
  /** Which one is changed, or a new one. */
  const [edits, setEdits] = useState<QuickAction | null>(null);
  const list = s.command.quick_actions;
  const keep = (a: QuickAction) => {
    setEdits(null);
    update((s) => {
      const at = s.command.quick_actions.findIndex((x) => x.id === a.id);
      if (at < 0) s.command.quick_actions.push(a);
      else s.command.quick_actions[at] = a;
    });
  };
  const drop = (a: QuickAction) => {
    setEdits(null);
    update((s) => void (s.command.quick_actions = s.command.quick_actions.filter((x) => x.id !== a.id)));
  };
  const [x, setX] = useState(EXAMPLES[0]);
  const [turn, setTurn] = useState(0);
  /** What was asked for the last time was said. */
  const [said, setSaid] = useState(-1);
  const says = useCallback(() => setSaid(turn), [turn]);
  const shows = (id: string) => (setX(EXAMPLES.find((x) => x.id === id)!), setTurn((n) => n + 1));
  const both = shares(s);
  const holds = both || s.hotkeys.command_mode === "hold";
  // The fourth has no room in a small window.
  const box = useRef<HTMLDivElement>(null);
  const three = useLess(box, 640);
  return (
    <Page name="commands" title="Commands" by="commands" star>
      <article className="page home">
        <motion.div {...rise(0)}>
          <Top
            title={
              s.command.enabled ? (
                <>
                  Change text by saying how
                </>
              ) : (
                "Change text by saying how"
              )
            }
            text={
              s.command.enabled ? (
                <>
                  Select it in any app, {holds ? "hold" : "tap"} <Keys accel={both ? s.hotkeys.dictate : s.hotkeys.command} os={system?.environment.os} /> and say what to do. {holds ? "Let go" : "Tap again"}, and it’s replaced.
                </>
              ) : (
                "Select it in any app and say what to do. It’s replaced."
              )
            }
            light={{ kind: "asks", texts: [x.name], turn, said: says }}
          />
        </motion.div>
        {!s.command.enabled && (
          <Notice plain title="Commands are switched off" action={<Button onClick={() => go({ page: "settings", tab: "keys", find: "commands" })}>Switch on…</Button>} />
        )}
        <Issues page="dictations" />
        <motion.div ref={box} className="wishes-for" {...rise(1)}>
          <h3>For example</h3>
          <Sample x={x} said={said === turn}>
            <Switcher again even={!three} label="What you can say" value={x.id} set={shows} options={(three ? EXAMPLES.slice(0, 3) : EXAMPLES).map((x) => ({ value: x.id, name: x.name }))} />
          </Sample>
        </motion.div>
        <motion.section className="day" {...rise(2)}>
          <h2>
            Without speaking
            <small>{s.general.show_tray_icon ? `Select text, then pick one from the ${trayName}` : "Other apps and scripts can start them"}</small>
            <button type="button" className="pull" onClick={() => setEdits({ id: `own-${Date.now().toString(36).slice(-4)}`, name: "", prompt: "", icon: "" })}>
              <Plus size={13} /> New command
            </button>
          </h2>
          <Rows>
            <ul>
              <AnimatePresence mode="popLayout" initial={false}>
                {list.map((a) => {
                  const t = tileOf(a);
                  return (
                    <motion.li key={a.id} layout="position" initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, transition: { duration: 0.12 } }} transition={quick}>
                      <div className="took">
                        <button type="button" className="take" onClick={() => setEdits(a)}>
                          <span className={cx("tint", t.tint)}>{t.icon}</span>
                          <span className="one-line">
                            <b>{a.name || "Untitled"}</b>
                            <small>{a.prompt}</small>
                          </span>
                          <Pen size={14} />
                        </button>
                      </div>
                    </motion.li>
                  );
                })}
              </AnimatePresence>
            </ul>
          </Rows>
        </motion.section>
      </article>
      {edits && <Edit a={edits} known={list.some((x) => x.id === edits.id)} keep={keep} drop={drop} close={() => setEdits(null)} />}
    </Page>
  );
}

function Edit({ a, known, keep, drop, close }: { a: QuickAction; known: boolean; keep: (a: QuickAction) => void; drop: (a: QuickAction) => void; close: () => void }) {
  const [now, set] = useState(a);
  const tile = tileOf(now);
  const can = !!now.name.trim() && !!now.prompt.trim();
  return (
    <Dialog
      title={known ? "Change the command" : "New command"}
      onClose={close}
      actions={
        <>
          {known && (
            <Button quiet className="apart" onClick={() => drop(a)}>
              Delete
            </Button>
          )}
          <Button quiet onClick={close}>
            Cancel
          </Button>
          <Button primary disabled={!can} onClick={() => keep({ ...now, name: now.name.trim(), prompt: now.prompt.trim() })}>
            Save
          </Button>
        </>
      }
    >
      <div className="edits">
        <motion.span key={tile.id} className={cx("tint", tile.tint)} initial={{ scale: 0.8 }} animate={{ scale: 1 }} transition={{ type: "spring", stiffness: 520, damping: 22 }}>
          {tile.icon}
        </motion.span>
        <Text className="wide" autoFocus={!known} value={now.name} placeholder="Its name" aria-label="Its name" onChange={(e) => set({ ...now, name: e.target.value })} />
      </div>
      <div className="signs" role="radiogroup" aria-label="Its picture">
        {TILES.map((t) => (
          <button key={t.id} type="button" role="radio" aria-checked={t === tile} aria-label={t.name} className={cx("icon", t === tile && "on")} onClick={() => set({ ...now, icon: t.id })}>
            {t.icon}
          </button>
        ))}
      </div>
      <Area minRows={3} value={now.prompt} placeholder="What to do with the text, as you would say it: “Say the same in half as many words.”" aria-label="What to do with the text" onChange={(e) => set({ ...now, prompt: e.target.value })} />
    </Dialog>
  );
}
