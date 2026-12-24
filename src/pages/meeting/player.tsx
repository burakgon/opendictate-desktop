// Playing the sound of a meeting. The position lives outside React's state, so that only what
// shows it is drawn again while it plays.

import { convertFileSrc } from "@tauri-apps/api/core";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Pause, Play } from "../../components/icons";
import { IconButton, useSay } from "../../components/ui";
import { errorText, meetings, type Meeting } from "../../lib/api";
import { clock } from "../../lib/format";
import { isLinux } from "../../lib/platform";

interface Player {
  /** There is something to play. */
  ready: boolean;
  playing: boolean;
  /** From a second of the meeting, up to another one if that is given. */
  play: (from?: number, to?: number) => void;
  pause: () => void;
  subscribe: (f: () => void) => () => void;
  time: () => number;
  rate: number;
  setRate: (r: number) => void;
}

const Ctx = createContext<Player | null>(null);
const RATES = [1, 1.25, 1.5, 2];

export function PlayerProvider({ meeting, children }: { meeting: Meeting; children: ReactNode }) {
  const { id, sound } = meeting;
  const say = useSay();
  const audio = useRef<HTMLAudioElement | null>(null);
  const loading = useRef<Promise<HTMLAudioElement> | null>(null);
  const until = useRef<number | null>(null);
  const heard = useRef(new Set<() => void>());
  const position = useRef(0);
  const speed = useRef(1);
  const [playing, setPlaying] = useState(false);
  const [rate, changeRate] = useState(1);

  // Counts what has been opened: the page may be left, or the sound be deleted, before it is there.
  const turn = useRef(0);
  useEffect(() => {
    if (!sound) return;
    return () => {
      turn.current++;
      loading.current = null;
      const a = audio.current;
      audio.current = null;
      if (!a) return;
      a.pause();
      if (a.src.startsWith("blob:")) URL.revokeObjectURL(a.src);
    };
  }, [sound]);

  const load = useCallback(() => {
    const mine = turn.current;
    loading.current ??= (async () => {
      const open = (src: string) =>
        new Promise<HTMLAudioElement>((done, failed) => {
          const a = new Audio();
          a.preload = "auto";
          a.oncanplay = () => done(a);
          a.onerror = () => failed(new Error("The sound can’t be played."));
          a.src = src;
        });
      const whole = async () => open(URL.createObjectURL(new Blob([await meetings.sound(id)], { type: "audio/flac" })));
      // Reading the file piece by piece is quicker, where the web view can do it.
      const path = isLinux ? null : await meetings.soundPath(id);
      const a = path ? await open(convertFileSrc(path)).catch(whole) : await whole();
      if (turn.current !== mine) {
        if (a.src.startsWith("blob:")) URL.revokeObjectURL(a.src);
        throw new DOMException("Nobody is waiting for it any more.", "AbortError");
      }
      audio.current = a;
      a.playbackRate = speed.current;
      const moved = () => {
        position.current = a.currentTime;
        heard.current.forEach((f) => f());
      };
      a.ontimeupdate = () => {
        moved();
        if (until.current !== null && a.currentTime >= until.current) {
          until.current = null;
          a.pause();
        }
      };
      a.onseeked = moved;
      a.onplay = () => setPlaying(true);
      a.onpause = () => setPlaying(false);
      return a;
    })();
    return loading.current;
  }, [id]);

  const play = useCallback(
    async (from?: number, to?: number) => {
      try {
        const a = await load();
        until.current = to ?? null;
        if (from !== undefined) a.currentTime = from;
        else if (a.ended) a.currentTime = 0;
        await a.play();
      } catch (e) {
        if ((e as Error)?.name === "AbortError") return;
        loading.current = null;
        say(errorText(e), true);
      }
    },
    [load, say],
  );

  const value = useMemo<Player>(
    () => ({
      ready: sound,
      playing,
      play,
      pause: () => audio.current?.pause(),
      subscribe: (f) => {
        heard.current.add(f);
        return () => void heard.current.delete(f);
      },
      time: () => position.current,
      rate,
      setRate: (r) => {
        changeRate(r);
        speed.current = r;
        if (audio.current) audio.current.playbackRate = r;
      },
    }),
    [sound, playing, play, rate, load],
  );

  useEffect(() => {
    if (!sound) return;
    const key = (e: KeyboardEvent) => {
      if (e.key !== " " || (e.target as HTMLElement).closest("input, textarea, button, select, [contenteditable]")) return;
      e.preventDefault();
      if (value.playing) value.pause();
      else value.play();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [sound, value]);

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function usePlayer(): Player {
  const p = useContext(Ctx);
  if (!p) throw new Error("usePlayer outside PlayerProvider");
  return p;
}

/** What `pick` makes of the position; a new rendering only when that changes. */
export function usePosition<R extends string | number | boolean | null>(pick: (secs: number) => R): R {
  const p = usePlayer();
  return useSyncExternalStore(p.subscribe, () => pick(p.time()));
}

/** Who spoke when, as one line one can jump around in. */
function Voices({ meeting, person }: { meeting: Meeting; person: number | null }) {
  const p = usePlayer();
  const canvas = useRef<HTMLCanvasElement>(null);
  const total = Math.max(meeting.secs, meeting.lines[meeting.lines.length - 1]?.end ?? 0, 1);
  const [width, setWidth] = useState(0);

  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const seen = new ResizeObserver(() => setWidth(c.clientWidth));
    seen.observe(c);
    return () => seen.disconnect();
  }, []);

  useEffect(() => {
    const c = canvas.current;
    const g = c?.getContext("2d");
    if (!c || !g || !width) return;
    const height = 20;
    const draw = () => {
      const scale = window.devicePixelRatio || 1;
      c.width = width * scale;
      c.height = height * scale;
      g.setTransform(scale, 0, 0, scale, 0, 0);
      const style = getComputedStyle(c);
      const [ink, faint] = [style.getPropertyValue("--ink"), style.getPropertyValue("--ink-3")];
      const at = (secs: number) => (secs / total) * width;
      const now = p.time();
      for (const l of meeting.lines) {
        const mine = person === null ? l.start < now : l.speaker === person;
        g.fillStyle = mine ? ink : faint;
        g.globalAlpha = mine ? 0.85 : person === null ? 0.7 : 0.35;
        const x = at(l.start);
        g.fillRect(x, 6, Math.max(1, at(l.end) - x), 8);
      }
      g.globalAlpha = 1;
      g.fillStyle = ink;
      g.fillRect(Math.min(width - 2, at(now)), 0, 2, height);
    };
    draw();
    const stop = p.subscribe(draw);
    const dark = window.matchMedia("(prefers-color-scheme: dark)");
    dark.addEventListener("change", draw);
    return () => {
      stop();
      dark.removeEventListener("change", draw);
    };
  }, [meeting.lines, person, width, total, p]);

  const seek = (e: React.PointerEvent) => {
    const box = canvas.current!.getBoundingClientRect();
    p.play(Math.max(0, Math.min(1, (e.clientX - box.left) / box.width)) * total);
  };
  return (
    <canvas
      ref={canvas}
      role="slider"
      aria-label="Position in the recording"
      aria-valuemin={0}
      aria-valuemax={Math.round(total)}
      aria-valuenow={Math.round(p.time())}
      tabIndex={0}
      className="h-5 w-full"
      onPointerDown={seek}
      onKeyDown={(e) => {
        const step = { ArrowLeft: -10, ArrowRight: 10 }[e.key];
        if (step) p.play(Math.max(0, p.time() + step));
      }}
    />
  );
}

/** At the foot of the page: plays the recording. */
export function PlayerBar({ meeting, person }: { meeting: Meeting; person: number | null }) {
  const p = usePlayer();
  const secs = usePosition(Math.floor);
  if (!p.ready) return null;
  return (
    <footer className="entry relative shrink-0 items-center border-t border-rule py-1.5">
      <div className="aside flex items-center justify-end gap-1">
        <IconButton label={p.playing ? "Pause" : "Play"} onClick={() => (p.playing ? p.pause() : p.play())}>
          {p.playing ? <Pause /> : <Play />}
        </IconButton>
        <span className="min-w-[30px] text-right tabular-nums text-ink-2">{clock(secs)}</span>
      </div>
      <div className="main flex items-center gap-4">
        <Voices meeting={meeting} person={person} />
        <span className="shrink-0 tabular-nums text-ink-3">{clock(meeting.secs)}</span>
        <button
          type="button"
          title="Speed"
          className="w-9 shrink-0 rounded-md py-0.5 text-right tabular-nums text-ink-2 hover:text-ink"
          onClick={() => p.setRate(RATES[(RATES.indexOf(p.rate) + 1) % RATES.length])}
        >
          {p.rate}×
        </button>
      </div>
    </footer>
  );
}
