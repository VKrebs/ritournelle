// Starts the service worker, which keeps the app on the device, and lets a newer build take over
// while the app opens.

// Asked while the page is still opening, Chrome may leave the new worker waiting for good, however
// often it is asked again. A few hundredths of a second were enough to avoid it: this is far more.
const settled = 500;

export function startOffline(): void {
  // The development server has no worker, and without HTTPS the browser offers none.
  if (!import.meta.env.PROD || !("serviceWorker" in navigator)) {
    return;
  }
  // A reload loses what someone typed, so there is none once they have touched the app.
  let used = false;
  for (const type of ["pointerdown", "keydown"]) {
    window.addEventListener(type, () => (used = true), { capture: true, once: true });
  }
  // The app works without it, so a browser that refuses is not an error to show.
  register(() => used).catch(() => {});
}

async function register(used: () => boolean): Promise<void> {
  const { waiting } = await navigator.serviceWorker.register("/service-worker.js");
  // Waiting is a complete build that arrived while an earlier one showed this page. On a first
  // visit there is no earlier one, and nothing to reload.
  if (waiting === null || navigator.serviceWorker.controller === null) {
    return;
  }
  navigator.serviceWorker.addEventListener(
    "controllerchange",
    () => {
      if (!used()) {
        window.location.reload();
      }
    },
    { once: true },
  );
  window.setTimeout(() => waiting.postMessage("take over"), settled);
}
