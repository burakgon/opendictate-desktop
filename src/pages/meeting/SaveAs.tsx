// One or more meetings as files. On the left what kind of file, on the right what it is going to look like, with the real words
// in it. What can be left out is chosen right below.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Cover } from "../../components/Cover";
import { File, List, Loud, Note, Pen, Phone } from "../../components/icons";
import { Fits, Swap } from "../../components/parts";
import { Switcher } from "../../components/Switcher";
import { titleOf } from "../../components/Side";
import { Button, cx, Dialog } from "../../components/ui";
import { api, meetings, type Brief, type Meeting } from "../../lib/api";
import { clock, day, length, names, time } from "../../lib/format";
import { hazy, quick } from "../../lib/move";
import { inkOf } from "../../lib/people";
import { failed, say } from "../../lib/say";
import { castIn } from "../../lib/sound";
import { calm } from "../../lib/tick";

type Kind = "pdf" | "word" | "text" | "subtitles" | "markdown" | "sound";
const KINDS: { id: Kind; name: string; for: string; sign: ReactNode; ends: string[] }[] = [
  { id: "pdf", name: "PDF", for: "To send or print", sign: <File />, ends: ["pdf"] },
  { id: "word", name: "Word", for: "To go on writing", sign: <Pen />, ends: ["docx"] },
  { id: "text", name: "Text", for: "Opens everywhere", sign: <Note />, ends: ["txt"] },
  { id: "subtitles", name: "Subtitles", for: "To go with a video", sign: <Phone />, ends: ["srt", "vtt"] },
  { id: "markdown", name: "Markdown", for: "For your notes app", sign: <List />, ends: ["md"] },
  { id: "sound", name: "Sound", for: "To listen to it again", sign: <Loud />, ends: ["flac"] },
];
/** Roughly, for a minute of sound. */
const MB: Record<string, number> = { m4a: 0.36, mp3: 0.48, flac: 0.9, wav: 1.9 };

type Part = "summary" | "transcript" | "notes" | "names" | "times";
const PARTS: Record<Part, string> = { summary: "Summary", transcript: "Transcript", notes: "Your notes", names: "Names", times: "Times" };
/** The kinds of sound this computer can write. */
let canWrite: string[] | null = null;
/** What somebody chose is still chosen the next time. */
let kept: { kind: Kind; parts: Record<Part, boolean>; ends: Partial<Record<Kind, string>> } = { kind: "pdf", parts: { summary: true, transcript: true, notes: false, names: true, times: true }, ends: {} };

export function SaveAs({ list, tongue, onClose }: { list: Brief[]; /** The transcript was translated. */ tongue?: { name: string; lines: string[] } | null; onClose: () => void }) {
  const [m, setM] = useState<Meeting | null>(null);
  const [kind, setKind] = useState(kept.kind);
  const [parts, setParts] = useState(kept.parts);
  const [ends, setEnds] = useState(kept.ends);
  const [busy, setBusy] = useState(false);
  const [other, setOther] = useState<"own" | "other">(tongue ? "other" : "own");
  const first = list[0];
  const many = list.length > 1;
  useEffect(() => void meetings.get(first.id).then(setM, failed), [first.id]);
  useEffect(() => void (kept = { kind, parts, ends }), [kind, parts, ends]);
  const [sounds, setSounds] = useState(canWrite);
  useEffect(() => {
    if (!canWrite) meetings.kinds().then((all) => setSounds((canWrite = all)), console.error);
  }, []);
  const known = KINDS.find((k) => k.id === kind)!;
  const its = kind === "sound" && sounds?.length ? { ...known, ends: sounds } : known;
  const end = its.ends.find((x) => x === ends[kind]) ?? its.ends[0];
  const can: Part[] = kind === "sound" ? [] : kind === "subtitles" ? ["names"] : (["summary", "transcript", "notes", "names", "times"] as Part[]).filter((p) => (p === "names" || p === "times" ? parts.transcript : p === "notes" ? many || !!m?.notes.trim() : true));
  const nothing = !["sound", "subtitles"].includes(kind) && !can.some((p) => p !== "names" && p !== "times" && parts[p]);
  const size = list.reduce((n, b) => n + (b.secs / 60) * MB[end], 0);
  const does = async () => {
    setBusy(true);
    try {
      const to = await meetings.saveAs(list.map((b) => b.id), { end, parts, language: other === "other" && kind !== "sound" ? (tongue?.name ?? null) : null });
      // Whoever thinks better of it only wants another place, or another kind.
      if (!to) return setBusy(false);
      say(to[1] > 1 ? `${to[1]} files saved` : "Saved", false, { name: "Show", does: () => void api.showFile(to[0]).catch(failed) });
      onClose();
    } catch (e) {
      failed(e);
      setBusy(false);
    }
  };
  const keys = (e: KeyboardEvent) => {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!by) return;
    e.preventDefault();
    const next = (KINDS.findIndex((k) => k.id === kind) + by + KINDS.length) % KINDS.length;
    setKind(KINDS[next].id);
    (e.currentTarget.children[next] as HTMLElement).focus();
  };
  return (
    <Dialog
      title={many ? `Save ${list.length} meetings` : "Save as a file"}
      onClose={onClose}
      actions={
        <>
          <span className="saves-name">
            <Swap text={many ? `${list.length} files, one for each meeting` : `${titleOf(first)}.${end}`} />
          </span>
          <Button quiet onClick={onClose}>
            Cancel
          </Button>
          <Button primary busy={busy || nothing} onClick={does}>
            {many ? "Choose a folder…" : "Save…"}
          </Button>
        </>
      }
    >
      <div className="saves-as">
        <div className="saves-kinds" role="radiogroup" aria-label="Kind of file" onKeyDown={keys}>
          {KINDS.map((k) => (
            <button key={k.id} type="button" role="radio" aria-checked={k.id === kind} tabIndex={k.id === kind ? 0 : -1} data-start={k.id === kind ? true : undefined} className={cx("saves-kind", k.id === kind && "is")} onClick={() => setKind(k.id)}>
              {k.id === kind && <motion.i layoutId="saves-kind" className="saves-on" transition={quick} />}
              {k.sign}
              <span>
                <b>{k.name}</b>
                <small>{k.for}</small>
              </span>
            </button>
          ))}
        </div>
        <div className="saves-look">
          <div className="saves-sheets" data-many={many || undefined}>
            <AnimatePresence mode="popLayout" initial={false}>
              <motion.div key={kind} className="saves-sheet" data-kind={kind} initial={{ opacity: 0, y: 18, scale: 0.96, ...hazy(4) }} animate={{ opacity: 1, y: 0, scale: 1, ...hazy(0) }} exit={{ opacity: 0, y: -10, scale: 0.97, ...hazy(3), transition: { duration: 0.12 } }} transition={quick}>
                {m && <Looks m={m} b={first} kind={kind} end={end} parts={parts} lines={other === "other" ? tongue?.lines : undefined} />}
              </motion.div>
            </AnimatePresence>
          </div>
          <Fits>
            <div className="saves-parts">
              {its.ends.length > 1 && <Switcher radio label="Kind of file" even={false} value={end} set={(v) => setEnds((e) => ({ ...e, [kind]: v }))} options={its.ends.map((x) => ({ value: x, name: x.toUpperCase() }))} />}
              {tongue && kind !== "sound" && (
                <Switcher
                  radio
                  label="Language"
                  even={false}
                  value={other}
                  set={setOther}
                  options={[
                    { value: "own", name: "Original" },
                    { value: "other", name: tongue.name },
                  ]}
                />
              )}
              {can.map((p) => (
                <button key={p} type="button" role="switch" aria-checked={parts[p]} className={cx("saves-part", parts[p] && "is")} onClick={() => setParts((x) => ({ ...x, [p]: !x[p] }))}>
                  <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                    <motion.path d="m3.4 8.5 3 3 6.2-6.800" initial={false} animate={{ pathLength: parts[p] ? 1 : 0, opacity: parts[p] ? 1 : 0 }} transition={{ duration: 0.18 }} />
                  </svg>
                  {PARTS[p]}
                </button>
              ))}
              {kind === "sound" && <small className="saves-size">{`${length(list.reduce((n, b) => n + b.secs, 0))}, about ${size < 10 ? size.toFixed(1) : Math.round(size)} MB`}</small>}
              {nothing && <small className="saves-size">Choose what goes in.</small>}
            </div>
          </Fits>
        </div>
      </div>
    </Dialog>
  );
}

const stamp = (secs: number, end: string) => new Date(secs * 1000).toISOString().slice(11, 23).replace(".", end === "srt" ? "," : ".");
/** Parts of the page come and go in their place. */
const Part = ({ is, children }: { is: boolean; children: ReactNode }) => (
  <AnimatePresence initial={false}>
    {is && (
      <motion.div className="saves-bit" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 420, damping: 40, opacity: { duration: 0.14 } }}>
        {children}
      </motion.div>
    )}
  </AnimatePresence>
);

/** The beginning of the file. */
function Looks({ m, b, kind, end, parts, lines }: { m: Meeting; b: Brief; kind: Kind; end: string; parts: Record<Part, boolean>; lines?: string[] }) {
  // Whoever gets the file doesn’t know who "you" is.
  const cast = useMemo(() => castIn(m).map((c) => (c.me ? { ...c, name: m.me || "Me" } : c)), [m]);
  const who = (id: number | null) => cast[m.speakers.findIndex((s) => s.id === id)];
  const text = (i: number) => lines?.[i] ?? m.lines[i].text;
  const some = m.lines.slice(0, 9);
  const people = names(b.people.map((p) => (p === "Me" ? m.me || "Me" : p)));
  if (kind === "sound")
    return (
      <div className="saves-sound">
        <Cover b={b} size={132} opens />
        <b>{titleOf(b)}</b>
        <small>{length(b.secs)}</small>
      </div>
    );
  if (kind === "subtitles") return some.length ? <Cues m={m} end={end} named={parts.names} who={(id) => who(id)?.name ?? ""} text={text} /> : <p className="saves-none">Nothing was written down that could go below a video.</p>;
  const plain = kind === "text" || kind === "markdown";
  const md = kind === "markdown";
  const actions = m.summary?.actions.slice(0, 4) ?? [];
  const head = (t: string) => (plain ? <p className="saves-h">{md ? `## ${t}` : t.toUpperCase()}</p> : <h4>{t}</h4>);
  return (
    <div className={plain ? "saves-plain" : "saves-page"}>
      {plain ? <p className="saves-h">{md ? `# ${titleOf(b)}` : titleOf(b)}</p> : <h3>{titleOf(b)}</h3>}
      <p className="saves-when">{`${day(m.started)}, ${time(m.started)} · ${length(m.secs)} · ${people}`}</p>
      <Part is={parts.summary && !!m.summary}>
        <p>{m.summary?.overview}</p>
        {actions.length > 0 && head("To do")}
        {actions.map((a, i) => (
          <p key={i} className="saves-do">
            {plain ? (md ? "- [ ] " : "- ") : <i />}
            <span>{`${a.owner ? `${a.owner}: ` : ""}${a.task}`}</span>
          </p>
        ))}
      </Part>
      <Part is={parts.notes && !!m.notes.trim()}>
        {head("Notes")}
        <p className="saves-notes">{m.notes}</p>
      </Part>
      <Part is={parts.transcript && some.length > 0}>
        {head("Transcript")}
        {some.map((l, i) => {
          const by = who(l.speaker);
          return (
            <p key={i} className="saves-said">
              {parts.times && <small>{clock(l.start)}</small>}
              {parts.names && by && <b style={plain ? undefined : { color: inkOf(by.hue) }}>{md ? `**${by.name}:** ` : `${by.name}: `}</b>}
              {text(i)}
            </p>
          );
        })}
      </Part>
    </div>
  );
}

/** What it looks like below a picture, and in the file. */
function Cues({ m, end, named, who, text }: { m: Meeting; end: string; named: boolean; who: (id: number | null) => string; text: (i: number) => string }) {
  const [at, setAt] = useState(3);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (calm()) return;
    const next = window.setInterval(() => setAt((n) => (n >= 8 ? 1 : n + 1)), 2300);
    return () => window.clearInterval(next);
  }, []);
  useEffect(() => {
    const el = box.current?.children[at - 1] as HTMLElement | undefined;
    if (el) box.current!.scrollTo({ top: el.offsetTop - 12, behavior: calm() ? "auto" : "smooth" });
  }, [at]);
  /** As much as fits below a picture. */
  const cut = (t: string) => {
    const words = t.split(" ");
    let long = "";
    for (const w of words) {
      if (long.length + w.length > 62) break;
      long += `${long && " "}${w}`;
    }
    return long;
  };
  const line = (i: number) => `${named ? `${who(m.lines[i].speaker)}: ` : ""}${cut(text(i))}`;
  return (
    <div className="saves-cues">
      <div className="saves-film">
        <span className="saves-heads" aria-hidden="true">
          <i />
          <i />
          <i />
        </span>
        <AnimatePresence mode="popLayout" initial={false}>
          <motion.p key={at} initial={{ opacity: 0, y: 5 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, transition: { duration: 0.08 } }} transition={{ duration: 0.16 }}>
            <span>{line(at)}</span>
          </motion.p>
        </AnimatePresence>
      </div>
      <div className="saves-list" ref={box}>
        {m.lines.slice(1, 9).map((l, i) => (
          <p key={i} className={cx(i + 1 === at && "is")}>
            {end === "srt" && <span>{i + 1}</span>}
            <span>{`${stamp(l.start, end)} --> ${stamp(l.end, end)}`}</span>
            <span>{line(i + 1)}</span>
          </p>
        ))}
      </div>
    </div>
  );
}
