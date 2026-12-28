// A meeting in a list: whose it was, what came of it, and what is still to be done.

import { memo, useLayoutEffect, useRef } from "react";
import type { Brief } from "../lib/api";
import { count, length, names, time } from "../lib/format";
import { comes, lands, leaves } from "../lib/flight";
import { useNow } from "../lib/live";
import { useNav } from "../lib/nav";
import { Cover } from "./Cover";
import { PickIt, takesIt, usePicked } from "./Picking";
import { Running } from "./Side";
import { about, titleOf } from "./Side";
import { cx } from "./ui";

/** `big`: where there are only meetings. Among other things it is one line, like the rest. */
export const Met = memo(function Met({ b, big }: { b: Brief; big?: boolean }) {
  const { go } = useNav();
  const row = useRef<HTMLButtonElement>(null);
  const is = usePicked(b.id);
  const parts = () => [row.current?.querySelector<HTMLElement>(".moon"), big ? row.current?.querySelector("b") : null] as const;
  // Its page was left, and it comes back. The list is where it was only after this.
  useLayoutEffect(() => void (comes(b.id) && queueMicrotask(() => lands(b.id, ...parts()))), []);
  const now = useNow((n) => n?.id === b.id);
  const others = b.people.map((p) => (p === "Me" ? "you" : p)).sort((x, y) => Number(x === "you") - Number(y === "you"));
  const ready = b.state === "ready";
  const who = names(others).replace(/^you/, "You");
  const does = ready ? null : now ? <Running /> : <small>{about(b)}</small>;
  const todo = ready && b.open > 0 && <em className="to-do">{count(b.open, "to-do")}</em>;
  return (
    <li>
      <div className={cx("took", is && "is-picked")}>
        <button ref={row} type="button" className={cx("take met", big && "big")} onClick={(e) => takesIt(e, b.id) || (leaves(b.id, row.current?.querySelector<HTMLElement>(".moon"), row.current?.querySelector("b")), go({ page: "meeting", id: b.id }))}>
          <Cover b={b} size={big ? 40 : 24} part={b.part} />
          {big ? (
            <span>
              <b>{titleOf(b)}</b>
              {does ?? <span className="one-line">{b.overview || who}</span>}
            </span>
          ) : (
            <span className="one-line">
              <b>{titleOf(b)}</b>
              {does ?? <small>{who}</small>}
            </span>
          )}
          {big ? (
            <span className="ends-at">
              <time>{time(b.started)}</time>
              <small>{ready ? [todo && count(b.open, "to-do"), length(b.secs)].filter(Boolean).join(" · ") : ""}</small>
            </span>
          ) : (
            <span className="ends-at">
              {todo}
              <time>{time(b.started)}</time>
            </span>
          )}
        </button>
        <PickIt k={b.id} name={titleOf(b)} />
      </div>
    </li>
  );
});
