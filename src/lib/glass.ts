// What one takes hold of is glass (src/styles/glass.css). Two things of it can't be said in a style sheet: that it bends what
// lies behind it, and that the pointer is a light which shines on the edges near it.

import { isLinux } from "./platform";
import { calm } from "./tick";

// Bending ------------------------------------------------------------------------------------------------------------

/** Only this web view can move the points behind an element, by a map that says how far. WebKit says it could, and draws
 *  nothing. On a Mac the app has the glass of the system for that, and on Linux glass costs too much. */
const bends = /\bChrome\/\d/.test(navigator.userAgent) && !isLinux;

/** How wide the edge is that bends, and by how much, in pixels. */
const KINDS = { control: [12, 15], drop: [11, 13], panel: [20, 26] } as const;
type Kind = keyof typeof KINDS;

/** Red is how far to the side, green how far up or down. In the middle it is flat, and towards the edge it gets steeper,
 *  as a drop does. */
function map(w: number, h: number, r: number, rim: number): string {
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const c = canvas.getContext("2d")!;
  const all = c.createImageData(w, h);
  const [hw, hh] = [w / 2, h / 2];
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const [px, py] = [x + 0.5 - hw, y + 0.5 - hh];
      const [qx, qy] = [Math.abs(px) - hw + r, Math.abs(py) - hh + r];
      const round = Math.hypot(Math.max(qx, 0), Math.max(qy, 0));
      const inside = -(Math.min(Math.max(qx, qy), 0) + round - r);
      const near = Math.min(1, Math.max(0, 1 - inside / rim));
      const much = 1 - Math.sqrt(1 - near * near);
      // Away from the edge that is nearest.
      const [nx, ny] = qx > 0 && qy > 0 ? [qx / (round || 1), qy / (round || 1)] : qx > qy ? [1, 0] : [0, 1];
      const at = (y * w + x) * 4;
      all.data[at] = 127.5 - Math.sign(px) * nx * much * 127.5;
      all.data[at + 1] = 127.5 - Math.sign(py) * ny * much * 127.5;
      all.data[at + 2] = 0;
      all.data[at + 3] = 255;
    }
  c.putImageData(all, 0, 0);
  return canvas.toDataURL();
}

const NS = "http://www.w3.org/2000/svg";
const part = (name: string, is: Record<string, string | number>) => {
  const el = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(is)) el.setAttribute(k, String(v));
  return el;
};
let shelf: SVGSVGElement | null = null;
const made = new Map<string, string>();
/** One for each size. Most are there twice or more often. */
function lens(w: number, h: number, r: number, kind: Kind): string {
  const id = `lens-${kind}-${w}-${h}-${r}`;
  const has = made.get(id);
  if (has) return has;
  if (!shelf) {
    shelf = part("svg", { width: 0, height: 0, "aria-hidden": "true", style: "position:absolute" }) as SVGSVGElement;
    document.body.append(shelf);
  }
  // Those of a size that isn't needed any more.
  if (made.size > 48) {
    shelf.firstChild?.remove();
    made.delete(made.keys().next().value!);
  }
  const [wide, far] = KINDS[kind];
  const rim = Math.min(wide, w / 2, h / 2);
  const f = part("filter", { id, x: 0, y: 0, width: w, height: h, filterUnits: "userSpaceOnUse", primitiveUnits: "userSpaceOnUse", "color-interpolation-filters": "sRGB" });
  f.append(part("feImage", { href: map(w, h, Math.min(r, w / 2, h / 2), rim), x: 0, y: 0, width: w, height: h, preserveAspectRatio: "none", result: "how" }), part("feDisplacementMap", { in: "SourceGraphic", in2: "how", scale: far * 2, xChannelSelector: "R", yChannelSelector: "G" }));
  shelf.append(f);
  made.set(id, `url(#${id})`);
  return made.get(id)!;
}

/** Gives everything with `data-lens` the one for its size, as soon as it is there, and another one when it changes. */
function grind() {
  const waits = new Map<Element, number>();
  const fit = (el: HTMLElement) => {
    waits.delete(el);
    const [w, h] = [Math.round(el.offsetWidth), Math.round(el.offsetHeight)];
    // What fills half a window is a sheet, not a lens.
    if (w < 8 || h < 8 || w * h > 260000) return void el.style.removeProperty("--lens");
    el.style.setProperty("--lens", lens(w, h, Math.round(parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0), (el.dataset.lens || "control") as Kind));
  };
  const sizes = new ResizeObserver((all) => {
    for (const { target } of all) {
      window.clearTimeout(waits.get(target));
      // While it grows it only blurs.
      waits.set(target, window.setTimeout(fit, (target as HTMLElement).style.getPropertyValue("--lens") ? 90 : 0, target as HTMLElement));
    }
  });
  const look = (at: Element) => {
    if (at.matches("[data-lens]")) sizes.observe(at);
    at.querySelectorAll("[data-lens]").forEach((x) => sizes.observe(x));
  };
  look(document.body);
  new MutationObserver((all) => {
    for (const m of all) for (const n of m.addedNodes) if (n instanceof Element) look(n);
  }).observe(document.body, { childList: true, subtree: true });
}

// Light ----------------------------------------------------------------------------------------------------------------

/** What it shines on, and from how far away. */
const GLASS = ".press, .push, .pick, .share, .tabs, .pill, .find, .finds, .player, .play, .round, .chip, .who-is, .to-record, .byline";
const FAR = 92;

function shine() {
  let at: { x: number; y: number; on: Element } | null = null;
  let frame = 0;
  let lit = new Set<HTMLElement>();
  const draw = () => {
    frame = 0;
    const next = new Set<HTMLElement>();
    if (at) {
      const { x, y, on } = at;
      // On Linux only what it is on: every other one would have to be painted again.
      const all = isLinux ? [on.closest<HTMLElement>(GLASS)] : (on.closest(".sheet, .how, dialog, .box, .sets-win, .win")?.querySelectorAll<HTMLElement>(GLASS) ?? []);
      for (const el of all) {
        if (!el) continue;
        const r = el.getBoundingClientRect();
        const far = Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom));
        if (far > FAR || !r.width) continue;
        next.add(el);
        el.style.setProperty("--lx", `${(x - r.left).toFixed(1)}px`);
        el.style.setProperty("--ly", `${(y - r.top).toFixed(1)}px`);
        el.style.setProperty("--near", ((1 - far / FAR) ** 1.6).toFixed(3));
      }
    }
    for (const el of lit) if (!next.has(el)) el.style.setProperty("--near", "0");
    lit = next;
  };
  const soon = () => void (frame ||= requestAnimationFrame(draw));
  window.addEventListener("pointermove", (e) => {
    if (e.pointerType !== "mouse" || !(e.target instanceof Element)) return;
    at = { x: e.clientX, y: e.clientY, on: e.target };
    soon();
  }, { passive: true });
  document.documentElement.addEventListener("pointerleave", () => ((at = null), soon()));
}

// What moves, turns into glass -------------------------------------------------------------------------------------------------

/** The knob of a switch lifts while it goes to the other side. */
const LIFTED = "inset 0 0.5px 0 rgb(255 255 255 / 0.95), inset 0 -0.5px 0 rgb(255 255 255 / 0.7), inset 0 0 0 0.5px rgb(255 255 255 / 0.4), inset 0 2px 4px -1px rgb(255 255 255 / 0.4), 0 3px 9px rgb(0 0 0 / 0.34)";
function lifts() {
  document.addEventListener("click", (e) => {
    const knob = (e.target as Element).closest?.('[role="switch"]')?.querySelector(".switch i");
    if (!knob || calm()) return;
    knob.animate(
      [
        { scale: "1", easing: "cubic-bezier(0.2, 0.9, 0.3, 1)" },
        { scale: "1.34 1.5", background: "rgb(255 255 255 / 0.32)", boxShadow: LIFTED, offset: 0.26, easing: "linear" },
        { scale: "1.3 1.44", background: "rgb(255 255 255 / 0.32)", boxShadow: LIFTED, offset: 0.52, easing: "cubic-bezier(0.4, 0, 0.3, 1)" },
        { scale: "1" },
      ],
      { duration: 460 },
    );
  });
}

export function glaze() {
  lifts();
  if (bends) {
    document.documentElement.dataset.bends = "";
    grind();
  }
  if (!calm()) shine();
}
