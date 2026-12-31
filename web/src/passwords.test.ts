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
      ],
    ],
    [
      "password.common",
      [
        "manchesterunited",
        "ManchesterUnited",
        "Thelegendofzelda",
        "iloveyouiloveyou",
        // What people add once it was refused.
        "manchesterunited1",
        "Manchesterunited!",
        "manchesterunited 14/07/89",
        "!!manchesterunited2026",
        "manchesterunitedx",
        "Passwordpassword!",
        // The one in the list has digits at its end too.
        "password123456789!",
      ],
    ],
    [
      "password.repeated",
      [
        "zuzuzuzuzuzuzuzuzuzu",
        "lilaslilaslilaslilas",
        "Lilas-lilas-LILAS-li",
        // What is said twice is only as good as once.
        "tournesol 7 tournesol 7 ",
        "marmelade marmelade",
        // Neither does a little more around it make it better.
        "motdepassemotdepasse1",
        "soleilsoleilsoleil!",
        "password1password1!",
        "Lilas2026Lilas2026!",
        "2026 lilas-lilas-lilas-lilas",
        // Much of it is a piece that is said again, and the rest is not enough.
        "oh soleil soleil soleil",
        "soleilsoleil!!!!",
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
        "aaaabbbbccccdddd",
        "                ",
        "a                1",
        // The top row, on a French keyboard and with Shift on an English and a German one.
        "&é\"'(-è_çà)=azerty",
        "!@#$%^&*()qwertyuiop",
        '!"§$%&/()=qwertzuiop',
        "йцукенгшщзхъфывап",
        "абвгдежзийклмноп",
        // Two rows in turns.
        "1a2z3e4r5t6y7u8i",
        "A1Z2E3R4T5Y6U7I8",
        "1a2b3c4d5e6f7g8h",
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
        // Four or five words.
        "tulip-anchor-marble-soup",
        "nuage girafe piano citron",
        "Regenschirm Apfel Mond Tasse",
        "ventana-queso-lluvia-tren-azul",
        "żółw kapusta rower dzwonek",
        "зонтик-яблоко-поезд-луна",
        "ομπρέλα μήλο τρένο φεγγάρι",
        "شمس قهوة قطار تفاحة",
        // Some of them twice, or with the same letters twice.
        "hello hello my friend",
        "bye bye bye my love",
        "papa maman bobo dodo",
        "chercher le coucou en juin",
        // A sentence.
        "The cat and the dog and the bird.",
        "Le chat du voisin dort sur le toit !",
        "Morgen backen wir einen Kuchen.",
        "छत पर बिल्ली सो रही है और चाय बन रही है",
        "แมวของเพื่อนบ้านนอนอยู่บนหลังคาบ้าน",
        "明日は友達と一緒に山へ行きます。",
        // Words with a number between, or signs.
        "tulipe 48 girafe 7 citron",
        "girafe1234citron5678nuage",
        "piano!!!!nuage????girafe",
        "Tulipe2026Girafe2026!",
        // From a password manager.
        "f7a0c93be1d84526",
        "xkqvrzhbwmtpjgnd",
        "8305172946618037",
        "V1StGXR8_Z5jdHi6B-myT",
        "hoqwyc-7bafxi-Vykmos",
        // One of the list, with enough beside it or with another word.
        "manchesterunited 48 kX9#mQ2$vL",
        "manchesterunited girafe",
      ],
    ],
  ] as const) {
    for (const password of passwords) {
      test(`${JSON.stringify(password)}: ${problem ?? "nothing"}`, () => {
        assert.equal(passwordProblem(password, "marguerite"), problem);
      });
    }
  }

  // Each of these signs is made of several characters.
  const [family, flag] = ["👨‍👩‍👧‍👦", "🇫🇷"];
  const joined = `${family}👩🏽‍💻🏳️‍🌈🧑🏽‍🚀`;
  for (const [what, password] of [
    ["8 emoji", "🌻🍋🌼🚲🐈🍎🌷🎈"],
    ["15 emoji", "🌻🍋🌼🚲🐈🍎🌷🎈🍞🌙🐟🎹🧦🍇🚂"],
    ["4 joined emoji", joined],
    ["one joined emoji and 14 letters", `${family}quatorze signe`],
    ["8 flags", "🇫🇷🇩🇪🇮🇹🇪🇸🇵🇱🇧🇪🇨🇭🇳🇱"],
    ["a few words of Hindi", "बिल्ली सो रही है"],
    ["a few words of Thai", "ที่นี่มีน้ำดื่มฟรี"],
  ] as const) {
    test(`${what} are too short`, () => {
      assert.ok(password.length >= 16);
      assert.equal(passwordProblem(password, "marguerite"), "password.short");
    });
  }

  test("16 emoji are enough, and one joined emoji again and again is not", () => {
    assert.equal(passwordProblem("🌻🍋🌼🚲🐈🍎🌷🎈🍞🌙🐟🎹🧦🍇🚂🧀", "marguerite"), null);
    assert.equal(passwordProblem(flag.repeat(16), "marguerite"), "password.keys");
    assert.equal(passwordProblem(joined.repeat(4), "marguerite"), "password.repeated");
  });

  test("a browser that cannot count as people do refuses no good password", (t) => {
    const { Segmenter } = Intl;
    t.after(() => Object.assign(Intl, { Segmenter }));
    Reflect.deleteProperty(Intl, "Segmenter");
    assert.equal(passwordProblem("crème brûlée à la vanille", "marguerite"), null);
    assert.equal(passwordProblem("15 characters..", "marguerite"), "password.short");
  });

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
