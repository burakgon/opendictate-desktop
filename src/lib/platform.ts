export type Os = "mac" | "linux" | "windows";

function detect(): Os {
  // `npm run dev` shows the window as it is on another system: ?os=linux
  const asked = import.meta.env.DEV && new URLSearchParams(window.location.search).get("os");
  if (asked) return asked === "linux" || asked === "windows" ? asked : "mac";
  if (/Mac/.test(navigator.platform) || /Macintosh/.test(navigator.userAgent)) return "mac";
  return /Linux/.test(navigator.userAgent) ? "linux" : "windows";
}

/** The system OpenDictate runs on, known before the backend reports the environment. */
export const os = detect();
export const isMac = os === "mac";
export const isLinux = os === "linux";

/** Where OpenDictate lives when its window is closed. */
export const trayName = isMac ? "menu bar" : "system tray";

/** What the user calls the machine. */
export const computer = isMac ? "Mac" : "computer";

/** A shortcut of this window, the way the platform writes it: `keys("Shift+R")`. */
export function keys(accel: string): string {
  if (!isMac) return `Ctrl+${accel}`;
  const parts = accel.split("+");
  return `${parts.includes("Shift") ? "⇧" : ""}⌘${parts[parts.length - 1]}`;
}

/** Whether the time of day has AM and PM, as on the rest of the computer. It says so itself, or names the country whose clock it is. */
export const twelve = (() => {
  // `npm run dev` shows it both ways: ?clock=12
  const told = (import.meta.env.DEV && new URLSearchParams(window.location.search).get("clock")) || (window as { odClock?: string }).odClock || "24";
  if (told === "12" || told === "24") return told === "12";
  try {
    return !!new Intl.DateTimeFormat(told, { hour: "numeric" }).resolvedOptions().hour12;
  } catch {
    return false;
  }
})();

/** Whoever asks their system for less motion gets none. */
export const still = window.matchMedia("(prefers-reduced-motion: reduce)");
