// The end of the first start: the key, and a letter to write into. What happens here happens in every other app.

import { useEffect, useRef, useState } from "react";
import { isOnIt, Keyboard } from "../../components/Keyboard";
import { usePressed } from "../../lib/pressed";
import { useStore } from "../../lib/store";
import { Stage, type Hands, type KeyIs } from "./Stage";

export function First({ waits }: { waits?: boolean }) {
  const { settings: s } = useStore();
  const [plays, setPlays] = useState<KeyIs>({ down: false });
  const pressed = usePressed(s.hotkeys.dictate);
  const hands = useRef<Hands | null>(null);
  const box = useRef<HTMLDivElement>(null);
  // As long as it waits nothing in it can be written.
  useEffect(() => void (waits || box.current?.querySelector<HTMLElement>(".paper")?.focus({ preventScroll: true })), [waits]);
  return (
    <div ref={box} className="deck open asks first" inert={waits}>
      <Stage way="dictate" still hands={hands} onKey={setPlays} />
      {isOnIt(s.hotkeys.dictate) && (
        <span className="its-key">
          <Keyboard lit={{ accel: s.hotkeys.dictate, down: pressed || plays.down, is: plays.is, calls: plays.calls && !waits }} unit={44} crop={{ width: 150, height: 62, x: 0.6, y: 0.5 }} onDown={() => hands.current?.press()} onUp={() => hands.current?.release()} />
        </span>
      )}
    </div>
  );
}
