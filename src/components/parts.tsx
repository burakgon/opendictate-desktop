// Small things that move: words that change, heights that follow what is in them, and what a
// button without a word does.

import { AnimatePresence, motion, PresenceContext, useIsPresent } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { hazy, quick } from "../lib/move";
import { calm } from "../lib/tick";
import { Copy } from "./icons";
import { cx } from "./ui";

/** Text that changes: the old one leaves upwards while the new one comes, and what stands beside it
 *  glides along. */
export function Swap({ text }: { text: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const last = useRef(text);
  const from = useRef("");
  const run = useRef<Animation>(undefined);
  // The old text is still there now, so this is how wide it was.
  if (last.current !== text && box.current) from.current = getComputedStyle(box.current).width;
  useLayoutEffect(() => {
    const el = box.current;
    if (!el || last.current === text) return;
    last.current = text;
    run.current?.cancel();
    el.style.setProperty("--was", from.current);
    const style = getComputedStyle(el);
    const now = el.querySelector<HTMLElement>(":scope > :not(.gone)");
    // Over several lines, or cut off at the end, only the words change.
    if (calm() || !now || style.width === from.current || el.offsetHeight > parseFloat(style.lineHeight) * 1.6 || now.scrollWidth > now.clientWidth + 1) return;
    el.classList.add("moves");
    const mine = (run.current = el.animate([{ width: from.current }, { width: style.width }], { duration: 300, easing: "cubic-bezier(0.32, 0.72, 0, 1)" }));
    mine.onfinish = mine.oncancel = () => {
      if (run.current === mine) el.classList.remove("moves");
    };
  }, [text]);
  return (
    <span ref={box} className="swap">
      <AnimatePresence initial={false}>
        <Says key={text} text={text} />
      </AnimatePresence>
    </span>
  );
}
function Says({ text }: { text: string }) {
  return (
    <motion.span className={useIsPresent() ? undefined : "gone"} initial={{ opacity: 0, y: 9, ...hazy(4) }} animate={{ opacity: 1, y: 0, ...hazy(0) }} exit={{ opacity: 0, y: -9, ...hazy(4) }} transition={quick}>
      {text}
    </motion.span>
  );
}

/** What comes later comes in, also where the place it is in was there from the beginning. */
export const Comes = ({ children }: { children: ReactNode }) => <PresenceContext.Provider value={null}>{children}</PresenceContext.Provider>;

/** What is in it can change: its height follows, and what stands below moves along. */
export function Fits({ children }: { children: ReactNode }) {
  const inner = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState<number | "auto">("auto");
  useLayoutEffect(() => {
    const el = inner.current;
    if (!el) return;
    const seen = new ResizeObserver(() => setHeight(el.offsetHeight));
    seen.observe(el);
    return () => seen.disconnect();
  }, []);
  return (
    <motion.div className="fits" initial={false} animate={{ height }} transition={{ type: "spring", stiffness: 460, damping: 42 }}>
      <div ref={inner}>{children}</div>
    </motion.div>
  );
}

/** Whether something has less room than that. */
export function useLess(ref: RefObject<HTMLElement | null>, px: number): boolean {
  const [less, set] = useState(false);
  useLayoutEffect(() => {
    const el = ref.current!;
    const look = () => set(el.clientWidth < px);
    look();
    const seen = new ResizeObserver(look);
    seen.observe(el);
    return () => seen.disconnect();
  }, [ref, px]);
  return less;
}

/** Two sheets, or another sign, that become a tick. */
export function Copied({ is, children = <Copy /> }: { is: boolean; children?: ReactNode }) {
  return (
    <span className="copied" aria-label={is ? "Copied" : undefined}>
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.span key={is ? "yes" : "no"} initial={{ opacity: 0, scale: 0.4 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.4 }} transition={quick}>
          {is ? (
            <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
              <motion.path d="m3.4 8.5 3 3 6.2-6.8" initial={{ pathLength: 0 }} animate={{ pathLength: 1 }} transition={{ duration: 0.22, delay: 0.06 }} />
            </svg>
          ) : (
            children
          )}
        </motion.span>
      </AnimatePresence>
    </span>
  );
}
/** `true` for a moment after `set()`. */
export function useMoment(ms = 1600): [boolean, () => void] {
  const [is, setIs] = useState(false);
  const over = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(over.current), []);
  return [
    is,
    () => {
      setIs(true);
      window.clearTimeout(over.current);
      over.current = window.setTimeout(() => setIs(false), ms);
    },
  ];
}

/** What a button without a word does. It waits a moment; once one was seen, the next one comes at
 *  once. */
let seenAt = -1e9;
export function Tells({ text, keys, at, children }: { text: string; keys?: string; at?: "above" | "end" | "wide"; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const wait = useRef<number | undefined>(undefined);
  const hide = () => {
    window.clearTimeout(wait.current);
    if (open) seenAt = performance.now();
    setOpen(false);
  };
  useEffect(() => () => window.clearTimeout(wait.current), []);
  return (
    <span
      className="tells"
      onPointerEnter={(e) => {
        if (e.pointerType === "mouse" && !e.buttons) wait.current = window.setTimeout(() => setOpen(true), performance.now() - seenAt < 400 ? 0 : 420);
      }}
      onPointerLeave={hide}
      onPointerDown={hide}
    >
      {children}
      <AnimatePresence>
        {open && (
          <motion.span
            className={cx("told", at)}
            role="tooltip"
            initial={{ opacity: 0, scale: 0.94, y: at === "above" ? 4 : -4 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, transition: { duration: 0.08 } }}
            transition={{ ...quick, opacity: { duration: 0.1 } }}
          >
            {text}
            {keys && <kbd>{keys}</kbd>}
          </motion.span>
        )}
      </AnimatePresence>
    </span>
  );
}
