// Beside the pages: everything there is, how to find it, and the button that records.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, type ReactNode } from "react";
import maker from "../art/maker.png";
import { api, type Brief } from "../lib/api";
import { useCell } from "../lib/cell";
import { clock, day, length, time } from "../lib/format";
import { sayKey } from "../lib/keys";
import { useBriefs, useNow } from "../lib/live";
import { quick } from "../lib/move";
import { TABS, useNav, type Tab } from "../lib/nav";
import { isMac, keys } from "../lib/platform";
import { player } from "../lib/player";
import { useStore } from "../lib/store";
import { Cover } from "./Cover";
import { Back, Chip, Gear, Info, Logo, Mic, People, Plus, Search, Wand, Waves } from "./icons";
import { News } from "./News";
import { Swap, Tells } from "./parts";
import { RecordButton, useRecording } from "./Recorder";
import { openSearch } from "./Search";
import { cx } from "./ui";

/** What a meeting is called before it has a title. */
export function titleOf(b: Pick<Brief, "title" | "state" | "kind">): string {
  if (b.title) return b.title;
  if (b.state === "recording") return "New meeting";
  return b.kind === "file" ? "Recording" : "Meeting";
}

/** What stands below the title: when it was and how long, or what is still being done. */
export function about(b: Brief): string {
  switch (b.state) {
    case "recording":
      return "Recording";
    case "transcribing":
      return b.secs ? "Being written down…" : "The file is being read…";
    case "summarizing":
      return "Being summed up…";
    case "failed":
      return b.secs ? "Not written down yet" : "The file couldn’t be read";
    default: {
      const on = day(b.started);
      // For last year's meetings nobody needs the time, and there is no room for it.
      return `${/\d{4}/.test(on) ? on : `${on}, ${time(b.started)}`} · ${length(b.secs)}`;
    }
  }
}

const Glide = ({ id = "here" }: { id?: string }) => <motion.span layoutId={id} className="glide" transition={quick} />;
/** Rows make room when they come and close it when they go. */
const room = {
  initial: { height: 0, opacity: 0, overflow: "hidden" },
  animate: { height: "auto", opacity: 1, transitionEnd: { overflow: "visible" } },
  exit: { height: 0, opacity: 0, overflow: "hidden" },
  transition: { type: "spring", stiffness: 420, damping: 40 },
} as const;

function Running() {
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const paused = useNow((n) => !!n?.paused);
  return <small className={cx(!paused && "is-live")}>{`${paused ? "Paused" : "Recording"} · ${clock(secs)}`}</small>;
}

/** WebKit doesn't focus what is clicked. From here the arrow keys go on through the list. */
const takes = (e: { currentTarget: HTMLElement }) => e.currentTarget.focus({ preventScroll: true });

function Row({ b, here }: { b: Brief; here: boolean }) {
  const { go } = useNav();
  const is = useNow((n) => n?.id === b.id);
  const plays = useCell(player, (p) => p.id === b.id && p.playing);
  const box = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (here) box.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [here]);
  const title = titleOf(b);
  return (
    <button ref={box} type="button" className={cx("row", here && "on")} aria-current={here || undefined} aria-label={plays ? `${title}, playing` : undefined} onClick={(e) => (takes(e), go({ page: "meeting", id: b.id }))}>
      {here && <Glide />}
      <Cover b={b} />
      <span className="two">
        <b>
          <Swap text={title} />
        </b>
        {is ? <Running /> : <small>{about(b)}</small>}
      </span>
    </button>
  );
}

function Meetings({ current }: { current: string | null }) {
  const { route, go } = useNav();
  const { open, busy } = useRecording();
  const { settings } = useStore();
  const briefs = useBriefs();
  const words = route.page === "dictations";
  return (
    <>
      <button type="button" className="find" onClick={() => openSearch()}>
        <Search />
        <span>Search or ask</span>
        <kbd>{keys("K")}</kbd>
      </button>
      <button type="button" className={cx("way", words && "on")} aria-current={words || undefined} onClick={(e) => (takes(e), go({ page: "dictations" }))}>
        {words && <Glide />}
        <Mic />
        <span>Dictation</span>
        <kbd>{sayKey(settings.hotkeys.dictate)}</kbd>
      </button>
      <h2 className="over-list">
        Meetings
        <Tells text="Open a recording…" keys={keys("O")} at="end">
          <button type="button" className="icon" aria-label="Open a recording…" disabled={busy} onClick={open}>
            <Plus />
          </button>
        </Tells>
      </h2>
      <div className="list">
        {briefs && (
          <AnimatePresence initial={false}>
            {briefs.map((b) => (
              <motion.div key={b.id} {...room}>
                <Row b={b} here={!words && current === b.id} />
              </motion.div>
            ))}
            {!briefs.length && (
              <motion.p key="none" className="quiet" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.1 } }}>
                Record a call, or people around a table. Its summary appears here.
              </motion.p>
            )}
          </AnimatePresence>
        )}
      </div>
      <News />
      <div className="foot">
        <RecordButton />
        <Tells text="Settings" keys={keys(",")} at="above">
          <button type="button" className="icon" aria-label="Settings" onClick={() => go({ page: "settings", tab: "general" })}>
            <Gear size={18} />
          </button>
        </Tells>
      </div>
    </>
  );
}

const ICONS: Record<Tab, ReactNode> = { general: <Gear />, models: <Chip />, dictation: <Mic />, commands: <Wand />, meetings: <People />, microphone: <Waves />, about: <Info /> };
function Pages({ tab }: { tab: Tab }) {
  const { go, leave } = useNav();
  return (
    <>
      <button type="button" className="way to-back" aria-label="Back" onClick={leave}>
        <Back />
        <span>Settings</span>
        <kbd>esc</kbd>
      </button>
      <div className="list pages">
        {TABS.map((x) => (
          <button key={x.id} type="button" className={cx("way", tab === x.id && "on")} aria-current={tab === x.id || undefined} onClick={() => go({ page: "settings", tab: x.id })}>
            {tab === x.id && <Glide id="tab-here" />}
            {ICONS[x.id]}
            <span>{x.name}</span>
          </button>
        ))}
      </div>
      <button type="button" className="made" onClick={() => api.openUrl("https://bgnresearch.com")}>
        <img src={maker} width={28} height={28} alt="" draggable={false} />
        <span>
          Made by <b>BGN Research</b>
        </span>
      </button>
    </>
  );
}

export function Side({ current }: { current: string | null }) {
  const { route } = useNav();
  const at = route.page === "settings";
  const from = at ? 26 : -26;
  return (
    <nav className="side" data-tauri-drag-region>
      <div className="lights" data-tauri-drag-region>
        {!isMac && (
          <span className="brand">
            <Logo />
            OpenDictate
          </span>
        )}
      </div>
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.div key={String(at)} className="leaf" initial={{ opacity: 0, x: from }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -from, transition: { duration: 0.1 } }} transition={{ ...quick, opacity: { duration: 0.18, delay: 0.06 } }}>
          {at ? <Pages tab={route.tab} /> : <Meetings current={current} />}
        </motion.div>
      </AnimatePresence>
    </nav>
  );
}
