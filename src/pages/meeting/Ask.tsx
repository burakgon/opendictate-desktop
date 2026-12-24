import { useEffect, useRef, useState, type ReactNode } from "react";
import { Entry, Link, Notice, cx, useSay } from "../../components/ui";
import { Fix } from "../../components/Fix";
import { api, asTrouble, meetings, type Meeting, type Trouble } from "../../lib/api";
import { clock } from "../../lib/format";

/** `[12]` in an answer is the twelfth line of the transcript: shown as the moment it was said. */
function linked(text: string, meeting: Meeting, onShow: (line: number) => void): ReactNode[] {
  return text.split(/((?:\s*\[\d+(?:[,–-]\s*\d+)*\])+)/g).map((part, i) => {
    if (i % 2 === 0) return part;
    const lines = [...new Set([...part.matchAll(/\d+/g)].map((n) => Number(n[0]) - 1))].filter((n) => meeting.lines[n]);
    return lines.slice(0, 3).map((n) => (
      <button key={`${i}:${n}`} type="button" title="Show in the transcript" className="ml-1.5 text-base tabular-nums text-ink-3 hover:text-link" onClick={() => onShow(n)}>
        {clock(meeting.lines[n].start)}
      </button>
    ));
  });
}

function Answer({ text, meeting, onShow }: { text: string; meeting: Meeting; onShow: (line: number) => void }) {
  const plain = text.replace(/\*\*(.+?)\*\*/g, "$1").replace(/^#+\s+/gm, "");
  return (
    <div className="selectable text-read">
      {plain.split("\n").map((line, i) => {
        if (!line.trim()) return <div key={i} className="h-2.5" />;
        const item = /^\s*(?:[-*•]|\d+\.)\s+/.exec(line);
        return (
          <div key={i} className={cx(item && "relative pl-4")}>
            {item && <span className="absolute left-0 text-ink-3">{/\d/.test(item[0]) ? item[0].trim() : "–"}</span>}
            {linked(item ? line.slice(item[0].length) : line, meeting, onShow)}
          </div>
        );
      })}
    </div>
  );
}

const IDEAS = [
  { name: "Write a follow-up e-mail", ask: "Write a follow-up e-mail to everyone who took part, in the language of the meeting." },
  { name: "What did I promise?", ask: "What did I promise to do, and by when?" },
  { name: "Where did we disagree?", ask: "Where did people disagree, and how was it settled?" },
];

/** Questions about the meeting, and what the model found in it. */
export function Ask({ meeting, onShow }: { meeting: Meeting; onShow: (line: number) => void }) {
  const say = useSay();
  const [question, setQuestion] = useState("");
  const [asking, setAsking] = useState<string | null>(null);
  const [trouble, setTrouble] = useState<Trouble | null>(null);
  const end = useRef<HTMLDivElement>(null);
  const count = useRef(meeting.asked.length);

  useEffect(() => {
    if (meeting.asked.length > count.current) end.current?.scrollIntoView({ block: "nearest" });
    count.current = meeting.asked.length;
  }, [meeting.asked.length]);

  const ask = async (q: string) => {
    if (!q.trim() || asking) return;
    setAsking(q);
    setTrouble(null);
    setQuestion("");
    try {
      await meetings.ask(meeting.id, q.trim());
    } catch (e) {
      setTrouble(asTrouble(e));
      setQuestion(q);
    } finally {
      setAsking(null);
    }
  };

  return (
    <section className="mt-10">
      {meeting.asked.map((a, i) => (
        <Entry key={i} className="group mb-6">
          <p className="selectable text-read font-semibold">{IDEAS.find((x) => x.ask === a.question)?.name ?? a.question}</p>
          <div className="mt-1">
            <Answer text={a.answer} meeting={meeting} onShow={onShow} />
          </div>
          <div className="mt-1.5 flex gap-4">
            <Link onClick={() => api.copy(a.answer.replace(/\s*\[\d+(?:[,–-]\s*\d+)*\]/g, "")).then(() => say("Copied"))}>Copy</Link>
            <Link onClick={() => meetings.forgetAnswer(meeting.id, i)}>Delete</Link>
          </div>
        </Entry>
      ))}
      <Entry>
        {asking && (
          <div className="mb-6">
            <p className="text-read font-semibold">{IDEAS.find((x) => x.ask === asking)?.name ?? asking}</p>
            <p className="mt-1 text-read text-ink-2">
              Reading the transcript
              <span className="caret" />
            </p>
          </div>
        )}
        {trouble && (
          <Notice className="mb-3" action={<Fix trouble={trouble} />}>
            {trouble.text}
          </Notice>
        )}
        <div ref={end} className="scroll-mb-12">
          <form
            onSubmit={(e) => {
              e.preventDefault();
              ask(question);
            }}
          >
            <input
              className="control field h-9 w-full text-read"
              value={question}
              placeholder="Ask about this meeting"
              aria-label="Ask about this meeting"
              onChange={(e) => setQuestion(e.target.value)}
            />
          </form>
          <div className="mt-2 flex flex-wrap gap-x-5 gap-y-1">
            {IDEAS.filter((x) => !meeting.asked.some((a) => a.question === x.ask)).map((x) => (
              <Link key={x.name} disabled={!!asking} onClick={() => ask(x.ask)}>
                {x.name}
              </Link>
            ))}
          </div>
        </div>
      </Entry>
    </section>
  );
}
