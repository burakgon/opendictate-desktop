// The keyboard as it lies on the desk, with the key that OpenDictate listens to lit up in its place. Nobody has to be told
// which of the two it is. It goes down when the real one does.

import type { CSSProperties, PointerEvent } from "react";
import { splitAccelerator } from "../lib/keys";
import { isMac } from "../lib/platform";
import { cx } from "./ui";

/** Its name for the backend, what is printed on it, how wide it is, and what else is printed. */
type K = [token: string, sign: string, wide: number, name?: string];
const letters = (text: string): K[] => [...text].map((c) => [c, c, 1]);

const TOP: K[] = [["`", "`", 1], ...letters("1234567890-="), ["Backspace", isMac ? "⌫" : "←", 1.5]];
const Q: K[] = [["Tab", isMac ? "⇥" : "Tab", 1.5], ...letters("QWERTYUIOP[]\\")];
const A: K[] = [["CapsLock", isMac ? "⇪" : "Caps", 1.8], ...letters("ASDFGHJKL;'"), ["Enter", isMac ? "↩" : "Enter", 1.7]];
const Z: K[] = [["LeftShift", isMac ? "⇧" : "Shift", 2.3], ...letters("ZXCVBNM,./"), ["RightShift", isMac ? "⇧" : "Shift", 2.2]];
const LAST: K[] = isMac
  ? [
      ["Fn", "fn", 1],
      ["LeftCtrl", "⌃", 1, "control"],
      ["LeftAlt", "⌥", 1, "option"],
      ["LeftSuper", "⌘", 1.3, "command"],
      ["Space", "", 4.9],
      ["RightSuper", "⌘", 1.3, "command"],
      ["RightAlt", "⌥", 1, "option"],
      ["Left", "◂", 1],
      ["Up", "▴▾", 1],
      ["Right", "▸", 1],
    ]
  : [
      ["LeftCtrl", "Ctrl", 1.3],
      ["LeftSuper", "⊞", 1],
      ["LeftAlt", "Alt", 1.1],
      ["Space", "", 5.2],
      ["RightAlt", "Alt", 1.1],
      ["Fn", "Fn", 0.9],
      ["RightCtrl", "Ctrl", 1.3],
      ["Left", "◂", 0.86],
      ["Up", "▴▾", 0.87],
      ["Right", "▸", 0.87],
    ];
const ROWS = [TOP, Q, A, Z, LAST];
const WIDE = 14.5;
const GAP = 0.1;

/** Where a key is, in keys from the corner. */
const PLACES = new Map<string, { x: number; y: number }>();
ROWS.forEach((row, y) => {
  let x = 0;
  for (const [token, , wide] of row) {
    PLACES.set(token, { x: x + wide / 2, y: y + 0.5 });
    x += wide;
  }
});
const SIDES: Record<string, string> = { Ctrl: "LeftCtrl", Alt: "LeftAlt", Shift: "LeftShift", Super: "LeftSuper" };
/** The keys of a shortcut, as they are on the keyboard. */
export const keysOf = (accel: string) => splitAccelerator(accel).map((k) => SIDES[k] ?? k);
export const isOnIt = (accel: string) => {
  const all = keysOf(accel);
  return all.length > 0 && all.every((k) => PLACES.has(k));
};

export interface Lit {
  accel: string;
  down?: boolean;
  /** What it listens to right now. */
  is?: "words" | "command";
  /** It waits for somebody. */
  calls?: boolean;
}

/** The keys that can do it on their own: nobody writes with them. */
const ALONE = isMac ? ["Fn", "LeftCtrl", "LeftAlt", "LeftSuper", "RightSuper", "RightAlt", "LeftShift", "RightShift"] : ["LeftCtrl", "LeftAlt", "RightAlt", "RightCtrl", "LeftShift", "RightShift"];

/** `unit`: how large a key is. `crop`: only what is around the first key, as large as this. `onChoose`: a key can be chosen
 *  in the picture; `asks`: that is what it waits for. */
export function Keyboard({ lit, also, unit = 40, crop, asks, onChoose, onDown, onUp }: { lit: Lit; also?: Lit; unit?: number; crop?: { width: number; height: number; x?: number; y?: number }; asks?: boolean; onChoose?: (accel: string) => void; onDown?: (e: PointerEvent) => void; onUp?: () => void }) {
  const mine = keysOf(lit.accel);
  const other = also ? keysOf(also.accel) : [];
  const at = PLACES.get(mine[mine.length - 1]) ?? { x: WIDE / 2, y: 4.5 };
  const size = { "--u": `${unit}px`, width: WIDE * unit, height: ROWS.length * unit } as CSSProperties;
  const board = (
    <span className={cx("keyboard", asks && "asks", onChoose && "chooses")} style={crop ? { ...size, translate: `${crop.width * (crop.x ?? 0.5) - at.x * unit}px ${crop.height * (crop.y ?? 0.62) - at.y * unit}px` } : size} aria-hidden="true">
      {ROWS.map((row, y) => (
        <span key={y} className="keys-row">
          {row.map(([token, sign, wide, name]) => {
            const [a, b] = [mine.includes(token), other.includes(token)];
            const l = a ? lit : b ? also : undefined;
            return (
              <i
                key={token}
                className={cx("cap", l && "here", b && !a && "second", l?.down && "down", l?.is, l?.calls && "calls", name && "says-what", token.startsWith("Right") && "right", token === "Space" && "space", onChoose && ALONE.includes(token) && "can")}
                style={{ width: (wide - GAP) * unit }}
                {...(onChoose && ALONE.includes(token) ? { onClick: () => onChoose(token) } : {})}
                {...(a && onDown ? { onPointerDown: onDown, onPointerUp: onUp, onPointerLeave: onUp, onMouseDown: (e: { preventDefault: () => void }) => e.preventDefault() } : {})}
              >
                <b>{sign}</b>
                {name && <small>{name}</small>}
              </i>
            );
          })}
        </span>
      ))}
    </span>
  );
  return crop ? (
    <span className="crop" style={{ width: crop.width, height: crop.height }}>
      {board}
    </span>
  ) : (
    board
  );
}
