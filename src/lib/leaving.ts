// What is still being typed is saved before the window closes or OpenDictate quits
// (src-tauri/src/tray.rs, `have_it_saved`), and, to be on the safe side, when another window comes
// to the front.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

/** What is being typed, or waits a moment before it is saved. */
const unsaved = new Set<(over: boolean) => unknown>();

/** `save` is called when there is no time left to wait. Unless it is `over`, the user will be back
 *  and goes on typing: the field stays as it is. */
export function useLeaving(save: (over: boolean) => unknown) {
  const latest = useRef(save);
  latest.current = save;
  useEffect(() => {
    const now = (over: boolean) => latest.current(over);
    unsaved.add(now);
    return () => void unsaved.delete(now);
  }, []);
}

export function watchLeaving() {
  window.addEventListener("blur", (e) => e.target === window && unsaved.forEach((save) => save(false)));
  listen("od://leaving", async () => {
    // Not every web view tells a field that it is left while another window is in front: `over`
    // does that as well.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    // What one hands over, another may have to save.
    for (let i = 0; i < 2; i++) await Promise.allSettled([...unsaved].map((save) => save(true)));
    invoke("window_left");
  });
}
