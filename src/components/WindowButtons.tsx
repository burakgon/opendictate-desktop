import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { isLinux } from "../lib/platform";
import { useStore } from "../lib/store";
import { Close, Maximize, Minimize, Restore } from "./icons";
import { IconButton } from "./ui";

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
  // The bar below them keeps clear of them.
  useEffect(() => void (document.documentElement.dataset.buttons = all ? "3" : "1"), [all]);
  return (
    <div className="wb">
      {all && (
        <>
          <IconButton label="Minimize" onClick={() => w.minimize()}>
            <Minimize />
          </IconButton>
          <IconButton label={maximized ? "Restore" : "Maximize"} onClick={() => w.toggleMaximize()}>
            {maximized ? <Restore /> : <Maximize />}
          </IconButton>
        </>
      )}
      <IconButton label={close} onClick={() => w.close()}>
        <Close />
      </IconButton>
    </div>
  );
}
