// Hotkey helpers: KeyboardEvent.code → canonical tokens understood by the Rust backends.

import { isMac } from "./platform";

const CODE_TO_TOKEN: Record<string, string> = {
  ControlLeft: "LeftCtrl",
  ControlRight: "RightCtrl",
  ShiftLeft: "LeftShift",
  ShiftRight: "RightShift",
  AltLeft: "LeftAlt",
  AltRight: "RightAlt",
  MetaLeft: "LeftSuper",
  MetaRight: "RightSuper",
  OSLeft: "LeftSuper",
  OSRight: "RightSuper",
  Fn: "Fn",
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Escape: "Escape",
  Backspace: "Backspace",
  Insert: "Insert",
  Delete: "Delete",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  CapsLock: "CapsLock",
  ScrollLock: "ScrollLock",
  Pause: "Pause",
  PrintScreen: "PrintScreen",
  ContextMenu: "Menu",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  NumpadEnter: "NumpadEnter",
  NumpadAdd: "Numpad+",
  NumpadSubtract: "Numpad-",
  NumpadMultiply: "Numpad*",
  NumpadDivide: "Numpad/",
  NumpadDecimal: "Numpad.",
};

export function codeToToken(code: string): string | null {
  if (CODE_TO_TOKEN[code]) return CODE_TO_TOKEN[code];
  let m = /^Key([A-Z])$/.exec(code);
  if (m) return m[1];
  m = /^Digit([0-9])$/.exec(code);
  if (m) return m[1];
  m = /^F([0-9]{1,2})$/.exec(code);
  if (m) return `F${m[1]}`;
  m = /^Numpad([0-9])$/.exec(code);
  if (m) return `Numpad${m[1]}`;
  return null;
}

const SIDED = ["LeftCtrl", "RightCtrl", "LeftShift", "RightShift", "LeftAlt", "RightAlt", "LeftSuper", "RightSuper"];
const GENERIC: Record<string, string> = {
  LeftCtrl: "Ctrl",
  RightCtrl: "Ctrl",
  LeftShift: "Shift",
  RightShift: "Shift",
  LeftAlt: "Alt",
  RightAlt: "Alt",
  LeftSuper: "Super",
  RightSuper: "Super",
};
const ORDER = ["Ctrl", "Alt", "Shift", "Super", ...SIDED];

export function isModifier(token: string): boolean {
  return SIDED.includes(token) || ["Ctrl", "Alt", "Shift", "Super", "Fn"].includes(token);
}

/** Turns the set of keys pressed during recording into an accelerator string. */
export function buildAccelerator(tokens: string[]): string {
  const unique = Array.from(new Set(tokens));
  const keys = unique.filter((t) => !isModifier(t));
  const mods = unique.filter((t) => isModifier(t));
  let finalMods: string[];
  if (keys.length > 0) {
    // With a regular key, either side of a modifier works.
    finalMods = Array.from(new Set(mods.map((m) => GENERIC[m] ?? m)));
  } else {
    finalMods = mods;
  }
  finalMods.sort((a, b) => ORDER.indexOf(a) - ORDER.indexOf(b));
  return [...finalMods, ...keys.slice(-1)].join("+");
}

/** Nobody can write without these: as a shortcut they need another key held down with them. */
const WRITING = /^([A-Z0-9]|[-`=[\]\\;',./]|Space|Enter|Tab|Backspace|Delete|Up|Down|Left|Right|Home|End|PageUp|PageDown)$/;

/** Whether a shortcut would take a key away that is needed for writing. */
export function neededForWriting(accel: string): boolean {
  const parts = splitAccelerator(accel);
  return parts.some((p) => WRITING.test(p)) && !parts.some((p) => isModifier(p) && GENERIC[p] !== "Shift" && p !== "Shift");
}

/** Return, unless it only confirms a word in an input method. WebKit reports that one after the
 *  composition is over, as if it were any other; its key code still gives it away. */
export function isEnter(e: { key: string; keyCode: number; isComposing?: boolean; nativeEvent?: { isComposing?: boolean } }): boolean {
  return e.key === "Enter" && !(e.nativeEvent ?? e).isComposing && e.keyCode !== 229;
}

const PRETTY: Record<string, string> = {
  LeftCtrl: "Left Ctrl",
  RightCtrl: "Right Ctrl",
  LeftShift: "Left Shift",
  RightShift: "Right Shift",
  LeftAlt: "Left Alt",
  RightAlt: "Right Alt",
  LeftSuper: "Left Super",
  RightSuper: "Right Super",
  Mouse4: "Mouse Back",
  Mouse5: "Mouse Forward",
  MouseMiddle: "Middle Click",
  Up: "↑",
  Down: "↓",
  Left: "←",
  Right: "→",
};

const MAC: Record<string, string> = {
  Super: "⌘",
  Alt: "⌥",
  Ctrl: "⌃",
  Shift: "⇧",
  LeftSuper: "Left ⌘",
  RightSuper: "Right ⌘",
  LeftAlt: "Left ⌥",
  RightAlt: "Right ⌥",
  LeftCtrl: "Left ⌃",
  RightCtrl: "Right ⌃",
  LeftShift: "Left ⇧",
  RightShift: "Right ⇧",
  Fn: "fn",
  Enter: "↩",
  Backspace: "⌫",
  Delete: "⌦",
  Escape: "esc",
  Tab: "⇥",
};

export function prettyToken(token: string, os?: string): string {
  if (os === "macos" && MAC[token]) return MAC[token];
  return PRETTY[token] ?? token;
}

/** What stands on the keys of a shortcut, and the side they are on. */
export function capsOf(accel: string, os = isMac ? "macos" : undefined): { side: string; sign: string }[] {
  if (isCopilotKey(accel)) return [{ side: "", sign: "Copilot" }];
  return splitAccelerator(accel).map((token) => {
    const name = prettyToken(token, os);
    const [, side, sign] = /^(Right|Left) (.+)$/.exec(name) ?? [null, "", name];
    return { side: side.toLowerCase(), sign };
  });
}

/** A shortcut in one line: "right ⌘", "Ctrl+Alt+Space". */
export function sayKey(accel: string): string {
  const text = capsOf(accel)
    .map((c) => `${c.side} ${c.sign}`.trim())
    .join(isMac ? " " : "+");
  return isCopilotKey(accel) ? `the ${text} key` : text;
}

/** Whether the shortcut includes the fn (🌐) key, which macOS also uses for its own actions. */
export function usesFnKey(accel: string): boolean {
  return splitAccelerator(accel).includes("Fn");
}

export function splitAccelerator(accel: string): string[] {
  return accel
    .split("+")
    .map((s) => s.trim())
    .filter(Boolean);
}

export function sameAccelerator(a: string, b: string): boolean {
  const x = splitAccelerator(a).sort().join("+");
  const y = splitAccelerator(b).sort().join("+");
  return x === y && x.length > 0;
}

export function isCopilotKey(accel: string): boolean {
  return sameAccelerator(accel, "Shift+Super+F23");
}
