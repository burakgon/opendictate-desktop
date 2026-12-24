/** True in the macOS app (known synchronously, before the backend reports the environment). */
export const isMac = /Mac/.test(navigator.platform) || /Macintosh/.test(navigator.userAgent);
export const isLinux = !isMac && /Linux/.test(navigator.userAgent);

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
