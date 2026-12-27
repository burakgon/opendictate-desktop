// What is going on right now, whichever page is shown: the recording that is running, the list of
// meetings, an update that is being installed. Kept outside
// React, because the recording reports a dozen times a second.

import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { meetings, type Brief, type ChatGpt, type Local, type LocalModel, type Meeting, type Now, type Status, type UpdateInfo, type UpdateProgress, api, errorText } from "./api";
import { Cell, useCell } from "./cell";

const now = new Cell<Now | null>(null);
const briefs = new Cell<Brief[] | null>(null);
const chatgpt = new Cell<ChatGpt | null>(null);
const local = new Cell<Local>({ models: [], chip: null });
const status = new Cell<Status | null>(null);
const update = new Cell<Update>({ known: null, installing: false, progress: null, failure: null });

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
  api.local().then((l) => local.set(l), console.error);
  api.lastStatus().then((s) => status.set(s), console.error);
  listen<Status>("od://status", (e) => status.set(e.payload));
  listen<Now | null>("od://recording", (e) => {
    remember(e.payload);
    now.set(e.payload);
  });
  listen<string>("od://meeting", refreshList);
  listen<ChatGpt>("od://chatgpt", (e) => chatgpt.set(e.payload));
  listen<Local>("od://local", (e) => local.set(e.payload));

  api.updateInfo().then((known) => tell({ known }), console.error);
  listen<UpdateInfo>("od://update", (e) => tell({ known: e.payload }));
  // Also in a window that was opened after the download had begun.
  listen<UpdateProgress>("od://update-progress", (e) => tell({ progress: e.payload, installing: true }));
  listen<string>("od://update-failed", (e) => failed(e.payload));
}

// What the running recording sounds like ----------------------------------------------------------

/** Somebody speaks: the user, or anybody else. More isn't known before it is written down. */
export interface Stretch {
  mine: boolean;
  from: number;
  to: number;
}
/** It reports this often, in milliseconds. */
export const BEAT = 80;
/** Everything this window has heard of the running recording. */
export const taking = {
  /** Seconds, and when that was. */
  secs: 0,
  at: 0,
  /** How loud, one for each report. */
  level: [] as number[],
  mine: [] as boolean[],
  /** How loud each second was. Empty for those from before the window was opened. */
  each: [] as (number | undefined)[],
  stretches: [] as Stretch[],
};
/** How many seconds are recorded. It moves on between the reports. */
export const takes = () => (now.value?.paused ? taking.secs : taking.secs + Math.min(0.3, (performance.now() - taking.at) / 1000));

/** Below this nobody speaks. */
const QUIET = 0.05;
/** Somebody who only pauses for breath still speaks. */
const BREATH = 2.2;
function remember(n: Now | null) {
  if (!n || n.id !== now.value?.id) Object.assign(taking, { secs: n?.secs ?? 0, level: [], mine: [], each: [], stretches: [] });
  if (!n) return;
  const before = taking.secs;
  Object.assign(taking, { secs: n.secs, at: performance.now() });
  if (n.paused) return;
  const mic = n.muted ? 0 : n.mic;
  const v = Math.max(mic, n.system);
  // In a room everybody speaks into the same microphone.
  const mine = n.kind === "computer" && !n.company && mic >= n.system;
  taking.level.push(v);
  taking.mine.push(mine);
  if (taking.level.length > 900) {
    taking.level.splice(0, 300);
    taking.mine.splice(0, 300);
  }
  const sec = Math.floor(n.secs);
  taking.each[sec] = Math.max(v, taking.each[sec] ?? 0);

  if (v < QUIET) return;
  const all = taking.stretches;
  const last = all[all.length - 1];
  const from = Math.max(before, n.secs - 0.3);
  if (last?.mine === mine && from - last.to < BREATH) return void (last.to = n.secs);
  // A cough, or an echo, isn't somebody else who speaks.
  const earlier = all[all.length - 2];
  if (last && earlier?.mine === mine && last.to - last.from < 0.5 && from - earlier.to < BREATH) {
    all.pop();
    earlier.to = n.secs;
  } else all.push({ mine, from, to: n.secs });
}

/** A part of the running recording. Only what `pick` returns causes a new rendering. */
export function useNow<R extends string | number | boolean | null | undefined>(pick: (now: Now | null) => R): R {
  return useCell(now, pick);
}

export function useBriefs(): Brief[] | null {
  return useCell(briefs, (b) => b);
}

/** Calls `heard` for everything the running recording reports. */
export function onNow(heard: (now: Now | null) => void): () => void {
  heard(now.value);
  return now.subscribe(() => heard(now.value));
}

/** What dictation is doing, or did last. */
export function useStatus(): Status | null {
  return useCell(status, (s) => s);
}

export function useChatGpt(): ChatGpt | null {
  return useCell(chatgpt, (c) => c);
}

/** The speech models that run on this computer: here, on their way, or to be had. */
export function useLocal(): Local & { find: (id: string) => LocalModel | undefined } {
  const all = useCell(local, (l) => l);
  return { ...all, find: (id) => all.models.find((m) => m.id === id) };
}

interface Update {
  known: UpdateInfo | null;
  installing: boolean;
  progress: UpdateProgress | null;
  /** Why the last attempt to install it failed. */
  failure: string | null;
}
const tell = (change: Partial<Update>) => update.set({ ...update.value, ...change });
const failed = (failure: string) => tell({ installing: false, progress: null, failure });

/** Downloads and installs the update. OpenDictate restarts when that succeeds. */
function install() {
  if (update.value.installing) return;
  tell({ installing: true, progress: null, failure: null });
  api.installUpdate().catch((e) => failed(errorText(e)));
}

/** The update OpenDictate knows about, and installing it. */
export function useUpdate() {
  const { known, installing, progress, failure } = useCell(update, (u) => u);
  const percent = progress?.total ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100)) : null;
  return { update: known, setUpdate: (known: UpdateInfo | null) => tell({ known }), installing, percent, install, failure };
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
