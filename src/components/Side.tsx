// Beside the pages: the four places there are, and what is being written down right now.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, type ReactNode } from "react";
import type { Brief } from "../lib/api";
import { useCell } from "../lib/cell";
import { clock, day, length, time } from "../lib/format";
import { useBriefs, useNow } from "../lib/live";
import { quick } from "../lib/move";
import { useNav, type Route } from "../lib/nav";
import { isMac, keys } from "../lib/platform";
import { player } from "../lib/player";
import { Cover } from "./Cover";
import { BookSolid, GearSolid, HomeSolid, Logo, PeopleSolid, Search, StarSolid } from "./icons";
import { News } from "./News";
import { Swap } from "./parts";
import { fromHere, openSearch } from "./Search";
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
      return b.kind === "file" && !b.secs ? "Waits for its turn" : b.part ? `Being written down… ${Math.floor(b.part * 100)}%` : "Being written down…";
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

export function Running() {
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const paused = useNow((n) => !!n?.paused);
  return <small className={cx(!paused && "is-live")}>{`${paused ? "Paused" : "Recording"} · ${clock(secs)}`}</small>;
}

/** WebKit doesn't focus what is clicked. From here the arrow keys go on through the list. */
const takes = (e: { currentTarget: HTMLElement }) => e.currentTarget.focus({ preventScroll: true });

/** A meeting that is being recorded or worked on. */
function Row({ b, here }: { b: Brief; here: boolean }) {
  const { go } = useNav();
  const is = useNow((n) => n?.id === b.id);
  const secs = useNow((n) => (n?.id === b.id ? Math.floor(n.secs) : 0));
  const plays = useCell(player, (p) => p.id === b.id && p.playing);
  const box = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (here) box.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [here]);
  // Before it has a name, what is being done tells more.
  const title = b.title || is ? titleOf(b) : about(b);
  return (
    <button ref={box} type="button" className={cx("row", here && "on")} aria-current={here || undefined} aria-label={plays ? `${title}, playing` : undefined} title={`${title}\n${about(b)}`} onClick={(e) => (takes(e), go({ page: "meeting", id: b.id }))}>
      {here && <Glide />}
      <Cover b={b} size={18} />
      <b>
        <Swap text={title} />
      </b>
      {is && <small className="is-live">{clock(secs)}</small>}
    </button>
  );
}

const WAYS: { to: Route; name: string; icon: ReactNode }[] = [
  { to: { page: "home" }, name: "Home", icon: <HomeSolid /> },
  { to: { page: "meetings" }, name: "Meetings", icon: <PeopleSolid /> },
  { to: { page: "commands" }, name: "Commands", icon: <StarSolid /> },
  { to: { page: "words" }, name: "Words", icon: <BookSolid /> },
];
/** What is being recorded isn't listed: it is at the top of the page, and its bar is below. It comes into the lists once it is over. */
export const over = (b: Brief) => b.state !== "recording";
export const works = (b: Brief) => b.state === "transcribing" || b.state === "summarizing";
/** So many at the same time. The others are on their page. */
const MOST = 4;

export function Side({ current }: { current: string | null }) {
  const { route, go, sets } = useNav();
  const briefs = useBriefs();
  const shown = (briefs ?? []).filter(works).slice(0, MOST);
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
      <button type="button" className="find" onClick={(e) => (fromHere(e.currentTarget), openSearch())}>
        <Search size={15} />
        <span>Search</span>
        <kbd>{keys("K")}</kbd>
      </button>
      {WAYS.map((w) => {
        // Whoever is in a meeting that isn't shown below is among the meetings.
        const here = route.page === w.to.page || (w.to.page === "meetings" && route.page === "meeting" && !shown.some((b) => b.id === current));
        return (
          <button key={w.name} type="button" data-way={w.to.page} className={cx("way", here && "on")} aria-current={here || undefined} onClick={(e) => (takes(e), go(w.to))}>
            {here && <Glide />}
            {w.icon}
            <span>{w.name}</span>
          </button>
        );
      })}
      <div className="list">
        <AnimatePresence initial={false}>
          {shown.map((b) => (
            <motion.div key={b.id} {...room}>
              <Row b={b} here={route.page === "meeting" && current === b.id} />
            </motion.div>
          ))}
        </AnimatePresence>
      </div>
      <News />
      <button type="button" className={cx("way sets", sets && "lit")} data-way="settings" onClick={() => go({ page: "settings" })}>
        <GearSolid />
        <span>Settings</span>
        <kbd>{keys(",")}</kbd>
      </button>
    </nav>
  );
}
