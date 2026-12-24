// What is going on right now: the recording that is running, and the list of meetings. Kept
// outside React, because the recording reports a dozen times a second.

import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { meetings, type Brief, type ChatGpt, type Meeting, type Now, api, errorText } from "./api";

class Cell<T> {
  private heard = new Set<() => void>();
  constructor(public value: T) {}
  set(value: T) {
    this.value = value;
    this.heard.forEach((f) => f());
  }
  subscribe = (f: () => void) => {
    this.heard.add(f);
    return () => void this.heard.delete(f);
  };
}

const now = new Cell<Now | null>(null);
const briefs = new Cell<Brief[] | null>(null);
const chatgpt = new Cell<ChatGpt | null>(null);

function useCell<T, R>(cell: Cell<T>, pick: (value: T) => R): R {
  return useSyncExternalStore(cell.subscribe, () => pick(cell.value));
}

let waiting: number | undefined;
function refreshList() {
  window.clearTimeout(waiting);
  waiting = window.setTimeout(() => meetings.list().then((l) => briefs.set(l), console.error), 60);
}

/** Call once, when the window opens. */
export function follow() {
  meetings.now().then((n) => now.set(n), console.error);
  meetings.list().then((l) => briefs.set(l), console.error);
  api.chatgpt().then((c) => chatgpt.set(c), console.error);
  listen<Now | null>("od://recording", (e) => {
    now.set(e.payload);
    document.documentElement.toggleAttribute("data-recording", !!e.payload && !e.payload.paused);
  });
  listen<string>("od://meeting", refreshList);
  listen<ChatGpt>("od://chatgpt", (e) => chatgpt.set(e.payload));
}

/** A part of the running recording. Only what `pick` returns causes a new rendering. */
export function useNow<R extends string | number | boolean | null | undefined>(pick: (now: Now | null) => R): R {
  return useCell(now, pick);
}

export function useBriefs(): Brief[] | null {
  return useCell(briefs, (b) => b);
}

export function useChatGpt(): ChatGpt | null {
  return useCell(chatgpt, (c) => c);
}

/** One meeting, always as it is. `null` while it is loaded, "gone" when there is none. */
export function useMeeting(id: string): [Meeting | "gone" | null, (change: (m: Meeting) => Meeting) => void] {
  const [meeting, setMeeting] = useState<Meeting | "gone" | null>(null);
  const latest = useRef(0);
  useEffect(() => {
    let live = true;
    let soon: number | undefined;
    const load = () => {
      const turn = ++latest.current;
      meetings.get(id).then(
        (m) => live && turn === latest.current && setMeeting(m),
        (e) => {
          console.info(errorText(e));
          if (live && turn === latest.current) setMeeting("gone");
        },
      );
    };
    setMeeting(null);
    load();
    const heard = listen<string>("od://meeting", (e) => {
      if (e.payload !== id) return;
      window.clearTimeout(soon);
      soon = window.setTimeout(load, 40);
    });
    return () => {
      live = false;
      window.clearTimeout(soon);
      heard.then((stop) => stop());
    };
  }, [id]);
  // What the user just did is shown at once; the backend's version follows.
  const change = (f: (m: Meeting) => Meeting) => {
    latest.current++;
    setMeeting((m) => (m && m !== "gone" ? f(m) : m));
  };
  return [meeting, change];
}
