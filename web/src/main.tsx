import "./styles/tokens.css";
import "./styles/base.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { keeper } from "./keeper";
import { startLanguage } from "./language";
import { startOffline } from "./offline";
import { startSession } from "./session";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("index.html has no element with the id root.");
}

async function start(root: HTMLElement): Promise<void> {
  // Before the first drawing, so that no text shows in one language and then in another.
  await startLanguage();
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  startSession();
  // After the drawing, which needs none of this. But at once, so that a tab left open on an
  // earlier build has all of it when a newer one takes over.
  await keeper.start();
}

const started = start(root);
// Whatever becomes of this build, a newer one can take its place.
startOffline(started);
await started;
