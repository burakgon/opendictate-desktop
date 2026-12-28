// The words of whoever speaks: names it has to spell right, and short phrases that stand for long ones.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState } from "react";
import { Arrow, Close, Plus } from "../components/icons";
import { Page } from "../components/Page";
import { Tells } from "../components/parts";
import { Rows } from "../components/Rows";
import { Top } from "../components/Top";
import { cx, IconButton, Text } from "../components/ui";
import { meetings, type Replacement } from "../lib/api";
import { isEnter } from "../lib/keys";
import { quick, rise } from "../lib/move";
import { isMac } from "../lib/platform";
import { useNav } from "../lib/nav";
import { useStore } from "../lib/store";
import { unlearn } from "../lib/learn";
import { Tones } from "./words/Tones";
import { Switch } from "../components/ui";

const listOf = (text: string) => [...new Set(text.split(/[,;\n]/).map((t) => t.trim()).filter(Boolean))];

export function WordsPage({ find }: { find?: string }) {
  const { settings: s, update } = useStore();
  const { route } = useNav();
  const [here, setHere] = useState<string | null>(null);
  useEffect(() => {
    if (!find) return;
    setHere(find);
    const wait = window.setTimeout(() => setHere(null), 1700);
    return () => window.clearTimeout(wait);
  }, [route]);
  const terms = useMemo(() => listOf(s.dictation.vocabulary), [s.dictation.vocabulary]);
  const setTerms = (v: string[]) => update((s) => void ((s.dictation.vocabulary = v.join(", ")), (s.dictation.learned = s.dictation.learned.filter((l) => v.includes(l.word)))));
  // The newest is drawn first, by the light above.
  const names = useMemo(() => [...terms].reverse().filter((w) => w.length < 24).slice(0, 5), [terms]);
  return (
    <Page name="words" title="Words">
      <article className="page home words-of">
        <motion.div {...rise(0)}>
          <Top title="Names it always spells right" text="In dictation and in meetings. Terms of your work, too." light={{ kind: "names", texts: names }}>
            <Adds list={terms} set={setTerms} />
          </Top>
        </motion.div>
        <motion.section className={cx("day", here === "names" && "flash")} {...rise(1)}>
          <h2>
            Names <small>{terms.length}</small>
            <span className="learns-too">
              Learn from my corrections
              <Switch label="Learn from my corrections" checked={s.dictation.learns} onChange={(on) => update((s) => void (s.dictation.learns = on))} />
            </span>
          </h2>
          <Terms list={terms} set={setTerms} />
          <Learned />
          <Offers list={terms} set={setTerms} />
        </motion.section>
        <motion.section className={cx("day", here === "style" && "flash")} {...rise(2)}>
          <Tones />
        </motion.section>
        <motion.section className={cx("day", here === "replace" && "flash")} {...rise(3)}>
          <Swaps list={s.dictation.replacements} change={(f) => update((s) => f(s.dictation.replacements))} />
        </motion.section>
      </article>
    </Page>
  );
}

/** Names it has learned by itself. One click, and it forgets one again. */
function Learned() {
  const { settings: s, update } = useStore();
  const all = s.dictation.learned;
  if (!all.length && !s.dictation.learns) return null;
  return (
    <div className="offers learned">
      <span>{all.length ? "Learned from you" : isMac ? "When you correct a name after it was typed, it is remembered here." : "When you correct a name in a transcript, it is remembered here."}</span>
      <AnimatePresence mode="popLayout" initial={false}>
        {[...all].reverse().map((l) => (
          <motion.span key={l.word} layout="position" className="learned-one" initial={{ opacity: 0, scale: 0.8 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={quick}>
            <s>{l.was}</s>
            <Arrow size={12} />
            <b>{l.word}</b>
            <Tells text="Forget it" at="above">
              <button type="button" aria-label={`Forget ${l.word}`} onClick={() => update((s) => unlearn(s, l.word))}>
                <Close size={11} />
              </button>
            </Tells>
          </motion.span>
        ))}
      </AnimatePresence>
    </div>
  );
}

/** Several can be pasted at once. */
function Adds({ list, set }: { list: string[]; set: (v: string[]) => void }) {
  const [text, setText] = useState("");
  const add = () => {
    const fresh = listOf(text).filter((w) => !list.includes(w));
    if (fresh.length) set([...list, ...fresh]);
    setText("");
  };
  return (
    <label className="find adds-word" data-lens="">
      <Plus size={15} />
      <input
        value={text}
        aria-label="Add a name or a term"
        placeholder="Add a name or a term"
        spellCheck={false}
        autoComplete="off"
        onChange={(e) => setText(e.target.value)}
        onBlur={add}
        onKeyDown={(e) => {
          if (!isEnter(e) && e.key !== ",") return;
          e.preventDefault();
          add();
        }}
      />
      {!!text.trim() && <kbd>↩</kbd>}
    </label>
  );
}

function Terms({ list, set }: { list: string[]; set: (v: string[]) => void }) {
  return (
    <div className="terms">
      <AnimatePresence mode="popLayout" initial={false}>
        {[...list].reverse().map((w) => (
          <motion.span key={w} layout className="chip" initial={{ opacity: 0, scale: 0.7 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.7, transition: { duration: 0.12 } }} transition={quick}>
            {w}
            <button type="button" aria-label={`Remove ${w}`} onClick={() => set(list.filter((x) => x !== w))}>
              <Close size={11} />
            </button>
          </motion.span>
        ))}
      </AnimatePresence>
    </div>
  );
}

/** Names from the meetings that aren't among them yet. One click, and they are. */
function Offers({ list, set }: { list: string[]; set: (v: string[]) => void }) {
  const [known, setKnown] = useState<string[]>([]);
  useEffect(() => void meetings.names().then(setKnown, console.error), []);
  const has = new Set(list.map((w) => w.toLowerCase()));
  const some = known.filter((n) => !has.has(n.toLowerCase())).slice(0, 6);
  if (!some.length) return null;
  return (
    <div className="offers">
      <span>From your meetings</span>
      <AnimatePresence mode="popLayout" initial={false}>
        {some.map((n) => (
          <motion.button key={n} layout="position" type="button" aria-label={`Add ${n}`} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={quick} onClick={() => set([...list, n])}>
            <Plus size={12} />
            {n}
          </motion.button>
        ))}
      </AnimatePresence>
    </div>
  );
}

/** What is said, and what is typed for it. A line becomes two fields when it is clicked. */
function Swaps({ list, change }: { list: Replacement[]; change: (f: (l: Replacement[]) => void) => void }) {
  const [open, setOpen] = useState<number | null>(null);
  const close = () => {
    setOpen(null);
    // Without one of the two it would do nothing.
    if (list.some((r) => !r.from.trim() || !r.to.trim())) change((l) => void l.splice(0, l.length, ...l.filter((r) => r.from.trim() && r.to.trim())));
  };
  return (
    <>
      <h2>
        Phrases <small>Say a few words, and it types the whole thing</small>
        <button
          type="button"
          className="pull"
          onClick={() => {
            change((l) => void l.push({ from: "", to: "" }));
            setOpen(list.length);
          }}
        >
          <Plus size={13} /> New phrase
        </button>
      </h2>
      <Rows className="swaps">
        <AnimatePresence initial={false}>
        {list.map((r, i) => (
          <motion.div
            key={i}
            className={cx("one-swap took", open === i && "open")}
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={quick}
            onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && open === i && close()}
            onKeyDown={(e) => open === i && (isEnter(e) || e.key === "Escape") && (e.stopPropagation(), close())}
          >
            {open === i ? (
              <div>
                <Text autoFocus={!r.from} value={r.from} placeholder="What you say" aria-label="What you say" onChange={(e) => change((l) => void (l[i].from = e.target.value))} />
                <Arrow size={15} />
                <Text autoFocus={!!r.from} className="wide" value={r.to} placeholder="What it types" aria-label="What it types" onChange={(e) => change((l) => void (l[i].to = e.target.value))} />
              </div>
            ) : (
              <div>
                <button type="button" onClick={() => setOpen(i)}>
                  <q>{r.from}</q>
                  <Arrow size={15} />
                  <span>{r.to}</span>
                </button>
                <Tells text="Remove" at="end">
                  <IconButton label={`Remove ${r.from}`} onClick={() => change((l) => void l.splice(i, 1))}>
                    <Close size={14} />
                  </IconButton>
                </Tells>
              </div>
            )}
          </motion.div>
        ))}
      </AnimatePresence>
      </Rows>
    </>
  );
}
