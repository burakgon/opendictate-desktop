// This version, the next one, and what was new in all of them.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import maker from "../../art/maker.png";
import { Down } from "../../components/icons";
import { breathes, full, Moon, upTo, writes, type Goal } from "../../components/Moon";
import { Button, cx, Link } from "../../components/ui";
import { api, type Update } from "../../lib/api";
import { changes, partsOf, piecesOf, type Part } from "../../lib/changes";
import { day, longDay, time } from "../../lib/format";
import { update, useNow, useUpdate } from "../../lib/live";
import { quick } from "../../lib/move";
import { Unfolds, useWorld, type PageOf } from "./parts";

const HOME = "https://github.com/burakgon/opendictate-desktop";

/** Starts again as the newest version. What goes wrong is told where the state is. */
export const goOn = (page?: string) => void api.updateGo(page ?? null).catch(console.info);

/** "today at 14:05", "on Monday" */
function when(ms: number): string {
  const on = day(ms);
  return on === "Today" || on === "Yesterday" ? `${on.toLowerCase()} at ${time(ms)}` : `on ${on}`;
}

export const percent = (u: Update) => `${Math.round(u.share * 100)}%`;

/** It is told about, and somebody has to do the rest. */
const isAsked = (u: Update | null) => u?.way === "package" || u?.quiet === false;

function about(u: Update, by_itself: boolean, recording: boolean): string {
  if (u.way === "moved") return "Move OpenDictate to your Applications folder and open it there. From then on it keeps itself up to date.";
  switch (u.step) {
    case "looking":
      return "Looking for a newer version…";
    case "fetching":
      return `Downloading ${u.version}, ${percent(u)}`;
    case "installing":
      return `Restarting as ${u.version}…`;
    case "ready":
      if (u.trouble) return u.trouble;
      if (recording) return `${u.version} is ready. It has to wait until the meeting is over.`;
      return by_itself && u.quiet ? `${u.version} is ready, and is installed while you’re not using OpenDictate.` : `${u.version} is ready.`;
    case "found":
      if (u.way === "package") return `${u.version} is out. OpenDictate can’t replace this copy: update it the way it was installed.`;
      return u.trouble ?? `${u.version} is out.`;
    default:
      if (u.trouble) return by_itself ? `${u.trouble} OpenDictate tries again by itself.` : u.trouble;
      return u.checked ? `Up to date. Checked ${when(u.checked)}.` : "Not checked yet.";
  }
}

/** The moon tells how far it is. */
function goalOf(u: Update): Goal {
  if (u.step === "looking" || u.step === "installing") return writes();
  if (u.step === "fetching") return upTo(Math.max(0.04, u.share));
  return u.step === "ready" ? full() : breathes();
}

function State() {
  const u = useUpdate();
  const { system, settings } = useWorld();
  const recording = useNow((n) => !!n);
  useEffect(() => {
    if (u?.news) void api.updateSeen();
  }, [u?.news]);
  const goal = useMemo(() => (u ? goalOf(u) : breathes()), [u]);
  if (!u) return null;
  const text = about(u, settings.general.check_updates, recording);
  const act: ReactNode =
    u.way === "moved" || u.step === "fetching" || u.step === "installing" ? null : u.step === "ready" ? (
      <Button primary disabled={recording} onClick={() => goOn("about")}>
        {u.trouble ? "Try again" : "Restart now"}
      </Button>
    ) : u.step === "found" ? (
      u.way === "package" ? (
        <Button onClick={() => api.openUrl(`${HOME}/releases/tag/v${u.version}`)}>See it on GitHub</Button>
      ) : (
        <Button primary disabled={recording} onClick={() => goOn("about")}>
          {u.trouble ? "Try again" : "Update and restart"}
        </Button>
      )
    ) : (
      <Button disabled={u.step === "looking"} onClick={() => api.updateLook()}>
        {u.trouble ? "Try again" : "Check now"}
      </Button>
    );
  return (
    <div className="this-one">
      <Moon own size={76} goal={goal} of={u.step === "fetching" ? u.share : u.step} live={u.step !== "fetching" && u.step !== "ready"} opens stiff={120} step={u.step === "fetching" ? 0 : 0.03} />
      <span className="says">
        <b>OpenDictate {system?.version}</b>
        <span className="p" aria-live="polite">
          <AnimatePresence mode="popLayout" initial={false}>
            <motion.span key={u.step + (u.trouble ?? "")} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -6, transition: { duration: 0.1 } }} transition={quick}>
              {text}
            </motion.span>
          </AnimatePresence>
        </span>
      </span>
      <AnimatePresence mode="popLayout" initial={false}>
        {act && (
          <motion.span key={u.step === "looking" ? "current" : u.step} className="does" initial={{ opacity: 0, scale: 0.96 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={quick}>
            {act}
          </motion.span>
        )}
      </AnimatePresence>
    </div>
  );
}

const Parts = ({ parts }: { parts: Part[] }) => (
  <div className="parts selectable">
    {parts.map((p) => (
      <section key={p.title}>
        {p.title && <h3>{p.title}</h3>}
        <ul>
          {p.items.map((t) => (
            <li key={t}>{piecesOf(t).map((x, i) => (x.is === "code" ? <code key={i}>{x.text}</code> : x.is ? <b key={i}>{x.text}</b> : x.text))}</li>
          ))}
        </ul>
      </section>
    ))}
  </div>
);

function Version({ version, on, parts, opens = false }: { version: string; on: string; parts: Part[]; opens?: boolean }) {
  const [open, setOpen] = useState(opens);
  return (
    <div className="set">
      <button type="button" className={cx("line-of turn opens-it")} aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="says of-one">
          <b>{version}</b>
          <span className="p">{on}</span>
        </span>
        <Down size={14} />
      </button>
      <Unfolds open={open}>
        <Parts parts={parts} />
      </Unfolds>
    </div>
  );
}

/** So many are seen at once. The others are there for whoever wants to know. */
const FEW = 3;
function News() {
  const u = useUpdate();
  const [all, setAll] = useState(false);
  if (!u) return null;
  const coming = u.version && u.notes ? partsOf(u.notes) : [];
  // Everything since the version that was here before is new, not only the last one.
  const fresh = Math.max(coming.length ? 0 : 1, changes().findIndex((c) => c.version === u.since));
  const few = Math.max(FEW, fresh);
  return (
    <>
      <div className="card">
        {coming.length > 0 && <Version key={u.version} version={u.version!} on="New" parts={coming} opens />}
        {(all ? changes() : changes().slice(0, few)).map((c, i) => (
          <Version key={c.version} version={c.version} on={longDay(Date.parse(`${c.date}T12:00`))} parts={c.parts} opens={i < fresh} />
        ))}
      </div>
      {!all && changes().length > few && (
        <button type="button" className="text-button earlier" onClick={() => setAll(true)}>
          Earlier versions
        </button>
      )}
    </>
  );
}

const Links = () => (
  <footer className="made">
    <button type="button" onClick={() => api.openUrl("https://bgnresearch.com")}>
      <img src={maker} alt="" draggable={false} />
      <span>
        <b>Made by BGN Research</b>
        <small>Free and open source</small>
      </span>
    </button>
    <p className="links">
      <Link onClick={() => api.openUrl(HOME)}>GitHub</Link>
      <Link onClick={() => api.openUrl(`${HOME}/issues/new/choose`)}>Report a problem</Link>
      <Link onClick={() => api.openUrl(`${HOME}/blob/main/THIRD-PARTY.md`)}>Licences</Link>
    </p>
  </footer>
);

/** Asked for from the menu bar. */
export function lookNow() {
  if (update.value?.step === "current" || update.value?.step === "found") void api.updateLook();
}

export const About: PageOf = {
  tab: "about",
  cards: [
    { bare: true, rows: { version: { title: "Version and updates", below: () => <State />, words: "about version update check newer latest release" } } },
    {
      rows: {
        daily: {
          name: () => (isAsked(update.value) ? "Look for newer versions" : "Update automatically"),
          title: "Update automatically",
          why: () =>
            update.value?.way === "package" ? "Once a day. Installing them is left to you." : isAsked(update.value) ? "Once a day. You are asked before one is installed." : "New versions are installed while you’re not using OpenDictate.",
          on: ({ settings: s }) => s.general.check_updates,
          turn: ({ update }, v) => update((s) => void (s.general.check_updates = v)),
          when: () => update.value?.way !== "moved",
          words: "version update daily background auto check",
        },
      },
    },
    { title: "What’s new", bare: true, rows: { news: { title: "What’s new", below: () => <News />, words: "changelog changes release notes history versions" } } },
    { bare: true, rows: { links: { title: "Source code and licences", below: () => <Links />, words: "github open source licence report problem issue bug help" } } },
  ],
};
