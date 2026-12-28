// All meetings, and how one is recorded.

import { AnimatePresence, motion } from "motion/react";
import { useMemo, useState } from "react";
import { AskAll } from "../components/AskField";
import { Deleted, remove } from "../components/Deleted";
import { endPicking, PickBar, Select, usePickable, usePicking } from "../components/Picking";
import { SaveAs } from "./meeting/SaveAs";
import { Issues } from "../components/Issues";
import { Hearing } from "./how/Meet";
import { Met } from "../components/Met";
import { Page } from "../components/Page";
import { Save, Trash } from "../components/icons";
import { Swap, Tells } from "../components/parts";
import { useRecording } from "../components/Recorder";
import { RecordIt } from "../components/RecordIt";
import { Rows } from "../components/Rows";
import { over } from "../components/Side";
import { Top } from "../components/Top";
import { Button } from "../components/ui";
import type { Brief } from "../lib/api";
import { clock, day } from "../lib/format";
import { taking, useBriefs, useNow } from "../lib/live";
import { hazy, quick, rise } from "../lib/move";
import { useNav } from "../lib/nav";
import { keys } from "../lib/platform";
import { Stage } from "./home/Stage";

const room = () => taking.level[taking.level.length - 1] ?? 0;

export function MeetingsPage() {
  const briefs = useBriefs();
  const { go } = useNav();
  const { open, busy } = useRecording();
  const now = useNow((n) => n?.id ?? null);
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const paused = useNow((n) => !!n?.paused);
  const days = useMemo(() => {
    const all: { day: string; list: Brief[] }[] = [];
    for (const b of (briefs ?? []).filter(over)) {
      const on = day(b.started);
      if (all[all.length - 1]?.day !== on) all.push({ day: on, list: [] });
      all[all.length - 1].list.push(b);
    }
    return all;
  }, [briefs]);
  const picking = usePicking();
  usePickable(useMemo(() => days.flatMap((d) => d.list.map((b) => b.id)), [days]));
  const [saves, setSaves] = useState<Brief[] | null>(null);
  if (!briefs) return null;
  return (
    <Page
      name="meetings"
      title="Meetings"
      by="meetings"
      tools={(past) => (
        <>
          {/* It is never out of reach. */}
          <AnimatePresence initial={false}>
            {past && !now && (
              <motion.span key="record" initial={{ opacity: 0, scale: 0.7, ...hazy(6) }} animate={{ opacity: 1, scale: 1, ...hazy(0) }} exit={{ opacity: 0, scale: 0.8, ...hazy(6), transition: { duration: 0.14 } }} transition={quick}>
                <RecordIt small />
              </motion.span>
            )}
          </AnimatePresence>
        </>
      )}
    >
      <article data-picking={picking || undefined} className="page home">
        <motion.div {...rise(0)}>
          <Top title={now ? `${paused ? "Paused" : "Recording"} · ${clock(secs)}` : "In person or on a call"} text={<Swap text={now ? "It hears everybody. You’ll get a summary and to-dos when it’s over." : "It writes down who said what, and sums it up with everybody’s to-dos."} />} light={now ? { kind: "records", hears: room } : { kind: "meets", faceless: !briefs.length }}>
            {now ? (
              <Button onClick={() => go({ page: "meeting", id: now })}>Open</Button>
            ) : (
              <>
                <RecordIt>Record a meeting</RecordIt>
                <Tells text="Or drop files anywhere on this window" keys={keys("O")}>
                  <button type="button" className="press quiet imports" disabled={busy} onClick={open}>
                    <Save size={15} /> Import
                  </button>
                </Tells>
              </>
            )}
          </Top>
        </motion.div>
        <Issues page="meetings" />
        <Hearing />
        <motion.div {...rise(1)}>
          {briefs.length ? (
            <>
            <AskAll />
            <Rows className="of-meetings">
              {days.map((d, i) => (
                <section key={d.day} className="day">
                  <h2>
                    {d.day}
                    {i === 0 && <Select />}
                  </h2>
                  <ul>
                    {d.list.map((b) => (
                      <Met key={b.id} b={b} big />
                    ))}
                  </ul>
                </section>
              ))}
            </Rows>
            <Deleted />
            </>
          ) : (
            <>
              <div className="unfolds">
                <Stage way="meeting" />
              </div>
              <Deleted />
            </>
          )}
        </motion.div>
      </article>
      <PickBar all={days.reduce((n, d) => n + d.list.length, 0)}>
        {(keys) => (
          <>
            <Button onClick={() => setSaves(briefs.filter((b) => keys.includes(b.id)))}>
              <Save /> Save as files…
            </Button>
            <Button className="deletes" onClick={() => (endPicking(), remove(keys))}>
              <Trash /> Delete
            </Button>
          </>
        )}
      </PickBar>
      {saves && <SaveAs list={saves} onClose={() => (setSaves(null), endPicking())} />}
    </Page>
  );
}
