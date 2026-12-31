import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { before, describe, test } from "node:test";
import { knowCommon, passwordProblem } from "./passwords.ts";

const list = readFileSync(join(import.meta.dirname, "common-passwords.txt"), "utf8");

describe("passwordProblem", () => {
  before(() => knowCommon(list));

  for (const [problem, passwords] of [
    [
      "password.short",
      [
        "",
        "sesame",
        "15 characters..",
        // Counted as people count: this one is 15 letters, whatever keyboard typed its accents.
        "e\u0301te\u0301 a\u0300 la plage!",
        // Each of these is one sign.
        "🌻🌻🌼🌻🌻🌼🌷",
      ],
    ],
    [
      "password.common",
      ["manchesterunited", "ManchesterUnited", "Thelegendofzelda", "iloveyouiloveyou"],
    ],
    [
      "password.repeated",
      [
        "zuzuzuzuzuzuzuzuzuzu",
        "lilaslilaslilaslilas",
        "Lilas-lilas-LILAS-li",
        // What is said twice is only as good as once.
        "tournesol 7 tournesol 7 ",
      ],
    ],
    ["password.userName", ["marguerite123456", "2026-Marguerite!", "MARGUERITEmarguerite!"]],
    [
      "password.keys",
      [
        "qwertyuiopasdfgh1",
        "azertyuiopqsdfgh1",
        "qwertzuiopasdfg12",
        "poiuytrewqlkjhgf1",
        "abcdefghijklmnopq",
        "0987654321098765!",
        "1qaz2wsx3edc4rfv!",
        "zaq12wsxcde34rfv?",
        "azertyuiopLea1987",
        "2222333344445555",
      ],
    ],
    [
      null,
      [
        "crème brûlée à la vanille",
        "correct horse battery staple",
        "sixteen letters!",
        // Words in which some letters are neighbours on a keyboard.
        "property of the poverty line",
        "la liberté puberté, première",
        // The user name is a part of it, and the rest is enough.
        "marguerite du jardin derrière",
        "kX9#mQ2$vL7!pR4&",
        "чай с лимоном и мёдом",
        "日本語の長いパスワードです、はい",
        // Said twice, but once would do.
        "seize caractères! seize caractères! ",
      ],
    ],
  ] as const) {
    for (const password of passwords) {
      test(`${JSON.stringify(password)}: ${problem ?? "nothing"}`, () => {
        assert.equal(passwordProblem(password, "marguerite"), problem);
      });
    }
  }

  test("a user name counts in the form that it is kept in", () => {
    assert.equal(passwordProblem("marguerite123456", " Marguerite "), "password.userName");
  });

  test("a very short or missing user name is in no password", () => {
    for (const userName of ["", "e", "le"]) {
      assert.equal(passwordProblem("le chat et le chien", userName), null);
    }
  });
});

describe("the list of common passwords", () => {
  const [notice = "", passwords = ""] = list.split("\n\n");
  const all = passwords.trimEnd().split("\n");

  test("names its source and its licence, which has to go with it", () => {
    assert.match(notice, /SecLists/);
    assert.match(notice, /MIT License/);
    assert.match(notice, /Copyright \(c\) 2018 Daniel Miessler/);
    assert.match(notice, /Permission is hereby granted/);
  });

  test("has 2,000 passwords that the length alone would let through", () => {
    assert.equal(all.length, 2000);
    assert.equal(new Set(all).size, 2000);
    for (const password of all) {
      assert.ok(password.length >= 16, password);
      assert.equal(password, password.toLowerCase());
    }
  });

  test("names nobody: no address, and no first name with a last name", () => {
    assert.deepEqual(
      all.filter((password) => /[@/]|^[a-z]{3,}[._][a-z]{4,}\d*$/.test(password)),
      [],
    );
  });
});
