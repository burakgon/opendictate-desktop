// The sound of one dictation: to hear it again, and to have it written down once more by another model. Both texts are kept side
// by side, until somebody says which is the better one.

import { useEffect, useRef, useState } from "react";
import { api, type HistoryEntry, type ModelRef, type ProviderId } from "../lib/api";
import { clock } from "../lib/format";
import { failed } from "../lib/say";
import { every } from "../lib/tick";
import { useStore, useUsable } from "../lib/store";
import { Again, Play } from "./icons";
import { useChoices, useModelName, Whose } from "./ModelPicker";
import { makerOf } from "./logos";
import { Swap } from "./parts";
import { Switcher } from "./Switcher";
import { Popover } from "./ui";

const BARS = 34;
/** The samples of a WAV file as `src-tauri/src/audio.rs` writes it, 16 bits each, in `BARS` pieces: the loudest of each. */
function loudIn(wav: ArrayBuffer): number[] {
  const all = new Int16Array(wav, 44, (wav.byteLength - 44) >> 1);
  const each = Math.max(1, all.length / BARS);
  const loud = Array.from({ length: BARS }, (_, i) => {
    let sum = 0;
    const [from, to] = [Math.floor(i * each), Math.min(all.length, Math.floor((i + 1) * each))];
    for (let k = from; k < to; k++) sum += all[k] * all[k];
    return Math.sqrt(sum / Math.max(1, to - from));
  });
  const most = Math.max(300, ...loud);
  return loud.map((v) => 0.12 + 0.88 * Math.sqrt(v / most));
}
const FLAT = Array.from({ length: BARS }, () => 0.12);

/** Only one is heard at a time. */
let speaks: HTMLAudioElement | null = null;

export function Hear({ e }: { e: HistoryEntry }) {
  const [bars, setBars] = useState(FLAT);
  const audio = useRef<HTMLAudioElement | null>(null);
  const box = useRef<HTMLSpanElement>(null);
  const time = useRef<HTMLSpanElement>(null);
  const [plays, setPlays] = useState(false);
  const paint = () => {
    const at = audio.current?.currentTime ?? 0;
    if (!box.current) return;
    [...box.current.children].forEach((el, i) => el.classList.toggle("on", at > 0 && i / BARS <= at / e.audio_secs));
    time.current!.textContent = clock(at > 0 ? at : Math.round(e.audio_secs));
  };
  // It is read as soon as it can be seen, so that a click is answered at once.
  const loading = useRef<Promise<HTMLAudioElement> | null>(null);
  const load = () =>
    (loading.current ??= api.historySound(e.id).then((wav) => {
      setBars(loudIn(wav));
      const a = new Audio(URL.createObjectURL(new Blob([wav], { type: "audio/wav" })));
      a.onplay = () => setPlays(true);
      a.onpause = () => setPlays(false);
      a.onended = () => {
        a.currentTime = 0;
        paint();
      };
      return a;
    }));
  useEffect(() => {
    const mine = load();
    mine.then((a) => loading.current === mine && (audio.current = a), () => (loading.current = null));
    return () => {
      loading.current = audio.current = null;
      void mine.then((a) => {
        a.onplay = a.onpause = a.onended = null;
        a.pause();
        URL.revokeObjectURL(a.src);
      }, () => {});
    };
  }, [e.id]);
  useEffect(() => (plays ? every(paint) : undefined), [plays]);
  const play = async (from?: number) => {
    try {
      const a = await load();
      audio.current = a;
      if (from !== undefined) a.currentTime = from;
      if (speaks !== a) speaks?.pause();
      speaks = a;
      await a.play();
    } catch (x) {
      loading.current = null;
      if ((x as Error)?.name !== "AbortError") failed(x);
    }
  };
  const jump = (x: number) => {
    const r = box.current!.getBoundingClientRect();
    void play(Math.max(0, Math.min(0.999, (x - r.left) / r.width)) * e.audio_secs);
  };
  return (
    <span className="plays-back">
      <button type="button" className="round" aria-label={plays ? "Pause" : "Listen to it"} onClick={() => (plays ? audio.current?.pause() : void play())}>
        {plays ? (
          <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
            <rect x="4" y="3" width="2.8" height="10" rx="1" />
            <rect x="9.200" y="3" width="2.8" height="10" rx="1" />
          </svg>
        ) : (
          <Play size={14} />
        )}
      </button>
      <span ref={box} className="plays-bars" onPointerDown={(x) => jump(x.clientX)}>
        {bars.map((h, i) => (
          <i key={i} style={{ height: `${Math.round(h * 100)}%` }} />
        ))}
      </span>
      <span ref={time} className="plays-time">
        {clock(Math.round(e.audio_secs))}
      </span>
    </span>
  );
}

/** `onNew`: there is another text now. */
export function WriteAgain({ e, busy, set }: { e: HistoryEntry; busy: string | null; set: (model: string | null, now?: HistoryEntry) => void }) {
  const { settings } = useStore();
  const usable = useUsable();
  const { groups, here } = useChoices("dictation", "");
  const same = (provider: string | undefined, model: string) => `${provider ?? ""} ${model}`;
  const has = new Set([same(e.stt_provider, e.stt_model), ...(e.versions ?? []).map((v) => same(v.provider, v.model))]);
  const go = (model: ModelRef) => {
    set(model.model);
    api.writeAgain(e.id, model).then((now) => set(null, now), (x) => (set(null), failed(x)));
  };
  const all = [
    ...here.filter((m) => m.state === "here").map((m) => ({ provider: "local" as ProviderId, id: m.id, name: m.name })),
    ...groups.filter((g) => g.id !== "local" && usable({ provider: g.id })).flatMap((g) => g.rows.map((r) => ({ provider: g.id as ProviderId, id: r.id, name: r.name }))),
  ].filter((m) => !has.has(same(m.provider, m.id)));
  return (
    <Popover
      className="writes-again"
      button={(p) => (
        <button type="button" className="press" aria-haspopup="menu" disabled={!!busy} {...p}>
          <span className={busy ? "turns-round" : undefined}>
            <Again />
          </span>
          <Swap text={busy ? "Writing…" : "Write it again"} />
        </button>
      )}
    >
      {(close) => (
        <>
          <p className="group-of">With another model</p>
          {all.slice(0, 6).map((m) => (
            <button key={`${m.provider}${m.id}`} type="button" role="menuitem" onClick={() => (close(), go({ provider: m.provider, model: m.id }))}>
              <Whose id={m.provider === "local" ? "local" : makerOf({ provider: m.provider, model: m.id })} />
              <span>{m.name}</span>
            </button>
          ))}
          {!all.length && <p className="nothing">{settings.dictation.stt.provider ? "There is no other model yet. Connect a service, or download one." : "Choose a model first."}</p>}
        </>
      )}
    </Popover>
  );
}

/** Which of the texts counts. */
export function Versions({ e, set }: { e: HistoryEntry; set: (now: HistoryEntry) => void }) {
  const name = useModelName();
  if ((e.versions?.length ?? 0) < 2) return null;
  return (
    <div className="versions">
      <Switcher
        radio
        label="Written by"
        even={false}
        value={String(e.versions!.findIndex((v) => v.model === e.stt_model && v.provider === e.stt_provider))}
        set={(i) => {
          const v = e.versions![Number(i)];
          // It is seen at once. What is kept follows.
          set({ ...e, text: v.text, transcript: v.transcript, stt_model: v.model, stt_provider: v.provider });
          api.chooseVersion(e.id, Number(i)).then(set, failed);
        }}
        options={e.versions!.map((v, i) => ({ value: String(i), name: name("dictation", { provider: v.provider as ProviderId, model: v.model }) }))}
      />
      <small>The one you see is kept</small>
    </div>
  );
}
