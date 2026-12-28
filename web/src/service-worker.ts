// Keeps one complete build of the page on the device and answers from it first, so that the app
// opens without waiting for the network. `vite.config.ts` builds it and puts in `BUILD`.
export {};

declare const self: ServiceWorkerGlobalScope;
/** The files of this build, each with what its content must be, and the version they give. */
declare const BUILD: { version: string; files: { url: string; integrity: string }[] };

const prefix = "ritournelle-";
const { version, files } = BUILD;
/** Each version has a cache of its own, so that the files of two builds never mix. */
const name = prefix + version;
const paths = new Set(files.map((file) => file.url));

self.addEventListener("install", (event) => event.waitUntil(keep()));
self.addEventListener("activate", (event) => event.waitUntil(forgetOthers()));
// The page asks for this as it opens: never while someone uses it.
self.addEventListener("message", ({ data }) => {
  if (data === "take over") {
    self.skipWaiting();
  }
});

async function keep(): Promise<void> {
  // A cache of this name is there already, and in use, when only this worker changed.
  const existed = await caches.has(name);
  const cache = await caches.open(name);
  try {
    // All or nothing. A file that is not the one of this build, because the server changed
    // meanwhile, is refused.
    await cache.addAll(files.map(({ url, integrity }) => new Request(url, { integrity })));
  } catch (error) {
    if (!existed) {
      await caches.delete(name);
    }
    throw error;
  }
}

async function forgetOthers(): Promise<void> {
  // A newer build may be filling its cache now: then the next one to take over cleans up.
  if (self.registration.installing || self.registration.waiting) {
    return;
  }
  for (const key of await caches.keys()) {
    if (key.startsWith(prefix) && key !== name) {
      await caches.delete(key);
    }
  }
}

self.addEventListener("fetch", (event) => {
  const { request } = event;
  const { origin, pathname } = new URL(request.url);
  // The answers of the server's own interface are never kept, and other sites are not ours.
  const isApi = pathname === "/api" || pathname.startsWith("/api/");
  if (request.method !== "GET" || origin !== self.location.origin || isApi) {
    return;
  }
  // Opening any address of the app gives the page. A file opened in a tab is itself.
  const isAddress =
    request.mode === "navigate" && !paths.has(pathname) && !pathname.startsWith("/assets/");
  event.respondWith(answer(request, isAddress ? "/index.html" : pathname));
});

/** The file from the device, or else from the server. A path carries no `?…`, which is ignored. */
async function answer(request: Request, path: string): Promise<Response> {
  // The browser may refuse its storage at any time: then the server answers. `Vary` is ignored,
  // as the server or a proxy in front of it may send one, and there is one file per path.
  const options = { cacheName: name, ignoreVary: true };
  const kept = await caches.match(path, options).catch(() => undefined);
  if (kept) {
    return kept;
  }
  const response = await fetch(request);
  // The typefaces of other alphabets are not in the list: they are kept when first used.
  if (response.ok && path.startsWith("/assets/") && path.endsWith(".woff2")) {
    const copy = response.clone();
    await caches
      .open(name)
      .then((cache) => cache.put(path, copy))
      .catch(() => {});
  }
  return response;
}
