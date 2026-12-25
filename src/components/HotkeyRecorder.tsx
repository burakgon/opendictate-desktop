import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { buildAccelerator, codeToToken, isModifier, neededForWriting, prettyToken } from "../lib/keys";
import { Cell, useCell } from "../lib/live";
import { Close } from "./icons";
import { Button, IconButton, Keys } from "./ui";

const MOUSE: Record<number, string> = { 1: "MouseMiddle", 3: "Mouse4", 4: "Mouse5" };

/** Which shortcut is being taken in, by its name. The picture of the keyboard shows that, too. */
const taking = new Cell<string | null>(null);
export const useTaking = () => useCell(taking, (t) => t);
export const stopTaking = () => taking.set(null);

/** Shows a shortcut and takes in a new one as it is pressed. */
export function HotkeyRecorder({
  name,
  value,
  onChange,
  os,
  allowNone,
}: {
  name: string;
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
      if (!t || !allowMouse) return;
      e.preventDefault();
      finish(buildAccelerator([...down.current, t]));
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

  if (!recording) {
    if (!value) return <Button onClick={() => taking.set(name)}>Add a shortcut</Button>;
    return (
      <>
        <Keys accel={value} os={os} />
        <Button onClick={() => taking.set(name)}>Change</Button>
        {allowNone && (
          <IconButton className="less" label="Remove the shortcut" onClick={() => onChange("")}>
            <Close />
          </IconButton>
        )}
      </>
    );
  }
  return (
    <>
      <span className="capture" role="status">
        {live.length ? (
          <Keys accel={live.join("+")} os={os} />
        ) : refused ? (
          `${refused.split("+").map((k) => prettyToken(k, os)).join(" ")} is needed for writing. Add ${os === "macos" ? "⌘, ⌥ or ⌃" : "Ctrl or Alt"}.`
        ) : (
          "Press the keys…"
        )}
      </span>
      {/* macOS doesn't pass the fn (🌐) key to web content, so it can't be recorded by pressing it. */}
      {os === "macos" && (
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
      <Button onClick={stopTaking}>Cancel</Button>
    </>
  );
}
