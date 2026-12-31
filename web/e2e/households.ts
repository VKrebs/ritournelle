// Servers with a household, for the tests that sign in or out or change what the server says: the
// real program with a data folder of its own, behind a small proxy that a test can listen to,
// change or stop. The proxy also has the page through which the tests reach the keeper, under
// `/keeper-page/`. Tests that change nothing share a server: `signed-in.ts`.
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer, type IncomingHttpHeaders, request as send } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { createInterface } from "node:readline";
import {
  type Browser,
  type BrowserContext,
  test as base,
  expect,
  type Page,
} from "@playwright/test";
import type { Failed, Failure, Household, SetUpInput, State } from "../src/keeper/messages.ts";

const target = join(import.meta.dirname, "..", "..", "target");
const program = join(
  target,
  "release",
  process.platform === "win32" ? "ritournelle.exe" : "ritournelle",
);
const keeperPage = join(target, "keeper-page");

/** What `founding.setup.ts` makes once for each run. */
const founded = join(process.env.RITOURNELLE_E2E ?? "", "founded");
const foundedData = join(founded, "data");
const foundedBrowser = join(founded, "browser.json");

/** The household of the tests, with accents wherever they can be. */
export const lilas: Omit<SetUpInput, "code"> = {
  householdName: "Rue des Lilas",
  timeZone: "Europe/Paris",
  firstDay: 1,
  name: "Léa",
  userName: "léa",
  password: "Crème brûlée à la vanille",
};

export type Asked = { method: string; path: string; headers: IncomingHttpHeaders; body: Buffer };
export type Answer = { status: number; headers: IncomingHttpHeaders; body: Buffer };
/** What to do with a request: the answer to give, or `null` to break off without one. */
export type Between = (asked: Asked, forward: () => Promise<Answer>) => Promise<Answer | null>;

export const answerWith = (status: number, type: string, body: string): Answer => ({
  status,
  headers: { "content-type": type },
  body: Buffer.from(body),
});

type Running = { child: ChildProcess; port: number; code: Promise<string>; log: string[] };

/** What the server names as its source. `pages.spec.ts` looks for it, to see that the page asks. */
export const namedSource = "https://code.example.org/ritournelle";

/**
 * Runs the program with this data folder, and logs this much. A server without a household says a
 * setup code.
 */
async function start(data: string, level = "info"): Promise<Running> {
  const env = {
    ...process.env,
    RITOURNELLE_DATA: data,
    RITOURNELLE_LISTEN: "127.0.0.1:0",
    RITOURNELLE_SOURCE: namedSource,
    RITOURNELLE_LOG: level,
  };
  const child = spawn(program, ["serve"], { env, stdio: ["ignore", "ignore", "pipe"] });
  // Read to the end, so that the program never waits for a reader.
  const lines = createInterface({ input: child.stderr });
  const log: string[] = [];
  lines.on("line", (line) => log.push(line));
  const said = (pattern: RegExp) =>
    new Promise<string>((resolve) => {
      lines.on("line", (line) => {
        const found = pattern.exec(line)?.[1];
        if (found !== undefined) {
          resolve(found);
        }
      });
    });
  const code = said(/^\s+(\w{4}(?:-\w{4}){3})$/);
  const stopped = new Promise<never>((_, reject) => {
    child.once("exit", () => reject(new Error("The server stopped.")));
  });
  stopped.catch(() => {});
  const port = Number(await Promise.race([said(/Listening on http:\/\/[\d.]+:(\d+)/), stopped]));
  return { child, port, code, log };
}

async function stop(child: ChildProcess): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) {
    return;
  }
  const gone = new Promise((resolve) => child.once("exit", resolve));
  child.kill();
  await gone;
}

const types: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};

/** The program itself, with a copy of the household, and nothing between it and the browser. */
export async function serveFounded() {
  const folder = mkdtempSync(join(tmpdir(), "ritournelle-shared-"));
  const data = join(folder, "data");
  cpSync(foundedData, data, { recursive: true });
  const { child, port } = await start(data);
  return {
    // By its name, as the server is reached at an address of this machine only.
    url: `http://localhost:${port}`,
    remove: async () => {
      await stop(child);
      rmSync(folder, { recursive: true, force: true });
    },
  };
}

/** A server with a copy of this data folder, or a new one, that logs this much. */
export async function serve(from?: string, level?: string) {
  const folder = mkdtempSync(join(tmpdir(), "ritournelle-household-"));
  const data = join(folder, "data");
  if (from !== undefined) {
    cpSync(from, data, { recursive: true });
  }
  let running = await start(data, level);
  const asked: Asked[] = [];
  let between: Between = (_, forward) => forward();
  let beforeWorker = "";
  let changeRules: (rules: Buffer) => Buffer = (rules) => rules;

  const forward = ({ method, path, headers, body }: Asked) =>
    new Promise<Answer>((resolve, reject) => {
      const options = { host: "127.0.0.1", port: running.port, method, path, headers };
      const request = send(options, async (response) => {
        const parts: Buffer[] = [];
        for await (const part of response) {
          parts.push(part);
        }
        const { statusCode: status = 0, headers } = response;
        resolve({ status, headers, body: Buffer.concat(parts) });
      });
      request.on("error", reject);
      request.end(body);
    });

  /** A file of the test page, with the headers that protect every page of the program. */
  const file = async (one: Asked): Promise<Answer> => {
    const { headers } = await forward({ ...one, path: "/" });
    const name = one.path.replace("/keeper-page/", "") || "index.html";
    let body: Buffer = readFileSync(join(keeperPage, name));
    if (/\/worker-[^/]*\.js$/.test(name)) {
      body = Buffer.concat([Buffer.from(beforeWorker), body]);
    } else if (name.endsWith(".wasm")) {
      body = changeRules(body);
    }
    const policy = headers["content-security-policy"];
    const contentType = types[extname(name)] ?? "application/octet-stream";
    return {
      status: 200,
      headers: { "content-security-policy": policy, "content-type": contentType },
      body,
    };
  };

  const proxy = createServer(async (request, response) => {
    const parts: Buffer[] = [];
    for await (const part of request) {
      parts.push(part);
    }
    const { method = "GET", url: path = "/", headers } = request;
    const one: Asked = { method, path, headers, body: Buffer.concat(parts) };
    asked.push(one);
    try {
      const answer = path.startsWith("/keeper-page/")
        ? await file(one)
        : await between(one, () => forward(one));
      if (answer !== null) {
        const { "transfer-encoding": _, ...rest } = answer.headers;
        response.writeHead(answer.status, rest);
        response.end(answer.body);
        return;
      }
    } catch {
      // The program is stopped.
    }
    request.socket.destroy();
  });
  await new Promise<void>((resolve) => proxy.listen(0, "127.0.0.1", resolve));
  const url = `http://localhost:${(proxy.address() as AddressInfo).port}`;

  return {
    url,
    data,
    /** Every request so far. */
    asked,
    /** The addresses of the server's own interface that were asked for, in order. */
    calls: () =>
      asked
        .filter(({ path }) => path.startsWith("/api/"))
        .map(({ method, path }) => `${method} ${path}`),
    /** The setup code, which only a server without a household says. */
    code: () => running.code,
    /** What the server wrote in its log since it last started. */
    log: () => running.log.join("\n"),
    /** From now on, this stands between the browser and the program. */
    put: (next: Between) => {
      between = next;
    },
    /** Runs in the worker before anything of its own. */
    beforeWorker: (code: string) => {
      beforeWorker = `${code}\n`;
    },
    changeRules: (change: (rules: Buffer) => Buffer) => {
      changeRules = change;
    },
    stop: () => stop(running.child),
    restart: async () => {
      await stop(running.child);
      running = await start(data);
    },
    /**
     * Starts the server on an empty folder, as if its data was not connected. Gives what connects
     * it again.
     */
    loseData: async () => {
      await stop(running.child);
      const away = `${data}-away`;
      renameSync(data, away);
      mkdirSync(data);
      running = await start(data);
      return async () => {
        await stop(running.child);
        rmSync(data, { recursive: true, force: true });
        renameSync(away, data);
        running = await start(data);
      };
    },
    /** Makes a backup as the hosting guide says, and gives what puts it back as the guide says. */
    backUp: async () => {
      const file = join(folder, `${Date.now()}.backup`);
      const run = (...input: string[]) =>
        execFileSync(program, [...input, "--data", data], { stdio: "pipe" });
      run("backup", file);
      return async () => {
        await stop(running.child);
        run("restore", "--replace", file);
        running = await start(data);
      };
    },
    /** Puts back the data that the server began with, as if someone copied it there by hand. */
    goBack: async () => {
      if (from === undefined) {
        throw new Error("This server began with nothing.");
      }
      await stop(running.child);
      rmSync(data, { recursive: true, force: true });
      cpSync(from, data, { recursive: true });
      running = await start(data);
    },
    remove: async () => {
      proxy.close();
      proxy.closeAllConnections();
      await stop(running.child);
      rmSync(folder, { recursive: true, force: true });
    },
  };
}

export type Server = Awaited<ReturnType<typeof serve>>;

/** Opens the page through which the tests reach the keeper. */
export async function openKeeper(context: BrowserContext, { url }: Server): Promise<Page> {
  const built = "Run `cargo xtask check`, which builds the page that this test loads.";
  expect(existsSync(keeperPage), built).toBe(true);
  const page = await context.newPage();
  await page.goto(`${url}/keeper-page/`);
  await page.waitForFunction(() => window.keeperForTests !== undefined);
  return page;
}

/** What a step of the keeper gave, or why it was rejected. */
export type Outcome<Result> =
  | Result
  | {
      failure: Failure;
      seconds: number | null;
      question?: { missing: number; accept: number[] };
    };

/** The steps of the keeper in a page. */
export function keeperOf(page: Page) {
  const ask = <Result>(step: string, ...input: unknown[]) =>
    page.evaluate(
      async ([step, input]) => {
        const steps = window.keeperForTests as unknown as Record<
          string,
          (...input: unknown[]) => Promise<unknown>
        >;
        try {
          return await steps[step as string]?.(...(input as unknown[]));
        } catch (error) {
          const { failure, seconds, question } = error as Failed;
          // A question goes on as plain numbers.
          const asks = question && { ...question, accept: [...question.accept] };
          return { failure, seconds, ...(asks && { question: asks }) };
        }
      },
      [step, input],
    ) as Promise<Outcome<Result>>;
  return {
    state: () => ask<State>("state"),
    seemsSignedIn: () => page.evaluate(() => window.keeperForTests.seemsSignedIn()),
    checkCode: (code: string) => ask<undefined>("checkCode", code),
    prepare: (input: SetUpInput) => ask<{ recoveryCode: string }>("prepare", input),
    setUp: () => ask<Household>("setUp"),
    /** `accept` is that of a question. */
    signIn: (userName: string, password: string, accept?: number[]) =>
      ask<Household>("signIn", userName, password, accept && { accept: Uint8Array.from(accept) }),
    open: () => ask<Household>("open"),
    signOut: () => ask<undefined>("signOut"),
  };
}

/** A rejection that says no time to wait. */
export const failed = (failure: Failure) => ({ failure, seconds: null });

/** Makes the household that `founded` copies, once for each run: a password takes a second. */
export async function found(context: BrowserContext): Promise<void> {
  const server = await serve();
  try {
    const keeper = keeperOf(await openKeeper(context, server));
    const made = await keeper.prepare({ ...lilas, code: await server.code() });
    expect(made).toHaveProperty("recoveryCode");
    expect(await keeper.setUp()).toHaveProperty("name", lilas.householdName);
    const state = await context.storageState({ indexedDB: true });
    await server.stop();
    mkdirSync(founded, { recursive: true });
    cpSync(server.data, foundedData, { recursive: true });
    writeFileSync(foundedBrowser, JSON.stringify(state).replaceAll(server.url, "{url}"));
  } finally {
    await server.remove();
  }
}

/** The state of a browser that is signed in to a copy of the household at this address. */
export const signedInAt = (url: string) =>
  JSON.parse(readFileSync(foundedBrowser, "utf8").replaceAll("{url}", url));

/** A browser that was never here. Without a state of its own, it would get that of the test. */
export const newStranger = (browser: Browser) =>
  browser.newContext({ storageState: { cookies: [], origins: [] } });

/**
 * `newServer` has no household. `server` has a copy of the one that was founded for this run, and
 * `context` and `page` are of a browser that is signed in there: `page.goto("/")`.
 * `stranger` is a browser that was never there.
 */
export const test = base.extend<{
  newServer: Server;
  server: Server;
  stranger: BrowserContext;
}>({
  newServer: async ({ browserName: _ }, use) => {
    const server = await serve();
    await use(server);
    await server.remove();
  },
  server: async ({ browserName: _ }, use) => {
    const server = await serve(foundedData);
    await use(server);
    await server.remove();
  },
  stranger: async ({ browser }, use) => {
    const context = await newStranger(browser);
    await use(context);
    await context.close();
  },
  baseURL: ({ server }, use) => use(server.url),
  storageState: async ({ server }, use) => use(signedInAt(server.url)),
});
