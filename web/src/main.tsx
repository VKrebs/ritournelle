import "./styles/tokens.css";
import "./styles/base.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { loadCore } from "./core";
import { startLanguage } from "./language";
import { startOffline } from "./offline";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("index.html has no element with the id root.");
}
startOffline();
// The shared rules are loaded at once, so that a tab left open on an earlier build has all of it
// when a newer one takes over. The screen that needs them says so if they are missing.
loadCore().catch(() => {});
// Before the first drawing, so that no text shows in one language and then in another.
await startLanguage();
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
