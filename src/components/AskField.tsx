// Questions about what was said in meetings are asked where the meetings are: about all of them above their list, about one of
// them below its summary. The answer comes right below the question.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, asTrouble, meetings, type Answered, type Brief, type Meeting, type Trouble } from "../lib/api";
import { Cell } from "../lib/cell";
import { day, time } from "../lib/format";
import { isEnter } from "../lib/keys";
import { useBriefs } from "../lib/live";
import { quick, soft } from "../lib/move";
import { useNav } from "../lib/nav";
import { failed } from "../lib/say";
import { serviceOf } from "../lib/services";
import { useStore } from "../lib/store";
import { IDEAS } from "../pages/meeting/Summary";
import { Answer, withoutMarks } from "./Answer";
import { Cover } from "./Cover";
import { Fix } from "./Fix";
import { Ask, Close, Up } from "./icons";
import { Copied, Fits, useMoment } from "./parts";
import { titleOf } from "./Side";
import { Button, cx, IconButton } from "./ui";

/** What was asked about all meetings. Whoever looks at another page meanwhile finds the answer when they come back. */
interface Asked {
  q: string;
  waits: boolean;
  answer: Answered | null;
  trouble: Trouble | null;
  /** What was asked right before it, and answered. */
  before: [string, string][];
}
const asked = new Cell<Asked | null>(null);
function put(q: string) {
  const last = asked.value;
  const before: [string, string][] = last?.answer ? [...last.before, [last.q, withoutMarks(last.answer.text)] as [string, string]].slice(-3) : [];
  const own: Asked = { q, waits: true, answer: null, trouble: null, before };
  asked.set(own);
  const done = (change: Partial<Asked>) => asked.value === own && asked.set({ ...own, waits: false, ...change });
  meetings.askAll(q, before).then(
    (answer) => done({ answer }),
    (e) => done({ trouble: asTrouble(e) }),
  );
}
/** Somebody typed a question where things are searched. */
export const askThem = (q: string) => put(q);

/** What works for everybody. */
const TRY = [
  { name: "What is still open?", ask: "What is still open?" },
  { name: "What did I promise?", ask: "What did I promise to do?" },
  { name: "What did we decide?", ask: "What was decided in the last meetings?" },
];

function Field({ hint, ideas, busy, ask }: { hint: string; ideas: { name: string; ask: string }[]; busy: boolean; ask: (q: string) => void }) {
  const [q, setQ] = useState("");
  const { settings } = useStore();
  const { go } = useNav();
  const does = (text: string) => {
    if (!text.trim() || busy) return;
    // First somebody has to be there who can answer.
    if (!settings.meetings.llm.provider) return go({ page: "meetings", how: { step: "sums" } });
    setQ("");
    ask(text.trim());
  };
  return (
    <>
      <label className="find asks-them" data-lens="">
        <Ask size={16} />
        <input
          value={q}
          placeholder={hint}
          aria-label={hint}
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (!isEnter(e)) return;
            e.preventDefault();
            does(q);
          }}
        />
        <button type="button" className={cx("sends", !!q.trim() && "can")} aria-label="Ask" disabled={!q.trim() || busy} onClick={() => does(q)}>
          <Up size={15} />
        </button>
      </label>
      <div className="could-ask">
        {ideas.map((x) => (
          <button key={x.ask} type="button" disabled={busy} onClick={() => does(x.ask)}>
            {x.name}
          </button>
        ))}
      </div>
    </>
  );
}
const Thinks = () => (
  <p className="thinks" role="status" aria-label="Looking for the answer">
    <i />
    <i />
    <i />
  </p>
);

/** About all meetings, above the list of them. */
export function AskAll() {
  const now = asked.use();
  return (
    <section className="asking">
      <Field hint="Ask about your meetings" ideas={TRY} busy={!!now?.waits} ask={put} />
      <AnimatePresence initial={false}>
        {now && (
          <motion.div key="reply" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={soft} style={{ overflow: "hidden" }}>
            <Reply now={now} />
          </motion.div>
        )}
      </AnimatePresence>
    </section>
  );
}

function Reply({ now }: { now: Asked }) {
  const [is, set] = useMoment();
  const { go } = useNav();
  const briefs = useBriefs();
  const { llm } = useStore().settings.meetings;
  const writer = llm.provider === "custom" ? "your own server" : (serviceOf(llm.provider)?.name ?? "a model");
  const a = now.answer;
  const toMeeting = (id: string, line: number | null) => go(line === null ? { page: "meeting", id } : { page: "meeting", id, line });
  // The meetings the answer comes from, each with the first place it names there.
  const sources = useMemo(() => {
    const out = new Map<string, number | null>();
    for (const [, n] of a?.text.matchAll(/\[(\d+)\]/g) ?? []) {
      const s = a!.sources[Number(n) - 1];
      if (s && (out.get(s.id) ?? null) === null) out.set(s.id, s.line);
    }
    return [...out].flatMap(([id, line]) => {
      const b = briefs?.find((x) => x.id === id);
      return b ? [{ b, line }] : [];
    });
  }, [a, briefs]);
  return (
    <div className="replied">
      <header>
        <span>{now.q}</span>
        <IconButton label="Close the answer" onClick={() => asked.set(null)}>
          <Close size={14} />
        </IconButton>
      </header>
      <Fits>
        {now.waits ? (
          <Thinks />
        ) : now.trouble ? (
          <div className="answer">
            <p>
              <b>That didn’t work.</b> {now.trouble.text}
            </p>
            <span className="after fixes">
              <Fix trouble={now.trouble} />
              <Button onClick={() => put(now.q)}>Try again</Button>
            </span>
          </div>
        ) : (
          <motion.div className="answer" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={soft}>
            <div className="selectable says-so">
              <Answer
                big
                text={a!.text}
                refOf={(n) => {
                  const s = a!.sources[n - 1];
                  const b = sources.find((x) => x.b.id === s?.id)?.b;
                  if (!s || !b) return null;
                  return { at: s.line === null ? null : s.at, title: `${titleOf(b)}, ${day(b.started)}`, mark: <Cover b={b as Brief} size={14} />, go: () => toMeeting(s.id, s.line) };
                }}
              />
            </div>
            <div className="from-these">
              {sources.slice(0, 4).map(({ b, line }) => (
                <button key={b.id} type="button" className="hit" onClick={() => toMeeting(b.id, line)}>
                  <Cover b={b} size={32} />
                  <span className="two">
                    <b>{titleOf(b)}</b>
                    <small>
                      {day(b.started)}, {time(b.started)}
                    </small>
                  </span>
                </button>
              ))}
            </div>
            <span className="after">
              <button type="button" className="text-button" onClick={() => api.copy(withoutMarks(a!.text)).then(set, failed)}>
                <Copied is={is} /> {is ? "Copied" : "Copy"}
              </button>
              <small>{`Written by ${writer} from your meetings. Check what matters.`}</small>
            </span>
          </motion.div>
        )}
      </Fits>
    </div>
  );
}

/** About one meeting, below its summary. The answers stay with it (`Asked` in pages/meeting/Summary.tsx). */
export function AskOne({ m }: { m: Meeting }) {
  const [waits, setWaits] = useState<string | null>(null);
  const [trouble, setTrouble] = useState<Trouble | null>(null);
  const here = useRef(true);
  useEffect(() => {
    here.current = true;
    return () => void (here.current = false);
  }, []);
  const ask = (q: string) => {
    setTrouble(null);
    setWaits(q);
    meetings
      .ask(m.id, q)
      .catch((e) => here.current && setTrouble(asTrouble(e)))
      .finally(() => here.current && setWaits(null));
  };
  return (
    <div className="asking about-one">
      <Field hint="Ask about this meeting" ideas={IDEAS} busy={!!waits} ask={ask} />
      <AnimatePresence initial={false}>
        {(waits || trouble) && (
          <motion.div key="waits" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0, transition: { duration: 0.12 } }} transition={quick} style={{ overflow: "hidden" }}>
            {waits ? (
              <Thinks />
            ) : (
              <p className="didnt">
                <b>That didn’t work.</b> {trouble!.text} <Fix trouble={trouble!} />
              </p>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
