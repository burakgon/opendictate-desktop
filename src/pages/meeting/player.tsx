// Playing the sound of a meeting. The position lives outside React's state, so that only what
// shows it is drawn again while it plays.

import { convertFileSrc } from "@tauri-apps/api/core";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Pause, Play } from "../../components/icons";
import { Glass, IconButton, cx, useSay } from "../../components/ui";
import { errorText, meetings, type Meeting } from "../../lib/api";
import { clock } from "../../lib/format";
import { isLinux, isMac } from "../../lib/platform";
import { Print } from "../../lib/print";
import { colour, coloursOf, UNKNOWN } from "../../lib/voices";

interface Player {
  /** There is something to play. */
  ready: boolean;
  playing: boolean;
  /** From a second of the meeting, up to another one if that is given. */
  play: (from?: number, to?: number) => void;
  pause: () => void;
  /** Goes to a place without starting to play. */
  seek: (secs: number) => void;
  subscribe: (f: () => void) => () => void;
  time: () => number;
  /** Only a passage is being played, not the recording from here on. */
  passage: () => boolean;
  rate: number;
  setRate: (r: number) => void;
  /** What is held up in the print while the user points at something on the page. */
  point: (at: Pointed) => void;
  pointed: Pointed;
  /** The part of the recording that is on the screen, as text. */
  reading: (view: [number, number] | null) => void;
  print: React.RefObject<Print | null>;
}

/** Lines of the transcript, or the colour of a voice. */
interface Pointed {
  lines?: number[];
  person?: number;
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
  const [pointed, point] = useState<Pointed>({});
  const print = useRef<Print>(null);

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
      a.currentTime = position.current;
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
      seek: (secs) => {
        position.current = secs;
        if (audio.current) audio.current.currentTime = secs;
        heard.current.forEach((f) => f());
      },
      passage: () => until.current !== null,
      point,
      pointed,
      reading: (view) => {
        if (!print.current) return;
        print.current.view = view;
        print.current.wake();
      },
      print,
      subscribe: (f) => {
        heard.current.add(f);
        return () => void heard.current.delete(f);
      },
      // More often than the sound itself reports.
      time: () => (audio.current && !audio.current.paused ? audio.current.currentTime : position.current),
      rate,
      setRate: (r) => {
        changeRate(r);
        speed.current = r;
        if (audio.current) audio.current.playbackRate = r;
      },
    }),
    [sound, playing, play, rate, load, pointed],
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

/** The meeting as its print needs it, and the colour of everyone in it. */
function useRecorded(meeting: Meeting) {
  const { id, started, lines, speakers, secs, levels, state, written } = meeting;
  return useMemo(() => {
    const colours = coloursOf(speakers);
    const total = Math.max(secs, lines[lines.length - 1]?.end ?? 0);
    const spoken = lines.map((l) => ({ start: l.start, end: l.end, who: colours.get(l.speaker ?? -1) ?? UNKNOWN }));
    // Another meeting has to look like another one, and this one the same each time.
    return { lines: spoken, secs: total, levels, seed: (started / 1000) % 9973, known: state === "transcribing" ? written : total };
  }, [id, started, lines, speakers, secs, levels, state, written]);
}

/** At the foot of the page: the recording as a print of its voices, and what plays it. */
export function PlayerBar({ meeting, quiet, onShow }: { meeting: Meeting; /** The words stand on the page already. */ quiet: boolean; onShow: (line: number) => void }) {
  const p = usePlayer();
  const of = useRecorded(meeting);
  const box = useRef<HTMLDivElement>(null);
  const now = useRef<HTMLSpanElement>(null);
  const say = useRef<HTMLDivElement>(null);
  const [line, setLine] = useState<number | null>(null);
  const [open, setOpen] = useState(false);
  const live = useRef({ p, meeting, quiet, onShow });
  live.current = { p, meeting, quiet, onShow };

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const print = new Print(el, {
      time: () => live.current.p.time(),
      playing: () => live.current.p.playing,
      choose: (secs) => {
        const { p, meeting, onShow } = live.current;
        if (p.ready) return p.play(secs);
        const at = meeting.lines.findIndex((l) => l.end > secs);
        if (at >= 0) onShow(at);
      },
      tell: (secs, line, size, x) => {
        const { p, quiet } = live.current;
        if (now.current) now.current.textContent = clock(secs);
        el.setAttribute("aria-valuenow", String(Math.round(secs)));
        const looking = print.look !== null;
        setLine(line);
        setOpen(size > 0.5 && line !== null && (looking || !(quiet || p.passage())));
        // The words stand above the place they were said at, as far as there is room.
        const s = say.current;
        const shelf = s?.parentElement;
        if (!s || !shelf) return;
        const edge = isMac ? 0 : 12;
        const at = el.getBoundingClientRect().left - shelf.getBoundingClientRect().left + x;
        const left = Math.max(edge, Math.min(shelf.clientWidth - s.offsetWidth - edge, at - s.offsetWidth / 2));
        s.style.transform = `translateX(${left}px)`;
        s.style.setProperty("--from", `${at - left}px`);
      },
    });
    p.print.current = print;
    return () => {
      p.print.current = null;
      print.free();
    };
  }, []);
  useEffect(() => p.print.current?.show(of), [of]);
  useEffect(() => {
    const print = p.print.current;
    if (!print) return;
    print.lit = p.pointed.lines ? new Set(p.pointed.lines) : null;
    print.person = p.pointed.person ?? null;
    print.wake();
  }, [p.pointed]);
  useEffect(() => p.print.current?.wake(), [p.playing]);
  useEffect(() => p.subscribe(() => p.print.current?.wake()), [p]);

  const said = line === null ? undefined : meeting.lines[line];
  const who = said && meeting.speakers.find((s) => s.id === said.speaker);
  return (
    <>
      <div className={cx("player", !p.ready && "mute")}>
        <Glass />
        {p.ready && (
          <IconButton className="play" label={p.playing ? "Pause" : "Play"} onClick={() => (p.playing ? p.pause() : p.play())}>
            {p.playing ? <Pause /> : <Play />}
          </IconButton>
        )}
        <span ref={now} className="time now">
          0:00
        </span>
        <div
          ref={box}
          className="print"
          role="slider"
          tabIndex={0}
          aria-label="Position in the recording"
          aria-valuemin={0}
          aria-valuemax={Math.round(of.secs)}
          onKeyDown={(e) => {
            const step = { ArrowLeft: -5, ArrowRight: 5 }[e.key];
            if (!step) return;
            e.preventDefault();
            p.seek(Math.max(0, Math.min(of.secs, p.time() + step)));
            p.print.current?.peek();
          }}
        >
          <canvas className="all" />
          <i className="beam" />
          {isMac && <div className="lens" />}
        </div>
        <span className="time">{clock(of.secs)}</span>
        {p.ready && (
          <button type="button" className="speed" title="Speed" aria-label={`Speed: ${p.rate}×`} onClick={() => p.setRate(RATES[(RATES.indexOf(p.rate) + 1) % RATES.length])}>
            {p.rate}×
          </button>
        )}
      </div>
      <div ref={say} className={cx("say", open && "on")} aria-hidden="true">
        <Glass />
        {said && (
          <p>
            <b style={{ color: colour(who && coloursOf(meeting.speakers).get(who.id), "t") }}>{who ? (who.me ? "You" : who.label) : "Someone"}</b> {said.text}
          </p>
        )}
      </div>
    </>
  );
}
