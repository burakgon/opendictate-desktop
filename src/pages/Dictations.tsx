import { useEffect, useState } from "react";
import { Find } from "../components/Find";
import { Down } from "../components/icons";
import { Issues } from "../components/Issues";
import { Page } from "../components/Page";
import { Button, cx, Keys, Link, useSay } from "../components/ui";
import { api, useEvent, type HistoryEntry, type Stats } from "../lib/api";
import { count, day, length, shortModel, time } from "../lib/format";
import { isCopilotKey, sameAccelerator } from "../lib/keys";
import { useNav } from "../lib/nav";
import { computer } from "../lib/platform";
import { useStore } from "../lib/store";

const KINDS = { dictation: "Dictated", command: "Command", action: "Quick action" };

/** How to dictate, with the keys the user has chosen. */
export function HowTo() {
  const { settings, system } = useStore();
  const os = system?.environment.os;
  const h = settings.hotkeys;
  const commands = settings.command.enabled;
  const shared = commands && sameAccelerator(h.dictate, h.command);
  const dictate = shared ? "Tap" : h.dictate_mode === "hold" ? "Hold" : "Press";
  return (
    <p className="how">
      {dictate} <Keys accel={h.dictate} os={os} /> and speak: what you say is typed where your cursor is.
      {commands &&
        (shared ? (
          <> {isCopilotKey(h.command) ? "Double-tap" : "Hold"} it to say what should happen to the text you have selected.</>
        ) : (
          <>
            {" "}
            With <Keys accel={h.command} os={os} /> you say what should happen to the text you have selected.
          </>
        ))}
    </p>
  );
}

function Said({ entry: e, onDelete }: { entry: HistoryEntry; onDelete: () => void }) {
  const [open, setOpen] = useState(false);
  const say = useSay();
  const other = e.transcript.trim() !== e.text.trim();
  const how = [e.app && `in ${e.app}`, `${length(e.audio_secs)} of speech`, `ready after ${(e.latency_ms / 1000).toFixed(1)} s`, [e.stt_model, e.llm_model].filter(Boolean).map((m) => shortModel(m!)).join(" and ")];
  return (
    <section className={cx("said", open && "open")}>
      <div className="where">
        <b>{e.app ?? KINDS[e.kind]}</b>
        {time(e.ts)}
      </div>
      <div className="selectable">
        <p className="typed" onClick={() => !window.getSelection()?.toString() && setOpen(!open)}>
          {e.text}
        </p>
        {/* What was asked for says more than how it was heard. */}
        {(open || e.kind !== "dictation") && other && <p className="heard">{e.kind === "dictation" ? e.transcript : `“${e.transcript}”`}</p>}
        {open && e.selection && <p className="heard was">{e.selection}</p>}
        {open && (
          <p className="heard">
            {KINDS[e.kind]} {how.filter(Boolean).join(", ")}
          </p>
        )}
      </div>
      <div className="act">
        <Button onClick={() => api.copy(e.text).then(() => say("Copied"))}>Copy</Button>
        {open && <Button onClick={onDelete}>Delete</Button>}
        <button type="button" className="less" aria-expanded={open} aria-label={open ? "Less" : "More"} title={open ? "Less" : "More"} onClick={() => setOpen(!open)}>
          <Down />
        </button>
      </div>
    </section>
  );
}

export function Dictations() {
  const { settings } = useStore();
  const { go } = useNav();
  const say = useSay();
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [stats, setStats] = useState<Stats | null>(null);
  const [query, setQuery] = useState("");
  const load = () => {
    api.history().then(setEntries, console.error);
    api.stats().then(setStats, console.error);
  };
  useEffect(load, []);
  useEvent("od://history", load);

  const words = query.trim().toLowerCase();
  const shown = (entries ?? []).filter((e) => !words || `${e.text}\n${e.transcript}`.toLowerCase().includes(words));
  // Typing takes about 40 words a minute.
  const saved = stats ? (stats.words / 40) * 60 - stats.audio_secs : 0;
  const empty = async () => {
    if (!(await api.confirm("Delete all dictations?", "The list is emptied. Meetings stay.", "Delete All"))) return;
    await api.clearHistory();
    load();
    say("Deleted");
  };

  return (
    <Page
      view="dictations"
      name="dictations"
      top={
        <>
          <b className="small">Dictations</b>
          {!!entries?.length && <Find inline value={query} onChange={setQuery} placeholder="Search dictations" />}
        </>
      }
    >
      <article className="doc narrow">
        <header>
          <h1>Dictations</h1>
          {stats && stats.words > 0 && (
            <p className="when">
              {count(stats.words, "word")} so far{saved > 600 && `, about ${length(saved)} faster than typing them`}.
            </p>
          )}
        </header>
        <Issues page="dictations" />
        {!words && <HowTo />}
        {shown.map((e, i) => (
          <div key={e.id}>
            {(i === 0 || day(shown[i - 1].ts) !== day(e.ts)) && <h2>{day(e.ts)}</h2>}
            <Said
              entry={e}
              onDelete={() => {
                setEntries(entries!.filter((x) => x.id !== e.id));
                api.deleteHistory(e.id);
              }}
            />
          </div>
        ))}
        {entries && !entries.length && (
          <p className="hint">
            {settings.general.history_enabled ? `What you dictate is listed here, on this ${computer} only.` : "What you dictate isn’t kept."} <Link onClick={() => go({ page: "settings", tab: "dictation", find: "history" })}>Settings</Link>
          </p>
        )}
        {!!entries?.length && !shown.length && <p className="hint">Nothing was found for “{query.trim()}”.</p>}
        {!!shown.length && !words && (
          <p className="foot">
            <Button onClick={empty}>Delete all…</Button>
          </p>
        )}
      </article>
    </Page>
  );
}
