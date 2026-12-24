import { useEffect, useState, type ReactNode } from "react";
import { Issues } from "../components/Issues";
import { useRecording } from "../components/Recorder";
import { Marked, SearchField, Sheet } from "../components/Sheet";
import { Button, Entry, Link, cx } from "../components/ui";
import { meetings, type Brief, type Hit } from "../lib/api";
import { clock, count, day, length, names, time } from "../lib/format";
import { useBriefs, useNow } from "../lib/live";
import { useNav } from "../lib/nav";
import { computer } from "../lib/platform";

/** "46 min with Ada, Ben and you, 3 things to do" */
function about(b: Brief): string {
  const others = b.people.filter((p) => p !== "Me");
  const people = others.length && others.length < b.people.length ? [...others, "you"] : others;
  const who = people.length ? ` with ${names(people)}` : "";
  return `${length(b.secs)}${who}${b.open ? `, ${count(b.open, "thing")} to do` : ""}`;
}

function State({ brief }: { brief: Brief }) {
  const secs = useNow((n) => (n?.id === brief.id ? Math.floor(n.secs) : null));
  switch (brief.state) {
    case "recording":
      return <span className="tabular-nums text-red">Recording{secs !== null && `, ${clock(secs)}`}</span>;
    case "transcribing":
      return <span className="text-ink-2">{brief.secs ? `${length(brief.secs)}, being written down…` : "The file is being read…"}</span>;
    case "summarizing":
      return <span className="text-ink-2">{about(brief)}, being summed up…</span>;
    case "failed":
      return <span className="text-amber">{brief.secs ? `${length(brief.secs)}, not written down yet` : "The file could not be read"}</span>;
    default:
      return (
        <span className="text-ink-2">
          {about(brief)}
          {brief.trouble && !brief.overview && <span className="text-amber">, no summary yet</span>}
        </span>
      );
  }
}

function Row({ brief, first, children, line }: { brief: Brief; first: boolean; children?: ReactNode; line?: number }) {
  const { go } = useNav();
  return (
    <Entry who={first && day(brief.started)} when={time(brief.started)} className={cx("[&>.aside]:pt-[11.5px]", first && "mt-3 first:mt-0")}>
      <button type="button" className="-mx-3 block w-[calc(100%+24px)] rounded-md px-3 py-2.5 text-left hover:bg-well" onClick={() => go({ page: "meeting", id: brief.id, line })}>
        <span className="block truncate text-read font-semibold leading-[21px]">
          {brief.title || (brief.state === "recording" ? "This meeting" : brief.kind === "room" ? "Meeting in the room" : brief.kind === "file" ? "Recording" : "Call")}
        </span>
        <span className="mt-0.5 block">
          <State brief={brief} />
        </span>
        {children ?? (brief.overview && <span className="mt-1 line-clamp-2">{brief.overview}</span>)}
      </button>
    </Entry>
  );
}

function useSearch(query: string): Hit[] | null {
  const [hits, setHits] = useState<Hit[] | null>(null);
  useEffect(() => {
    if (!query.trim()) return setHits(null);
    let live = true;
    const wait = window.setTimeout(() => meetings.search(query).then((h) => live && setHits(h), console.error), 120);
    return () => {
      live = false;
      window.clearTimeout(wait);
    };
  }, [query]);
  return hits;
}

export function Meetings() {
  const briefs = useBriefs();
  const [query, setQuery] = useState("");
  const hits = useSearch(query);
  if (!briefs) return <Sheet>{null}</Sheet>;
  const found = hits && hits.map((h) => ({ hit: h, brief: briefs.find((b) => b.id === h.id) })).filter((x) => x.brief);
  const isFirst = (b: Brief, before?: Brief) => !before || day(before.started) !== day(b.started);

  return (
    <Sheet name="meetings">
      <Issues page="meetings" />
      {briefs.length === 0 ? (
        <Nothing />
      ) : (
        <>
          <Entry className="mb-4">
            <SearchField value={query} onChange={setQuery} placeholder="Search in everything that was said" />
          </Entry>
          {found ? (
            found.length ? (
              found.map(({ hit, brief }, i) => (
                <Row key={hit.id} brief={brief!} first={isFirst(brief!, found[i - 1]?.brief)} line={hit.line ?? undefined}>
                  <span className="mt-1 line-clamp-2">
                    <Marked text={hit.passage} query={query} />
                  </span>
                </Row>
              ))
            ) : (
              <Entry>
                <p className="py-2 text-ink-2">Nothing was found for “{query.trim()}”.</p>
              </Entry>
            )
          ) : (
            briefs.map((b, i) => <Row key={b.id} brief={b} first={isFirst(b, briefs[i - 1])} />)
          )}
        </>
      )}
    </Sheet>
  );
}

/** Before the first meeting. */
function Nothing() {
  const { record, open, busy } = useRecording();
  const { go } = useNav();
  return (
    <Entry className="mt-8">
      <h1 className="text-title font-semibold">Record a meeting</h1>
      <p className="mt-2 max-w-[56ch] text-read">
        OpenDictate writes down who said what, and sums it up: what was decided, who does what by when, and what is still open. Every point leads to the moment it was said.
      </p>
      <dl className="mt-6 grid max-w-[560px] grid-cols-[auto_1fr] items-baseline gap-x-5 gap-y-3">
        <dt>
          <Button busy={busy} onClick={() => record("computer")} className="w-full">
            Record a call
          </Button>
        </dt>
        <dd className="text-ink-2">Hears what this {computer} plays and your microphone, so it works with every app. Nobody else joins the call.</dd>
        <dt>
          <Button busy={busy} onClick={() => record("room")} className="w-full">
            Record the room
          </Button>
        </dt>
        <dd className="text-ink-2">Put the {computer} on the table. The voices around it are told apart.</dd>
        <dt>
          <Button busy={busy} onClick={open} className="w-full">
            Open a recording…
          </Button>
        </dt>
        <dd className="text-ink-2">From your phone, a recorder or the meeting app: audio or video.</dd>
      </dl>
      <p className="mt-6 max-w-[56ch] text-ink-2">
        Tell the others that you are recording. Everything is kept on this {computer}. Only the providers you chose get to hear the sound and read the transcript.{" "}
        <Link onClick={() => go({ page: "settings", tab: "meetings" })}>Settings for meetings</Link>
      </p>
    </Entry>
  );
}
