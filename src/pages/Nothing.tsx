// What somebody sees who has no meetings yet.

import { motion } from "motion/react";
import { Issues } from "../components/Issues";
import { breathes, Moon } from "../components/Moon";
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
  return (
    <Page>
      <div className="first">
        <Issues page="meetings" />
        <div className="starts">
          <motion.span {...rise(0)}>
            <Moon tile size={104} rows={15} goal={breathes()} live opens step={0.05} />
          </motion.span>
          <motion.h1 {...rise(2)}>Record your first meeting</motion.h1>
          <motion.p {...rise(3)}>OpenDictate hears the call and you, and writes everything down. No bot joins, so let the others know.</motion.p>
          <motion.span {...rise(4)}>
            <button type="button" className="push" disabled={busy} onClick={() => record("computer")}>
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
