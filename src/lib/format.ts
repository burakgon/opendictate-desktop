// Dates, lengths and lists, the way one would say them.

import { twelve } from "./platform";

const DAY = 24 * 3600 * 1000;

/** Writes dates in one way. Making it takes long, so each is made once and not for every row of a list. */
const as = (o: Intl.DateTimeFormatOptions, locale = "en-GB") => new Intl.DateTimeFormat(locale, o);
const WEEKDAY = as({ weekday: "long" });
const THIS_YEAR = as({ weekday: "short", day: "numeric", month: "short" });
const OTHER_YEAR = as({ day: "numeric", month: "short", year: "numeric" });
const LONG = as({ weekday: "short", day: "numeric", month: "long" });
const LONG_YEAR = as({ day: "numeric", month: "long", year: "numeric" });
const SOME_DAY = as({ day: "numeric", month: "long" });
const TIME = as({ hour: "numeric", minute: "2-digit" }, twelve ? "en-US" : "en-GB");

function midnight(ms: number): number {
  return new Date(ms).setHours(0, 0, 0, 0);
}

/** "Today", "Yesterday", "Monday", "Mon 14 December", "14 December 2025". */
export function day(ms: number, now = Date.now()): string {
  const ago = Math.round((midnight(now) - midnight(ms)) / DAY);
  const d = new Date(ms);
  if (ago === 0) return "Today";
  if (ago === 1) return "Yesterday";
  if (ago > 1 && ago < 7) return WEEKDAY.format(d);
  return d.getFullYear() === new Date(now).getFullYear() ? THIS_YEAR.format(d).replace(",", "") : OTHER_YEAR.format(d);
}

/** When something has to be done. The day somebody named moves closer: "today", "Friday". What is further away stays as it
 *  was said, unless that was a long sentence. */
export function until(date: string | null, said: string | null, now = Date.now()): string {
  if (!date) return said ?? "";
  const d = new Date(`${date}T12:00`);
  const days = Math.round((midnight(d.getTime()) - midnight(now)) / DAY);
  if (days === 0) return "today";
  if (Math.abs(days) === 1) return days > 0 ? "tomorrow" : "yesterday";
  if (days > 1 && days < 7) return WEEKDAY.format(d);
  return days > 0 && said && said.length < 17 ? said : (Math.abs(days) < 300 ? SOME_DAY : OTHER_YEAR).format(d);
}

/** For a page about that day: "Mon 14 December", "14 December 2025". */
export function longDay(ms: number, now = Date.now()): string {
  const same = new Date(ms).getFullYear() === new Date(now).getFullYear();
  return (same ? LONG : LONG_YEAR).format(new Date(ms)).replace(",", "");
}

/** The time of day: "10:09 PM" or "22:09", as the computer has it. */
export function time(ms: number): string {
  return TIME.format(new Date(ms));
}

/** A place in a recording: "4:07", "1:12:30". */
export function clock(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const pad = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  return h ? `${h}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}` : `${Math.floor(s / 60)}:${pad(s % 60)}`;
}

/** How long something took: "40 s", "46 min", "1 h 20 min". */
export function length(secs: number): string {
  if (secs < 59.5) return `${Math.round(secs)} s`;
  const m = Math.round(secs / 60);
  if (m < 60) return `${m} min`;
  return m % 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m / 60} h`;
}

/** "Ada, Ben and Cem". */
export function names(list: string[], most = 5): string {
  if (list.length > most) return `${list.slice(0, most - 1).join(", ")} and ${list.length - most + 1} others`;
  return list.length < 2 ? (list[0] ?? "") : `${list.slice(0, -1).join(", ")} and ${list[list.length - 1]}`;
}

/** "1 word", "12,480 words". */
export function count(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;
}

/** The name of a model without what is before it: "anthropic/claude-sonnet-5.6" → "claude-sonnet-5.6". */
export function shortModel(id: string): string {
  return id.split("/").pop() || id;
}
