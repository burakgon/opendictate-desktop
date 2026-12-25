// What is going on right now, whichever page is shown: the recording that is running, the list of
// meetings, questions that are being answered, an update that is being installed. Kept outside
// React, because the recording reports a dozen times a second.

import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { meetings, type Brief, type ChatGpt, type Local, type LocalModel, type Meeting, type Now, type Trouble, type UpdateInfo, type UpdateProgress, api, errorText } from "./api";

/** Something the whole window shares. */
export class Cell<T> {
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
const local = new Cell<Local>({ models: [], chip: null });
const questions = new Cell<Record<string, Question>>({});
const update = new Cell<Update>({ known: null, installing: false, progress: null, failure: null });

export function useCell<T, R>(cell: Cell<T>, pick: (value: T) => R): R {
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
  api.local().then((l) => local.set(l), console.error);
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

/** What was heard last, as bars: how loud, and whether it was the user or the computer. */
export const sound: { v: number; mine: boolean }[] = [];
function remember(n: Now | null) {
  if (!n || n.id !== now.value?.id) sound.length = 0;
  if (!n || n.paused) return;
  const mic = n.muted ? 0 : n.mic;
  sound.push({ v: Math.max(mic, n.system), mine: n.kind === "computer" && !n.company && mic >= n.system });
  if (sound.length > 600) sound.splice(0, 200);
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

export function useChatGpt(): ChatGpt | null {
  return useCell(chatgpt, (c) => c);
}

/** The speech models that run on this computer: here, on their way, or to be had. */
export function useLocal(): Local & { find: (id: string) => LocalModel | undefined } {
  const all = useCell(local, (l) => l);
  return { ...all, find: (id) => all.models.find((m) => m.id === id) };
}

/** What the user wants to know about a meeting. */
interface Question {
  /** What stands in the field. */
  text: string;
  /** On its way to the model. */
  asked: string | null;
  trouble: Trouble | null;
}
const NONE: Question = { text: "", asked: null, trouble: null };

/** The question about a meeting that is being written or answered. */
export function useQuestion(id: string): [Question, (change: Partial<Question>) => void] {
  const question = useCell(questions, (q) => q[id] ?? NONE);
  const change = (c: Partial<Question>) => questions.set({ ...questions.value, [id]: { ...(questions.value[id] ?? NONE), ...c } });
  return [question, change];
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
