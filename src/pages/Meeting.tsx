import { useEffect, useRef, useState } from "react";
import { Fix } from "../components/Fix";
import { More } from "../components/icons";
import { FIND, SearchField, Sheet } from "../components/Sheet";
import { Area, Button, Dialog, Entry, IconButton, Link, MenuItem, MenuLine, Notice, Popover, Select, Text, cx, useSay } from "../components/ui";
import { api, errorText, meetings, type Meeting, type Progress, type Template } from "../lib/api";
import { clock, length, longDay, time } from "../lib/format";
import { isEnter } from "../lib/keys";
import { useMeeting, useNow } from "../lib/live";
import { useNav } from "../lib/nav";
import { useStore } from "../lib/store";
import { Ask } from "./meeting/Ask";
import { People } from "./meeting/People";
import { PlayerBar, PlayerProvider } from "./meeting/player";
import { Record } from "./meeting/Record";
import { Transcript } from "./meeting/Transcript";

type Tab = "summary" | "transcript" | "notes";
type Change = (f: (m: Meeting) => Meeting) => void;

export function MeetingPage({ id, line }: { id: string; line?: number }) {
  const [meeting, change] = useMeeting(id);
  const { go } = useNav();
  const gone = meeting === "gone";
  useEffect(() => {
    if (gone) go({ page: "meetings" }, true);
  }, [gone]);
  if (!meeting || gone) return <Sheet>{null}</Sheet>;
  return (
    <PlayerProvider meeting={meeting}>{meeting.state === "recording" ? <Live meeting={meeting} change={change} /> : <Finished meeting={meeting} change={change} line={line} />}</PlayerProvider>
  );
}

function fallback(m: Meeting): string {
  return { computer: "Call", room: "Meeting in the room", file: "Recording" }[m.kind];
}

function Title({ meeting, change, live }: { meeting: Meeting; change: Change; live?: boolean }) {
  const say = useSay();
  const [draft, setDraft] = useState<string | null>(null);
  const save = () => {
    setDraft(null);
    const title = draft?.trim();
    if (title === undefined || title === meeting.title) return;
    change((m) => ({ ...m, title }));
    meetings.rename(meeting.id, title).catch((e) => say(errorText(e), true));
  };
  // The recording may end, or another page be opened, while the user is still typing.
  const leave = useRef(save);
  leave.current = save;
  useEffect(() => () => leave.current(), []);
  return (
    <Area
      bare
      minRows={1}
      aria-label="Title"
      className="text-title font-semibold"
      placeholder={live ? "What is this meeting about?" : fallback(meeting)}
      value={draft ?? meeting.title}
      onChange={(e) => setDraft(e.target.value.replace(/\n/g, " "))}
      onKeyDown={(e) => {
        if (isEnter(e)) {
          e.preventDefault();
          e.currentTarget.blur();
        } else if (e.key === "Escape") {
          e.stopPropagation();
          setDraft(null);
          const el = e.currentTarget;
          window.setTimeout(() => el.blur(), 0);
        }
      }}
      onBlur={save}
    />
  );
}

/** What the user writes down. Saved shortly after the last key. */
function Notes({ meeting, change, live }: { meeting: Meeting; change: Change; live?: boolean }) {
  const say = useSay();
  const [text, setText] = useState(meeting.notes);
  const timer = useRef<number | undefined>(undefined);
  const latest = useRef(meeting.notes);
  const save = () => {
    window.clearTimeout(timer.current);
    if (timer.current === undefined) return;
    timer.current = undefined;
    const notes = latest.current;
    change((m) => ({ ...m, notes }));
    meetings.notes(meeting.id, notes).catch((e) => say(errorText(e), true));
  };
  const leave = useRef(save);
  leave.current = save;
  useEffect(() => () => leave.current(), []);
  return (
    <Area
      bare
      autoFocus={live}
      minRows={live ? 6 : 10}
      className="text-read"
      aria-label="Notes"
      value={text}
      placeholder={live ? "Your notes. What you write here is given more weight in the summary." : "No notes. What you add here is used when the summary is written again."}
      onChange={(e) => {
        setText(e.target.value);
        latest.current = e.target.value;
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(save, 600);
      }}
      onBlur={save}
    />
  );
}

// ---------------------------------------------------------------------------------------------
// While it is being recorded
// ---------------------------------------------------------------------------------------------

function Live({ meeting, change }: { meeting: Meeting; change: Change }) {
  const { go } = useNav();
  const muted = useNow((n) => !!n?.muted);
  const problem = useNow((n) => n?.problem);
  const said = useRef<HTMLDivElement>(null);
  const low = useRef(true);
  const hitch = meeting.work?.hitch;
  const call = meeting.kind === "computer";

  // New lines push the old ones up, as long as the user is at the end.
  useEffect(() => {
    if (low.current && said.current) said.current.scrollTop = said.current.scrollHeight;
  }, [meeting.lines.length]);

  return (
    <>
      <main className="relative flex min-h-0 flex-1 flex-col pt-5">
        <Entry aside={<span className="block pt-[5px] tabular-nums text-ink-2">{time(meeting.started)}</span>}>
          <Title meeting={meeting} change={change} live />
          <p className="mt-0.5 text-ink-2">
            {call ? (
              <>
                A call, {muted ? "without your microphone. " : `with your microphone${meeting.company ? " and those around you" : ""}. `}
                <Link onClick={() => meetings.mute(!muted)}>{muted ? "Turn the microphone on" : "Turn the microphone off"}</Link>
              </>
            ) : (
              "Everyone around the microphone."
            )}{" "}
            <Link
              className="ml-3"
              onClick={async () => {
                if (await api.confirm("Discard this recording?", "It is stopped, and nothing of it is kept.", "Discard")) {
                  await meetings.discard();
                  go({ page: "meetings" }, true);
                }
              }}
            >
              Discard
            </Link>
          </p>
          {problem && <Notice className="mt-3">{problem}</Notice>}
        </Entry>
        <div className="mt-5 min-h-[30%] flex-1 overflow-y-auto pb-4">
          <Entry>
            <Notes meeting={meeting} change={change} live />
          </Entry>
        </div>
        <div
          ref={said}
          className="relative max-h-[46%] shrink-0 overflow-y-auto border-t border-rule py-4"
          onScroll={(e) => {
            const el = e.currentTarget;
            low.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
          }}
        >
          {meeting.lines.length ? (
            <Transcript meeting={meeting} live />
          ) : (
            <Entry>
              <p className="text-read text-ink-3">
                What is said appears here, about a minute later
                <span className="caret" />
              </p>
            </Entry>
          )}
          {hitch && (
            <Entry className="mt-3">
              <Notice action={<Fix trouble={hitch} />}>{hitch.text} The recording goes on, and is written down as soon as that is possible.</Notice>
            </Entry>
          )}
        </div>
      </main>
    </>
  );
}

// ---------------------------------------------------------------------------------------------
// Afterwards
// ---------------------------------------------------------------------------------------------

function doing(work: Progress, m: Meeting): string {
  switch (work.doing) {
    case "transcribing": {
      if (!m.secs) return "Reading the file";
      const of = m.secs > 90 ? `: ${clock(m.written)} of ${clock(m.secs)}` : "";
      return `Writing down what was said${of}`;
    }
    case "reading":
      return "Reading the transcript, part by part";
    case "writing":
      return "Writing the summary";
    case "checking":
      return "Checking the summary against what was said";
  }
}

function Finished({ meeting, change, line }: { meeting: Meeting; change: Change; line?: number }) {
  const m = meeting;
  const { go } = useNav();
  const say = useSay();
  const [tab, setTab] = useState<Tab>(line !== undefined ? "transcript" : "summary");
  const [show, setShow] = useState<number | undefined>(line);
  const [query, setQuery] = useState("");
  // The search field appears because the user wants to type into it.
  const [finding, setFinding] = useState(false);
  const [person, setPerson] = useState<number | null>(null);
  const [dialog, setDialog] = useState<"rewrite" | "correct" | null>(null);
  const [picked, setPicked] = useState("");
  const sheet = useRef<HTMLElement>(null);

  const open = (n: number) => {
    setQuery("");
    setTab("transcript");
    // The same line again, too.
    setShow(undefined);
    window.setTimeout(() => setShow(n), 0);
  };
  const choose = (t: Tab) => {
    setTab(t);
    setFinding(false);
    setShow(undefined);
    if (sheet.current) sheet.current.scrollTop = 0;
  };

  useEffect(() => {
    const find = () => {
      setFinding(true);
      setTab("transcript");
    };
    window.addEventListener(FIND, find, true);
    return () => window.removeEventListener(FIND, find, true);
  }, []);

  const hit = useRef(-1);
  const nextHit = (back: boolean) => {
    const all = [...(sheet.current?.querySelectorAll("[data-hit]") ?? [])];
    if (!all.length) return;
    hit.current = (hit.current + (back ? -1 : 1) + all.length) % all.length;
    all[hit.current].scrollIntoView({ block: "center" });
  };

  const copy = () => {
    const done = () => say("Copied");
    const failed = (e: unknown) => say(errorText(e), true);
    if (tab === "notes") api.copy(m.notes).then(done, failed);
    else meetings.copy(m.id, tab === "summary" ? "record" : "transcript").then(done, failed);
  };
  const again = () => meetings.retry(m.id).catch((e) => say(errorText(e), true));
  const hitch = m.work?.hitch;
  // A file that has just been opened is on nobody's list of work yet.
  const work: Progress | null = m.work ?? (m.state === "transcribing" ? { doing: "transcribing", done: null, hitch: null } : null);

  return (
    <>
      <Sheet ref={sheet} foot={m.sound && <PlayerBar meeting={m} person={person} />}>
        <Entry
          aside={
            <div className="pt-[5px] text-ink-2">
              <div>{longDay(m.started)}</div>
              <div className="tabular-nums">
                {time(m.started)}
                {m.secs > 0 && `, ${length(m.secs)}`}
              </div>
            </div>
          }
        >
          <Title meeting={m} change={change} />
          <div className="mt-0.5 min-h-[19px]">
            <People meeting={m} onPoint={setPerson} />
          </div>
        </Entry>

        <Entry className="sticky -top-5 z-10 mb-5 mt-3 bg-paper [&>.main]:py-2">
          <div className="flex h-7 items-center gap-1">
            <div className="-ml-2.5 flex gap-1" role="tablist">
              {(["summary", "transcript", "notes"] as Tab[]).map((t) => (
                <button
                  key={t}
                  type="button"
                  role="tab"
                  aria-selected={tab === t}
                  className={cx("rounded-md px-2.5 py-1", tab === t ? "bg-well font-medium" : "text-ink-2 hover:text-ink")}
                  onClick={() => choose(t)}
                >
                  {{ summary: "Summary", transcript: "Transcript", notes: "Notes" }[t]}
                </button>
              ))}
            </div>
            <div className="flex-1" />
            {tab === "transcript" && <SearchField autoFocus={finding} className="w-44" value={query} placeholder="Find" onEnter={nextHit} onChange={(v) => ((hit.current = -1), setQuery(v))} />}
            <Button className="ml-1" onClick={copy} disabled={tab === "summary" ? !m.summary : tab === "transcript" ? !m.lines.length : !m.notes}>
              Copy
            </Button>
            <Popover align="end" className="w-[232px] p-1" button={(props) => <IconButton {...props} label="More" onMouseDown={() => setPicked(window.getSelection()?.toString().trim() ?? "")}><More /></IconButton>}>
              {(close) => {
                const item = (f: () => unknown) => () => {
                  close();
                  f();
                };
                const failed = (e: unknown) => say(errorText(e), true);
                return (
                  <>
                    <MenuItem disabled={!m.lines.length || !!m.work} onClick={item(() => setDialog("rewrite"))}>
                      Write the summary again…
                    </MenuItem>
                    <MenuItem disabled={!m.lines.length} onClick={item(() => setDialog("correct"))}>
                      Correct a word everywhere…
                    </MenuItem>
                    <MenuLine />
                    <MenuItem onClick={item(() => meetings.copy(m.id, "everything").then(() => say("Copied"), failed))}>Copy everything</MenuItem>
                    <MenuItem onClick={item(() => meetings.save(m.id).then((p) => p && say("Saved"), failed))}>Save as Markdown…</MenuItem>
                    <MenuLine />
                    {m.sound && (
                      <MenuItem
                        onClick={item(async () => {
                          if (await api.confirm("Delete the sound?", "The transcript and the summary stay. You won’t be able to listen to the meeting any more.", "Delete Sound")) meetings.deleteSound(m.id).catch(failed);
                        })}
                      >
                        Delete the sound…
                      </MenuItem>
                    )}
                    <MenuItem
                      onClick={item(async () => {
                        if (!(await api.confirm(`Delete “${m.title || fallback(m)}”?`, `Its summary, transcript, notes and sound are deleted for good.${m.file ? " The Markdown file stays." : ""}`, "Delete"))) return;
                        meetings.delete(m.id).then(() => go({ page: "meetings" }, true), failed);
                      })}
                    >
                      Delete the meeting…
                    </MenuItem>
                  </>
                );
              }}
            </Popover>
          </div>
        </Entry>

        <Entry>
          <div className="mb-5 flex flex-col gap-3 empty:hidden">
            {work && !hitch && (
              <p role="status" className="text-ink-2">
                {doing(work, m)}
                <span className="caret" />
              </p>
            )}
            {hitch && <Notice action={<Fix trouble={hitch} />}>{hitch.text} It goes on by itself as soon as that is possible.</Notice>}
            {!m.work && m.trouble && (
              <Notice
                action={
                  <>
                    <Fix trouble={m.trouble} />
                    {(m.lines.length > 0 || m.state === "failed") && <Button onClick={again}>Try again</Button>}
                  </>
                }
              >
                {m.trouble.text}
              </Notice>
            )}
          </div>
        </Entry>

        {tab === "summary" && (
          <>
            {m.summary ? (
              <Record meeting={m} change={change} onShow={open} />
            ) : (
              m.work && m.lines.length > 0 && <Transcript meeting={m} live />
            )}
            {m.state === "ready" && m.lines.length > 0 && <Ask meeting={m} onShow={open} />}
          </>
        )}
        {tab === "transcript" &&
          (m.lines.length ? (
            <Transcript meeting={m} query={query} show={show} live={m.state === "transcribing"} />
          ) : (
            !work && <Entry><p className="text-ink-2">Nothing was written down.</p></Entry>
          ))}
        {tab === "notes" && (
          <Entry>
            <Notes meeting={m} change={change} />
          </Entry>
        )}
      </Sheet>
      {dialog === "rewrite" && <Rewrite meeting={m} onClose={() => setDialog(null)} />}
      {dialog === "correct" && <Correct meeting={m} picked={picked} onClose={() => setDialog(null)} />}
    </>
  );
}

/** The summary again, in another form. */
function Rewrite({ meeting, onClose }: { meeting: Meeting; onClose: () => void }) {
  const { settings } = useStore();
  const say = useSay();
  const [templates, setTemplates] = useState<Template[]>([]);
  const [template, setTemplate] = useState(meeting.template || settings.meetings.template || "auto");
  const [wishes, setWishes] = useState(meeting.wishes);
  useEffect(() => void meetings.templates().then(setTemplates), []);
  const start = () => {
    onClose();
    meetings.summarize(meeting.id, template, wishes).catch((e) => say(errorText(e), true));
  };
  return (
    <Dialog
      title="Write the summary again"
      onClose={onClose}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button primary onClick={start}>
            Write
          </Button>
        </>
      }
    >
      <label className="block">
        <span className="mb-1 block text-ink-2">What kind of meeting was it?</span>
        <Select className="w-full" value={template} onChange={setTemplate} options={templates.map((t) => ({ value: t.id, label: t.name }))} />
      </label>
      <label className="mt-3 block">
        <span className="mb-1 block text-ink-2">Anything it should pay attention to?</span>
        <Area minRows={3} value={wishes} placeholder="Shorter, please. And keep all the prices." onChange={(e) => setWishes(e.target.value)} />
      </label>
      {meeting.edited && <p className="mt-3 text-amber">You have changed this summary. Your changes will be replaced.</p>}
    </Dialog>
  );
}

/** A word that was misheard: right in the transcript, the summary, and from now on. */
function Correct({ meeting, picked, onClose }: { meeting: Meeting; picked: string; onClose: () => void }) {
  const { settings, update } = useStore();
  const say = useSay();
  const [from, setFrom] = useState(picked.length <= 60 && !picked.includes("\n") ? picked : "");
  const [to, setTo] = useState("");
  const [learn, setLearn] = useState(true);
  // Only where it stands as a word of its own. The backend knows best where that is.
  const [places, setPlaces] = useState<number | null>(null);
  const word = from.trim();
  useEffect(() => {
    let live = true;
    setPlaces(null);
    if (word) meetings.places(meeting.id, word).then((n) => live && setPlaces(n), console.error);
    return () => {
      live = false;
    };
  }, [word, meeting.id]);
  const said = () => {
    if (!word) return "Upper and lower case matter.";
    if (places === null) return " ";
    if (places) return `Found in ${places === 1 ? "one place" : `${places} places`}.`;
    const inside = meeting.lines.some((l) => l.text.includes(word)) || JSON.stringify(meeting.summary ?? "").includes(word);
    return inside ? "Only found inside longer words, which stay as they are." : "That isn’t in this meeting.";
  };
  const ready = !!places && !!to.trim();
  const correct = async () => {
    onClose();
    try {
      const count = await meetings.replace(meeting.id, from, to);
      const terms = settings.dictation.vocabulary;
      if (learn && !terms.toLowerCase().includes(to.trim().toLowerCase())) update((s) => void (s.dictation.vocabulary = [terms.trim().replace(/[,;]$/, ""), to.trim()].filter(Boolean).join(", ")));
      say(count === 1 ? "Corrected in one place" : `Corrected in ${count} places`);
    } catch (e) {
      say(errorText(e), true);
    }
  };
  return (
    <Dialog
      title="Correct a word everywhere"
      onClose={onClose}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button primary disabled={!ready} onClick={correct}>
            Correct
          </Button>
        </>
      }
    >
      <div className="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-2">
        <label htmlFor="heard" className="text-ink-2">
          It says
        </label>
        <Text id="heard" data-start={from ? undefined : true} value={from} onChange={(e) => setFrom(e.target.value)} />
        <label htmlFor="meant" className="text-ink-2">
          It should say
        </label>
        <Text id="meant" data-start={from ? true : undefined} value={to} onChange={(e) => setTo(e.target.value)} onKeyDown={(e) => isEnter(e) && ready && correct()} />
      </div>
      <p className="mt-2 text-small text-ink-2">{said()}</p>
      <label className="mt-2 flex items-start gap-2">
        <input type="checkbox" className="mt-[2.5px]" checked={learn} onChange={(e) => setLearn(e.target.checked)} />
        <span>Listen for the right word from now on</span>
      </label>
    </Dialog>
  );
}

