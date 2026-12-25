import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { Safe } from "./components/Safe";
import { watchLeaving } from "./lib/leaving";
import { follow } from "./lib/live";
import { isMac, os } from "./lib/platform";
import { setTheme } from "./lib/theme";
import "./styles/index.css";

// What the window is made of: glass on macOS, the system's own where there is some, and solid
// surfaces elsewhere. See src/styles.
const root = document.documentElement;
root.dataset.os = os;
// Not in a browser: there the page has to draw what the window lays under it.
if ("__TAURI_INTERNALS__" in window) root.dataset.window = "";
if ("hasMica" in window) root.dataset.mica = "";
if (!isMac) root.dataset.matt = "";
else root.dataset.glass = CSS.supports("-apple-visual-effect", "-apple-system-glass-material") ? "sys" : "blur";
setTheme("system");

// The web view's own menu only makes sense where there is text to work with.
window.addEventListener("contextmenu", (e) => {
  if (!(e.target as HTMLElement).closest("input, textarea, .selectable")) e.preventDefault();
});

// In a browser there is no backend: `npm run dev` shows the app with made-up meetings.
const pretend = import.meta.env.DEV && !("__TAURI_INTERNALS__" in window) ? import("./dev/mock").then((m) => m.pretend()) : Promise.resolve();

pretend.then(() => {
  follow();
  watchLeaving();
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <Safe className="main" whole>
        <App />
      </Safe>
    </StrictMode>,
  );
});
