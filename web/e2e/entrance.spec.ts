// What someone sees who is not signed in: the sign-in screen at every address, and the two pages
// that need no account. Nothing here signs in: that is in `sign-in.spec.ts`.
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";
import { answerInstead } from "./fake-keeper.ts";
import { test } from "./signed-in.ts";

test.use({ signedIn: false });

const phone = { width: 360, height: 740 };
const computer = { width: 1280, height: 800 };

const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const userName = (page: Page) => page.getByRole("textbox", { name: "User name" });
const password = (page: Page) => page.getByLabel("Password", { exact: true });
const submit = (page: Page) => page.getByRole("button", { name: "Sign in", exact: true });

test("every address shows the sign-in screen, and nothing of the areas", async ({ page }) => {
  for (const { path } of [...screenList, { path: "/nowhere" }]) {
    if (["/about", "/server-knows"].includes(path)) {
      continue;
    }
    await page.goto(path);
    await expect(heading(page), path).toHaveText("Welcome back");
    await expect(page).toHaveTitle("Sign in – Ritournelle");
    await expect(page).toHaveURL(new RegExp(`:\\d+${path}$`));
    await expect(page.getByRole("navigation")).toHaveCount(0);
    // Nothing takes the focus when the app opens.
    await expect(page.locator("body")).toBeFocused();
  }
});

for (const viewport of [phone, computer]) {
  test(`the two pages that need no account lead back, ${viewport.width} px`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/calendar");
    for (const name of ["About", "What this server knows"]) {
      await page.getByRole("link", { name }).click();
      await expect(heading(page)).toHaveText(name);
      await expect(heading(page)).toBeFocused();
      await expect(page).toHaveTitle(`${name} – Ritournelle`);
      await expect(page.getByRole("navigation")).toHaveCount(0);
      await page.getByRole("link", { name: "Back to sign-in" }).click();
      await expect(heading(page)).toHaveText("Welcome back");
      await expect(heading(page)).toBeFocused();
    }
    await page.goto("/about");
    await expect(heading(page)).toHaveText("About");
    await page.getByRole("link", { name: "Ritournelle" }).click();
    await expect(heading(page)).toHaveText("Welcome back");
  });
}

for (const [locale, words] of [
  [
    "en-US",
    {
      invitation: "New here? You need an invitation from a household.",
      forgot: "Forgot your password?",
      help: "In this version, nothing but the password opens your household, and nobody can reset it.",
      later: "A reset link from a manager and your recovery code will do that",
    },
  ],
  [
    "fr-FR",
    {
      invitation: "Nouveau ici ? Il vous faut l’invitation d’un foyer.",
      forgot: "Mot de passe oublié ?",
      help: "Dans cette version, seul le mot de passe ouvre votre foyer, et personne ne peut le réinitialiser.",
      later: "Un lien de réinitialisation donné par un responsable et votre code de secours",
    },
  ],
] as const) {
  test.describe(`in ${locale}`, () => {
    test.use({ locale });

    test("the screen says how to get in, and offers no way to register", async ({ page }) => {
      await page.goto("/");
      const main = page.getByRole("main");
      await expect(main).toContainText(words.invitation);
      // One button that sends something, one that shows the password, and nothing else to press.
      await expect(main.getByRole("button")).toHaveCount(2);
      const help = main.getByText(words.help);
      await expect(help).toBeHidden();
      await main.getByText(words.forgot).click();
      await expect(help).toBeVisible();
      await expect(help).toContainText(words.later);
    });
  });
}

test("a password manager and a phone's keyboard know the fields", async ({ page }) => {
  await page.goto("/");
  for (const [name, value] of [
    ["autocomplete", "username"],
    ["autocapitalize", "none"],
    ["autocorrect", "off"],
    ["spellcheck", "false"],
  ] as const) {
    await expect(userName(page)).toHaveAttribute(name, value);
  }
  await expect(password(page)).toHaveAttribute("autocomplete", "current-password");
  await expect(password(page)).toHaveAttribute("type", "password");
  // Shown as text, it must not go to a spelling service.
  await expect(password(page)).toHaveAttribute("spellcheck", "false");
  await expect(password(page)).toHaveAttribute("autocapitalize", "none");
  // Whatever goes wrong, a form of this kind never puts what is in it into an address.
  await expect(page.locator("form")).toHaveAttribute("method", "post");
});

test("the password can be shown and hidden", async ({ page }) => {
  await page.goto("/");
  await password(page).fill("sesame");
  const show = page.getByRole("button", { name: "Show password" });
  await expect(show).toHaveAttribute("aria-pressed", "false");
  await show.click();
  await expect(show).toHaveAttribute("aria-pressed", "true");
  await expect(password(page)).toHaveAttribute("type", "text");
  await expect(password(page)).toHaveValue("sesame");
  await show.click();
  await expect(show).toHaveAttribute("aria-pressed", "false");
  await expect(password(page)).toHaveAttribute("type", "password");
});

test("Caps Lock is told while the password is typed", async ({ page }) => {
  await page.goto("/");
  /** A key as a browser reports it with Caps Lock on or off, which the harness cannot set. */
  const press = (on: boolean) =>
    password(page).evaluate((field, on) => {
      const key = { bubbles: true, key: "A", modifierCapsLock: on };
      field.dispatchEvent(new KeyboardEvent("keydown", key));
    }, on);
  const told = page.getByText("Caps Lock is on.");
  await press(false);
  await expect(told).toHaveCount(0);
  await press(true);
  await expect(told).toBeVisible();
  await press(false);
  await expect(told).toHaveCount(0);
  // A password manager fills in without a key, and its events have none of this.
  await password(page).evaluate((field) => {
    field.dispatchEvent(new Event("keydown", { bubbles: true }));
  });
  await expect(submit(page)).toBeVisible();
});

/** Where everything stands on the screen. */
async function places(page: Page) {
  const parts = page.locator("main :is(h1, label, input, button, summary, details + p)");
  await expect(parts).toHaveCount(9);
  await page.evaluate(() => document.fonts.ready);
  return parts.evaluateAll((all) => all.map((element) => element.getBoundingClientRect().top));
}

for (const [locale, viewport] of [
  ["en-US", phone],
  ["fr-FR", phone],
  ["en-US", computer],
] as const) {
  test.describe(`in ${locale}`, () => {
    test.use({ locale, viewport });

    test(`nothing moves when a message appears, ${viewport.width} px`, async ({ page }) => {
      await page.goto("/");
      const before = await places(page);
      const send = page.locator("main button[type=submit]");
      const [name, secret] = [page.locator("input").first(), page.locator("input").nth(1)];
      await send.click();
      await expect(name).toHaveAttribute("aria-invalid", "true");
      expect(await places(page), "no user name").toEqual(before);
      await name.fill("léa");
      await send.click();
      await expect(secret).toHaveAttribute("aria-invalid", "true");
      expect(await places(page), "no password").toEqual(before);
      await name.fill("l@éa");
      await secret.fill("x");
      await send.click();
      await expect(name).toHaveAttribute("aria-invalid", "true");
      expect(await places(page), "no such user name").toEqual(before);
      for (const failure of ["wrong", "wait", "unreachable", "failed"] as const) {
        const other = await page.context().newPage();
        await answerInstead(other, { state: "signedOut", signIn: { failure, seconds: 30 } });
        await other.goto("/");
        await other.locator("input").first().fill("léa");
        await other.locator("input").nth(1).fill("x");
        await other.locator("main button[type=submit]").click();
        await expect(
          other.locator("main [role=status]:not(:empty), main [aria-invalid=true]").first(),
        ).toBeVisible();
        await expect(other.locator("input").first()).not.toHaveAttribute("readonly");
        expect(await places(other), failure).toEqual(before);
        await other.close();
      }
    });
  });
}

/** What a screen reader says of a field besides its name. */
const describedBy = (page: Page, field: "User name" | "Password") =>
  page.getByLabel(field, { exact: true }).evaluate((element) => {
    const ids = element.getAttribute("aria-describedby") ?? "";
    return ids
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent ?? "")
      .join(" ");
  });

test("an empty or impossible field is told, and gets the focus", async ({ page }) => {
  const sent: string[] = [];
  page.on("request", (request) => {
    if (request.method() !== "GET") {
      sent.push(request.url());
    }
  });
  await page.goto("/");
  await submit(page).click();
  await expect(userName(page)).toBeFocused();
  await expect(userName(page)).toHaveAttribute("aria-invalid", "true");
  await expect(password(page)).not.toHaveAttribute("aria-invalid");
  expect(await describedBy(page, "User name")).toBe("Enter your user name.");

  // Spaces alone are none.
  await userName(page).fill("  ");
  await page.keyboard.press("Enter");
  await expect(userName(page)).toBeFocused();
  await userName(page).fill("léa");
  await page.keyboard.press("Enter");
  await expect(password(page)).toBeFocused();
  await expect(password(page)).toHaveAttribute("aria-invalid", "true");
  await expect(userName(page)).not.toHaveAttribute("aria-invalid");
  expect(await describedBy(page, "Password")).toBe("Enter your password.");
  expect(await describedBy(page, "User name")).toBe("");

  // Only the shared rules know that this can be no user name.
  await userName(page).fill("l@éa");
  await password(page).fill("sesame");
  await page.keyboard.press("Enter");
  await expect(userName(page)).toBeFocused();
  expect(await describedBy(page, "User name")).toBe("Use only letters, digits and . _ or -.");
  await expect(password(page)).toHaveValue("sesame");
  // The field says it, so no other part of the page does.
  for (const status of await page.getByRole("status").all()) {
    await expect(status).toBeEmpty();
  }
  expect(sent).toEqual([]);
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`a message has no accessibility fault, ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await answerInstead(page, { state: "signedOut", signIn: { failure: "wrong" } });
    await page.goto("/");
    await userName(page).fill("léa");
    await password(page).fill(" x");
    await submit(page).click();
    await expect(password(page)).toHaveAttribute("aria-invalid", "true");
    await page.getByText("Forgot your password?").click();
    const { violations } = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    expect(violations).toEqual([]);
  });
}

for (const viewport of [phone, computer]) {
  test(`the language and the display are within reach, ${viewport.width} px`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.emulateMedia({ colorScheme: "dark" });
    await page.goto("/");
    const language = page.getByRole("banner").getByRole("combobox", { name: "Language" });
    // It shows the language that is on the screen, by its own name.
    await expect(language.locator("option:checked")).toHaveText("English");
    await expect(language).toBeInViewport();
    await language.selectOption({ label: "Français" });
    await expect(heading(page)).toHaveText("Bon retour");
    await expect(page.locator("html")).toHaveAttribute("lang", "fr");
    await expect(page).toHaveTitle("Se connecter – Ritournelle");
    await page.reload();
    await expect(heading(page)).toHaveText("Bon retour");
    await page.getByRole("button", { name: "Passer au tableau blanc" }).click();
    await expect(page.locator("body")).toHaveCSS("background-color", "rgb(255, 255, 255)");
  });
}

test("everything can be reached with the keyboard, in the order of the screen", async ({
  page,
}) => {
  await page.goto("/");
  await expect(heading(page)).toBeVisible();
  const focused = page.locator(":focus");
  for (const next of [
    page.getByRole("link", { name: "Ritournelle" }),
    page.getByRole("combobox", { name: "Language" }),
    page.getByRole("button", { name: /^Switch to/ }),
    userName(page),
    password(page),
    page.getByRole("button", { name: "Show password" }),
    submit(page),
    page.getByText("Forgot your password?"),
    page.getByRole("link", { name: "About" }),
    page.getByRole("link", { name: "What this server knows" }),
  ]) {
    await page.keyboard.press("Tab");
    await expect(next).toBeFocused();
    await expect(focused).toHaveCSS("outline-style", "solid");
  }
});
