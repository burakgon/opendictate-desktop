import { motion } from "motion/react";
import { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import { asTrouble, meetings, type Trouble } from "../lib/api";
import { useBriefs, useNow } from "../lib/live";
import { quick } from "../lib/move";
import { useNav } from "../lib/nav";
import { computer, keys } from "../lib/platform";
import { say } from "../lib/say";
import { Fix } from "./Fix";
import { Swap, Tells } from "./parts";
import { Button, cx, Dialog } from "./ui";

interface Recording {
  /** Starts recording and shows the new meeting. */
  record: () => Promise<void>;
  stop: () => Promise<void>;
  /** Asks for a recording made with something else. */
  open: () => Promise<void>;
  busy: boolean;
}

const Ctx = createContext<Recording | null>(null);

export function RecordingProvider({ children }: { children: ReactNode }) {
  const { go } = useNav();
  const last = useBriefs();
  const [busy, setBusy] = useState(false);
  const [trouble, setTrouble] = useState<Trouble | null>(null);

  const attempt = useCallback(async (f: () => Promise<string | null>) => {
    setBusy(true);
    try {
      const id = await f();
      if (id) go({ page: "meeting", id });
    } catch (e) {
      setTrouble(asTrouble(e));
    } finally {
      setBusy(false);
    }
  }, [go]);

  const value: Recording = {
    record: () => attempt(() => meetings.start()),
    stop: () => attempt(() => meetings.stop()),
    open: async () => {
      if (last) say("Choose a file. Long recordings take a moment to open.");
      await attempt(() => meetings.import(null));
    },
    busy,
  };
  return (
    <Ctx.Provider value={value}>
      {children}
      {trouble && (
        <Dialog
          title="That didn’t work"
          onClose={() => setTrouble(null)}
          actions={
            <>
              <Button quiet onClick={() => setTrouble(null)}>
                Close
              </Button>
              {trouble.fix && (
                <span className="does" onClick={() => setTrouble(null)}>
                  <Fix trouble={trouble} primary />
                </span>
              )}
            </>
          }
        >
          <p>{trouble.text}</p>
        </Dialog>
      )}
    </Ctx.Provider>
  );
}

export function useRecording(): Recording {
  const r = useContext(Ctx);
  if (!r) throw new Error("useRecording outside RecordingProvider");
  return r;
}

/** At the foot of the sidebar. Whether it is a call or people around a table shows by itself, so there is nothing to
 *  choose. */
export function RecordButton() {
  const { record, stop, busy } = useRecording();
  const running = useNow((n) => !!n);
  return (
    <span className={cx("record", running && "on")}>
      <Tells text={running ? "Its summary follows" : `Your microphone, and what this ${computer} plays`} keys={keys(running ? "." : "R")} at="above">
        <motion.button type="button" disabled={busy} whileTap={{ scale: 0.97 }} transition={quick} onClick={() => (running ? stop() : record())}>
          <i />
          <Swap text={running ? "Stop recording" : "Record meeting"} />
        </motion.button>
      </Tells>
    </span>
  );
}
