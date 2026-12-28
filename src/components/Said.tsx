// One text that was spoken, in one line: where it went, and for a command also what was asked for. A click opens it where it
// stands. What can be done with it is only there when somebody comes near, because there are hundreds of them.

import { memo, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { api, type HistoryEntry } from "../lib/api";
import { length, names, shortModel, time } from "../lib/format";
import { room } from "../lib/move";
import { failed, say } from "../lib/say";
import { calm } from "../lib/tick";
import { AppIcon, useApp } from "./AppIcon";
import { Hear, Versions, WriteAgain } from "./Listens";
import { PickIt, takesIt, usePicked, usePicking } from "./Picking";
import { Marked } from "./Find";
import { Star } from "./icons";
import { Copied, Tells, useMoment } from "./parts";
import { Button, cx } from "./ui";

/** Several lines in one. */
const inOne = (text: string) => text.trim().replace(/^[-•*]\s+/, "").replace(/\s*\n+\s*(?:[-•*]\s+)?/g, "  ·  ");

/** `fresh`: it has just been said. */
export const Said = memo(function Said({ e, words, fresh, onDelete, onChange }: { e: HistoryEntry; words: string[]; fresh: boolean; onChange: (e: HistoryEntry) => void; onDelete: (id: number) => void }) {
  const row = useRef<HTMLLIElement>(null);
  const k = `e${e.id}`;
  const is = usePicked(k);
  const picking = usePicking();
  const box = useRef<HTMLDivElement>(null);
  const was = useRef(0);
  const [near, setNear] = useState(false);
  const [open, setOpen] = useState(false);
  const [copied, isCopied] = useMoment();
  useLayoutEffect(() => void (fresh && room(row.current)), []);
  // It grows out of its line, and goes back into it.
  useLayoutEffect(() => {
    const el = box.current!;
    const from = was.current;
    was.current = 0;
    if (!from || calm()) return;
    el.animate([{ height: `${from}px`, overflow: "hidden" }, { height: `${el.offsetHeight}px`, overflow: "hidden" }], { duration: open ? 300 : 200, easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" });
  }, [open]);
  const turn = () => {
    was.current = box.current!.offsetHeight;
    setOpen(!open);
  };
  const comes = () => setNear(true);
  const copy = () => void api.copy(e.text).then(isCopied, failed);
  const key = (k: KeyboardEvent) => {
    if ((k.metaKey || k.ctrlKey) && k.key.toLowerCase() === "c" && !String(getSelection())) (k.preventDefault(), copy());
    if (k.key === "Escape" && open) (k.stopPropagation(), turn());
  };
  return (
    <li ref={row}>
      <div ref={box} className={cx("took", open && "open", is && "is-picked")} onPointerEnter={comes} onFocus={comes} onKeyDown={key}>
        <button type="button" className="take" aria-expanded={open} onClick={(x) => takesIt(x, k) || turn()}>
          <AppIcon id={e.app} size={24} />
          <span className="one-line">
            {e.kind !== "dictation" && (
              <small className="wish">
                <Star size={13} />
                {e.transcript}
              </small>
            )}
            <Marked text={open ? e.text : inOne(e.text)} words={words} />
          </span>
          <time>{time(e.ts)}</time>
        </button>
        {(near || picking) && !open && <PickIt k={k} name={inOne(e.text).slice(0, 60)} />}
        {near && !open && (
          <span className="near">
            <Tells text={copied ? "Copied" : "Copy"} at="end">
              <button type="button" className="icon" tabIndex={-1} aria-label="Copy" onClick={copy}>
                <Copied is={copied} />
              </button>
            </Tells>
          </span>
        )}
        {open && <Details e={e} onChange={onChange} onCopy={copy} copied={copied} onDelete={() => void room(row.current, true).then(() => onDelete(e.id))} />}
      </div>
    </li>
  );
});

/** What was said, what it was about, and how long it took. */
function Details({ e, copied, onCopy, onDelete, onChange }: { e: HistoryEntry; onChange: (e: HistoryEntry) => void; copied: boolean; onCopy: () => void; onDelete: () => void }) {
  const other = !!e.transcript && e.transcript.trim() !== e.text.trim() && e.kind === "dictation";
  const by = names([...new Set([e.stt_model, e.llm_model].filter(Boolean).map((m) => shortModel(m!)))]);
  const [busy, setBusy] = useState<string | null>(null);
  const app = useApp(e.app);
  const took = `${(e.latency_ms / 1000).toFixed(1)} s`;
  return (
    <div className="how-said">
      {(other || e.selection) && (
        <p className="selectable">
          <span className="label">{other ? "You said" : "Before"}</span>
          {other ? e.transcript : e.selection}
        </p>
      )}
      {e.sound && e.kind === "dictation" && (
        <div className="sound-of" data-busy={busy || undefined}>
          <Hear e={e} />
          <WriteAgain e={e} busy={busy} set={(model, now) => (setBusy(model), now && onChange(now))} />
          <Versions e={e} set={onChange} />
        </div>
      )}
      <div className="acts">
        <Button onClick={onCopy}>
          <Copied is={copied} /> Copy
        </Button>
        {other && (
          <Button quiet onClick={() => api.copy(e.transcript).then(() => say("Copied"), failed)}>
            Copy what was said
          </Button>
        )}
        <Button quiet onClick={onDelete}>
          Delete
        </Button>
        <small title={by && `By ${by}`}>
          {[app && `${e.inserted ? "Typed" : "Dictated"} in ${app.name}`, e.audio_secs > 0 && `${length(e.audio_secs)} of speech`, `ready after ${took}`].filter(Boolean).join(" · ")}
        </small>
      </div>
    </div>
  );
}
