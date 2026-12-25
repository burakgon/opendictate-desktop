import { useEffect, useRef, useState } from "react";
import { Back, Down } from "../components/icons";
import { Page } from "../components/Page";
import { Notice } from "../components/ui";
import { useNav, type Tab } from "../lib/nav";
import { isMac } from "../lib/platform";
import { useStore } from "../lib/store";
import { Commands } from "./settings/Commands";
import { Dictation } from "./settings/Dictation";
import { General } from "./settings/General";
import { Meetings } from "./settings/Meetings";
import { Microphone } from "./settings/Microphone";
import { Models } from "./settings/Models";
import { Below, Line, of, plain, shown, useWorld, type PageOf, type Row } from "./settings/parts";
import { Shortcuts } from "./settings/Shortcuts";

/** `null`: a gap in the list. */
const PAGES: (PageOf | null)[] = [Shortcuts, Microphone, null, Dictation, Commands, Meetings, null, Models, General];
const pages = PAGES.filter((p): p is PageOf => !!p);
const rowsOf = (p: PageOf): [string, Row][] => [...p.cards.flatMap((c) => Object.entries(c.rows)), ...Object.entries(p.rare ?? {})];

/** The pages on which what is rarely needed is unfolded. */
const unfolded = new Set<Tab>();

export function SettingsPage({ tab, find }: { tab: Tab; find?: string }) {
  const w = useWorld();
  const { route } = useNav();
  const { saveError } = useStore();
  const p = pages.find((x) => x.tab === tab) ?? pages[0];
  const [open, setOpen] = useState(unfolded.has(tab));
  // The setting the user looked for stands out for a moment.
  const [here, setHere] = useState<string | null>(null);
  useEffect(() => {
    if (!find) return;
    if (p.rare?.[find]) setOpen(true);
    setHere(find);
    const wait = window.setTimeout(() => setHere(null), 1600);
    return () => window.clearTimeout(wait);
  }, [route]);
  const first = useRef(true);
  useEffect(() => {
    if (!first.current) unfolded[open ? "add" : "delete"](tab);
    first.current = false;
  }, [open]);

  const lines = (rows: Record<string, Row>) =>
    Object.entries(rows)
      .filter(([, row]) => shown(row, w))
      .map(([id, row]) => <Line key={id} id={id} row={row} here={here === id} />);
  const rare = Object.values(p.rare ?? {}).filter((row) => shown(row, w));
  return (
    <Page view="settings" name={find ? undefined : `settings/${tab}`} top={<b className="small">{p.name}</b>}>
      <article className="doc narrow settings">
        <header>
          <h1>{p.name}</h1>
        </header>
        {saveError && <Notice title="Your settings could not be saved">{saveError}</Notice>}
        {p.lead && <p className="lead">{p.lead}</p>}
        {p.picture?.()}
        {p.notices?.()}
        {p.cards.map((c, i) => {
          const list = lines(c.rows);
          const title = c.title && of(c.title, w);
          const hint = c.hint && of(c.hint, w);
          return (
            list.length > 0 && (
              <section key={i}>
                {title && <h2>{title}</h2>}
                {hint && <p className="lead-in">{hint}</p>}
                <div className="card">{list}</div>
              </section>
            )
          );
        })}
        {rare.length > 0 && (
          <section className="rare">
            <button type="button" className="opener" aria-expanded={open} onClick={() => setOpen(!open)}>
              <div>
                <b>Rarely needed</b>
                <p>
                  {rare
                    .map((row) => of(row.name ?? "", w))
                    .map((name, i) => (i ? name.replace(/^./, (c) => c.toLowerCase()) : name))
                    .join(", ")}
                </p>
              </div>
              <Down />
            </button>
            <Below open={open}>
              <div className="card">{lines(p.rare!)}</div>
            </Below>
          </section>
        )}
      </article>
    </Page>
  );
}

/** In the sidebar: the pages with what is set on them, or what a search has found. */
export function SettingsList({ query }: { query: string }) {
  const w = useWorld();
  const { route, go, leave } = useNav();
  const back = (
    <button type="button" className="row plain" onClick={leave}>
      <Back />
      <b>Back</b>
      {isMac && <kbd>esc</kbd>}
    </button>
  );
  if (!query.trim())
    return (
      <>
        {back}
        {PAGES.map((p, i) =>
          p ? (
            <button key={p.tab} type="button" className="row" aria-current={route.page === "settings" && route.tab === p.tab} onClick={() => go({ page: "settings", tab: p.tab })}>
              <b>{p.name}</b>
              <span className="sub">{p.state(w)}</span>
            </button>
          ) : (
            <hr key={i} />
          ),
        )}
      </>
    );

  const words = query.trim().toLowerCase().split(/\s+/);
  const all = (text: string) => words.every((word) => text.toLowerCase().includes(word));
  const found = pages
    .flatMap((p) => rowsOf(p).filter(([, row]) => shown(row, w)).map(([id, row]) => ({ p, id, row, title: row.title ?? of(row.name ?? "", w) })))
    .map((x) => {
      const rest = [x.title, x.row.words, plain(x.row.hint && of(x.row.hint, w)), x.p.name].join(" ");
      return { ...x, score: all(x.title) ? 3 : all(rest) ? 2 : all((x.row.options ?? []).join(" ")) ? 1 : 0 };
    })
    .filter((x) => x.score)
    .sort((a, b) => b.score - a.score)
    .slice(0, 9);
  return (
    <>
      {back}
      {found.map(({ p, id, title }) => (
        <button key={id} type="button" className="row" data-hit onClick={() => go({ page: "settings", tab: p.tab, find: id })}>
          <b>{title}</b>
          <span className="sub">{p.name}</span>
        </button>
      ))}
      {!found.length && <p className="none">There is no setting for “{query.trim()}”.</p>}
    </>
  );
}
