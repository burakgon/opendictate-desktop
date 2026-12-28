import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { Cell } from "../lib/cell";
import { buildAccelerator, codeToToken, isModifier, neededForWriting, prettyToken } from "../lib/keys";
import { quick } from "../lib/move";
import { Close } from "./icons";
import { Button, cx, IconButton, Keys } from "./ui";

const MOUSE: Record<number, string> = { 1: "MouseMiddle", 3: "Mouse4", 4: "Mouse5" };

/** Which shortcut is being taken in, by its name. The picture of the key shows that, too. */
const taking = new Cell<string | null>(null);
export const useTaking = () => taking.use();
const stopTaking = () => taking.set(null);
/** `null`: nobody waits for it any more, because it was chosen in another way. */
export const take = (name: string | null) => taking.set(name);

/** Shows a shortcut and takes in a new one as it is pressed. */
export function HotkeyRecorder({
  name,
  label,
  value,
  onChange,
  os,
  allowNone,
}: {
  name: string;
  /** What it is for. */
  label: string;
  value: string;
  onChange: (accel: string) => void;
  os?: string;
  allowNone?: boolean;
}) {
  const recording = useTaking() === name;
  const [live, setLive] = useState<string[]>([]);
  const [refused, setRefused] = useState<string | null>(null);
  const down = useRef(new Set<string>());
  const all = useRef<string[]>([]);
  const box = useRef<HTMLButtonElement>(null);
  const allowMouse = os === "linux" || os === "macos";
  // The page is drawn again every few seconds: that is no reason to forget which keys are down.
  const done = useRef(onChange);
  done.current = onChange;

  useEffect(() => {
    if (!recording) return;
    api.pauseHotkeys(true).catch(() => {});
    const begin = () => {
      down.current = new Set();
      all.current = [];
      setLive([]);
    };
    begin();
    setRefused(null);

    const finish = (accel: string | null) => {
      if (accel && neededForWriting(accel)) {
        begin();
        return setRefused(accel);
      }
      stopTaking();
      if (accel) done.current(accel);
    };
    const onDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      const t = codeToToken(e.code);
      if (!t) return;
      down.current.add(t);
      if (!all.current.includes(t)) all.current.push(t);
      setLive([...all.current]);
    };
    const onUp = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const t = codeToToken(e.code);
      if (t) down.current.delete(t);
      // macOS sends no key-up for keys pressed while ⌘ is held: once no modifier is down any
      // more, nothing else can still be held either.
      if (t && isModifier(t) && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) {
        for (const k of [...down.current]) if (!isModifier(k)) down.current.delete(k);
      }
      if (down.current.size === 0 && all.current.length > 0) {
        if (all.current.length === 1 && all.current[0] === "Escape") return finish(null);
        finish(buildAccelerator(all.current));
      }
    };
    const onMouse = (e: MouseEvent) => {
      const t = MOUSE[e.button];
      if (t && allowMouse) {
        e.preventDefault();
        return finish(buildAccelerator([...down.current, t]));
      }
      // Whoever clicks somewhere else has changed their mind. In the picture of the keyboard, they choose.
      if (!box.current?.parentElement?.contains(e.target as Node) && !(e.target as Element).closest?.(".keyboard.asks")) stopTaking();
    };
    window.addEventListener("keydown", onDown, true);
    window.addEventListener("keyup", onUp, true);
    window.addEventListener("mousedown", onMouse, true);
    // Whatever is pressed in another window isn't meant for this one, and doesn't get here either.
    window.addEventListener("blur", stopTaking);
    return () => {
      window.removeEventListener("keydown", onDown, true);
      window.removeEventListener("keyup", onUp, true);
      window.removeEventListener("mousedown", onMouse, true);
      window.removeEventListener("blur", stopTaking);
      api.pauseHotkeys(false).catch(() => {});
    };
  }, [recording, allowMouse]);
  // The page is left: nobody waits for the keys any more.
  useEffect(() => () => void (taking.value === name && stopTaking()), [name]);

  if (!value && !recording) return <Button onClick={() => taking.set(name)}>Add a shortcut</Button>;
  const needs = refused && `${refused.split("+").map((k) => prettyToken(k, os)).join(" ")} is needed for writing. Add ${os === "macos" ? "⌘, ⌥ or ⌃" : "Ctrl or Alt"}.`;
  const shows = !recording ? value : live.length ? live.join("+") : "";
  return (
    <span className="takes">
      <button
        ref={box}
        type="button"
        className={cx("pick key", recording && "asks")}
        title={recording ? "Cancel" : "Change it"}
        aria-label={recording ? "Press the keys" : `${label}: ${value.split("+").map((k) => prettyToken(k, os)).join(" ")}. Change it`}
        onClick={() => (recording ? stopTaking() : taking.set(name))}
      >
        <AnimatePresence mode="popLayout" initial={false}>
          <motion.span key={shows || (needs ? "no" : "asks")} initial={{ opacity: 0, y: 7 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -7, transition: { duration: 0.1 } }} transition={quick}>
            {shows ? <Keys accel={shows} os={os} /> : needs || "Press the keys…"}
          </motion.span>
        </AnimatePresence>
      </button>
      {/* macOS doesn't pass the fn (🌐) key to web content, so it can't be recorded by pressing it. */}
      {recording && os === "macos" && !live.length && (
        <Button
          title="The fn key on its own"
          onClick={() => {
            stopTaking();
            onChange("Fn");
          }}
        >
          Use fn
        </Button>
      )}
      {!recording && allowNone && (
        <IconButton label="Remove the shortcut" title="Remove" onClick={() => onChange("")}>
          <Close size={14} />
        </IconButton>
      )}
    </span>
  );
}
