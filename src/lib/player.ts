// Playing the sound of a meeting. It lives outside React: the position moves with every frame, and
// only what shows it has to know.

import { convertFileSrc } from "@tauri-apps/api/core";
import { meetings, type Meeting } from "./api";
import { Cell } from "./cell";
import { castIn, lengthOf, lineAt, voiceAt } from "./sound";
import { SOMEONE, type Cast } from "./people";
import { isLinux } from "./platform";
import { failed } from "./say";
import { every } from "./tick";

export interface Playing {
  /** The meeting whose page is open. */
  id: string | null;
  playing: boolean;
  /** The line that is being said, or was said last. -1 before the first one. */
  line: number;
  /** Only this passage is being played, not the recording from here on: its first second. */
  from: number | null;
}
const NOBODY: Playing = { id: null, playing: false, line: -1, from: null };
export const player = new Cell<Playing>(NOBODY);
export const speed = new Cell(1);
/** Where it is, in seconds. */
export const heard = { time: 0, secs: 1 };

/** What the pointer is at, on the page: it is held up in the sound. `who` is a place in `speakers`. */
export type Hint = { from: number; to: number } | { who: number };
export const hint = new Cell<Hint | null>(null);
/** For something on the page that has a place in the sound. */
export const points = (h: Hint | null) =>
  h
    ? {
        onPointerEnter: (e: { pointerType: string }) => void (e.pointerType === "mouse" && hint.set(h)),
        onPointerLeave: () => hint.set(null),
      }
    : {};

const frames = new Set<() => void>();
/** Calls `f` whenever the position has moved. */
export const onFrame = (f: () => void) => {
  frames.add(f);
  return () => void frames.delete(f);
};

let meeting: Meeting | null = null;
let cast: Cast[] = [];
let audio: HTMLAudioElement | null = null;
let loading: Promise<HTMLAudioElement> | null = null;
/** Counts what has been opened: the page may be left, or the sound be deleted, before it is there. */
let turn = 0;
let until: number | null = null;
let off: (() => void) | null = null;
/** Whoever comes back to a meeting finds it where they left it. */
const places = new Map<string, number>();

function free() {
  turn++;
  off?.();
  off = until = loading = null;
  if (player.value.playing || player.value.from !== null) player.set({ ...player.value, playing: false, from: null });
  const a = audio;
  audio = null;
  if (!a) return;
  a.onpause = null;
  a.pause();
  if (a.src.startsWith("blob:")) URL.revokeObjectURL(a.src);
}

/** The page of a meeting is open, or shows it as it is now. */
export function open(m: Meeting) {
  if (meeting && (meeting.id !== m.id || meeting.sound !== m.sound)) free();
  const other = player.value.id !== m.id;
  meeting = m;
  cast = castIn(m);
  heard.secs = lengthOf(m);
  if (other) heard.time = Math.min(places.get(m.id) ?? 0, heard.secs);
  if (other) player.set({ ...NOBODY, id: m.id, line: heard.time ? lineAt(m, heard.time) : -1 });
  frames.forEach((f) => f());
}
/** Its page is left. */
export function shut(id: string) {
  if (meeting?.id !== id) return;
  free();
  meeting = null;
  hint.set(null);
  player.set(NOBODY);
}

/** Who speaks right now in what is being played, and how loud. */
export function voiceNow(): { v: number; who: Cast } {
  if (!meeting || !player.value.playing) return { v: 0, who: SOMEONE };
  const { v, who } = voiceAt(meeting, heard.time);
  return { v, who: cast[who] ?? SOMEONE };
}

function moved(playing = player.value.playing, from = player.value.from) {
  if (meeting) {
    if (heard.time > 0) places.set(meeting.id, heard.time);
    const line = lineAt(meeting, heard.time);
    const p = player.value;
    if (p.line !== line || p.playing !== playing || p.from !== from) player.set({ id: meeting.id, line, playing, from });
  }
  frames.forEach((f) => f());
}

function load(m: Meeting): Promise<HTMLAudioElement> {
  const mine = turn;
  return (loading ??= (async () => {
    const start = (src: string) =>
      new Promise<HTMLAudioElement>((done, wrong) => {
        const a = new Audio();
        a.preload = "auto";
        a.oncanplay = () => done(a);
        a.onerror = () => wrong(new Error("The sound can’t be played."));
        a.src = src;
      });
    const whole = async () => start(URL.createObjectURL(new Blob([await meetings.sound(m.id)], { type: "audio/flac" })));
    // Reading the file piece by piece is quicker, where the web view can do it.
    const path = isLinux ? null : await meetings.soundPath(m.id);
    const a = path ? await start(convertFileSrc(path)).catch(whole) : await whole();
    a.oncanplay = null;
    if (turn !== mine) {
      if (a.src.startsWith("blob:")) URL.revokeObjectURL(a.src);
      throw new DOMException("Nobody is waiting for it any more.", "AbortError");
    }
    a.playbackRate = speed.value;
    const at = () => {
      heard.time = a.currentTime;
      if (until !== null && a.currentTime >= until) {
        until = null;
        a.pause();
      }
      moved();
    };
    a.onplay = () => {
      off ??= every(at);
      moved(true);
    };
    a.onpause = () => {
      off?.();
      off = null;
      heard.time = a.currentTime;
      moved(false, null);
    };
    // Nothing is drawn while the window is hidden. A passage ends there all the same.
    a.ontimeupdate = () => void (document.hidden && !a.paused && at());
    return (audio = a);
  })());
}

export async function play() {
  const m = meeting;
  if (!m?.sound) return;
  try {
    const a = await load(m);
    if (a.ended || heard.time >= heard.secs - 0.1) heard.time = 0;
    if (Math.abs(a.currentTime - heard.time) > 0.05) a.currentTime = heard.time;
    await a.play();
  } catch (e) {
    if ((e as Error)?.name === "AbortError") return;
    loading = null;
    failed(e);
  }
}
export const pause = () => audio?.pause();
export function toggle() {
  if (player.value.playing) pause();
  else {
    until = null;
    play();
  }
}

/** Goes to a place. `on`: and plays from there, `to`: up to there. */
export function seek(secs: number, on = false, to: number | null = null) {
  heard.time = Math.max(0, Math.min(heard.secs, secs));
  until = to;
  if (audio) audio.currentTime = heard.time;
  moved(player.value.playing, to === null ? null : secs);
  if (on) play();
}

speed.subscribe(() => {
  if (audio) audio.playbackRate = speed.value;
});
