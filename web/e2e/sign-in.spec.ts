// Signing in, against a real server of its own for each test.
import { expect, type Page } from "@playwright/test";
import { answerWith, lilas, test } from "./households.ts";
import {
  asksHousehold,
  asksSession,
  computer,
  fillIn,
  gate,
  heading,
  lookAgain,
  noteScreens,
  openAt,
  password,
  phone,
  said,
  signsIn,
  submit,
  userName,
} from "./session-tools.ts";

for (const viewport of [phone, computer]) {
  test(`someone signs in, and is where they wanted to go, ${viewport.width} px`, async ({
    server,
    stranger,
  }) => {
    const page = await openAt(stranger, server, "/chores");
    await page.setViewportSize(viewport);
    await expect(heading(page)).toHaveText("Welcome back");
    // As a phone writes it: a capital, and a space after its suggestion.
    await fillIn(page, "Léa ", lilas.password);
    await submit(page).click();
    await expect(heading(page)).toHaveText("Chores");
    await expect(heading(page)).toBeFocused();
    await expect(page).toHaveURL(`${server.url}/chores`);
    await expect(page).toHaveTitle("Chores – Ritournelle");
    await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
    await expect(page.getByRole("main")).toContainText("Rue des Lilas");
    // Once for the sign-in: the household that came with it is not asked for again.
    expect(server.asked.filter(asksHousehold)).toHaveLength(1);
    await page.reload();
    await expect(heading(page)).toHaveText("Household");
  });
}

test("someone signs in with the keyboard alone", async ({ server, stranger }) => {
  const page = await openAt(stranger, server);
  await expect(heading(page)).toBeVisible();
  for (let step = 0; step < 4; step += 1) {
    await page.keyboard.press("Tab");
  }
  await page.keyboard.type(lilas.userName);
  await page.keyboard.press("Tab");
  await page.keyboard.type("not the password");
  await page.keyboard.press("Enter");
  await expect(password(page)).toHaveAttribute("aria-invalid", "true");
  await expect(password(page)).toBeFocused();
  await page.keyboard.type(lilas.password);
  await page.keyboard.press("Enter");
  await expect(heading(page)).toHaveText("Today");
  await expect(heading(page)).toBeFocused();
});

test("a wrong user name and a wrong password are told in the same way", async ({
  server,
  stranger,
}) => {
  const page = await openAt(stranger, server);
  const told: unknown[] = [];
  for (const [name, secret] of [
    [lilas.userName, "not the password"],
    ["nobody", lilas.password],
  ] as const) {
    await fillIn(page, name, secret);
    await submit(page).click();
    await expect(password(page)).toHaveValue("");
    await expect(password(page)).toBeFocused();
    await expect(userName(page)).toHaveValue(name);
    told.push(
      await page.locator("input").evaluateAll((fields) =>
        fields.map((field) => ({
          invalid: field.getAttribute("aria-invalid"),
          words: document.getElementById(field.getAttribute("aria-describedby") ?? "")?.textContent,
        })),
      ),
    );
    // The field says it, so nothing else on the page says it a second time.
    await expect(said(page)).toBeEmpty();
    await expect(page.getByText("The user name or the password is wrong.")).toHaveCount(1);
  }
  const both = { invalid: "true", words: "The user name or the password is wrong." };
  expect(told).toEqual([
    [both, both],
    [both, both],
  ]);
  // The message is about the last try, and goes with the next one.
  await fillIn(page, lilas.userName, `${lilas.password} `);
  await submit(page).click();
  await expect(said(page)).toHaveText("The password began or ended with a space. Was that meant?");
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(heading(page)).toHaveText("Today");
});

test("after too many tries the time left is said, and the button comes back", async ({
  server,
  stranger,
}) => {
  server.put(async (asked, forward) => {
    if (!signsIn(asked)) {
      return forward();
    }
    const answer = answerWith(429, "application/json", '{"error":"wait"}');
    return { ...answer, headers: { ...answer.headers, "retry-after": "30" } };
  });
  const page = await stranger.newPage();
  await page.clock.install();
  await page.goto(server.url);
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(said(page)).toHaveText("Too many tries with this user name. Please wait a little.");
  const left = page.getByText(/^You can try again in/);
  await expect(left).toHaveText(/ (30|29) seconds\.$/);
  // It changes each second, so a screen reader must not say it each time.
  expect(await left.evaluate((it) => it.closest("[role=status], [role=alert]"))).toBeNull();
  await expect(submit(page)).toHaveAttribute("aria-disabled", "true");
  await expect(password(page)).toHaveValue(lilas.password);
  const before = server.asked.length;
  await submit(page).click({ force: true });
  await password(page).press("Enter");
  await page.clock.runFor(20_000);
  await expect(left).toHaveText(/ (10|9) seconds\.$/);
  // A laptop that slept meanwhile counts the time that has passed.
  await page.clock.fastForward(60_000);
  await expect(left).toHaveCount(0);
  await expect(said(page)).toHaveText("You can try again now.");
  await expect(submit(page)).not.toHaveAttribute("aria-disabled");
  expect(server.asked).toHaveLength(before);
  server.put((_, forward) => forward());
  await submit(page).click();
  await expect(heading(page)).toHaveText("Today");
});

test("too many tries with one user name do not keep another one out", async ({
  server,
  stranger,
}) => {
  server.put(async (asked, forward) => {
    if (!signsIn(asked)) {
      return forward();
    }
    const answer = answerWith(429, "application/json", '{"error":"wait"}');
    return { ...answer, headers: { ...answer.headers, "retry-after": "30" } };
  });
  const page = await openAt(stranger, server);
  await fillIn(page, "noé", "not the password");
  await submit(page).click();
  const left = page.getByText(/^You can try again in/);
  await expect(left).toBeVisible();
  server.put((_, forward) => forward());

  await userName(page).fill(lilas.userName);
  await expect(left).toHaveCount(0);
  await expect(said(page)).toBeEmpty();
  await expect(submit(page)).not.toHaveAttribute("aria-disabled");
  // The first one still has to wait, however it is written.
  await userName(page).fill("NOÉ ");
  await expect(left).toBeVisible();
  await expect(said(page)).toHaveText("Too many tries with this user name. Please wait a little.");
  await expect(submit(page)).toHaveAttribute("aria-disabled", "true");

  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(heading(page)).toHaveText("Today");
});

test("without the server the password stays in its field", async ({ server, stranger }) => {
  const page = await openAt(stranger, server);
  await expect(heading(page)).toHaveText("Welcome back");
  await fillIn(page, lilas.userName, lilas.password);
  await server.stop();
  await submit(page).click();
  await expect(said(page)).toHaveText(
    "The server does not answer. Check your connection, or tell the person who runs the server.",
  );
  await expect(password(page)).toHaveValue(lilas.password);
  await expect(password(page)).not.toHaveAttribute("aria-invalid");
  await expect(submit(page)).toBeFocused();
  await server.restart();
  await submit(page).click();
  await expect(heading(page)).toHaveText("Today");
});

test("a second tap does nothing, and the screen says what goes on", async ({
  server,
  stranger,
}) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    if (signsIn(asked)) {
      await open;
    }
    return forward();
  });
  const page = await openAt(stranger, server);
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).dblclick();
  await expect(said(page)).toHaveText("Signing in… This can take a few seconds.");
  await expect(submit(page)).toHaveAttribute("aria-disabled", "true");
  await submit(page).click({ force: true });
  await password(page).press("Enter");
  // What is being sent stays what is in the fields.
  await expect(userName(page)).toHaveAttribute("readonly");
  await expect.poll(() => server.asked.filter(signsIn)).toHaveLength(1);
  release();
  await expect(heading(page)).toHaveText("Today");
  expect(server.asked.filter(signsIn)).toHaveLength(1);
});

test("whoever is signed in never sees the sign-in screen", async ({ page, server }) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    await (asked.path.startsWith("/api/") && open);
    return forward();
  });
  const seen = await noteScreens(page);
  await page.goto("/calendar");
  await expect(heading(page)).toHaveText("Calendar");
  release();
  await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  const screens = await seen();
  expect(screens).toContain("nav");
  expect(screens).not.toContain("form");
  expect(screens).not.toContain("Welcome back");
});

test("whoever is not signed in never sees the areas, and waits without a claim", async ({
  server,
  stranger,
}) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    await (asksSession(asked) && open);
    return forward();
  });
  const page = await stranger.newPage();
  const seen = await noteScreens(page);
  await page.goto(`${server.url}/calendar`);
  await expect(page.getByRole("banner")).toBeVisible();
  // Only the frame at first, and after a moment what is awaited.
  expect(await seen()).toEqual([]);
  await expect(page.getByRole("main").getByRole("status")).toHaveText("Waiting for the server…");
  release();
  await expect(heading(page)).toHaveText("Welcome back");
  expect(await seen()).toEqual(["Waiting for the server…", "Welcome back", "form"]);
});

for (const [how, again] of [
  ["a tap", (page: Page) => page.getByRole("button", { name: "Try again" }).click()],
  ["being online again", (page: Page) => page.evaluate(() => dispatchEvent(new Event("online")))],
  ["being looked at again", lookAgain],
] as const) {
  test(`without the server the screen says so, and goes on after ${how}`, async ({
    server,
    stranger,
  }) => {
    let answers = false;
    server.put((asked, forward) =>
      asked.path.startsWith("/api/") && !answers ? Promise.resolve(null) : forward(),
    );
    const page = await openAt(stranger, server);
    await expect(heading(page)).toHaveText("The app cannot open yet");
    await expect(page.getByRole("main")).toContainText("The server does not answer.");
    await expect(page.getByRole("navigation")).toHaveCount(0);
    // About needs no server.
    await page.getByRole("link", { name: "About" }).click();
    await expect(heading(page)).toHaveText("About");
    await page.goBack();
    await expect(heading(page)).toHaveText("The app cannot open yet");
    // Still nothing: it stays, and asks no more by itself.
    const before = server.asked.filter(asksSession).length;
    await again(page);
    await expect.poll(() => server.asked.filter(asksSession)).toHaveLength(before + 1);
    await expect(page.getByRole("button", { name: "Try again" })).not.toHaveAttribute(
      "aria-disabled",
    );
    await page.waitForTimeout(300);
    expect(server.asked.filter(asksSession)).toHaveLength(before + 1);
    answers = true;
    await again(page);
    await expect(heading(page)).toHaveText("Welcome back");
  });
}
