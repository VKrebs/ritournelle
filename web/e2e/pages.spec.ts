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
          "Each user name, how many members the household has, and who manages it.",
          "When it was set up, when the household and each account were created, and when the list of members changes.",
          "On which devices each person is signed in: the browser and system, such as “Firefox, Android”, the day they signed in, and the day of the last use.",
          "When someone changes something: who, at what moment, and roughly how long it is.",
          "The network address, browser and language of each device, and what it asks for, while the server answers it. It does not keep the address, and its log does not say who asked, unless the person who runs the server sets the log to show more.",
        ],
      ],
      [
        "What it cannot read",
        [
          "The names of your household and its members, and the settings of the household. Your device seals them before it sends them.",
          "Your password and your recovery code. They are never sent. But whoever has the data of the server can try to guess a password, so choose a long one.",
          "Your choices of appearance, dates and numbers, which stay on this device.",
        ],
      ],
      [
        "What you have to trust",
        [
          "This server also delivers the app. Whoever controls the server could change the app, so that it gives away your password and all that you write.",
          "A hosting company, or a proxy in front of the server, can see what the server sees, and could do the same.",
        ],
      ],
      ["What optional features change", ["There are none yet."]],
    ],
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
          "Chaque nom d’utilisateur, combien de membres compte le foyer, et qui le gère.",
          "Quand il a été installé, quand le foyer et chaque compte ont été créés, et quand la liste des membres change.",
          "Sur quels appareils chacun est connecté\u00a0: le navigateur et le système, comme «\u00a0Firefox, Android\u00a0», le jour de la connexion et celui de la dernière utilisation.",
          "Quand quelqu’un modifie quelque chose\u00a0: qui, à quel moment, et à peu près quelle longueur cela fait.",
          "L’adresse réseau, le navigateur et la langue de chaque appareil, et ce qu’il demande, pendant que le serveur lui répond. Il ne garde pas l’adresse, et son journal ne dit pas qui a demandé, sauf si la personne qui gère le serveur règle le journal pour qu’il en montre plus.",
        ],
      ],
      [
        "Ce qu’il ne peut pas lire",
        [
          "Le nom de votre foyer et de ses membres, et les réglages du foyer. Votre appareil les scelle avant de les envoyer.",
          "Votre mot de passe et votre code de secours. Ils ne sont jamais envoyés. Mais quiconque a les données du serveur peut essayer de deviner un mot de passe\u00a0: choisissez-le long.",
          "Vos choix d’apparence, de dates et de nombres, qui restent sur cet appareil.",
        ],
      ],
      [
        "Ce qui demande votre confiance",
        [
          "Ce serveur fournit aussi l’application. Quiconque contrôle le serveur pourrait la modifier, pour qu’elle révèle votre mot de passe et tout ce que vous écrivez.",
          "Un hébergeur, ou un serveur intermédiaire placé devant ce serveur, peut voir ce que voit ce serveur, et pourrait faire de même.",
        ],
      ],
      ["Ce que changent les fonctions facultatives", ["Il n’y en a pas encore."]],
    ],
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
