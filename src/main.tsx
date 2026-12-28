import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { Safe } from "./components/Safe";
import type { Theme } from "./lib/api";
import { glaze } from "./lib/glass";
import { watchLeaving } from "./lib/leaving";
import { follow } from "./lib/live";
import { isMac, os, twelve } from "./lib/platform";
import { setTheme } from "./lib/theme";
import "./styles/index.css";

const root = document.documentElement;
root.dataset.os = os;
root.dataset.clock = twelve ? "12" : "24";
// Not in a browser: there nothing rounds the corners of the page.
if ("__TAURI_INTERNALS__" in window) root.dataset.window = "";
// On a Mac scrollbars lie over the page and come when they are needed, unless a mouse is connected.
const box = document.body.appendChild(document.createElement("div"));
box.style.cssText = "position: absolute; width: 50px; height: 50px; overflow: scroll";
root.dataset.bars = isMac && box.offsetWidth === box.clientWidth ? "over" : "thin";
box.remove();
// Before the settings are there. Where the window doesn't look like it itself, it is told: on Linux what the user chose,
// and everywhere that the first start is dark.
setTheme((window as { odTheme?: Theme }).odTheme ?? "system");

// The web view's own menu only makes sense where there is text to work with.
window.addEventListener("contextmenu", (e) => {
  if (!(e.target as HTMLElement).closest("input, textarea, .selectable, .editable")) e.preventDefault();
});

// In a browser there is no backend: `npm run dev` shows the app with made-up meetings.
const pretend = import.meta.env.DEV && !("__TAURI_INTERNALS__" in window) ? import("./dev/mock").then((m) => m.pretend()) : Promise.resolve();

pretend.then(() => {
  follow();
  watchLeaving();
  glaze();
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <Safe className="pane" whole>
        <App />
      </Safe>
    </StrictMode>,
  );
});
