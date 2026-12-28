// Blackboard or whiteboard, before anything is drawn. An ordinary script that needs no other, so
// that it runs before the first paint, also when the rest of the app does not load. It puts the
// member's choice on the root, and keeps the browser's own bar in the colour of the board.
(() => {
  // `--board` of `src/styles/tokens.css`. Repeated here because the style file has not loaded when
  // this first runs. `e2e/display.spec.ts` compares the two.
  const boards = { light: "#fff", dark: "#222a28" };
  const root = document.documentElement;
  const device = matchMedia("(prefers-color-scheme: dark)");
  const bar = document.head.appendChild(document.createElement("meta"));
  bar.name = "theme-color";

  try {
    // The name that `src/display.ts` keeps the choice under, with the prefix of `src/device.ts`.
    const choice = localStorage.getItem("ritournelle.display");
    if (choice === "dark" || choice === "light") {
      root.dataset.display = choice;
    }
  } catch {
    // Storage is refused: the device decides.
  }

  function colourBar() {
    // Once there is a page to read it from, the colour is the one that it is drawn on.
    const drawn = document.body && getComputedStyle(document.body).backgroundColor;
    const shown = root.dataset.display ?? (device.matches ? "dark" : "light");
    bar.content = drawn && drawn !== "rgba(0, 0, 0, 0)" ? drawn : boards[shown];
  }

  colourBar();
  device.addEventListener("change", colourBar);
  new MutationObserver(colourBar).observe(root, { attributeFilter: ["data-display"] });
})();
