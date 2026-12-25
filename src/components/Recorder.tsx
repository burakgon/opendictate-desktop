import { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import { asTrouble, meetings, type MeetingKind, type Trouble } from "../lib/api";
import { clock } from "../lib/format";
import { useBriefs, useNow } from "../lib/live";
import { useNav } from "../lib/nav";
import { computer, keys } from "../lib/platform";
import { Fix } from "./Fix";
import { Tick } from "./icons";
import { Button, Dialog, Glass, MenuItem, MenuLine, Popover, useSay } from "./ui";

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
  const say = useSay();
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
              <Button onClick={() => setTrouble(null)}>Close</Button>
              {trouble.fix && (
                <span className="control" onClick={() => setTrouble(null)}>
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

/** At the foot of the sidebar: starts a recording, or shows the one that is running. */
export function RecordButton() {
  const { record, open, busy, company, setCompany } = useRecording();
  const { go } = useNav();
  const running = useNow((n) => n?.id);
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  if (running)
    return (
      <div className="record on">
        <Glass />
        <button type="button" className="go" aria-label="Show the recording" onClick={() => go({ page: "meeting", id: running })}>
          <i />
          {clock(secs)}
        </button>
      </div>
    );
  return (
    <div className="record">
      <Glass />
      <Popover
        className="recorder"
        most={640}
        button={(props) => (
          <button type="button" className="go" aria-haspopup="menu" disabled={busy} {...props}>
            <i />
            Record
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
              <MenuItem keys={keys("R")} note={`What this ${computer} plays, and your microphone`} onClick={() => start("computer")}>
                A call
              </MenuItem>
              <button type="button" role="menuitemcheckbox" className="also" aria-checked={company} onClick={() => setCompany(!company)}>
                <span className="box">
                  <Tick />
                </span>
                <span>Others sit in the room with me</span>
              </button>
              <MenuItem keys={keys("Shift+R")} note="Your microphone, for everyone around it" onClick={() => start("room")}>
                A meeting in the room
              </MenuItem>
              <MenuLine />
              <MenuItem
                keys={keys("O")}
                onClick={() => {
                  close();
                  open();
                }}
              >
                Open a recording…
              </MenuItem>
              <p>Tell the others that you are recording.</p>
            </>
          );
        }}
      </Popover>
    </div>
  );
}
