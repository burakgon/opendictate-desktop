import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { follow } from "./lib/live";
import { isMac } from "./lib/platform";
import "./styles.css";

// macOS draws the frame of the window and its buttons itself.
if (isMac) document.documentElement.classList.add("mac");

// The web view's own menu only makes sense where there is text to work with.
window.addEventListener("contextmenu", (e) => {
  if (!(e.target as HTMLElement).closest("input, textarea, .selectable")) e.preventDefault();
});

// In a browser there is no backend: `npm run dev` shows the app with made-up meetings.
const pretend = import.meta.env.DEV && !("__TAURI_INTERNALS__" in window) ? import("./dev/mock").then((m) => m.pretend()) : Promise.resolve();

pretend.then(() => {
  follow();
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
});
