import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { useStore } from "../lib/store";
import { Close, Maximize, Minimize, Restore } from "./icons";
import { IconButton } from "./ui";

/** Minimize, maximize, close: macOS draws its own. */
export function WindowButtons() {
  const { settings } = useStore();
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
    <div className="ml-2 flex">
      <IconButton label="Minimize" onClick={() => w.minimize()}>
        <Minimize />
      </IconButton>
      <IconButton label={maximized ? "Restore" : "Maximize"} onClick={() => w.toggleMaximize()}>
        {maximized ? <Restore /> : <Maximize />}
      </IconButton>
      <IconButton label={settings.general.show_tray_icon ? "Close to the system tray" : "Close (OpenDictate keeps running)"} onClick={() => w.close()}>
        <Close />
      </IconButton>
    </div>
  );
}
