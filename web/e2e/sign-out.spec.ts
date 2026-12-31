// Signing out, and what is left of it, against a real server of its own for each test.
import { expect } from "@playwright/test";
import { lilas, newStranger, test } from "./households.ts";
import {
  asks,
  asksHousehold,
  changeWorker,
  computer,
  fakes,
  fillIn,
  gate,
  heading,
  impatient,
  leftBehind,
  lookAgain,
  phone,
  problem,
  said,
  submit,
  wait,
} from "./session-tools.ts";

for (const viewport of [phone, computer]) {
  test(`signing out takes everything away, in every tab, ${viewport.width} px`, async ({
    page,
    context,
    server,
  }) => {
    await page.setViewportSize(viewport);
    const other = await context.newPage();
    await other.goto("/household");
    await expect(other.getByRole("main")).toContainText("Rue des Lilas");
    await page.goto("/household");
    const main = page.getByRole("main");
    await expect(main).toContainText("You will need your password to come back.");
    await main.getByRole("button", { name: "Sign out" }).click();
    for (const tab of [page, other]) {
      await expect(heading(tab)).toHaveText("Welcome back");
      await expect(tab.locator("body")).not.toContainText("Rue des Lilas");
      await expect(tab.getByRole("navigation")).toHaveCount(0);
    }
    await expect(heading(page)).toBeFocused();
    expect(await leftBehind(page)).toEqual({ member: null, storage: {} });
    expect(await context.cookies()).toEqual([]);
    expect(server.asked.filter(asks("DELETE", "/api/session"))).toHaveLength(1);

    // Whoever comes next sees where they are, also in the other tab.
    await fillIn(page, lilas.userName, lilas.password);
    await submit(page).click();
    for (const tab of [page, other]) {
      await expect(tab.getByRole("main")).toContainText("Rue des Lilas");
    }
  });
}

test("signing out without the server says what is left of it", async ({ page, server }) => {
  await page.goto("/");
  await expect(heading(page)).toHaveText("Today");
  await server.stop();
  await lookAgain(page);
  await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(heading(page)).toHaveText("Welcome back");
  await expect(page.getByRole("main")).toContainText("But the server could not be told");
  // It stays until the next try to sign in.
  await page.waitForTimeout(300);
  await expect(page.getByRole("main")).toContainText("But the server could not be told");
  expect(await leftBehind(page)).toMatchObject({ member: null });
  await server.restart();
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(heading(page)).toHaveText("Household");
});

test("a browser that does not delete the keys says so, and asks for no password", async ({
  page,
}) => {
  const giveUp = await changeWorker(
    page,
    "IDBObjectStore.prototype.delete = () => { throw new DOMException('Refused.'); };",
  );
  await page.goto("/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  await page.getByRole("button", { name: "Sign out" }).click();
  const expectLeft = async () => {
    await expect(heading(page)).toHaveText("Something is left on this device");
    await expect(page.getByRole("main")).toContainText("the browser did not delete");
    // Nobody can sign in here before.
    await expect(page.locator("form")).toHaveCount(0);
    await expect(page.locator("body")).not.toContainText("Rue des Lilas");
  };
  await expectLeft();
  await expect(page).toHaveTitle("Something is left on this device – Ritournelle");
  // The keeper says that someone is signed in, which leads nowhere.
  await lookAgain(page);
  await page.waitForTimeout(300);
  await expectLeft();
  const again = page.getByRole("button", { name: "Load the page again" });
  await again.click();
  await expectLeft();
  // Once the browser does it, everything is as after any sign-out.
  await giveUp();
  await again.click();
  await expect(page.locator("form")).toBeVisible();
  expect(await leftBehind(page)).toMatchObject({ member: null });
});

test("with a storage that cannot be read, signing out is the way on, in every tab", async ({
  page,
  context,
}) => {
  const other = await context.newPage();
  for (const tab of [page, other]) {
    await changeWorker(
      tab,
      "IDBObjectStore.prototype.get = () => { throw new DOMException('Refused.'); };",
    );
    await tab.goto("/");
    await expect(problem(tab)).toContainText("Something went wrong here.");
  }
  await problem(page).getByRole("button", { name: "Sign out" }).click();
  for (const tab of [page, other]) {
    await expect(heading(tab)).toHaveText("Welcome back");
  }
  // It stays so, though the keeper cannot tell that nobody is signed in.
  await page.waitForTimeout(500);
  for (const tab of [page, other]) {
    await lookAgain(tab);
    await expect(tab.locator("form")).toBeVisible();
    await expect(tab.getByRole("navigation")).toHaveCount(0);
  }
});

test("whoever signs out while the household opens is not told that it was ended", async ({
  page,
  server,
}) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    const answer = await forward();
    await (asksHousehold(asked) && open);
    return answer;
  });
  await page.goto("/household");
  await expect.poll(() => server.asked.filter(asksHousehold)).toHaveLength(1);
  await page.getByRole("button", { name: "Sign out" }).click();
  // The keeper waits a few seconds for what is under way.
  await expect(heading(page)).toHaveText("Welcome back", { timeout: 10_000 });
  release();
  await page.waitForTimeout(500);
  await expect(heading(page)).toHaveText("Welcome back");
  await expect(page.getByText("This device is not signed in any more.")).toHaveCount(0);
});

test("a sign-out that did not happen is told beside its button", async ({ page }) => {
  await fakes(page, { signOut: { failure: "failed" } });
  await page.goto("/household");
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByText("Something went wrong here.")).toBeVisible();
  await expect(heading(page)).toHaveText("Household");
  await expect(page.getByRole("button", { name: "Sign out" })).not.toHaveAttribute("aria-disabled");
});

test("a session that is over leads to the sign-in screen, and back", async ({
  page,
  server,
  browser,
}) => {
  await page.goto("/household");
  // The areas are there before the household is, and a session that ends meanwhile is told at once.
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  await page.getByRole("navigation").getByRole("link", { name: "History" }).click();
  await expect(heading(page)).toHaveText("History");
  // Ended elsewhere, with the same cookie.
  const cookies = await page.context().cookies();
  const elsewhere = await newStranger(browser);
  await elsewhere.addCookies(cookies);
  const status = await elsewhere.request
    .delete(`${server.url}/api/session`, { headers: { origin: server.url } })
    .then((answer) => answer.status());
  expect(status).toBe(204);
  await elsewhere.close();

  await page.reload();
  await expect(heading(page)).toHaveText("Welcome back");
  await expect(page.getByRole("main")).toContainText("This device is not signed in any more.");
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(heading(page)).toHaveText("History");
});

for (const [how, endless] of [
  ["late", false],
  ["never", true],
] as const) {
  test(`whoever signs in again stays in, though the sign-out before is answered ${how}`, async ({
    page,
    context,
    server,
  }) => {
    test.setTimeout(60_000);
    await changeWorker(page, impatient);
    const ends = asks("DELETE", "/api/session");
    let opened = 0;
    let ended = 0;
    server.put(async (asked, forward) => {
      const answer = await forward();
      if (asksHousehold(asked)) {
        opened += 1;
        // The first is slow, so that signing out does not wait for it.
        await (opened === 1 && wait(1_500));
      } else if (ends(asked)) {
        ended += 1;
        await (ended === 1 && wait(endless ? 20_000 : 2_000));
      }
      return answer;
    });
    await page.goto("/household");
    await expect.poll(() => opened).toBe(1);
    await page.getByRole("button", { name: "Sign out" }).click();
    await expect(heading(page)).toHaveText("Welcome back");
    await fillIn(page, lilas.userName, lilas.password);
    await submit(page).click();
    const member = page.locator("[data-member]");
    await expect(member).toHaveText(["Léa"], { timeout: 20_000 });
    // Longer than every answer and every wait of before.
    await wait(4_500);
    await expect(member).toHaveText(["Léa"]);
    expect(await context.cookies()).toHaveLength(1);
    await page.reload();
    await expect(member).toHaveText(["Léa"]);
    await expect(problem(page)).toHaveCount(0);
  });
}

test("the server that does not hear of a sign-out is told about at once, and nothing moves", async ({
  page,
  server,
}) => {
  await changeWorker(page, impatient);
  await page.goto("/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  server.put(async (asked, forward) => {
    if (asks("DELETE", "/api/session")(asked)) {
      await wait(20_000);
    }
    return forward();
  });
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(heading(page)).toHaveText("Welcome back");
  expect(await leftBehind(page)).toMatchObject({ member: null });
  const places = () =>
    page
      .locator("main :is(input, button)")
      .evaluateAll((all) => all.map((element) => element.getBoundingClientRect().top));
  const before = await places();
  await expect(said(page)).toHaveText(
    "You are signed out on this device. The server is still being told.",
  );
  expect(await places()).toEqual(before);
  await expect(said(page)).toContainText("But the server could not be told");
  expect(await places()).toEqual(before);
});

test("keys that were not deleted are told in every tab", async ({ page, context }) => {
  const other = await context.newPage();
  for (const tab of [page, other]) {
    await changeWorker(
      tab,
      "IDBObjectStore.prototype.delete = () => { throw new DOMException('Refused.'); };",
    );
    await tab.goto("/household");
    await expect(tab.getByRole("main")).toContainText("Rue des Lilas");
  }
  await page.getByRole("button", { name: "Sign out" }).click();
  for (const tab of [page, other]) {
    await expect(heading(tab)).toHaveText("Something is left on this device");
    await expect(tab.locator("body")).not.toContainText("Rue des Lilas");
  }
});

test("a session that is over is told with its reason in every tab", async ({ page, context }) => {
  const other = await context.newPage();
  for (const tab of [page, other]) {
    await tab.goto("/household");
    await expect(tab.getByRole("main")).toContainText("Rue des Lilas");
  }
  const { origin } = new URL(page.url());
  await context.request.delete(`${origin}/api/session`, { headers: { origin } });
  await page.reload();
  for (const tab of [page, other]) {
    await expect(heading(tab)).toHaveText("Welcome back");
    await expect(said(tab)).toHaveText(
      "This device is not signed in any more. Sign in to see your household.",
    );
  }
});

for (const event of ["visibilitychange", "pageshow"] as const) {
  test(`a tab that missed the word of a sign-out notices it when it is seen again: ${event}`, async ({
    page,
    context,
    server,
  }) => {
    // As a page that was put away: no word of another tab reaches it.
    await page.addInitScript(() => {
      const { prototype } = BroadcastChannel;
      Object.defineProperty(prototype, "onmessage", { set: () => {} });
    });
    await page.goto("/household");
    await expect(page.getByRole("main")).toContainText("Rue des Lilas");
    const other = await context.newPage();
    await other.goto("/household");
    await other.getByRole("button", { name: "Sign out" }).click();
    await expect(heading(other)).toHaveText("Welcome back");
    await expect(page.getByRole("main")).toContainText("Rue des Lilas");
    const before = server.asked.length;
    const seenAgain = () =>
      page.evaluate((event) => {
        if (event === "pageshow") {
          window.dispatchEvent(new PageTransitionEvent(event, { persisted: true }));
        } else {
          document.dispatchEvent(new Event(event));
        }
      }, event);
    await seenAgain();
    await expect(heading(page)).toHaveText("Welcome back");
    await expect(page.locator("body")).not.toContainText("Rue des Lilas");
    // The device itself says so.
    expect(server.asked).toHaveLength(before);

    // The same the other way.
    await fillIn(other, lilas.userName, lilas.password);
    await submit(other).click();
    await expect(other.getByRole("main")).toContainText("Rue des Lilas");
    await seenAgain();
    await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  });
}

test("a device whose choices were cleared stays signed in", async ({ page }) => {
  await page.goto("/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  // The mark goes with them, and the keys are still there.
  await page.evaluate(() => localStorage.clear());
  await lookAgain(page);
  await wait(500);
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  await page.reload();
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
});
