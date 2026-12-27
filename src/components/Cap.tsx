import { capsOf } from "../lib/keys";
import { cx } from "./ui";

/** The key as it lies on the desk, or the keys that are pressed together. `on`: it listens to words,
 *  or to a command. */
export function Cap({ accel, os, on, down, onClick, label }: { accel: string; os?: string; on?: boolean | "command"; down?: boolean; onClick?: () => void; label?: string }) {
  const keys = capsOf(accel, os);
  const own = keys.map((k, i) => (
    <span key={i} className={cx("cap", on && "on", on === "command" && "command", down && "down", k.sign.length > 2 && "wide")}>
      <small>{k.side}</small>
      <b>{k.sign}</b>
    </span>
  ));
  const className = cx("on-desk", keys.length > 1 && "many");
  return onClick ? (
    <button type="button" className={className} aria-label={label} onClick={onClick}>
      {own}
    </button>
  ) : (
    <span className={className} aria-hidden="true">
      {own}
    </span>
  );
}
