import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Fold } from "../components/controls";
import { Page } from "../components/Page";
import { cx, Notice } from "../components/ui";
import { rise } from "../lib/move";
import { TABS, useNav, type Tab } from "../lib/nav";
import { useStore } from "../lib/store";
import { About } from "./settings/About";
import { Commands } from "./settings/Commands";
import { Dictation } from "./settings/Dictation";
import { General } from "./settings/General";
import { Meetings } from "./settings/Meetings";
import { Microphone } from "./settings/Microphone";
import { Models } from "./settings/Models";
import { Line, of, plain, shown, useWorld, type CardOf, type PageOf, type World } from "./settings/parts";

const PAGES: Record<Tab, PageOf> = { general: General, models: Models, dictation: Dictation, commands: Commands, meetings: Meetings, microphone: Microphone, about: About };

/** The pages on which what is rarely needed is unfolded. */
const unfolded = new Set<Tab>();

export function SettingsPage({ tab, find }: { tab: Tab; find?: string }) {
  const w = useWorld();
  const { route } = useNav();
  const { saveError } = useStore();
  const p = PAGES[tab];
  const [open, setOpen] = useState(unfolded.has(tab));
  // The setting the user looked for stands out for a moment.
  const [here, setHere] = useState<string | null>(null);
  useEffect(() => {
    if (!find) return;
    if (p.rare?.some((c) => c.rows[find])) setOpen(true);
    setHere(find);
    const wait = window.setTimeout(() => setHere(null), 1700);
    return () => window.clearTimeout(wait);
  }, [route]);
  const first = useRef(true);
  useEffect(() => {
    if (!first.current) unfolded[open ? "add" : "delete"](tab);
    first.current = false;
  }, [open]);

  const draw = (cards: CardOf[]) =>
    cards.map((c, i) => {
      const rows = Object.entries(c.rows).filter(([, row]) => shown(row, w));
      const title = c.title && of(c.title, w);
      const note = c.note && of(c.note, w);
      if (!rows.length) return null;
      const lines = rows.map(([id, row]) => <Line key={id} id={id} row={row} here={here === id} />);
      return (
        <section key={i} className={cx("group", c.bare && "bare")}>
          {title && <h2>{title}</h2>}
          {c.bare ? lines : <div className="card">{lines}</div>}
          {note && <p className="note">{note}</p>}
        </section>
      );
    });
  const rare = p.rare?.some((c) => Object.values(c.rows).some((row) => shown(row, w)));
  const intro = p.intro && of(p.intro, w);
  return (
    <Page name={find ? undefined : `settings/${tab}`}>
      <motion.article className="page settings" {...rise(0)}>
        <h1>{TABS.find((t) => t.id === tab)!.name}</h1>
        {intro && <p className="intro">{intro}</p>}
        {saveError && <Notice title="Your settings could not be saved">{saveError}</Notice>}
        {p.notices?.()}
        {draw(p.cards)}
        {rare && (
          <Fold name={p.more} open={open} set={setOpen}>
            {draw(p.rare!)}
          </Fold>
        )}
      </motion.article>
    </Page>
  );
}

export interface Found {
  tab: Tab;
  page: string;
  id: string;
  title: string;
}
/** The settings that fit to what somebody types, the best first. */
export function findSettings(query: string, w: World): Found[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const all = (text: string) => words.every((word) => text.toLowerCase().split(/[\s–-]+/).some((x) => x.startsWith(word)));
  const rows = TABS.flatMap(({ id: tab, name: page }) => [...PAGES[tab].cards, ...(PAGES[tab].rare ?? [])].flatMap((c) => Object.entries(c.rows).map(([id, row]) => ({ tab, page, id, row, title: row.title ?? of(row.name ?? "", w), above: c.title ? of(c.title, w) : "" }))));
  return rows
    .filter((x) => x.title && shown(x.row, w))
    .map((x) => {
      const rest = [x.title, x.row.words, x.above, plain(x.row.hint && of(x.row.hint, w)), x.page].join(" ");
      return { ...x, score: all(x.title) ? 3 : all(rest) ? 2 : all((x.row.options ?? []).join(" ")) ? 1 : 0 };
    })
    .filter((x) => x.score)
    .sort((a, b) => b.score - a.score)
    .map(({ tab, page, id, title }) => ({ tab, page, id, title }));
}
