// Starts the service worker, which keeps the app on the device, and lets a newer build take over
// while the app opens.

// Requests that reach the earlier worker just after the new one was asked to take over make Chrome
// wait until that worker is idle, about half a minute. So the page asks once it has loaded, and its
// own requests had a moment to finish.
const settled = 500;
// Later than this, a reload would surprise someone who is reading.
const soon = 10_000;

/** `loaded` settles once this page has all of its files, or could not get them. */
export function startOffline(loaded: Promise<void>): void {
  // The development server has no worker, and without HTTPS the browser offers none.
  if (!import.meta.env.PROD || !("serviceWorker" in navigator)) {
    return;
  }
  // A reload loses what someone typed, so there is none once they have used the app. Assistive
  // technology and voice control may click or fill in without a key or a pointer.
  let used = false;
  for (const type of ["pointerdown", "keydown", "click", "input"]) {
    window.addEventListener(type, () => (used = true), { capture: true, once: true });
  }
  // The app works without it, so a browser that refuses is not an error to show.
  register(() => used, loaded).catch(() => {});
}

async function register(used: () => boolean, loaded: Promise<void>): Promise<void> {
  const { waiting } = await navigator.serviceWorker.register("/service-worker.js");
  // Waiting is a complete build that arrived while an earlier one showed this page. On a first
  // visit there is no earlier one, and nothing to reload.
  if (waiting === null || navigator.serviceWorker.controller === null) {
    return;
  }
  navigator.serviceWorker.addEventListener(
    "controllerchange",
    () => {
      // Counted from the start of the page.
      if (!used() && performance.now() < soon) {
        window.location.reload();
      }
    },
    { once: true },
  );
  if (document.readyState !== "complete") {
    await new Promise((resolve) => window.addEventListener("load", resolve, { once: true }));
  }
  // The files of this build are gone once the next one has taken over.
  await loaded.catch(() => {});
  window.setTimeout(() => waiting.postMessage("take over"), settled);
}
