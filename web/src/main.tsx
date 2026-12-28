// The typefaces come with the app: nothing is fetched from another site.
import "@fontsource-variable/inter/wght.css";
import "@fontsource-variable/caveat/wght.css";
import "./styles/tokens.css";
import "./styles/base.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { startLanguage } from "./language";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("index.html has no element with the id root.");
}
// Before the first drawing, so that no text shows in one language and then in another.
await startLanguage();
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
