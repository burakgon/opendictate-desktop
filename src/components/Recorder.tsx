import { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import { asTrouble, meetings, type MeetingKind, type Trouble } from "../lib/api";
import { clock } from "../lib/format";
import { useBriefs, useNow } from "../lib/live";
import { useNav } from "../lib/nav";
import { computer, keys } from "../lib/platform";
import { Fix } from "./Fix";
import { Down } from "./icons";
import { Wave } from "./Wave";
import { Button, Check, Dialog, MenuItem, MenuLine, Popover, useSay } from "./ui";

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
              <Fix trouble={trouble} primary />
            </>
          }
        >
          {trouble.text}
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

/** At the top right: starts a recording, or shows and ends the one that is running. */
export function Recorder() {
  const running = useNow((n) => n?.id);
  return running ? <Running id={running} /> : <Start />;
}

function Start() {
  const { record, open, busy, company, setCompany } = useRecording();
  return (
    <Popover
      align="end"
      className="w-[336px] p-1"
      button={(props) => (
        <Button {...props} busy={busy} className="pr-2">
          <span className="size-2 rounded-full bg-red" />
          Record
          <span className="text-ink-2">
            <Down size={12} />
          </span>
        </Button>
      )}
    >
      {(close) => {
        const start = (kind: MeetingKind) => {
          close();
          record(kind);
        };
        return (
          <>
            <MenuItem keys={keys("R")} onClick={() => start("computer")}>
              A call
              <span className="block text-small text-ink-2">What this {computer} plays, and your microphone</span>
            </MenuItem>
            <div className="px-2.5 pb-1">
              <Check checked={company} onChange={setCompany}>
                <span className="text-small">Others sit in the room with me</span>
              </Check>
            </div>
            <MenuItem keys={keys("Shift+R")} onClick={() => start("room")}>
              A meeting in the room
              <span className="block text-small text-ink-2">Your microphone, for everyone around it</span>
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
            <p className="px-2.5 pb-2 pt-1.5 text-small text-ink-2">Tell the others that you are recording.</p>
          </>
        );
      }}
    </Popover>
  );
}

function Running({ id }: { id: string }) {
  const { stop, busy } = useRecording();
  const { route, go } = useNav();
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const paused = useNow((n) => !!n?.paused);
  const here = route.page === "meeting" && route.id === id;
  return (
    <div className="flex items-center gap-2.5">
      <button
        type="button"
        className="flex items-center gap-2.5 rounded-md px-1.5 py-1 enabled:hover:bg-well"
        disabled={here}
        title={here ? undefined : "Show the meeting"}
        onClick={() => go({ page: "meeting", id })}
      >
        {paused ? <span className="text-ink-2">Paused</span> : <Wave event="od://recording" bars={14} height={16} />}
        <span className="min-w-[34px] text-right tabular-nums">{clock(secs)}</span>
      </button>
      <Button onClick={() => meetings.pause(!paused)}>{paused ? "Continue" : "Pause"}</Button>
      <Button busy={busy} onClick={stop}>
        <span className="size-2 rounded-[1px] bg-red" />
        Stop
      </Button>
    </div>
  );
}

