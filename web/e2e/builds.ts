// A server of its own with a copy of the built page, which a test can change, slow down or stop.
// It answers as the program does: `crates/server/src/web.rs`.
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { keptFiles } from "../scripts/kept-files.ts";
import { screenList } from "../src/screen-list.ts";

const dist = join(import.meta.dirname, "..", "dist");

const types: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".woff2": "font/woff2",
  ".svg": "image/svg+xml; charset=utf-8",
  ".png": "image/png",
  ".webmanifest": "application/manifest+json; charset=utf-8",
};

/** What the navigation calls History in the copy after so many upgrades. */
export const textOfBuild = (build: number) => (build === 1 ? "History" : `Build ${build}.`);

/** What the build puts into the worker, as `vite.config.ts` writes it. */
const workerData = (folder: string) =>
  JSON.stringify({ ...keptFiles(folder), addresses: screenList.map((screen) => screen.path) });

/** Changes the copy as an upgrade does: files with new names, and the earlier ones gone. */
function upgrade(folder: string, build: number): void {
  const assets = join(folder, "assets");
  const read = (path: string) => readFileSync(join(folder, path), "utf8");
  const change = (text: string, from: string, to: string) => {
    if (!text.includes(from)) {
      throw new Error(`The build no longer has: ${from}`);
    }
    return text.replace(from, to);
  };
  const find = (pattern: RegExp) => {
    const name = readdirSync(assets).find((file) => pattern.test(file));
    if (name === undefined) {
      throw new Error(`The build has no file like ${pattern}.`);
    }
    return name;
  };
  const script = find(/^index-.*\.js$/);
  const keeper = find(/^worker-.*\.js$/);
  const rules = find(/\.wasm$/);
  const nextScript = `index-build${build}.js`;
  const nextKeeper = `worker-build${build}.js`;
  const nextRules = `rules-build${build}.wasm`;
  const earlierList = workerData(folder);
  let code = read(`assets/${script}`);
  code = change(code, textOfBuild(build - 1), textOfBuild(build));
  code = change(code, keeper, nextKeeper);
  writeFileSync(join(assets, nextRules), readFileSync(join(assets, rules)));
  writeFileSync(join(assets, nextKeeper), change(read(`assets/${keeper}`), rules, nextRules));
  writeFileSync(join(assets, nextScript), code);
  writeFileSync(join(folder, "index.html"), change(read("index.html"), script, nextScript));
  rmSync(join(assets, script));
  rmSync(join(assets, keeper));
  rmSync(join(assets, rules));
  // The worker of the next build keeps the files of the next build.
  const worker = change(read("service-worker.js"), earlierList, workerData(folder));
  writeFileSync(join(folder, "service-worker.js"), worker);
}

/** `household` is the address of a real server, which answers what is asked about the household. */
export async function serveCopy(household: string) {
  const folder = mkdtempSync(join(tmpdir(), "ritournelle-build-"));
  cpSync(dist, folder, { recursive: true });
  /** Every request that reached the server, with what it was answered. */
  const requests: { path: string; status: number }[] = [];
  const faults = new Map<string, "missing" | "different" | "gone">();
  const held = new Map<string, Promise<void>>();
  let delay = 0;
  const logins = new Map<string, { to: string; cookie: string }>();
  let builds = 1;

  const server = createServer(async (request, response) => {
    const path = new URL(request.url ?? "/", "http://localhost").pathname;
    await held.get(path);
    if (delay > 0) {
      await new Promise((resolve) => setTimeout(resolve, delay));
    }
    const answer = (status: number, type: string, body: string | Buffer, cache = "no-cache") => {
      requests.push({ path, status });
      response.writeHead(status, { "content-type": type, "cache-control": cache });
      response.end(body);
    };
    if (path === "/api/health") {
      return answer(200, "application/json", '{"status":"ok"}');
    }
    if (path === "/api/about") {
      return answer(200, "application/json", '{"source":"https://code.example.org/build"}');
    }
    if (path.startsWith("/api/")) {
      const { cookie = "" } = request.headers;
      const real = await fetch(household + path, { method: request.method, headers: { cookie } });
      const type = real.headers.get("content-type") ?? "";
      return answer(real.status, type, Buffer.from(await real.arrayBuffer()));
    }
    const login = logins.get(path);
    if (login !== undefined) {
      requests.push({ path, status: 302 });
      response.writeHead(302, { location: login.to, "set-cookie": `${login.cookie}; Path=/` });
      return response.end();
    }
    if (faults.get(path) === "missing") {
      return answer(500, "text/plain", "Broken.");
    }
    if (faults.get(path) === "gone") {
      return answer(404, "text/plain", "Not found.");
    }
    const under = path.startsWith("/assets/");
    let name = path === "/" ? "/index.html" : path;
    let content: Buffer;
    try {
      content = readFileSync(join(folder, name));
    } catch {
      if (under) {
        return answer(404, "text/plain", "Not found.");
      }
      name = "/index.html";
      content = readFileSync(join(folder, name));
    }
    if (faults.get(path) === "different") {
      content = Buffer.concat([content, Buffer.from("\n")]);
    }
    const type = types[extname(name)] ?? "application/octet-stream";
    answer(200, type, content, under ? "public, max-age=31536000, immutable" : "no-cache");
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));

  const stop = () =>
    new Promise<void>((resolve) => {
      server.close(() => resolve());
      server.closeAllConnections();
    });

  return {
    url: `http://localhost:${(server.address() as AddressInfo).port}`,
    requests,
    upgrade: () => upgrade(folder, ++builds),
    /** From now on, this file is answered with an error, as not there, or with other content. */
    spoil: (path: string, how: "missing" | "different" | "gone") => faults.set(path, how),
    mend: () => faults.clear(),
    /** An address of a proxy in front of the app: it sets a cookie, and sends the browser on. */
    login: (path: string, to: string, cookie: string) => logins.set(path, { to, cookie }),
    /** Every answer from now on takes this long. */
    slowDown: (milliseconds: number) => {
      delay = milliseconds;
    },
    /** Keeps requests for this address unanswered until the returned function is called. */
    hold: (path: string) => {
      let release = () => {};
      held.set(path, new Promise<void>((resolve) => (release = resolve)));
      return () => release();
    },
    stop,
    remove: async () => {
      await stop();
      rmSync(folder, { recursive: true, force: true });
    },
  };
}
