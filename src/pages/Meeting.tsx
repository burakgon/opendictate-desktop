import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { FIND, Find } from "../components/Find";
import { Fix } from "../components/Fix";
import { Issues } from "../components/Issues";
import { Copy, More } from "../components/icons";
import { Page } from "../components/Page";
import { Area, Button, cx, Dialog, Glass, IconButton, MenuItem, MenuLine, Notice, Pick, Popover, Seg, Text, Toggle, useSay } from "../components/ui";
import { api, errorText, meetings, type Meeting, type Progress, type Template } from "../lib/api";
import { clock, length, longDay, time } from "../lib/format";
import { isEnter } from "../lib/keys";
import { useMeeting } from "../lib/live";
import { useNav, type Route } from "../lib/nav";
import { isMac } from "../lib/platform";
import { useStore } from "../lib/store";
import { Ask } from "./meeting/Ask";
import { Live } from "./meeting/Live";
import { fallback, Notes, Title, type Change } from "./meeting/parts";
import { People } from "./meeting/People";
import { PlayerBar, PlayerProvider, usePlayer } from "./meeting/player";
import { Record } from "./meeting/Record";
import { Transcript } from "./meeting/Transcript";

type Tab = "summary" | "transcript" | "notes";
const TABS: { value: Tab; label: string }[] = [
  { value: "summary", label: "Summary" },
  { value: "transcript", label: "Transcript" },
  { value: "notes", label: "Notes" },
];

export function MeetingPage({ id, line }: { id: string; line?: number }) {
  const [meeting, change] = useMeeting(id);
  const { go } = useNav();
  const gone = meeting === "gone";
  useEffect(() => {
    if (gone) go({ page: "meetings" }, true);
  }, [gone]);
  if (!meeting || gone) return <div className="main" />;
  return (
    <PlayerProvider meeting={meeting}>
      {meeting.state === "recording" ? <Live meeting={meeting} change={change} /> : <Finished meeting={meeting} change={change} line={line} />}
    </PlayerProvider>
  );
}

/** Where to choose who sums up meetings. */
const SUMMARIES: Route = { page: "settings", tab: "models", find: "m_summary" };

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

/** A meeting that is over. */
function Finished({ meeting: m, change, line }: { meeting: Meeting; change: Change; line?: number }) {
  const say = useSay();
  const player = usePlayer();
  const { settings } = useStore();
  const { go } = useNav();
  // Nobody was to sum it up.
  const unsummed = m.state === "ready" && !m.summary && !m.work && !m.trouble && m.lines.length > 0;
  const [tab, setTab] = useState<Tab>(line !== undefined || unsummed ? "transcript" : "summary");
  const [show, setShow] = useState<number | undefined>(line);
  // `null` as long as nobody wants to find anything.
  const [query, setQuery] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [dialog, setDialog] = useState<"rewrite" | "correct" | null>(null);
  const [picked, setPicked] = useState("");
  const sheet = useRef<HTMLDivElement>(null);

  const open = (n: number) => {
    setQuery(null);
    setTab("transcript");
    // The same line again, too.
    setShow(undefined);
    window.setTimeout(() => setShow(n), 0);
  };
  // A passage found in the sidebar, while this meeting is open already.
  const first = useRef(true);
  useEffect(() => {
    if (!first.current && line !== undefined) open(line);
    first.current = false;
  }, [line]);
  const choose = (t: Tab) => {
    setTab(t);
    setQuery(null);
    setShow(undefined);
    if (sheet.current) sheet.current.scrollTop = 0;
  };

  const seeking = query !== null;
  useEffect(() => {
    const find = (e: Event) => {
      // The field that is there already takes it.
      if (!m.lines.length || seeking) return;
      // It stays here, and doesn't reach the sidebar.
      e.preventDefault();
      setTab("transcript");
      setQuery("");
    };
    window.addEventListener(FIND, find, true);
    return () => window.removeEventListener(FIND, find, true);
  }, [m.lines.length, seeking]);

  const [hit, setHit] = useState(-1);
  const [hits, setHits] = useState(0);
  const places = () => [...(sheet.current?.querySelectorAll("[data-hit]") ?? [])];
  useLayoutEffect(() => {
    const all = places();
    all.forEach((el) => el.removeAttribute("data-now"));
    setHits(all.length);
    setHit(-1);
  }, [query, tab, m.lines]);
  const step = (back: boolean) => {
    const all = places();
    if (!all.length) return;
    const next = (Math.max(hit, back ? 0 : -1) + (back ? -1 : 1) + all.length) % all.length;
    setHit(next);
    all.forEach((el, i) => el.toggleAttribute("data-now", i === next));
    all[next].scrollIntoView({ block: "center" });
  };

  // While the transcript is read, the print shows which part of it is on the screen.
  const reading = () => {
    const box = sheet.current?.getBoundingClientRect();
    const all = tab === "transcript" && box ? [...(sheet.current?.querySelectorAll<HTMLElement>(".line") ?? [])] : [];
    if (!box || !all.length) return player.reading(null);
    const [top, end] = [box.top + (isMac ? 60 : 4), box.bottom - (isMac ? 76 : 4)];
    // They stand one below the other: there is no need to look at each of them.
    const after = (y: number, edge: "top" | "bottom") => {
      let [a, b] = [0, all.length];
      while (a < b) {
        const mid = (a + b) >> 1;
        if (all[mid].getBoundingClientRect()[edge] > y) b = mid;
        else a = mid + 1;
      }
      return a;
    };
    const [from, to] = [after(top, "bottom"), after(end, "top") - 1];
    const [a, b] = [m.lines[Number(all[from]?.dataset.line)], m.lines[Number(all[to]?.dataset.line)]];
    player.reading(a && b ? [a.start, b.end] : null);
  };
  useEffect(reading, [tab, m.lines]);

  // A summary that was written while the user was waiting for it comes in piece by piece.
  const had = useRef(!!m.summary);
  const [arriving, setArriving] = useState(false);
  useEffect(() => {
    const now = !!m.summary;
    if (now && !had.current) {
      setArriving(true);
      window.setTimeout(() => setArriving(false), 1800);
    }
    had.current = now;
  }, [!m.summary]);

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

  const top = (
    <>
      <Seg glass label="What to show" value={tab} options={TABS} onChange={choose} />
      {query === null ? (
        <b className="small">{m.title || fallback(m)}</b>
      ) : (
        <Find
          inline
          autoFocus
          value={query}
          onChange={setQuery}
          placeholder="Find in the transcript"
          at={query.trim() && (hit < 0 ? hits : `${hit + 1} of ${hits}`)}
          onEnter={step}
          onClose={() => setQuery(null)}
        />
      )}
      <div className="group" data-tauri-drag-region="false">
        <Glass />
        <IconButton label="Copy" onClick={copy} disabled={tab === "summary" ? !m.summary : tab === "transcript" ? !m.lines.length : !m.notes}>
          <Copy />
        </IconButton>
        <Popover
          align="end"
          button={(props) => (
            <IconButton {...props} label="More" onMouseDown={() => setPicked(window.getSelection()?.toString().trim() ?? "")}>
              <More />
            </IconButton>
          )}
        >
          {(close) => <Menu meeting={m} close={close} open={setDialog} />}
        </Popover>
      </div>
    </>
  );
  const shelf = (
    <div className={cx("shelf", asking && "asking")}>
      <PlayerBar meeting={m} quiet={tab === "transcript"} onShow={open} />
      {m.state === "ready" && m.lines.length > 0 && <Ask meeting={m} open={asking} setOpen={setAsking} onShow={open} />}
    </div>
  );

  return (
    <>
      <Page ref={sheet} view="meeting" top={top} shelf={m.secs > 0 && (m.sound || m.lines.length > 0) ? shelf : null} onScroll={reading}>
        <article className="doc">
          <header>
            <p className="when">
              {longDay(m.started)}, {time(m.started)}
              {m.secs > 0 && <span>{length(m.secs)}</span>}
            </p>
            <Title meeting={m} change={change} />
            <People meeting={m} />
          </header>
          <Issues page="meetings" />
          {work && !hitch && (
            <p role="status" className="doing">
              {doing(work, m)}
              <i className="caret" />
            </p>
          )}
          {hitch && (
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
          {tab === "summary" && (m.summary ? <Record meeting={m} change={change} onShow={open} arriving={arriving} /> : m.work && m.lines.length > 0 && <div className="talk"><Transcript meeting={m} live /></div>)}
          {tab === "summary" && unsummed && (
            <Notice
              className="plain"
              title="Nobody has summed up this meeting"
              action={
                settings.meetings.llm.provider ? (
                  <Button onClick={() => setDialog("rewrite")}>Write a summary…</Button>
                ) : (
                  <Button onClick={() => go(SUMMARIES)}>Choose a model</Button>
                )
              }
            >
              {settings.meetings.llm.provider ? "It was only written down." : "No model is chosen for summaries, so it was only written down."}
            </Notice>
          )}
          {tab === "transcript" && (m.lines.length ? <div className="talk"><Transcript meeting={m} query={query ?? ""} show={show} live={m.state === "transcribing"} /></div> : !work && <p className="hint">Nothing was written down.</p>)}
          {tab === "notes" && <Notes meeting={m} change={change} />}
        </article>
      </Page>
      {dialog === "rewrite" && <Rewrite meeting={m} onClose={() => setDialog(null)} />}
      {dialog === "correct" && <Correct meeting={m} picked={picked} onClose={() => setDialog(null)} />}
    </>
  );
}

function Menu({ meeting: m, close, open }: { meeting: Meeting; close: () => void; open: (d: "rewrite" | "correct") => void }) {
  const say = useSay();
  const { go } = useNav();
  const writer = useStore().settings.meetings.llm.provider;
  const item = (f: () => unknown) => () => {
    close();
    f();
  };
  const failed = (e: unknown) => say(errorText(e), true);
  const deleteSound = async () => {
    if (await api.confirm("Delete the sound?", "The transcript and the summary stay. You won’t be able to listen to the meeting any more.", "Delete Sound")) meetings.deleteSound(m.id).catch(failed);
  };
  const deleteAll = async () => {
    if (!(await api.confirm(`Delete “${m.title || fallback(m)}”?`, `Its summary, transcript, notes and sound are deleted for good.${m.file ? " The Markdown file stays." : ""}`, "Delete"))) return;
    meetings.delete(m.id).then(() => go({ page: "meetings" }, true), failed);
  };
  return (
    <>
      <MenuItem disabled={!m.lines.length || !!m.work} note={writer ? undefined : "Choose a model for it first"} onClick={item(() => (writer ? open("rewrite") : go(SUMMARIES)))}>
        {m.summary ? "Write the summary again…" : "Write a summary…"}
      </MenuItem>
      <MenuItem disabled={!m.lines.length} onClick={item(() => open("correct"))}>
        Correct a word everywhere…
      </MenuItem>
      <MenuLine />
      <MenuItem onClick={item(() => meetings.copy(m.id, "everything").then(() => say("Copied"), failed))}>Copy everything</MenuItem>
      <MenuItem onClick={item(() => meetings.save(m.id).then((p) => p && say("Saved"), failed))}>Save as Markdown…</MenuItem>
      <MenuLine />
      {m.sound && <MenuItem onClick={item(deleteSound)}>Delete the sound…</MenuItem>}
      <MenuItem onClick={item(deleteAll)}>Delete the meeting…</MenuItem>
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
      title={meeting.summary ? "Write the summary again" : "Write a summary"}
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
      <div className="line-up">
        <span>What kind of meeting was it?</span>
        <Pick label="What kind of meeting was it?" value={template} onChange={setTemplate} options={templates.map((t) => ({ value: t.id, label: t.name }))} />
      </div>
      <label>
        <span>Anything it should pay attention to?</span>
        <Area minRows={3} value={wishes} placeholder="Shorter, please. And keep all the prices." onChange={(e) => setWishes(e.target.value)} />
      </label>
      {meeting.edited && <p className="rec">You have changed this summary. Your changes will be replaced.</p>}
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
      <div className="line-up">
        <label htmlFor="heard">It says</label>
        <Text id="heard" data-start={from ? undefined : true} value={from} onChange={(e) => setFrom(e.target.value)} />
        <label htmlFor="meant">It should say</label>
        <Text id="meant" data-start={from ? true : undefined} value={to} onChange={(e) => setTo(e.target.value)} onKeyDown={(e) => isEnter(e) && ready && correct()} />
      </div>
      <p className="hint">{said()}</p>
      <div className="line-up">
        <span>Listen for the right word from now on</span>
        <Toggle label="Listen for the right word from now on" checked={learn} onChange={setLearn} />
      </div>
    </Dialog>
  );
}

