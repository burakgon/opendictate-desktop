// The strip at the edge of the screen on Linux and Windows. macOS has a native one.

import { StrictMode, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Strip } from "./components/Strip";
import { api, useEvent, type Settings, type Status } from "./lib/api";
import { isLinux, os } from "./lib/platform";
import { setTheme } from "./lib/theme";
import "./styles/overlay.css";

document.documentElement.dataset.os = os;
document.documentElement.dataset.matt = "";
// GNOME and KDE lay dark signs over the screen, whatever the theme is.
setTheme(isLinux ? "dark" : "system");

function Overlay() {
  const [status, setStatus] = useState<Status | null>(null);
  const [secs, setSecs] = useState(0);
  const started = useRef(Date.now());
  const session = useRef(0);
  // A failed recording is tried again from the tray menu, unless its icon is hidden.
  const [trayIcon, setTrayIcon] = useState(true);
  const follow = (s: Settings) => {
    setTrayIcon(s.general.show_tray_icon);
    if (!isLinux) setTheme(s.general.theme);
  };
  useEffect(() => void api.getSettings().then(follow), []);
  useEvent<Settings>("od://settings", follow);

  const apply = (s: Status) => {
    if (s.phase === "recording" && s.session !== session.current) {
      session.current = s.session;
      started.current = Date.now();
      setSecs(0);
    }
    setStatus(s);
  };
  useEvent<Status>("od://status", apply);
  useEffect(() => {
    // The window may have loaded, or come up again, after the last status was sent.
    const catchUp = () => document.visibilityState === "visible" && api.lastStatus().then((s) => s && apply(s));
    catchUp();
    document.addEventListener("visibilitychange", catchUp);
    return () => document.removeEventListener("visibilitychange", catchUp);
  }, []);

  const recording = status?.phase === "recording";
  useEffect(() => {
    if (!recording) return;
    const id = window.setInterval(() => setSecs(Math.floor((Date.now() - started.current) / 1000)), 250);
    return () => window.clearInterval(id);
  }, [recording]);

  if (!status || status.phase === "idle") return null;
  return (
    <div className="edge-of-screen">
      <Strip status={status} secs={secs} trayIcon={trayIcon} />
    </div>
  );
}

const root = createRoot(document.getElementById("overlay-root")!);
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) import("./dev/strips").then((m) => m.show(root));
else
  root.render(
    <StrictMode>
      <Overlay />
    </StrictMode>,
  );
