import { useEffect, useRef, type ReactNode } from "react";
import { Fix } from "../../components/Fix";
import { Up } from "../../components/icons";
import { Button, Glass, Notice, useSay } from "../../components/ui";
import { api, asTrouble, meetings, type Meeting } from "../../lib/api";
import { clock } from "../../lib/format";
import { useQuestion } from "../../lib/live";
import { colour, coloursOf } from "../../lib/voices";
import { usePlayer } from "./player";

/** `[12]` in an answer is the twelfth line of the transcript: shown as the moment it was said. */
function linked(text: string, meeting: Meeting, onShow: (line: number) => void): ReactNode[] {
  const colours = coloursOf(meeting.speakers);
  return text.split(/((?:\s*\[\d+(?:[,–-]\s*\d+)*\])+)/g).map((part, i) => {
    if (i % 2 === 0) return part;
    const lines = [...new Set([...part.matchAll(/\d+/g)].map((n) => Number(n[0]) - 1))].filter((n) => meeting.lines[n]);
    return lines.slice(0, 3).map((n) => {
      const who = colours.get(meeting.lines[n].speaker ?? -1);
      return (
        <button key={`${i}:${n}`} type="button" title="Show in the transcript" className="src" onClick={() => onShow(n)}>
          <span className="bars">
            <i data-ink={who === 0 ? "" : undefined} style={{ background: colour(who) }} />
          </span>
          {clock(meeting.lines[n].start)}
        </button>
      );
    });
  });
}

function Answer({ text, meeting, onShow }: { text: string; meeting: Meeting; onShow: (line: number) => void }) {
  const plain = text.replace(/\*\*(.+?)\*\*/g, "$1").replace(/^#+\s+/gm, "");
  return plain.split("\n").map((line, i) => {
    if (!line.trim()) return null;
    const item = /^\s*(?:[-*•]|(\d+)\.)\s+/.exec(line);
    return (
      <p key={i} className={item ? "item" : undefined} data-n={item?.[1]}>
        {linked(item ? line.slice(item[0].length) : line, meeting, onShow)}
      </p>
    );
  });
}

const IDEAS = [
  { name: "Write a follow-up e-mail", ask: "Write a follow-up e-mail to everyone who took part, in the language of the meeting." },
  { name: "What did I promise?", ask: "What did I promise to do, and by when?" },
  { name: "Where did we disagree?", ask: "Where did people disagree, and how was it settled?" },
];
const nameOf = (question: string) => IDEAS.find((x) => x.ask === question)?.name ?? question;

/** Questions about the meeting, and what the model found in it. Opens out of the shelf. */
export function Ask({ meeting, open, setOpen, onShow }: { meeting: Meeting; open: boolean; setOpen: (v: boolean) => void; onShow: (line: number) => void }) {
  const say = useSay();
  const player = usePlayer();
  const [{ text, asked, trouble }, change] = useQuestion(meeting.id);
  const field = useRef<HTMLInputElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const roll = useRef<HTMLDivElement>(null);
  const count = meeting.asked.length;

  // The newest answer is in sight: its beginning, if it is a long one.
  useEffect(() => {
    if (!open) return;
    const last = roll.current?.querySelector<HTMLElement>("section:last-of-type");
    if (roll.current && last) roll.current.scrollTop = last.offsetTop - 4;
  }, [open, count, asked, trouble]);

  useEffect(() => {
    if (!open) return;
    player.pause();
    const focus = window.setTimeout(() => field.current?.focus({ preventScroll: true }), 60);
    const outside = (e: MouseEvent) => {
      const at = e.target as Node;
      if (!panel.current?.contains(at) && !form.current?.contains(at) && !(e.target as HTMLElement).closest(".menu, dialog, .toast")) setOpen(false);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      setOpen(false);
    };
    window.addEventListener("mousedown", outside, true);
    window.addEventListener("keydown", key, true);
    return () => {
      window.clearTimeout(focus);
      // Otherwise what is typed next goes on into a field nobody sees.
      if (form.current?.contains(document.activeElement) || panel.current?.contains(document.activeElement)) (document.activeElement as HTMLElement).blur();
      window.removeEventListener("mousedown", outside, true);
      window.removeEventListener("keydown", key, true);
    };
  }, [open]);

  const ask = async (q: string) => {
    if (!q.trim() || asked) return;
    change({ asked: q, trouble: null, text: "" });
    try {
      await meetings.ask(meeting.id, q.trim());
      change({ asked: null });
    } catch (e) {
      change({ asked: null, trouble: asTrouble(e), text: q });
    }
  };
  const show = (line: number) => {
    setOpen(false);
    onShow(line);
  };
  const ideas = IDEAS.filter((x) => !meeting.asked.some((a) => a.question === x.ask));

  return (
    <>
      <form
        ref={form}
        className="ask"
        onSubmit={(e) => {
          e.preventDefault();
          ask(text);
        }}
      >
        <Glass />
        <button type="button" className="open" tabIndex={open ? -1 : 0} aria-expanded={open} onClick={() => setOpen(true)}>
          Ask
        </button>
        <input ref={field} type="text" value={text} tabIndex={open ? 0 : -1} placeholder="Ask about this meeting" aria-label="Ask about this meeting" autoComplete="off" onChange={(e) => change({ text: e.target.value })} />
        <button type="submit" className="send" aria-label="Ask" tabIndex={open ? 0 : -1} disabled={!text.trim() || !!asked}>
          <Up />
        </button>
      </form>
      <div ref={panel} className="answer" inert={!open}>
        <Glass />
        <div ref={roll}>
          {meeting.asked.map((a, i) => (
            <section key={i} className="selectable">
              <h3>{nameOf(a.question)}</h3>
              <Answer text={a.answer} meeting={meeting} onShow={show} />
              <div className="actions">
                <Button onClick={() => api.copy(a.answer.replace(/\s*\[\d+(?:[,–-]\s*\d+)*\]/g, "")).then(() => say("Copied"))}>Copy</Button>
                <Button onClick={() => meetings.forgetAnswer(meeting.id, i)}>Delete</Button>
              </div>
            </section>
          ))}
          {asked && (
            <section>
              <h3>{nameOf(asked)}</h3>
              <p className="hint">
                Reading the transcript
                <i className="caret" />
              </p>
            </section>
          )}
          {trouble && (
            <section>
              <Notice title={trouble.text} action={<Fix trouble={trouble} />} />
            </section>
          )}
          {!asked &&
            ideas.map((x) => (
              <button key={x.name} type="button" className="idea" onClick={() => ask(x.ask)}>
                {x.name}
              </button>
            ))}
        </div>
      </div>
    </>
  );
}
