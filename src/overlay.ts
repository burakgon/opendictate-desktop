// The strip at the edge of the screen on Linux and Windows. macOS has a native one.

import { listen } from "@tauri-apps/api/event";
import { api, type Settings, type Status } from "./lib/api";
import { isLinux, os } from "./lib/platform";
import { light, setTheme } from "./lib/theme";
import { Strip } from "./strip/strip";
import "./styles/overlay.css";

document.documentElement.dataset.os = os;
const on = document.getElementById("strip")!;

function start() {
  const strip = new Strip(on);
  const follow = (s: Settings) => {
    // A failed recording is tried again from the tray menu, unless its icon is hidden.
    strip.story.again = s.general.show_tray_icon ? "Try again from the tray menu." : "Try again in the OpenDictate window.";
    strip.place(s.general.overlay_position === "top");
    // The desktop of Linux is dark at the edges, whatever the theme is.
    setTheme(isLinux ? "dark" : s.general.theme);
    strip.day = light.value;
  };
  setTheme(isLinux ? "dark" : "system");
  light.subscribe(() => (strip.day = light.value));
  api.getSettings().then(follow, console.error);
  listen<Settings>("od://settings", (e) => follow(e.payload));

  let last = "";
  const tell = (s: Status) => {
    const key = JSON.stringify(s);
    if (key !== last) strip.tell(s);
    last = key;
  };
  listen<Status>("od://status", (e) => tell(e.payload));
  listen<number[]>("od://heard", (e) => strip.reader.push(e.payload));
  listen("od://leave", () => strip.hide());
  // The window may have loaded, or come up again, after the last status was sent.
  const catchUp = () => document.visibilityState === "visible" && api.lastStatus().then((s) => s && tell(s), console.error);
  // On X11 the desktop can be seen through a window only while a compositor runs, and that can change.
  const cut = () => isLinux && api.cutStrip(null).then((is) => strip.cutOut(is ? (at) => void api.cutStrip(at) : null), console.error);
  catchUp();
  cut();
  document.addEventListener("visibilitychange", () => {
    catchUp();
    cut();
  });
}

if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) import("./dev/strips").then((m) => m.show(on));
else start();
