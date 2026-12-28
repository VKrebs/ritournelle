// Keeps one complete build of the page on the device and answers from it first, so that the app
// opens without waiting for the network. `vite.config.ts` builds it and puts in `BUILD`.
export {};

declare const self: ServiceWorkerGlobalScope;
/**
 * The files of this build, each with what its content must be, the version they give, and the
 * addresses of the app.
 */
declare const BUILD: {
  version: string;
  files: { url: string; integrity: string }[];
  addresses: string[];
};

const prefix = "ritournelle-";
const { version, files, addresses } = BUILD;
/** Each version has a cache of its own, so that the files of two builds never mix. */
const name = prefix + version;
const listed = new Map(files.map((file) => [file.url, file.integrity]));
const screens = new Set(addresses);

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
  if (request.mode === "navigate" && !listed.has(pathname)) {
    // Opening an address of the app gives the page, with or without a slash at its end. Any other
    // may belong to a proxy in front of the app, such as the way back from its login.
    const page = () => answer(event, "/index.html");
    const own = screens.has(pathname.replace(/(?<=.)\/$/, ""));
    event.respondWith(own ? page() : fetch(request).catch(page));
    return;
  }
  event.respondWith(answer(event, pathname));
});

/** The file from the device, or else from the server. A path carries no `?…`, which is ignored. */
async function answer(event: FetchEvent, path: string): Promise<Response> {
  // The browser may refuse its storage at any time: then the server answers. `Vary` is ignored,
  // as the server or a proxy in front of it may send one, and there is one file per path.
  const options = { cacheName: name, ignoreVary: true };
  const kept = await caches.match(path, options).catch(() => undefined);
  if (kept) {
    return kept;
  }
  const response = await fetch(event.request);
  const integrity = listed.get(path);
  if (integrity !== undefined) {
    event.waitUntil(restore(path, integrity, response.status).catch(() => {}));
  } else if (response.ok && path.startsWith("/assets/") && path.endsWith(".woff2")) {
    // The typefaces of other alphabets are not in the list: they are kept when first used.
    const copy = response.clone();
    await caches
      .open(name)
      .then((cache) => cache.put(path, copy))
      .catch(() => {});
  }
  return response;
}

/** Makes good a file of this build that the device lost, given what the server answered. */
async function restore(path: string, integrity: string, status: number): Promise<void> {
  if (status === 404 && /^\/index\.html$|\.(js|css|wasm)$/.test(path)) {
    // The server has another build now, and this copy cannot run without the file. Without the
    // copy, the next opening takes all from there.
    await caches.delete(name);
  } else if (status === 200) {
    // Only the content of this build passes, so another build never gets in, even into a cache
    // that was given up or lost as a whole.
    await (await caches.open(name)).add(new Request(path, { integrity }));
  }
}
