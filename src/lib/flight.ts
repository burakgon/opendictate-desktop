// A meeting is opened, and its moon flies from the list to where its title stands. Going back, it flies home.

import { calm } from "./tick";

interface From {
  id: string;
  /** Where the moon and the name were. */
  moon: DOMRect;
  name: DOMRect | null;
  /** Going back, the picture of the large one. It is sharp at any size on the way. */
  look: HTMLElement | null;
  at: number;
}
let from: From | null = null;
/** After so long, in ms, nobody remembers where it was. */
const LATE = 700;
const LASTS = 480;
/** When the last one set off. */
let began = 0;

/** The same moon once more, as it looks now. */
function twin(moon: HTMLElement): HTMLElement {
  const other = moon.cloneNode(true) as HTMLElement;
  const [is, was] = [other.querySelector("canvas"), moon.querySelector("canvas")];
  if (is && was?.width) is.getContext("2d")?.drawImage(was, 0, 0);
  return other;
}
/** Where it will be once what is around it has come to rest. */
function rests(el: HTMLElement): DOMRect {
  const r = el.getBoundingClientRect();
  let [x, y] = [0, 0];
  for (let p = el.parentElement; p && !p.classList.contains("scroll"); p = p.parentElement) {
    const t = getComputedStyle(p).transform;
    if (t === "none") continue;
    const m = new DOMMatrix(t);
    [x, y] = [x + m.m41, y + m.m42];
  }
  return new DOMRect(r.left - x, r.top - y, r.width, r.height);
}
const seen = (r: DOMRect) => r.width > 0 && r.bottom > 50 && r.top < window.innerHeight - 20;

/** The page of this meeting comes, or goes. `moon` and `name` are what is seen of it now. */
export function leaves(id: string, moon: HTMLElement | null | undefined, name: HTMLElement | null | undefined, back = false) {
  if (back && performance.now() - began < 40) return;
  from = null;
  if (!moon || calm()) return;
  const at = moon.getBoundingClientRect();
  if (!seen(at)) return;
  from = { id, moon: at, name: name?.getBoundingClientRect() ?? null, look: back ? twin(moon) : null, at: performance.now() };
}
export const comes = (id: string) => !!from && from.id === id && performance.now() - from.at < LATE;

/** They are here now, and come from where they were. Before anything is drawn. */
export function lands(id: string, moon: HTMLElement | null | undefined, name: HTMLElement | null | undefined) {
  if (!comes(id) || !moon) return;
  const { moon: was, name: named, look } = from!;
  from = null;
  began = performance.now();
  const is = rests(moon);
  if (!seen(is)) return;
  const high = Math.max(was.width, is.width);
  // It goes to the side at another pace than up, and so in a bow.
  const over = document.createElement("div");
  const flies = look ?? twin(moon);
  Object.assign(over.style, { position: "fixed", zIndex: "15", left: "0", top: "0", pointerEvents: "none" });
  Object.assign(flies.style, { transformOrigin: "0 0", margin: "0", backgroundColor: "var(--pane)", width: `${high}px`, height: `${high}px` });
  over.append(flies);
  over.setAttribute("aria-hidden", "true");
  (moon.closest(".pane") ?? document.body).append(over);
  moon.style.opacity = "0";
  const base = over.getBoundingClientRect();
  const time = { duration: LASTS, fill: "both" } as const;
  over.animate([{ transform: `translateX(${was.left - base.left}px)` }, { transform: `translateX(${is.left - base.left}px)` }], { ...time, easing: "cubic-bezier(0.5, 0, 0.1, 1)" });
  const goes = flies.animate([{ transform: `translateY(${was.top - base.top}px) scale(${was.width / high})` }, { transform: `translateY(${is.top - base.top}px) scale(${is.width / high})` }], { ...time, easing: "cubic-bezier(0.2, 0.9, 0.15, 1)" });
  const ends = () => {
    moon.style.opacity = "";
    const gone = over.animate([{ opacity: 1 }, { opacity: 0 }], { duration: look ? 110 : 1, fill: "both" });
    gone.onfinish = gone.oncancel = () => over.remove();
  };
  goes.onfinish = goes.oncancel = ends;
  // What the meeting is about comes after its title.
  if (!look)
    for (const el of [name?.nextElementSibling, ...(moon.closest(".title")?.parentElement?.children ?? [])].filter((x) => x && !x.contains(moon)) as HTMLElement[])
      el.animate([{ opacity: 0, transform: "translateY(14px)" }, { opacity: 1, transform: "none" }], { duration: 420, delay: 110, fill: "backwards", easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" });
  if (!name || !named) return;
  const to = name.getBoundingClientRect();
  if (!to.height) return;
  name.animate([{ transformOrigin: "0 0", transform: `translate(${named.left - to.left}px, ${named.top - to.top}px) scale(${named.height / to.height})` }, { transformOrigin: "0 0", transform: "none" }], { duration: LASTS, easing: "cubic-bezier(0.2, 0.9, 0.15, 1)" });
}
