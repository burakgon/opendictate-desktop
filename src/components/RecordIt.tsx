// The button that records a meeting, where that is what one is there for. It is the only one in a colour. What is recorded goes on
// in the same glass: it becomes the bar at the foot of the page (`arrives`).

import { useRef } from "react";
import { computer, keys } from "../lib/platform";
import { calm } from "../lib/tick";
import { useRecording } from "./Recorder";
import { Tells } from "./parts";
import { cx } from "./ui";

let left: { at: DOMRect; when: number } | null = null;
/** It was pressed here. */
export const leaves = (from: HTMLElement) => void (left = { at: from.getBoundingClientRect(), when: performance.now() });

/** `small`: in the bar of the page. `cap`: like a key, among keys. */
export function RecordIt({ small, cap, children = "Record" }: { small?: boolean; cap?: boolean; children?: string }) {
  const { record, busy } = useRecording();
  const el = useRef<HTMLButtonElement>(null);
  return (
    <Tells text={`Your microphone, and what this ${computer} plays`} keys={keys("R")} at={small ? "end" : undefined}>
      <button
        ref={el}
        type="button"
        className={cx("to-record", small && "small", cap && "as-key")}
        data-lens=""
        disabled={busy}
        aria-label={cap ? "Record a meeting" : undefined}
        onClick={() => {
          leaves(el.current!);
          void record();
        }}
      >
        <i className="dot" />
        {!cap && <span>{children}</span>}
      </button>
    </Tells>
  );
}

/** For the bar that shows what is recorded: it comes from the button, if somebody has just pressed one. It goes there as a
 *  drop, and opens where there is room for it. */
export function arrives(bar: HTMLElement | null) {
  const from = left;
  left = null;
  const room = bar?.offsetParent;
  if (!bar || !room || !from || performance.now() - from.when > 1200 || calm()) return;
  const [to, all] = [bar.getBoundingClientRect(), room.getBoundingClientRect()];
  if (!to.width) return;
  const drop = document.createElement("i");
  drop.className = "becomes";
  bar.before(drop);
  const px = (n: number) => `${n.toFixed(1)}px`;
  const [w, h] = [from.at.width, from.at.height];
  const [x, y] = [to.left + to.width / 2 - all.left, to.top + to.height / 2 - all.top];
  const LONG = 720;
  const goes = (frames: Keyframe[], more: KeyframeAnimationOptions) => drop.animate(frames, { duration: LONG, fill: "both", ...more });
  // Down and to the side are two movements, so that it doesn't go in a straight line.
  goes([{ left: px(from.at.left + w / 2 - all.left) }, { left: px(x) }], { duration: LONG * 0.56, easing: "cubic-bezier(0.55, 0, 0.35, 1)" });
  goes([{ top: px(from.at.top + h / 2 - all.top) }, { top: px(y) }], { duration: LONG * 0.56, easing: "cubic-bezier(0.4, 0, 0.12, 1)" });
  goes(
    [
      { width: px(w), height: px(h), easing: "ease-in" },
      { width: px(h * 1.5), height: px(h), offset: 0.3, easing: "ease-in-out" },
      { width: px(h * 1.7), height: px(h), offset: 0.46, easing: "cubic-bezier(0.2, 1.05, 0.35, 1)" },
      { width: px(to.width), height: px(to.height) },
    ],
    {},
  );
  goes([{ opacity: 1 }, { opacity: 1, offset: 0.62 }, { opacity: 0 }], {}).onfinish = () => drop.remove();
  bar.animate([{ opacity: 0 }, { opacity: 0, offset: 0.6 }, { opacity: 1 }], { duration: LONG });
}
