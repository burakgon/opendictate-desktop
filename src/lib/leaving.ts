// The window closes, or OpenDictate quits, while something is still being typed: what stands there
// is saved first (src-tauri/src/tray.rs, `have_it_saved`).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

/** What waits a moment before it is saved. */
const waiting = new Set<() => unknown>();

/** `save` is called when there is no time left to wait. */
export function useLeaving(save: () => unknown) {
  const latest = useRef(save);
  latest.current = save;
  useEffect(() => {
    const now = () => latest.current();
    waiting.add(now);
    return () => void waiting.delete(now);
  }, []);
}

export function watchLeaving() {
  // Chromium tells the field with the cursor that another window is in front now. WebKit only
  // tells this one.
  let told: EventTarget | null = null;
  window.addEventListener("focusout", (e) => (told = e.target), true);
  window.addEventListener("focusin", () => (told = null), true);
  window.addEventListener("blur", (e) => {
    const field = document.activeElement;
    if (e.target === window && field && field !== document.body && field !== told) field.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
  });
  listen("od://leaving", async () => {
    // A field that is left saves what is in it.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    await Promise.allSettled([...waiting].map((save) => save()));
    invoke("window_left");
  });
}
