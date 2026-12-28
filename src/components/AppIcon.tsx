// The app somebody dictated into, with the name and the picture the system has of it. It is asked once for each of them.

import { useEffect, useState } from "react";
import { api, type AppAbout } from "../lib/api";
import { Logo } from "./icons";
import { cx } from "./ui";

const known = new Map<string, AppAbout>();
const waits = new Map<string, Set<(a: AppAbout) => void>>();
let soon = 0;
/** What is asked for at the same time is asked for together. */
function ask(id: string, tell: (a: AppAbout) => void) {
  const all = waits.get(id);
  if (all) all.add(tell);
  else waits.set(id, new Set([tell]));
  soon ||= window.setTimeout(() => {
    soon = 0;
    const ids = [...waits.keys()].filter((x) => !asked.has(x));
    ids.forEach((x) => asked.add(x));
    if (!ids.length) return;
    api.appAbout(ids).then(
      (apps) =>
        apps.forEach((a) => {
          known.set(a.id, a);
          waits.get(a.id)?.forEach((f) => f(a));
          waits.delete(a.id);
        }),
      // The next one who wants to know asks again.
      () => ids.forEach((x) => asked.delete(x)),
    );
  }, 12);
}
const asked = new Set<string>();

/** What an identifier tells by itself, until more is known: "com.apple.mail" is "Mail". */
const guess = (id: string) => {
  const last = id.replace(/\.(exe|desktop|app)$/i, "").split(/[.\\/]/).pop() || id;
  return last[0].toUpperCase() + last.slice(1);
};

export function useApp(id: string | null): AppAbout | null {
  const [, turn] = useState(0);
  useEffect(() => {
    if (!id || known.has(id)) return;
    const tell = () => turn((n) => n + 1);
    ask(id, tell);
    return () => void waits.get(id)?.delete(tell);
  }, [id]);
  return id ? (known.get(id) ?? { id, name: guess(id), icon: null, kind: "other" }) : null;
}

/** `id`: the app, as the history has it. */
export function AppIcon({ id, size = 24 }: { id: string | null; size?: number }) {
  const app = useApp(id);
  const own = app?.name === "OpenDictate";
  return (
    <span className={cx("app-icon", own && "own", !!app?.icon && !own && "drawn")} style={{ width: size, height: size }} title={app?.name}>
      {own ? <Logo size={size * 0.58} /> : app?.icon ? <img src={app.icon} width={size} height={size} alt="" draggable={false} /> : (app?.name[0] ?? "")}
    </span>
  );
}
