import { motion } from "motion/react";
import { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import { asTrouble, meetings, type MeetingKind, type Trouble } from "../lib/api";
import { useBriefs, useNow } from "../lib/live";
import { quick } from "../lib/move";
import { useNav } from "../lib/nav";
import { computer, keys } from "../lib/platform";
import { say } from "../lib/say";
import { Fix } from "./Fix";
import { Down, File, Mic, Tick, Waves } from "./icons";
import { Swap } from "./parts";
import { Button, cx, Dialog, MenuItem, MenuLine, Popover } from "./ui";

interface Recording {
  /** Starts recording and shows the new meeting. */
  record: (kind: MeetingKind) => Promise<void>;
  stop: () => Promise<void>;
  /** Asks for a recording made with something else. */
  open: () => Promise<void>;
  busy: boolean;
  /** Others sit next to the user during a call. */
  company: boolean;
  setCompany: (v: boolean) => void;
}

const Ctx = createContext<Recording | null>(null);

export function RecordingProvider({ children }: { children: ReactNode }) {
  const { go } = useNav();
  const last = useBriefs();
  const [busy, setBusy] = useState(false);
  const [trouble, setTrouble] = useState<Trouble | null>(null);
  const [company, setCompany] = useState(false);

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
    record: (kind) => attempt(() => meetings.start(kind, kind === "computer" && company)),
    stop: () => attempt(() => meetings.stop()),
    open: async () => {
      if (last) say("Choose a file. Long recordings take a moment to open.");
      await attempt(() => meetings.import(null));
    },
    busy,
    company,
    setCompany,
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

/** At the foot of the sidebar: one button that records, and beside it what else there is. */
export function RecordButton() {
  const { record, stop, open, busy, company, setCompany } = useRecording();
  const running = useNow((n) => !!n);
  return (
    <span className={cx("record", running && "on")}>
      <motion.button type="button" disabled={busy} whileTap={{ scale: 0.97 }} transition={quick} onClick={() => (running ? stop() : record("computer"))}>
        <i />
        <Swap text={running ? "Stop recording" : "Record meeting"} />
      </motion.button>
      {!running && (
        <Popover
          className="ways"
          align="end"
          most={640}
          button={(props) => (
            <button type="button" className="else" aria-label="More ways to record" aria-haspopup="menu" disabled={busy} {...props}>
              <Down size={14} />
            </button>
          )}
        >
          {(close) => {
            const start = (kind: MeetingKind) => {
              close();
              record(kind);
            };
            return (
              <>
                <MenuItem icon={<Waves />} keys={keys("R")} note={`What this ${computer} plays, and your microphone`} onClick={() => start("computer")}>
                  A call
                </MenuItem>
                <button type="button" role="menuitemcheckbox" className="also" aria-checked={company} onClick={() => setCompany(!company)}>
                  <span className="box-of">{company && <Tick size={12} />}</span>
                  <span>Others sit here with me</span>
                </button>
                <MenuItem icon={<Mic />} keys={keys("Shift+R")} note="Your microphone, for everyone around it" onClick={() => start("room")}>
                  A meeting in this room
                </MenuItem>
                <MenuLine />
                <MenuItem
                  icon={<File />}
                  keys={keys("O")}
                  onClick={() => {
                    close();
                    open();
                  }}
                >
                  Open a recording…
                </MenuItem>
              </>
            );
          }}
        </Popover>
      )}
    </span>
  );
}
