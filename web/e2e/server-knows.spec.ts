// Compares each sentence of the page "What this server knows" with a real server: after a first
// start through the screens, what is in its data folder and its log, and what the browser sent.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { type Browser, test as base, expect, type Page } from "@playwright/test";
import english from "../src/languages/en.json" with { type: "json" };
import { type Asked, type Server, serve } from "./households.ts";
import { readCode, secretsOf } from "./keeper-tools.ts";

const DatabaseSync = quietly(() => process.getBuiltinModule("node:sqlite").DatabaseSync);

/** Node 22 warns that this module is new, wherever the tests are run. */
function quietly<Loaded>(load: () => Loaded): Loaded {
  const { emitWarning } = process;
  process.emitWarning = () => {};
  try {
    return load();
  } finally {
    process.emitWarning = emitWarning;
  }
}

/** What someone enters. No part of it is in another, so that each is found for itself. */
const typed = {
  household: "Rue des Lilas",
  name: "Marguerite",
  zone: "Europe/Lisbon",
  userName: "mado.d",
  password: "bicycle thunder velvet apricot",
};
/** Someone who tries a name that nobody has here. */
const guess = { userName: "nobody.of.that.name", password: "let me into this house" };
/** As a proxy tells where a visitor comes from. */
const visitor = "203.0.113.77";

/** Two devices, by what their browsers say of themselves. */
const phone = "Mozilla/5.0 (Android 16; Mobile; rv:146.0) Gecko/146.0 Firefox/146.0";
const computer =
  "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15";

type Row = Record<string, unknown>;
type Found = {
  /** The rows of each table, and the names of its columns. */
  tables: Map<string, { columns: string[]; rows: Row[] }>;
  files: { name: string; content: Buffer }[];
  log: string;
  asked: Asked[];
  /** Every server that the browser asked for anything. */
  hosts: Set<string>;
  recoveryCode: string;
  /** When the test began and ended, in seconds. */
  began: number;
  ended: number;
};

/** Everything that the stopped server left. */
function read(folder: string): Pick<Found, "tables" | "files"> {
  const files = readdirSync(folder).map((name) => ({
    name,
    content: readFileSync(join(folder, name)),
  }));
  const database = new DatabaseSync(join(folder, "ritournelle.sqlite"));
  const all = (query: string) => database.prepare(query).all() as Row[];
  const names = all("SELECT name FROM sqlite_schema WHERE type = 'table'").map(({ name }) => name);
  const tables = new Map(
    names.map((table) => {
      const columns = all(`PRAGMA table_info("${table}")`).map(({ name }) => String(name));
      return [String(table), { columns, rows: all(`SELECT * FROM "${table}"`) }];
    }),
  );
  database.close();
  return { tables, files };
}

const whole = ({ method, path, headers, body }: Asked) =>
  Buffer.concat([Buffer.from(`${method} ${path}\n${JSON.stringify(headers)}\n`), body]);

/** Where any of these texts stands in the files, the tables or the log, however it is written. */
function kept({ files, tables, log }: Found, texts: string[]): string[] {
  const needles = secretsOf(texts);
  const has = (content: Buffer) => needles.some((needle) => content.includes(needle));
  const cells = [...tables].flatMap(([table, { columns, rows }]) =>
    // Beside the files, as a long cell is in several pieces there.
    columns
      .filter((column) =>
        rows.some((row) => {
          const cell = row[column];
          return has(cell instanceof Uint8Array ? Buffer.from(cell) : Buffer.from(String(cell)));
        }),
      )
      .map((column) => `${table}.${column}`),
  );
  return [
    ...files.filter(({ content }) => has(content)).map(({ name }) => name),
    ...cells,
    ...(has(Buffer.from(log)) ? ["the log"] : []),
  ];
}

const sent = ({ asked }: Found, texts: string[]) => {
  const needles = secretsOf(texts);
  return asked.filter((one) => needles.some((needle) => whole(one).includes(needle)));
};

/** The only value of this column. */
function only({ tables }: Found, table: string, column: string): unknown {
  const rows = tables.get(table)?.rows ?? [];
  expect(rows, table).toHaveLength(1);
  return rows[0]?.[column];
}

const values = ({ tables }: Found, table: string, column: string) =>
  (tables.get(table)?.rows ?? []).map((row) => row[column]);

type Claim = {
  /** The columns that hold what the sentence tells. */
  columns?: string[];
  /** Fails if the sentence is not true of what was found. */
  holds: (found: Found) => void;
};

/** What backs each sentence of the page, by its name in the language files. */
const claims: Record<string, Claim> = {
  canMembers: {
    columns: [
      "account.user_name",
      "password.account_id",
      "recovery.account_id",
      "member.account_id",
      "member.manager",
      // Who was added, invited or given a role, by whom, with public keys. Signed, not sealed.
      "roster_entry.content",
      "roster_entry.number",
    ],
    holds: (found) => {
      expect(only(found, "account", "user_name")).toBe(typed.userName);
      expect(only(found, "member", "manager")).toBe(1);
      expect(only(found, "member", "account_id")).toEqual(only(found, "account", "id"));
    },
  },
  canTimes: {
    columns: [
      "server.created_at",
      "household.created_at",
      "account.created_at",
      "roster_entry.received_at",
    ],
    holds: (found) => {
      for (const table of ["server", "household", "account"]) {
        expect(only(found, table, "created_at")).toBeGreaterThanOrEqual(found.began);
        expect(only(found, table, "created_at")).toBeLessThanOrEqual(found.ended);
      }
      const change = only(found, "roster_entry", "received_at");
      expect(change).toBe(only(found, "household", "created_at"));
    },
  },
  canSessions: {
    columns: ["session.account_id", "session.device", "session.created_on", "session.last_used_on"],
    holds: (found) => {
      // The phone signed out, and came back.
      expect(values(found, "session", "device").sort()).toEqual([
        "Firefox, Android",
        "Safari, macOS",
      ]);
      // Days, and no times.
      const days = [found.began, found.ended].map((time) => Math.floor(time / 86_400));
      for (const column of ["created_on", "last_used_on"]) {
        for (const day of values(found, "session", column)) {
          expect(days).toContain(day);
        }
      }
    },
  },
  canChanges: {
    // Whose it is, how often it changed, and with which household key it was sealed.
    columns: ["record.slot", "record.version", "record.key_number", "key_lock.key_number"],
    holds: (found) => {
      // The household's and the member's, each filled up to a step of 8 KiB.
      const sizes = values(found, "record", "sealed").map((sealed) => (sealed as Buffer).length);
      expect(sizes).toEqual([8192, 8192]);
      const signedIn = found.asked.filter(
        ({ method, headers }) => method !== "GET" && headers.cookie !== undefined,
      );
      expect(signedIn).not.toEqual([]);
    },
  },
  canDevices: {
    holds: (found) => {
      const facts = [phone, computer, visitor, "en-IE"];
      for (const fact of facts) {
        expect(
          found.asked.some((one) => whole(one).includes(fact)),
          fact,
        ).toBe(true);
        for (const { name, content } of found.files) {
          expect(content.includes(fact), `${fact} in ${name}`).toBe(false);
        }
        expect(found.log).not.toContain(fact);
      }
      // It says that someone asked, and not who.
      expect(found.log).toContain("POST /api/session 401");
      expect(found.log).not.toMatch(/firefox|safari|android|macos/i);
      expect(kept({ ...found, files: [], tables: new Map() }, [typed.userName])).toEqual([]);
      expect(kept(found, [guess.userName, guess.password])).toEqual([]);
    },
  },
  cannotNames: {
    // What is sealed or locked, and what opens nothing by itself.
    columns: [
      "record.sealed",
      "key_lock.locked",
      "roster_entry.signature",
      "roster_entry.second",
      "server.secret",
    ],
    holds: (found) => {
      for (const text of [typed.household, typed.name, typed.zone]) {
        expect(kept(found, [text]), text).toEqual([]);
        expect(sent(found, [text]), text).toEqual([]);
      }
    },
  },
  cannotPassword: {
    // Whoever has them can try passwords against them, as the sentence says.
    columns: [
      "password.work",
      "password.check_value",
      "password.lock",
      "recovery.lock",
      "session.token_hash",
    ],
    holds: (found) => {
      const code = found.recoveryCode.replaceAll("-", "");
      const secrets = [typed.password, found.recoveryCode, code];
      expect(kept(found, secrets)).toEqual([]);
      expect(sent(found, secrets)).toEqual([]);
      const bits = readCode(code);
      expect(bits).toHaveLength(16);
      const places = [...found.files.map(({ content }) => content), ...found.asked.map(whole)];
      expect(places.filter((place) => place.includes(bits))).toEqual([]);
    },
  },
  cannotChoices: {
    holds: ({ asked }) => {
      // The one thing that a browser adds by itself is the cookie of the session.
      const cookies = asked.flatMap(({ headers }) => headers.cookie ?? []);
      expect(cookies).not.toEqual([]);
      expect(cookies.filter((cookie) => !/^__Host-ritournelle=[0-9a-f]{64}$/.test(cookie))).toEqual(
        [],
      );
    },
  },
  trustApp: {
    holds: ({ asked }) => {
      const app = [/^\/$/, /^\/assets\/.*\.js$/, /^\/assets\/worker-.*\.js$/, /\.wasm$/];
      for (const part of app) {
        expect(
          asked.some(({ path }) => part.test(path)),
          `${part}`,
        ).toBe(true);
      }
    },
  },
  trustProxy: {
    // The tests themselves stand there, and read what passes.
    holds: (found) => {
      const asks = found.asked.filter(({ path }) => path === "/api/session/work");
      expect(asks.some(({ body }) => body.includes(typed.userName))).toBe(true);
    },
  },
  optionalNone: {
    // Nothing goes to another company, and no table holds anything that no sentence tells.
    holds: ({ hosts, asked }) => {
      expect([...hosts]).toEqual([asked[0]?.headers.host]);
    },
  },
};

/** Random numbers that stand for something, and the number of the only row. */
const identifiers = [
  "server.id",
  "household.id",
  "account.id",
  "member.id",
  "member.household_id",
  "roster_entry.household_id",
  "key_lock.household_id",
  "key_lock.member_id",
  "record.household_id",
];
/** Where nothing can be yet: nobody can be invited, and no household key can be replaced. */
const notUsedYet = ["invitation", "older_key"];
const emptyColumns = ["key_lock.invitation_id"];

/** The columns that no sentence of the page tells of. */
function untold({ tables }: Found): string[] {
  const told = new Set([
    ...identifiers,
    ...emptyColumns,
    ...Object.values(claims).flatMap(({ columns }) => columns ?? []),
  ]);
  return [...tables]
    .filter(([table]) => !notUsedYet.includes(table))
    .flatMap(([table, { columns }]) => columns.map((column) => `${table}.${column}`))
    .filter((column) => !told.has(column));
}

const test = base.extend<{ server: Server }>({
  server: async ({ browserName: _ }, use) => {
    // It also logs each request, which the hosting guide offers to whoever looks for a problem.
    const server = await serve(undefined, "debug");
    server.put((asked, forward) => {
      asked.headers["x-forwarded-for"] = visitor;
      return forward();
    });
    await use(server);
    await server.remove();
  },
});

const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const press = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).click();

async function open(
  browser: Browser,
  { url }: Server,
  userAgent: string,
  hosts: Set<string>,
): Promise<Page> {
  const context = await browser.newContext({ locale: "en-IE", timezoneId: typed.zone, userAgent });
  context.on("request", (request) => hosts.add(new URL(request.url()).host));
  const page = await context.newPage();
  await page.goto(url);
  return page;
}

/** The first start, and gives the recovery code. */
async function setUp(page: Page, server: Server): Promise<string> {
  await field(page, "Setup code").fill(await server.code());
  await press(page, "Continue");
  await field(page, "Name of the household").fill(typed.household);
  await field(page, "Your name").fill(typed.name);
  await expect(field(page, "Time zone")).toHaveValue(typed.zone);
  await press(page, "Continue");
  await field(page, "User name").fill(typed.userName);
  await field(page, "Password").fill(typed.password);
  await field(page, "The same password again").fill(typed.password);
  await press(page, "Continue");
  await expect(heading(page)).toHaveText("Your recovery code");
  const shown = (await page.locator("[data-recovery-code]").textContent()) ?? "";
  const code = shown.trim().replace(/\s+/g, "-");
  await field(page, "The last 4 characters of the code").fill(code.slice(-4));
  await press(page, "Create the household");
  await expect(heading(page)).toHaveText("Today");
  return code;
}

async function signIn(page: Page, { userName, password }: typeof guess) {
  await field(page, "User name").fill(userName);
  await field(page, "Password").fill(password);
  await press(page, "Sign in");
}

test("what the page says of the server is true of its data, its log and its requests", async ({
  browser,
  server,
}) => {
  test.slow();
  const hosts = new Set<string>();
  const began = Math.floor(Date.now() / 1000);
  const page = await open(browser, server, phone, hosts);
  const recoveryCode = await setUp(page, server);

  // The choices of someone who is signed in.
  await page.goto(`${server.url}/household`);
  await expect(page.getByRole("main")).toContainText(typed.name);
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  const before = server.asked.length;
  await field(page, "Country").selectOption("CH");
  await page.getByRole("radio", { name: "Blackboard" }).check();
  const choices = await page.evaluate(() => JSON.stringify({ ...localStorage }));
  expect(choices).toContain("CH");
  expect(choices).toContain("dark");
  expect(server.asked.slice(before).map(({ path }) => path)).toEqual([]);

  // Out and in again, a stranger who guesses, and a second device.
  await press(page, "Sign out");
  await expect(heading(page)).toHaveText("Welcome back");
  await signIn(page, typed);
  await expect(page.getByRole("main")).toContainText(typed.name);
  const other = await open(browser, server, computer, hosts);
  await signIn(other, guess);
  await expect(other.getByText("The user name or the password is wrong.")).toBeVisible();
  await signIn(other, typed);
  await expect(heading(other)).toHaveText("Today");

  // The page shows these sentences, and no other.
  await other.goto(`${server.url}/server-knows`);
  await expect(heading(other)).toHaveText("What this server knows");
  const texts: Record<string, string> = english;
  const sentences = Object.keys(claims).map((name) => texts[`serverKnows.${name}`]);
  const shown = await other.getByRole("main").getByRole("listitem").allTextContents();
  expect(shown.toSorted()).toEqual(sentences.toSorted());

  await server.stop();
  const found: Found = {
    ...read(server.data),
    log: server.log(),
    asked: server.asked,
    hosts,
    recoveryCode,
    began,
    ended: Math.ceil(Date.now() / 1000),
  };
  expect(untold(found)).toEqual([]);
  for (const table of notUsedYet) {
    expect(found.tables.get(table)?.rows, table).toEqual([]);
  }
  expect(values(found, "key_lock", "invitation_id")).toEqual([null]);
  for (const [name, { holds }] of Object.entries(claims)) {
    await test.step(name, () => holds(found));
  }

  // All this would prove nothing if the search did not see what is there: a name where it should
  // not be, and something new that no sentence tells.
  expect(kept(found, [typed.userName])).toContain("account.user_name");
  const database = new DatabaseSync(join(server.data, "ritournelle.sqlite"));
  database.prepare("UPDATE session SET device = ?").run(`The phone of ${typed.name}`);
  database.exec("ALTER TABLE member ADD COLUMN birthday TEXT");
  database.close();
  const spoilt = {
    ...found,
    ...read(server.data),
    log: `${found.log}\nWelcome, ${typed.name}.`,
  };
  expect(kept(spoilt, [typed.name])).toEqual(
    expect.arrayContaining(["ritournelle.sqlite", "session.device", "the log"]),
  );
  expect(() => claims.cannotNames?.holds(spoilt)).toThrow(typed.name);
  expect(untold(spoilt)).toEqual(["member.birthday"]);
});
