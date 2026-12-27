// Where speech becomes text: this computer and the online services, side by side. The settings and
// the first start show the same pieces.

import { motion } from "motion/react";
import { useEffect, useId, useRef, useState, type CSSProperties, type KeyboardEvent as Press } from "react";
import { api, errorText, type Account, type ProviderConfig } from "../lib/api";
import { isEnter } from "../lib/keys";
import { quick } from "../lib/move";
import { computer } from "../lib/platform";
import { serviceOf, servicesFor } from "../lib/services";
import { useStore } from "../lib/store";
import { arrows } from "./controls";
import { Goes } from "./icons";
import { Logo } from "./logos";
import { full, Moon, none } from "./Moon";
import { cx, Link, Secret, Text } from "./ui";

export type Way = "here" | "online";

/** Two ways of the same weight. What is chosen is lit: here the moon, there the services, which
 *  come forward. */
export function Ways({ value, set, tall, download }: { value: Way; set: (v: Way) => void; tall?: boolean; /** It has to be downloaded first. */ download?: boolean }) {
  const id = useId();
  const on = value === "online";
  const ring = <motion.span layoutId={id} className="picked" transition={quick} />;
  return (
    <div className={cx("vs", tall && "tall")} role="radiogroup" aria-label="Where your speech becomes text" onKeyDown={arrows}>
      <button type="button" role="radio" aria-checked={!on} tabIndex={on ? -1 : 0} className={cx(!on && "on")} onClick={() => set("here")}>
        <span className="vs-top">
          <Moon tile size={34} goal={on ? none : full()} of={on} step={0.022} dark={0.24} />
        </span>
        <b>On this {computer}</b>
        <span>Free and private. Works offline{download ? ", after one download" : ""}.</span>
        {!on && ring}
      </button>
      <button type="button" role="radio" aria-checked={on} tabIndex={on ? 0 : -1} className={cx(on && "on")} onClick={() => set("online")}>
        <span className="vs-top marks">
          {servicesFor("speech")
            .filter((s) => s.id !== "custom")
            .map((s, n) => (
              <span key={s.id} style={{ "--n": n } as CSSProperties}>
                <Logo of={s.id} size={34} lit={on} />
              </span>
            ))}
        </span>
        <b>Online</b>
        <span>{tall ? `Quick on any ${computer}. Your voice is sent to a service you choose.` : `Quick on any ${computer}. Nothing to download.`}</span>
        {on && ring}
      </button>
    </div>
  );
}

// A key --------------------------------------------------------------------------------------------

export interface Typed {
  id: Account;
  key: string;
  address: string;
  type: (what: Partial<{ key: string; address: string }>) => void;
  /** It is being tried out, or it works. */
  is: "" | "asks" | "yes";
  problem: string | null;
  /** There is something to try out. */
  can: boolean;
  /** `anyway`: without trying it out. */
  send: (anyway?: boolean) => void;
}
/** Takes the key of a service and tries it out. `done` is told once it works. `anew`: it has one,
 *  and gets another one. */
export function useKey(id: Account, done: (own: ProviderConfig) => unknown, anew?: boolean): Typed {
  const { settings } = useStore();
  const saved = () => (id === "chatgpt" ? { api_key: "", base_url: "" } : settings.providers[id]);
  const begins = () => (anew && id !== "custom" ? "" : saved().api_key);
  const [key, setKey] = useState(begins);
  const [address, setAddress] = useState(saved().base_url);
  const [is, setIs] = useState<Typed["is"]>("");
  const [problem, setProblem] = useState<string | null>(null);
  // Which one is being tried out. Whoever changes anything meanwhile doesn't want that any more.
  const trial = useRef(0);
  const first = useRef(true);
  useEffect(() => {
    if (!first.current) {
      setKey(begins());
      setAddress(saved().base_url);
      setIs("");
      setProblem(null);
    }
    first.current = false;
    return () => void trial.current++;
  }, [id]);
  const can = !!(id === "custom" ? address : key).trim();
  return {
    id,
    key,
    address,
    is,
    problem,
    can,
    type: (what) => {
      trial.current++;
      if (what.key !== undefined) setKey(what.key);
      if (what.address !== undefined) setAddress(what.address);
      setIs("");
      setProblem(null);
    },
    send: async (anyway) => {
      if (!can || is) return;
      const mine = ++trial.current;
      const own = { api_key: key.trim(), base_url: id === "custom" ? address.trim() : saved().base_url };
      setProblem(null);
      setIs("asks");
      try {
        if (!anyway) await api.testProvider(id, own);
        if (trial.current !== mine) return;
        await done(own);
        if (trial.current === mine) setIs("yes");
      } catch (e) {
        if (trial.current !== mine) return;
        setIs("");
        setProblem(errorText(e));
      }
    },
  };
}
/** Return in the field does what the button does. */
export const sends = (e: Press, k: Typed) => {
  if (!isEnter(e) || !(e.target instanceof HTMLInputElement)) return;
  e.preventDefault();
  k.send();
};

/** The field for a key, and for the address of a server. */
export function KeyField({ k }: { k: Typed }) {
  const { providers } = useStore();
  const info = providers.find((p) => p.id === k.id);
  const own = k.id === "custom";
  return (
    <>
      {own && <Text className="wide" autoFocus aria-label="Address of your server" placeholder={`Its address, such as ${info?.base_url ?? ""}`} value={k.address} onChange={(e) => k.type({ address: e.target.value })} />}
      <Secret
        autoFocus={!own}
        aria-label={`Key for ${serviceOf(k.id)?.name}`}
        placeholder={own ? "Key, if it needs one" : `Paste your key${info?.key_hint ? `, ${info.key_hint.replace("...", "…")}` : ""}`}
        value={k.key}
        onChange={(v) => k.type({ key: v })}
      />
    </>
  );
}
/** What went wrong, or where a key comes from and where it goes. */
export function AboutKey({ k }: { k: Typed }) {
  const { providers } = useStore();
  const url = providers.find((p) => p.id === k.id)?.key_url;
  if (k.problem)
    return (
      <p className="about-key" role="alert">
        <span className="wrong">{k.problem}</span>
        <Link onClick={() => k.send(true)}>Use it anyway</Link>
      </p>
    );
  return (
    <p className="about-key">
      {url && (
        <Link onClick={() => api.openUrl(url)}>
          Get a key at {new URL(url).host}
          <Goes size={12} />
        </Link>
      )}
      <span>{url ? `It stays on this ${computer}.` : "Anything that works like OpenAI’s API."}</span>
    </p>
  );
}
