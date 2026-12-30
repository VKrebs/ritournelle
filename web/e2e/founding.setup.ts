import { test } from "@playwright/test";
import { found } from "./households.ts";

test("found the household of the tests", ({ context }) => found(context));
