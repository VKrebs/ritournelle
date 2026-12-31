import assert from "node:assert/strict";
import { test } from "node:test";
import { endsWith } from "./recovery-code.ts";

const code = "0A1B-2C3D-4E5F-6G7H-8J9K-0MNP-01YZ";

test("the last characters are taken however they are typed", () => {
  for (const typed of ["01YZ", "01yz", " 01 yz ", "0-1-Y-Z", "OIyz", "olYZ", "‑01YZ"]) {
    assert.ok(endsWith(code, typed), typed);
  }
});

test("other characters, fewer or more are not", () => {
  for (const typed of ["", "1YZ", "01Y", "01YX", "0MNP", "101YZ", "0A1B", code]) {
    assert.ok(!endsWith(code, typed), typed);
  }
});
