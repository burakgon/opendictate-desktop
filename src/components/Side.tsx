import { useEffect, useMemo, useRef, useState } from "react";
import { meetings, type Brief, type Hit } from "../lib/api";
import { clock, day, length, time } from "../lib/format";
import { useBriefs, useNow } from "../lib/live";
import { routeOf, useNav } from "../lib/nav";
import { isMac, keys } from "../lib/platform";
import { usePaint } from "../lib/theme";
import { drawBars, smallBars } from "../lib/voices";
import { SettingsList } from "../pages/Settings";
import { Find, Marked } from "./Find";
import { Beam, Gear, Logo } from "./icons";
import { UpdateNews } from "./Issues";
import { RecordButton } from "./Recorder";

/** What a meeting is called before it has a title. */
export function titleOf(b: Pick<Brief, "title" | "state" | "kind">): string {
  if (b.title) return b.title;
  if (b.state === "recording") return "This meeting";
  return b.kind === "room" ? "Meeting in the room" : b.kind === "file" ? "Recording" : "Call";
}

/** Beside the pages: everything there is, how to find it, and the button that records. */
export function Side({ current }: { current: string | null }) {
  const { route, go, leave } = useNav();
  const recorded = useNow((n) => n?.id);
  const settings = route.page === "settings";
  const [query, setQuery] = useState("");
  const list = useRef<HTMLElement>(null);
  // What is searched for in the settings isn't searched for in the meetings.
  useEffect(() => setQuery(""), [settings]);
  const live = !settings && !!recorded && route.page !== "dictations" && current === recorded;

  return (
    <div className="side" data-view={live ? "live" : route.page}>
      <div className="bar" data-tauri-drag-region>
        {!isMac && (
          <span className="brand" data-tauri-drag-region>
            <Logo />
            OpenDictate
          </span>
        )}
        {isMac && <span />}
        <button
          type="button"
          className="gear"
          aria-label="Settings"
          title={`Settings ${isMac ? "⌘," : "Ctrl+,"}`}
          aria-pressed={settings}
          onClick={() => (settings ? leave() : go(routeOf("settings")!))}
        >
          <Gear />
        </button>
      </div>
      <Find
        value={query}
        onChange={setQuery}
        placeholder={settings ? "Search settings" : "Search"}
        title={keys("F")}
        onEnter={() => list.current?.querySelector<HTMLElement>("[data-hit]")?.click()}
        onDown={() => list.current?.querySelector<HTMLElement>("[data-hit]")?.focus()}
      />
      <nav ref={list} className="list">
        {settings ? (
          <SettingsList query={query} />
        ) : (
          <>
            {!query && <UpdateNews />}
            <Everything query={query} current={current} />
          </>
        )}
      </nav>
      <RecordButton />
    </div>
  );
}

/** Asks for the passages in which the words were said. `null` while there is nothing to look for. */
function useSearch(query: string): Hit[] | null {
  const [hits, setHits] = useState<Hit[] | null>(null);
  const briefs = useBriefs();
  useEffect(() => {
    if (!query.trim()) return setHits(null);
    let live = true;
    const wait = window.setTimeout(() => meetings.search(query).then((h) => live && setHits(h), console.error), 120);
    return () => {
      live = false;
      window.clearTimeout(wait);
    };
  }, [query, briefs]);
  return query.trim() ? hits : null;
}

function Everything({ query, current }: { query: string; current: string | null }) {
  const { route, go } = useNav();
  const briefs = useBriefs() ?? [];
  const hits = useSearch(query);
  const recorded = useNow((n) => n?.id);
  const now = briefs.find((b) => b.id === recorded);
  const rows = hits
    ? hits.flatMap((hit) => briefs.filter((b) => b.id === hit.id).map((brief) => ({ brief, hit })))
    : briefs.filter((b) => b.id !== recorded).map((brief) => ({ brief, hit: undefined }));
  const here = route.page === "dictations" ? null : current;
  return (
    <>
      <button type="button" className="row plain" aria-current={route.page === "dictations"} onClick={() => go({ page: "dictations" })}>
        <Beam />
        <b>Dictations</b>
      </button>
      {!hits && now && (
        <>
          <h2>Now</h2>
          <button type="button" className="row" aria-current={here === now.id} onClick={() => go({ page: "meeting", id: now.id })}>
            <b>{titleOf(now)}</b>
            <Running />
          </button>
        </>
      )}
      {hits && !rows.length && <p className="none">Nothing was said about “{query.trim()}”.</p>}
      {rows.map(({ brief: b, hit }, i) => (
        <Row key={b.id} brief={b} hit={hit} query={query} here={here === b.id} first={!i || day(rows[i - 1].brief.started) !== day(b.started)} />
      ))}
    </>
  );
}

function Running() {
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const paused = useNow((n) => !!n?.paused);
  return (
    <span className="sub rec">
      {paused ? "Paused" : "Recording"}
      <span className="left">{clock(secs)}</span>
    </span>
  );
}

/** What stands below the title: when it was and how long, or what is still being done. */
function about(b: Brief): string {
  switch (b.state) {
    case "recording":
      return "Recording";
    case "transcribing":
      return b.secs ? "Being written down…" : "The file is being read…";
    case "summarizing":
      return "Being summed up…";
    case "failed":
      return b.secs ? "Not written down yet" : "The file could not be read";
    default:
      return `${time(b.started)}, ${length(b.secs)}`;
  }
}

function Row({ brief: b, hit, query, first, here }: { brief: Brief; hit?: Hit; query: string; first: boolean; here: boolean }) {
  const { go } = useNav();
  const left = b.open ? `${b.open} to do` : b.state === "ready" && b.trouble && !b.overview ? "No summary yet" : null;
  return (
    <>
      {first && <h2>{day(b.started)}</h2>}
      <button type="button" className="row" data-hit={hit ? "" : undefined} aria-current={here} onClick={() => go({ page: "meeting", id: b.id, line: hit?.line ?? undefined })}>
        <b>{titleOf(b)}</b>
        <span className="sub">
          {about(b)}
          {left && b.state === "ready" && <span className="left">{left}</span>}
        </span>
        {hit?.passage ? (
          <span className="passage">
            <Marked text={hit.passage} query={query} />
          </span>
        ) : (
          b.voices && <SmallPrint brief={b} />
        )}
      </button>
    </>
  );
}

/** Who spoke, and how much of the time. Longer meetings are longer, though not in proportion. */
function SmallPrint({ brief }: { brief: Brief }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { voices, levels, secs, started } = brief;
  const draw = useMemo(
    () => () => {
      const c = canvas.current;
      if (!c?.clientWidth) return;
      const width = c.clientWidth;
      const pitch = 4;
      const most = Math.floor(width / pitch);
      const n = Math.max(12, Math.min(most, Math.round(most * (secs / 4200) ** 0.35)));
      drawBars(c, smallBars(voices, levels, n, (started / 1000) % 9973), { w: width, h: 16, pitch, thick: 2.4, floor: 2.4 });
    },
    [voices, levels, secs, started],
  );
  useEffect(draw, [draw]);
  usePaint(draw);
  return <canvas ref={canvas} aria-hidden="true" />;
}
