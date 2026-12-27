// What somebody sees who has no meetings yet.

import { motion } from "motion/react";
import { useState } from "react";
import { Issues } from "../components/Issues";
import { breathes, Moon, rests } from "../components/Moon";
import { Page } from "../components/Page";
import { useRecording } from "../components/Recorder";
import { Keys } from "../components/ui";
import { rise } from "../lib/move";
import { useStore } from "../lib/store";
import { shares } from "./settings/Dictation";

export function Nothing() {
  const { record, open, busy } = useRecording();
  const { settings: s, system } = useStore();
  const holds = s.hotkeys.dictate_mode === "hold" && !shares(s);
  // It listens as soon as somebody comes near the button. Until then it rests.
  const [near, setNear] = useState(false);
  const wakes = (is: boolean) => () => setNear(is);
  return (
    <Page>
      <div className="first">
        <Issues page="meetings" />
        <div className="starts">
          <motion.span {...rise(0)}>
            <Moon tile size={104} rows={15} goal={near ? breathes() : rests()} of={near} live={near} opens step={near ? 0 : 0.05} />
          </motion.span>
          <motion.h1 {...rise(2)}>Record your first meeting</motion.h1>
          <motion.p {...rise(3)}>A call, or people around a table: OpenDictate hears everybody and writes it down. No bot joins, so let the others know.</motion.p>
          <motion.span {...rise(4)}>
            <button type="button" className="push" disabled={busy} onClick={record} onPointerEnter={wakes(true)} onPointerLeave={wakes(false)} onFocus={wakes(true)} onBlur={wakes(false)}>
              <i className="dot" /> Record a meeting
            </button>
          </motion.span>
          <motion.span {...rise(5)}>
            <button type="button" className="text-button" disabled={busy} onClick={open}>
              Open a recording…
            </button>
          </motion.span>
        </div>
        <motion.p className="bye" {...rise(7)}>
          To dictate, {holds ? "hold" : "tap"} <Keys accel={s.hotkeys.dictate} os={system?.environment.os} /> in any app.
        </motion.p>
      </div>
    </Page>
  );
}
