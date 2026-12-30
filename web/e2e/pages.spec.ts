// The two plain pages, linked from Household: About and What this server knows.
import { expect, type Page } from "@playwright/test";
import { namedSource as named } from "./households.ts";
import { test } from "./signed-in.ts";

const project = "https://github.com/VKrebs/ritournelle";

const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const main = (page: Page) => page.getByRole("main");

const pages = {
  "en-US": {
    about: "About",
    licence: "Ritournelle is free software under the GNU Affero General Public License, version 3.",
    source: "Source code of this version",
    knows: "What this server knows",
    household: "Household",
    version: /^Version \d+\.\d+\.\d+-dev$/,
    sections: [
      [
        "What it can read",
        [
          "The network address, browser and language of each device, and what it asks for, while the server answers it. Its log says nothing of who asked.",
          "When it was set up, each user name, how many members the household has and who manages it, and which kinds of device are signed in, with the day of their last use.",
        ],
      ],
      [
        "What it cannot read",
        [
          "The names of your household and its members, its settings, and your password. Names and settings are sealed on your device before they are sent, and the password never leaves it.",
          "Your choices of appearance, dates and numbers, which stay on this device.",
        ],
      ],
      ["What optional features change", ["There are none yet."]],
    ],
    proxy: "A hosting company or a proxy in front of the server also sees the network addresses.",
  },
  "fr-FR": {
    about: "À propos",
    licence:
      "Ritournelle est un logiciel libre, sous licence publique générale GNU Affero, version 3.",
    source: "Code source de cette version",
    knows: "Ce que sait ce serveur",
    household: "Foyer",
    version: /^Version \d+\.\d+\.\d+-dev$/,
    sections: [
      [
        "Ce qu’il peut lire",
        [
          "L’adresse réseau, le navigateur et la langue de chaque appareil, et ce qu’il demande, pendant que le serveur lui répond. Son journal ne dit rien de qui a demandé.",
          "Le moment de son installation, chaque nom d’utilisateur, combien de membres compte le foyer et qui le gère, et quels types d’appareils sont connectés, avec le jour de leur dernière utilisation.",
        ],
      ],
      [
        "Ce qu’il ne peut pas lire",
        [
          "Le nom de votre foyer et de ses membres, ses réglages, et votre mot de passe. Les noms et les réglages sont scellés sur votre appareil avant l’envoi, et le mot de passe ne le quitte jamais.",
          "Vos choix d’apparence, de dates et de nombres, qui restent sur cet appareil.",
        ],
      ],
      ["Ce que changent les fonctions facultatives", ["Il n’y en a pas encore."]],
    ],
    proxy:
      "Un hébergeur ou un serveur intermédiaire placé devant ce serveur voit aussi les adresses réseau.",
  },
} as const;

for (const locale of ["en-US", "fr-FR"] as const) {
  const words = pages[locale];
  const source = (page: Page) => main(page).getByRole("link", { name: words.source });

  test.describe(`in ${locale}`, () => {
    test.use({ locale });

    test("About shows version, licence and the source that the server names", async ({ page }) => {
      await page.goto("/household");
      await main(page).getByRole("link", { name: words.about, exact: true }).click();
      await expect(page).toHaveURL(/\/about$/);
      await expect(heading(page)).toHaveText(words.about);
      await expect(page.getByTestId("core-version")).toHaveText(words.version);
      await expect(main(page)).toContainText(words.licence);
      await expect(source(page)).toHaveAttribute("href", named);
      await expect(source(page)).toHaveAttribute("target", "_blank");
      await expect(source(page)).toHaveAttribute("rel", "noreferrer");
      await main(page).getByRole("link", { name: words.knows }).click();
      await expect(page).toHaveURL(/\/server-knows$/);
      await expect(heading(page)).toHaveText(words.knows);
    });

    test("What this server knows opens from its address, without an account", async ({ page }) => {
      await page.goto("/server-knows");
      await expect(heading(page)).toHaveText(words.knows);
      await expect(main(page).getByRole("heading", { level: 2 })).toHaveText(
        words.sections.map(([title]) => title),
      );
      const lists = main(page).getByRole("list");
      await expect(lists).toHaveCount(words.sections.length);
      for (const [index, [, items]] of words.sections.entries()) {
        await expect(lists.nth(index).getByRole("listitem")).toHaveText([...items]);
      }
      await expect(main(page)).toContainText(words.proxy);
    });

    test("Household links to What this server knows", async ({ page }) => {
      await page.goto("/household");
      await main(page).getByRole("link", { name: words.knows }).click();
      await expect(heading(page)).toHaveText(words.knows);
    });

    test("About is whole without the server or the shared rules", async ({ page }) => {
      await page.route("**/api/about", (route) => route.abort());
      await page.route("**/*.wasm", (route) => route.abort());
      await page.goto("/about");
      await expect(page.getByTestId("core-version")).toHaveText(words.version);
      await expect(main(page)).toContainText(words.licence);
      // Nothing was seen on this device yet, so it is the project's own address.
      await expect(source(page)).toHaveAttribute("href", project);
      await expect(main(page).getByRole("link", { name: words.knows })).toBeVisible();
    });
  });
}

const source = (page: Page) =>
  main(page).getByRole("link", { name: "Source code of this version" });

test("without the server, About shows the source last seen on this device", async ({ page }) => {
  await page.goto("/about");
  await expect(source(page)).toHaveAttribute("href", named);
  await page.route("**/api/about", (route) => route.abort());
  await page.reload();
  await expect(heading(page)).toHaveText("About");
  await expect(source(page)).toHaveAttribute("href", named);
});

test("the server is asked for the source only when About opens", async ({ page }) => {
  let asked = 0;
  page.on("request", (request) => {
    asked += new URL(request.url()).pathname === "/api/about" ? 1 : 0;
  });
  await page.goto("/household");
  await expect(heading(page)).toHaveText("Household");
  await page.evaluate(() => document.fonts.ready);
  expect(asked).toBe(0);
  await main(page).getByRole("link", { name: "About" }).click();
  await expect(source(page)).toHaveAttribute("href", named);
  // Once, for About: a question asked by Household, even a late one, would make two.
  expect(asked).toBe(1);
});

/** Marks the page once it has read the server's answer about the source, and acted on it. */
function noteWhenAnswerRead(page: Page) {
  return page.addInitScript(() => {
    const json = Response.prototype.json;
    Response.prototype.json = function () {
      const read = json.call(this);
      if (new URL(this.url).pathname === "/api/about") {
        const mark = () => {
          document.documentElement.dataset.answerRead = "";
        };
        // After what the page does with the answer, and the drawing that may follow.
        const later = () => requestAnimationFrame(() => requestAnimationFrame(mark));
        read.then(later, later);
      }
      return read;
    };
  });
}

test("the page does not take what is no web address as the source", async ({ page }) => {
  let body = "";
  await page.route("**/api/about", (route) =>
    route.fulfill({ body, contentType: "application/json" }),
  );
  await noteWhenAnswerRead(page);
  for (const [what, answer] of [
    ["a script", '{"source":"javascript:alert(1)"}'],
    ["no web address", '{"source":"example.org"}'],
    ["no text", '{"source":7}'],
    ["no source", "null"],
    ["not JSON", "<!doctype html>"],
  ] as const) {
    body = answer;
    await page.goto("/about");
    await expect(page.locator("html"), what).toHaveAttribute("data-answer-read", "");
    await expect.soft(source(page), what).toHaveAttribute("href", project);
    const kept = await page.evaluate(() => localStorage.getItem("ritournelle.source"));
    expect.soft(kept, what).toBeNull();
    // What one answer left does not count against the next.
    await page.evaluate(() => localStorage.clear());
  }
});

test("a kept value that is no web address is not used", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("ritournelle.source", "javascript:alert(1)"));
  await page.route("**/api/about", (route) => route.abort());
  await page.goto("/about");
  await expect(source(page)).toHaveAttribute("href", project);
});
