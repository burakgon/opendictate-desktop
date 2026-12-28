import { useEffect, useState } from "react";
import { codeToToken, splitAccelerator } from "./keys";

/** Whether the keys are held down, as long as this window sees them. */
export function usePressed(accel: string): boolean {
  const [down, setDown] = useState(false);
  useEffect(() => {
    const held = new Set<string>();
    const wanted = splitAccelerator(accel);
    const look = () => setDown(wanted.length > 0 && wanted.every((w) => [...held].some((h) => h === w || h.replace(/^(Left|Right)/, "") === w)));
    const key = (is: boolean) => (e: KeyboardEvent) => {
      const token = codeToToken(e.code);
      if (!token) return;
      if (is) held.add(token);
      else held.delete(token);
      look();
    };
    const [on, off] = [key(true), key(false)];
    const none = () => (held.clear(), look());
    window.addEventListener("keydown", on, true);
    window.addEventListener("keyup", off, true);
    window.addEventListener("blur", none);
    return () => {
      window.removeEventListener("keydown", on, true);
      window.removeEventListener("keyup", off, true);
      window.removeEventListener("blur", none);
    };
  }, [accel]);
  return down;
}
