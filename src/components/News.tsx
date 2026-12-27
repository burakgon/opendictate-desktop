// In the sidebar: a newer version is here, or this one is.

import { AnimatePresence, motion } from "motion/react";
import { useMemo, type ReactNode } from "react";
import { api, type Update } from "../lib/api";
import { useNow, useUpdate } from "../lib/live";
import { quick } from "../lib/move";
import { useNav } from "../lib/nav";
import { useStore } from "../lib/store";
import { goOn, percent } from "../pages/settings/About";
import { Close } from "./icons";
import { full, Moon, upTo, writes, type Goal } from "./Moon";
import { Swap } from "./parts";
import { Button, IconButton } from "./ui";

interface Card {
  id: string;
  title: string;
  text: string;
  goal: Goal;
  live?: boolean;
  does?: ReactNode;
}

export function News() {
  const u = useUpdate();
  const recording = useNow((n) => !!n);
  const { system, settings } = useStore();
  const { go } = useNav();
  const more = () => go({ page: "settings", tab: "about" });

  const button = (says: string) => !recording && <Button onClick={(e) => (e.stopPropagation(), goOn())}>{says}</Button>;
  const cardOf = (u: Update): Card | null => {
    if (u.step === "installing") return { id: "next", title: "Restarting…", text: `Version ${u.version}`, goal: writes(), live: true };
    // What comes by itself comes without a word.
    if (u.step === "fetching") return u.asked ? { id: "next", title: "Downloading update", text: percent(u), goal: upTo(u.share) } : null;
    if (u.step === "ready") return { id: "next", title: u.trouble ? "Update failed" : "Update ready", text: `Version ${u.version}`, goal: full(), does: button(u.trouble ? "Try again" : "Restart") };
    if (u.step === "found") {
      if (u.way !== "itself") return { id: "next", title: `${u.version} is out`, text: u.way === "moved" ? "How to get it" : "See what’s new", goal: full() };
      if (u.quiet && settings.general.check_updates) return null;
      return { id: "next", title: u.trouble ? "Update failed" : `${u.version} is out`, text: u.trouble ? `Version ${u.version}` : "See what’s new", goal: full(), does: button(u.trouble ? "Try again" : "Update") };
    }
    if (u.news && system)
      return {
        id: "new",
        title: `Updated to ${system.version}`,
        text: "See what’s new",
        goal: full(),
        does: (
          <IconButton label="Close" onClick={(e) => (e.stopPropagation(), void api.updateSeen())}>
            <Close size={14} />
          </IconButton>
        ),
      };
    return null;
  };
  const card = u && cardOf(u);
  const goal = useMemo(() => card?.goal ?? full(), [u?.step, u?.share]);
  return (
    <AnimatePresence initial={false} mode="popLayout">
      {card && (
        <motion.div key={card.id} className="news" role="status" initial={{ opacity: 0, y: 14, scale: 0.98 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, scale: 0.98, transition: { duration: 0.12 } }} transition={quick}>
          <button type="button" className="about-it" onClick={more}>
            <Moon size={24} rows={7} goal={goal} of={goal} live={card.live} opens stiff={120} />
            <span className="two">
              <b>{card.title}</b>
              <small>
                <Swap text={card.text} />
              </small>
            </span>
          </button>
          {card.does}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
