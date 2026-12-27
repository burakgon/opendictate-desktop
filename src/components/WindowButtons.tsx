import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { isLinux } from "../lib/platform";
import { useStore } from "../lib/store";
import { Close, Maximize, Minimize, Restore } from "./icons";

/** Minimize, maximize, close: macOS draws its own. */
export function WindowButtons() {
  const { settings, system } = useStore();
  // Windows of GNOME only have a button to close them.
  const all = !isLinux || !/gnome/i.test(system?.environment.desktop ?? "gnome");
  return <PlainButtons all={all} close={settings.general.show_tray_icon ? "Close to the system tray" : "Close (OpenDictate keeps running)"} />;
}

/** They work without knowing anything. */
export function PlainButtons({ all = true, close = "Close" }: { all?: boolean; close?: string }) {
  const [maximized, setMaximized] = useState(false);
  const w = getCurrentWindow();
  useEffect(() => {
    const sync = () =>
      w.isMaximized().then((m) => {
        setMaximized(m);
        document.documentElement.classList.toggle("maximized", m);
      });
    sync();
    const heard = w.onResized(sync);
    return () => void heard.then((stop) => stop());
  }, []);
  return (
    <div className="wb">
      {all && (
        <>
          <button type="button" aria-label="Minimize" title="Minimize" onClick={() => w.minimize()}>
            <Minimize />
          </button>
          <button type="button" aria-label={maximized ? "Restore" : "Maximize"} title={maximized ? "Restore" : "Maximize"} onClick={() => w.toggleMaximize()}>
            {maximized ? <Restore /> : <Maximize />}
          </button>
        </>
      )}
      <button type="button" aria-label={close} title={close} onClick={() => w.close()}>
        <Close />
      </button>
    </div>
  );
}
