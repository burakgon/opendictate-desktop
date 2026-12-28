// Everybody has a colour of their own, and keeps it: on their picture, at their name, in the sound, in every meeting.
// They are colours of warm light. Red is not among them, because red means that something is being
// recorded. A voice that has no name yet has no colour either.

import { light } from "./theme";

/** On the night, and as lines and bars on a light ground. As text they are in the styles, for both. */
const HUES = {
  you: ["#f2f2f2", "#5a5a5a"],
  someone: ["#a8a8a8", "#8c8c8c"],
  coral: ["#fe9b8d", "#d65f50"],
  gold: ["#ffd16a", "#b98a08"],
  pink: ["#f78bb8", "#d2508c"],
  orchid: ["#d393e8", "#a25bc0"],
  sand: ["#d8b592", "#a07a50"],
  wine: ["#cb7d93", "#a34f69"],
  cream: ["#f1e4c3", "#8f8258"],
  mauve: ["#b49ac0", "#836a92"],
} as const;
export type Hue = keyof typeof HUES;
const RED = ["#ff5f5b", "#d2403b"] as const;
const BLUE = ["#7aabfc", "#3072df"] as const;
/** What is recorded, and what is on or is a command, as lines of light or of ink. */
export const red = () => RED[light.value ? 1 : 0];
export const blue = () => BLUE[light.value ? 1 : 0];

/** The first four are for everybody, the others for meetings with more people. */
const FIRST: Hue[] = ["coral", "pink", "gold", "orchid"];
const ALL: Hue[] = [...FIRST, "sand", "wine", "cream", "mauve"];

/** Somebody in a meeting. */
export interface Cast {
  /** "You", their name, or "Speaker 3". */
  name: string;
  hue: Hue;
  me: boolean;
  /** They have a name. */
  known: boolean;
}

const sum = (name: string) => [...name.toLowerCase()].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7);

const called = (name: string) => name.trim().toLowerCase();
/** The colours that were given out. */
const given = new Map<string, Hue>();
/** One that is free. Where to begin depends on the name. */
function pick(name: string, taken: Set<Hue | undefined>): Hue {
  const at = sum(name);
  const free = (list: Hue[], from: number) => list.map((_, i) => list[(from + i) % list.length]).find((h) => !taken.has(h));
  return free(FIRST, at % FIRST.length) ?? free(ALL, 4) ?? ALL[at % ALL.length];
}
/** Who was in which meeting, the oldest first. Those who meet get different colours, as far as there are enough. */
export function introduce(meetings: string[][]) {
  const groups = meetings.map((g) => g.filter((x) => x !== "Me" && !/^Speaker \d+$/.test(x)).map(called));
  for (const name of groups.flat()) {
    if (given.has(name)) continue;
    const near = groups.filter((g) => g.includes(name)).flat();
    given.set(name, pick(name, new Set(near.map((x) => given.get(x)))));
  }
}

/** Who is who, in the order they were heard. The same name gets the same colour everywhere, unless
 *  somebody else in the meeting has it already. */
export function castOf(people: { label: string; known: boolean; me: boolean }[]): Cast[] {
  const taken = new Set<Hue>();
  return people.map(({ label, known, me }) => {
    if (me) return { name: "You", hue: "you", me, known: true };
    if (!known) return { name: label, hue: "someone", me, known };
    const own = given.get(called(label));
    const hue = own && !taken.has(own) ? own : pick(called(label), taken);
    if (!own) given.set(called(label), hue);
    taken.add(hue);
    return { name: label, hue, me, known };
  });
}
/** The same for the list, which only knows what they are called. */
export const castOfNames = (people: string[]) => castOf(people.map((label) => ({ label, known: !/^Speaker \d+$/.test(label), me: label === "Me" })));

/** Somebody who was heard, and nobody can tell who it is. */
export const SOMEONE: Cast = { name: "Someone", hue: "someone", me: false, known: false };
export const YOU: Cast = { name: "You", hue: "you", me: true, known: true };

/** On pictures. */
export const colourOf = (hue: Hue): string => HUES[hue][0];
/** In the sound and on the moons. */
export const barOf = (hue: Hue): string => HUES[hue][light.value ? 1 : 0];
/** As text. */
export const inkOf = (hue: Hue): string => `var(--${hue})`;
