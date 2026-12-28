// A meeting: what came out of it, and every word. While it is being recorded it looks the same, only
// that it still grows.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { Faces } from "../components/Avatar";
import { Cover } from "../components/Cover";
import { FIND, Find } from "../components/Find";
import { Fix } from "../components/Fix";
import { Issues } from "../components/Issues";
import { Again, Back, Copy, More, Out, Pen, People, Save, Search, Trash, Waves } from "../components/icons";
import { Copied, Swap, Tells, useMoment } from "../components/parts";
import { AskOne } from "../components/AskField";
import { finding } from "../components/Search";
import { titleOf } from "../components/Side";
import { Switcher } from "../components/Switcher";
import { Button, cx, Editable, MenuItem, MenuLine, Notice, Popover } from "../components/ui";
import { api, meetings, type Brief, type Meeting, type Progress } from "../lib/api";
import { day, length, names, time } from "../lib/format";
import { arrives } from "../components/RecordIt";
import { scrolls, useLight } from "../light/Light";
import { taking, useBriefs, useMeeting, useNow } from "../lib/live";
import { comes, lands as arrivesAt, leaves } from "../lib/flight";
import { fade, hazy, lands, quick, rise, soft } from "../lib/move";
import { openHow } from "../lib/how";
import { useNav } from "../lib/nav";
import { computer, keys } from "../lib/platform";
import { hint, open as play, points, shut, toggle } from "../lib/player";
import { failed } from "../lib/say";
import { castIn } from "../lib/sound";
import { useStore } from "../lib/store";
import { Correct, Rewrite } from "./meeting/Dialogs";
import { LiveWords, Recorder } from "./meeting/Live";
import { Kind } from "./meeting/Kind";
import { listenAgain, Who } from "./meeting/People";
import { Player } from "./meeting/Player";
import { Asked, Notes, Summary, type Change } from "./meeting/Summary";
import { Words } from "./meeting/Words";
import { SaveAs } from "./meeting/SaveAs";
import { Reads, type Tongue } from "./meeting/Tongue";
import { remove } from "../components/Deleted";
import { useModelName } from "../components/ModelPicker";
import { doing as whoDoes } from "../lib/catalog";

type Tab = "summary" | "words" | "notes";
const TABS: { id: Tab; name: string }[] = [
  { id: "summary", name: "Summary" },
  { id: "words", name: "Transcript" },
];
const LIVE: { id: Tab; name: string }[] = [
  { id: "words", name: "Transcript" },
  { id: "notes", name: "Your notes" },
];

/** How loud it is where something is recorded. */
const room = () => taking.level[taking.level.length - 1] ?? 0;
const HEARS = { kind: "records", hears: room } as const;

/** Where to choose who sums up meetings. */

/** What is known about it in the list, or as much of that as the meeting itself tells. */
function useBrief(m: Meeting): Brief {
  const known = useBriefs()?.find((b) => b.id === m.id);
  const { id, started, secs, kind, state, title, levels } = m;
  return known ?? { id, started, secs, kind, state, title, people: m.speakers.map((s) => s.label), overview: "", open: 0, trouble: !!m.trouble, voices: "", levels };
}

export function MeetingPage({ id, line }: { id: string; line?: number }) {
  const [meeting, change] = useMeeting(id);
  const { go } = useNav();
  const gone = meeting === "gone";
  useEffect(() => {
    if (gone) go({ page: "meetings" }, true);
  }, [gone]);
  // While it is read from the disk the window stays as it is. That takes no time.
  if (!meeting || gone) return null;
  return <Opened m={meeting} change={change} line={line} />;
}

function Opened({ m, change, line }: { m: Meeting; change: Change; line?: number }) {
  const { route, back } = useNav();
  const top = useRef<HTMLElement>(null);
  const [flew] = useState(() => comes(m.id));
  // Whichever way it is left, it flies back when its row is there again.
  useLayoutEffect(() => {
    const [moon, title] = [top.current!.querySelector<HTMLElement>(".moon"), top.current!.querySelector("h1")];
    arrivesAt(m.id, moon, title);
    return () => leaves(m.id, moon?.isConnected ? moon : null, title, true);
  }, []);
  const is = m.state === "recording";
  const b = useBrief(m);
  const [tab, setTab] = useState<Tab>(is || line !== undefined ? "words" : "summary");
  const [show, setShow] = useState<{ line: number } | undefined>(line === undefined ? undefined : { line });
  // `null` as long as nobody wants to find anything.
  const [query, setQuery] = useState<string | null>(null);
  const [dialog, setDialog] = useState<"rewrite" | "correct" | "save" | null>(null);
  /** Somebody puts right what was misheard. */
  const [edits, setEdits] = useState(false);
  const [tongue, setTongue] = useState<Tongue | null>(null);
  const { settings } = useStore();
  const by = useModelName()("meeting_text", whoDoes(settings, "meeting_text"));
  // Lines that were put right or written anew need another translation. Only what is new is asked for then.
  const text = useMemo(() => m.lines.map((l) => l.text).join("\n"), [m.lines]);
  useEffect(() => setTongue(null), [text]);
  const translate = async (name: string | null) => {
    setEdits(false);
    if (!name) return setTongue(null);
    setTongue({ name, lines: null, shows: "other" });
    try {
      const lines = await meetings.translate(m.id, name);
      setTongue((t) => (t?.name === name ? { ...t, lines } : t));
    } catch (e) {
      setTongue(null);
      failed(e);
    }
  };
  const [picked, setPicked] = useState("");
  const [away, setAway] = useState(false);
  /** Its title has gone on below the bar, and stands in it now. */
  const [named, setNamed] = useState(false);
  const scroll = useRef<HTMLDivElement>(null);
  const name = useRef<HTMLSpanElement>(null);
  const foot = useRef<HTMLDivElement>(null);
  // The button that was pressed becomes the bar of the recording.
  useLayoutEffect(() => void (is && arrives(foot.current)), []);

  // After it the summary is what everybody waits for.
  const was = useRef(is);
  if (was.current !== is) {
    was.current = is;
    setTab(is ? "words" : "summary");
  }
  // As long as nothing can be read yet, the voice is what there is to see.
  useLight(is ? HEARS : null);
  useLayoutEffect(() => scrolls(0), [is]);
  useEffect(() => play(m), [m]);
  useEffect(() => () => shut(m.id), [m.id]);

  const toLine = (n: number) => {
    setQuery(null);
    hint.set(null);
    setTab("words");
    // The same line again, too.
    setShow({ line: n });
  };
  // A passage found somewhere else, while this meeting is open already.
  const first = useRef(true);
  useEffect(() => {
    if (!first.current && line !== undefined) toLine(line);
    first.current = false;
  }, [route]);
  const choose = (t: Tab) => {
    setTab(t);
    setQuery(null);
    setEdits(false);
    setShow(undefined);
  };

  const shown: Tab = is ? (tab === "summary" ? "words" : tab) : tab === "notes" ? "summary" : tab;
  const work: Progress | null = m.work ?? (m.state === "transcribing" ? { doing: "transcribing", done: null, hitch: null } : null);
  const writes = !is && !!work && !work.hitch && shown === "summary" && !m.summary;
  const view = is ? `live-${shown}` : writes ? "writes" : shown;
  useLayoutEffect(() => {
    if (!show || shown !== "words") scroll.current?.scrollTo(0, 0);
  }, [view]);
  // Only from tab to tab it moves sideways. A new meeting comes from below, beginning with its title.
  const before = useRef(view);
  const side = before.current !== view && (view === "words" ? 18 : before.current === "words" ? -18 : 0);
  useEffect(() => void (before.current = view), [view]);

  const seeking = query !== null;
  useEffect(() => {
    const find = (e: Event) => {
      // The field that is there already takes it.
      if (!m.lines.length || is || seeking) return;
      // It stays here, and doesn't open the search for everything.
      e.preventDefault();
      e.stopImmediatePropagation();
      setTab("words");
      setQuery("");
    };
    window.addEventListener(FIND, find, true);
    return () => window.removeEventListener(FIND, find, true);
  }, [m.lines.length, is, seeking]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== " " || e.metaKey || e.ctrlKey || e.altKey || is || !m.sound || finding.value) return;
      if ((e.target as HTMLElement).closest("input, textarea, select, [contenteditable], dialog, .sheet, .box") || (e.target as HTMLElement).matches("button:not(.row, .way), [role=button]")) return;
      e.preventDefault();
      toggle();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [m.sound, is]);

  const [hit, setHit] = useState(-1);
  const [hits, setHits] = useState(0);
  const places = () => [...(scroll.current?.querySelectorAll("[data-hit]") ?? [])];
  const looks = useRef("");
  const stop = (all: Element[], next: number) => {
    setHit(next);
    all.forEach((el, i) => el.toggleAttribute("data-now", i === next));
    all[next].scrollIntoView({ block: "center", behavior: "smooth" });
  };
  useLayoutEffect(() => {
    const all = places();
    const fresh = looks.current !== (query ?? "").trim();
    looks.current = (query ?? "").trim();
    setHits(all.length);
    // While somebody types, the first place from here on comes into view by itself.
    const from = scroll.current?.getBoundingClientRect().top ?? 0;
    if (fresh && looks.current && all.length) return stop(all, Math.max(0, all.findIndex((el) => el.getBoundingClientRect().top >= from + 60)));
    all.forEach((el) => el.removeAttribute("data-now"));
    setHit(-1);
  }, [query, view, m.lines]);
  const step = (back: boolean) => {
    const all = places();
    if (all.length) stop(all, (Math.max(hit, back ? 0 : -1) + (back ? -1 : 1) + all.length) % all.length);
  };

  const unsummed = m.state === "ready" && !m.summary && !m.work && !m.trouble && m.lines.length > 0;
  const hitch = m.work?.hitch;
  const again = () => meetings.retry(m.id).catch(failed);
  const hears = m.secs > 0 && (m.sound || m.lines.length > 0);
  const part = m.state === "transcribing" && m.secs > 0 ? m.written / m.secs : null;
  return (
    <>
      <div className={cx("scroll", away && "away", !hears && !is && "bare")} ref={scroll} onScroll={(e) => (setAway(e.currentTarget.scrollTop > 4), setNamed(e.currentTarget.scrollTop > 84), scrolls(e.currentTarget.scrollTop))}>
      <header className="bar of-one" data-tauri-drag-region="deep">
        <span className="at">
          <Tells text="Back" keys={keys("[")}>
            <button type="button" className="round" data-lens="" aria-label="Back" onClick={back}>
              <Back size={17} />
            </button>
          </Tells>
          <motion.b initial={false} animate={{ opacity: named ? 1 : 0, y: named ? 0 : 8 }} transition={quick}>
            {titleOf(m)}
          </motion.b>
        </span>
        <Switcher label="What is shown" value={shown} set={choose} options={(is ? LIVE : TABS).map((x) => ({ value: x.id, name: x.name }))} />
        <span className="acts" data-tauri-drag-region="false">
          {query !== null ? (
            <motion.span {...fade} exit={undefined}>
              <Find value={query} onChange={setQuery} placeholder="Find in the transcript" at={query.trim() && (hit < 0 ? hits : `${hit + 1} of ${hits}`)} onEnter={step} onClose={() => setQuery(null)} />
            </motion.span>
          ) : edits && shown === "words" ? (
            <motion.span key="edits" className="while-edits" {...fade} exit={undefined}>
              <small>Click a word and type</small>
              <Button primary onClick={() => setEdits(false)}>
                Done
              </Button>
            </motion.span>
          ) : (
            <span className="pill" data-lens="">
              {shown === "words" && !is && m.lines.length > 0 && (
                <Tells text="Find in the transcript" keys={keys("F")}>
                  <button type="button" className="icon" aria-label="Find in the transcript" onClick={() => setQuery("")}>
                    <Search />
                  </button>
                </Tells>
              )}
              {!is && (m.lines.length > 0 || !!m.notes.trim()) && <Share m={m} save={() => setDialog("save")} />}
              <Menu m={m} is={is} open={setDialog} rename={() => name.current?.focus()} pick={setPicked} />
            </span>
          )}
        </span>
      </header>
        <article className="page">
          <motion.header ref={top} className={cx("title", is && "of-now")} {...lands} initial={flew ? { opacity: 1 } : lands.initial}>
            {!is && <Cover b={b} size={76} opens={!flew} part={part} />}
            <div>
              <h1>
                <Editable
                  ref={name}
                  className="named"
                  value={m.title}
                  label="Name of the meeting"
                  hint={is ? "Add a title" : titleOf({ ...m, state: "ready" })}
                  onChange={(title) => {
                    change((x) => ({ ...x, title }));
                    meetings.rename(m.id, title).catch(failed);
                  }}
                />
              </h1>
              <About m={m} is={is} />
            </div>
          </motion.header>
          <Issues page="meetings" />
          <Troubles m={m} is={is} />
          {hitch && !is && (
            <Notice title={hitch.text} action={<Fix trouble={hitch} />}>
              It goes on by itself as soon as that is possible.
            </Notice>
          )}
          {!m.work && m.trouble && (
            <Notice
              title={m.trouble.text}
              action={
                <>
                  <Fix trouble={m.trouble} />
                  {(m.lines.length > 0 || m.state === "failed") && <Button onClick={again}>Try again</Button>}
                </>
              }
            />
          )}
          <AnimatePresence mode="wait" initial={false}>
            <motion.div key={view} initial={{ opacity: 0, x: side || 0 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, transition: { duration: 0.06 } }} transition={{ ...soft, opacity: { duration: 0.16, ease: "easeOut" } }}>
              {view === "live-words" && <LiveWords m={m} scroll={scroll} />}
              {view === "live-notes" && <Notes m={m} change={change} live />}
              {view === "writes" && work && (
                <>
                  <Writing work={work} part={part} />
                  <motion.section {...rise(1)}>
                    <h2>Your notes</h2>
                    <Notes m={m} change={change} />
                  </motion.section>
                </>
              )}
              {view === "summary" && (
                <>
                  {unsummed && <Unwritten onWrite={() => setDialog("rewrite")} />}
                  <Summary m={m} change={change} onShow={toLine}>
                    {m.state === "ready" && m.lines.length > 0 && (
                      <>
                        <AskOne m={m} />
                        <Asked m={m} onShow={toLine} />
                      </>
                    )}
                  </Summary>
                  <motion.section {...rise(5)}>
                    <h2>Your notes</h2>
                    <Notes m={m} change={change} />
                  </motion.section>
                </>
              )}
              {view === "words" && (m.lines.length ? (
                <>
                  {!edits && !m.work && <Reads tongue={tongue} by={by} set={(shows) => setTongue((t) => t && { ...t, shows })} choose={translate} edit={() => (setTongue((t) => t && { ...t, shows: "own" }), setEdits(true))} />}
                  <Words m={m} scroll={scroll} query={query ?? ""} show={show} more={m.state === "transcribing"} edits={edits} onEdit={setEdits} tongue={tongue} />
                </>
              ) : work ? !hitch && <Writing work={work} part={part} /> : !m.trouble && <p className="hint">Nobody said anything.</p>)}
            </motion.div>
          </AnimatePresence>
        </article>
      </div>
      {(is || hears) && (
        <div className="player" data-lens="panel" ref={foot}>
          <AnimatePresence mode="popLayout" initial={false}>
            <motion.div key={is ? "listens" : "plays"} className="inner" {...fade}>
              {is ? <Recorder /> : <Player m={m} onShow={toLine} />}
            </motion.div>
          </AnimatePresence>
        </div>
      )}
      {dialog === "rewrite" && <Rewrite m={m} onClose={() => setDialog(null)} />}
      {dialog === "save" && <SaveAs list={[b]} tongue={tongue?.lines ? { name: tongue.name, lines: tongue.lines } : null} onClose={() => setDialog(null)} />}
      {dialog === "correct" && <Correct m={m} picked={picked} onClose={() => setDialog(null)} />}
    </>
  );
}

/** What stands in the way of the recording that is running. */
function Troubles({ m, is }: { m: Meeting; is: boolean }) {
  const problem = useNow((n) => (is ? n?.problem?.text : null));
  const fix = useNow((n) => (is ? n?.problem?.fix : null));
  const hitch = is ? m.work?.hitch : null;
  return (
    <>
      {problem && <Notice title={problem} action={fix && <Fix trouble={{ text: problem, fix }} />} />}
      {hitch && (
        <Notice title={hitch.text} action={<Fix trouble={hitch} />}>
          The recording goes on, and is written down as soon as that is possible.
        </Notice>
      )}
    </>
  );
}

/** Who, when and how long. */
function About({ m, is }: { m: Meeting; is: boolean }) {
  const paused = useNow((n) => !!n?.paused);
  const cast = useMemo(() => castIn(m), [m.speakers]);
  // The user comes first.
  const order = cast.map((c, i) => ({ c, i })).sort((a, b) => Number(b.c.me) - Number(a.c.me));
  const known = order.filter((x) => x.c.known);
  // While it is still at work the names may come by themselves.
  const unknown = is || m.work ? undefined : order.find((x) => !x.c.known);
  const others = order.length - known.length;
  const who = () => {
    if (!order.length) return "";
    if (!known.length) return others === 1 ? "One voice" : `${others} voices`;
    const list = known.map((x) => x.c.name);
    return names(others ? [...list, others > 1 ? `${others} others` : "someone else"] : list, 4);
  };
  return (
    <>
      {order.length > 0 && (
        <div className="about">
          <Faces people={order.map((x) => x.c)} points={is ? undefined : (n) => points({ who: order[n].i })} />
          <span className="names">
            <Swap text={who()} />
          </span>
          <AnimatePresence initial={false} mode="popLayout">
            {unknown && (
              <motion.span key={`${m.id}${unknown.c.name}`} style={{ originX: 0 }} exit={{ opacity: 0, scale: 0.9, ...hazy(5), transition: { duration: 0.17 } }}>
                <Who m={m} who={unknown.i} className="who-is">
                  Who is {unknown.c.name}?
                </Who>
              </motion.span>
            )}
          </AnimatePresence>
        </div>
      )}
      <div className="about">
        {is ? (
          <span className={cx(!paused && "is-live")}>
            <Swap text={paused ? "Paused" : "Recording"} />
          </span>
        ) : (
          <>
            <span>
              {day(m.started)}, {time(m.started)}
            </span>
            {m.secs > 0 && <i>·</i>}
            {m.secs > 0 && <span>{length(m.secs)}</span>}
            {!m.work && <Kind m={m} />}
          </>
        )}
      </div>
      {is && <p className="tells-them">Let everyone know. What is said appears here about a minute later.</p>}
    </>
  );
}

function doing(work: Progress, part: number | null): string {
  switch (work.doing) {
    case "transcribing":
      return part ? `Writing down what was said… ${Math.floor(part * 100)}%` : "Writing down what was said…";
    case "reading":
      return "Reading the transcript…";
    case "writing":
      return "Writing the summary…";
    case "checking":
      return "Checking the summary against what was said…";
  }
}

/** Lines of light where the words are about to be. */
function Writing({ work, part }: { work: Progress; part: number | null }) {
  return (
    <div className="writes" role="status">
      <p>{doing(work, part)}</p>
      {[96, 74, 0, 58, 66, 0, 70, 52].map((w, i) => (
        <motion.i key={i} style={{ width: `${w}%`, "--i": i } as CSSProperties} initial={{ scaleX: 0, opacity: 0 }} animate={{ scaleX: 1, opacity: 1 }} transition={{ delay: 0.1 + i * 0.09, duration: 0.7, ease: [0.2, 0.8, 0.2, 1] }} />
      ))}
    </div>
  );
}

/** Every word is there, only nobody has summed it up. */
function Unwritten({ onWrite }: { onWrite: () => void }) {
  const { settings } = useStore();
  const can = !!settings.meetings.llm.provider;
  return (
    <motion.section className="card unwritten" {...rise(0)}>
      <div>
        <b>No summary yet</b>
        <p>{can ? "It was only written down." : "It was only written down: no model is chosen that sums meetings up."}</p>
      </div>
      <span className="does">
        <Button onClick={(e) => (can ? onWrite() : openHow("meetings", { step: "sums", from: e.currentTarget }))}>{can ? "Write a summary…" : "Choose a model"}</Button>
      </span>
    </motion.section>
  );
}

/** Everything that takes it out of here. */
function Share({ m, save }: { m: Meeting; save: () => void }) {
  const [is, set] = useMoment();
  const copy = (what: "record" | "transcript" | "everything") => meetings.copy(m.id, what).then(set, failed);
  return (
    <Popover
      align="end"
      button={(props) => (
        <button type="button" className={cx("share", props["aria-expanded"] && "on")} aria-haspopup="menu" {...props}>
          <Copied is={is}>
            <Out />
          </Copied>
          <Swap text={is ? "Copied" : "Share"} />
        </button>
      )}
    >
      {(close) => {
        const item = (f: () => unknown) => () => {
          close();
          f();
        };
        return (
          <>
            {m.summary && (
              <MenuItem icon={<Copy />} onClick={item(() => copy("record"))}>
                Copy summary
              </MenuItem>
            )}
            {m.lines.length > 0 && (
              <MenuItem icon={<Copy />} onClick={item(() => copy("transcript"))}>
                Copy transcript
              </MenuItem>
            )}
            {(m.summary || m.notes.trim()) && (
              <MenuItem icon={<Copy />} onClick={item(() => copy("everything"))}>
                {m.summary || m.lines.length ? "Copy everything" : "Copy notes"}
              </MenuItem>
            )}
            <MenuLine />
            <MenuItem icon={<Save />} note="PDF, Word, subtitles, sound" onClick={() => (close(), window.setTimeout(save, 0))}>
              Save as a file…
            </MenuItem>
          </>
        );
      }}
    </Popover>
  );
}

function Menu({ m, is, open, rename, pick }: { m: Meeting; is: boolean; open: (d: "rewrite" | "correct") => void; rename: () => void; pick: (text: string) => void }) {
  const { go } = useNav();
  const call = useNow((n) => !!n?.call && !n.company);
  const writer = useStore().settings.meetings.llm.provider;
  const deleteSound = async () => {
    if (await api.confirm("Delete the sound?", "The transcript and the summary stay. You won’t be able to listen to the meeting any more.", "Delete Sound")) meetings.deleteSound(m.id).catch(failed);
  };
  const deleteAll = async () => {
    // It can be brought back, so nobody is asked.
    await remove([m.id], () => go({ page: "meetings" }, true));
  };
  const discard = async () => {
    if (!(await api.confirm("Discard this recording?", `It is stopped, and nothing of it is kept on this ${computer}.`, "Discard"))) return;
    meetings.discard().then(() => go({ page: "meetings" }, true), failed);
  };
  return (
    <Popover
      align="end"
      most={560}
      button={(props) => (
        <button type="button" className={cx("icon", props["aria-expanded"] && "on")} aria-label="More" aria-haspopup="menu" onMouseDown={() => pick(window.getSelection()?.toString().trim() ?? "")} {...props}>
          <More />
        </button>
      )}
    >
      {(close) => {
        const item = (f: () => unknown) => () => {
          close();
          // The menu gives the focus back first.
          window.setTimeout(f, 0);
        };
        const again = m.summary ? "Write the summary again…" : "Write a summary…";
        return (
          <>
            <MenuItem icon={<Pen />} onClick={item(rename)}>
              Rename
            </MenuItem>
            {!is && (
              <>
                <MenuItem icon={<Again />} disabled={!m.lines.length || !!m.work} onClick={item(() => (writer ? open("rewrite") : openHow("meetings", { step: "sums", from: document.querySelector<HTMLElement>(".bar [aria-label=More]") ?? undefined })))}>
                  {again}
                </MenuItem>
                {m.sound && (
                  <MenuItem icon={<Waves />} disabled={!!m.work} onClick={item(() => listenAgain(m))}>
                    Transcribe it again…
                  </MenuItem>
                )}
                <MenuItem icon={<Copy />} disabled={!m.lines.length} onClick={item(() => open("correct"))}>
                  Correct a word everywhere…
                </MenuItem>
              </>
            )}
            <MenuLine />
            {is && call && (
              <MenuItem icon={<People />} note="Tells the voices at your microphone apart" onClick={item(() => meetings.tellApart(m.id).catch(failed))}>
                Others are here with me
              </MenuItem>
            )}
            {is ? (
              <MenuItem bad icon={<Trash />} onClick={item(discard)}>
                Discard the recording…
              </MenuItem>
            ) : (
              <>
                {m.sound && (
                  <MenuItem icon={<Trash />} onClick={item(deleteSound)}>
                    Delete the sound…
                  </MenuItem>
                )}
                <MenuItem bad icon={<Trash />} onClick={item(deleteAll)}>
                  Delete the meeting
                </MenuItem>
              </>
            )}
          </>
        );
      }}
    </Popover>
  );
}
