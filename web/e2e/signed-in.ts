// For the tests that change nothing on the server: one real server with the household of the tests
// for all of them, and a browser that is signed in there. A test that signs someone in or out, or
// that changes what the server answers, takes the `test` of `households.ts`: a session that ends
// here would end for the others too.
import { test as base } from "@playwright/test";
import { serveFounded, signedInAt } from "./households.ts";

export const test = base.extend<{ signedIn: boolean }, { shared: string }>({
  /** Whether the browser is signed in: `test.use({ signedIn: false })` for one that was never here. */
  signedIn: [true, { option: true }],
  /** The address of the server. Each worker of the tests has one. */
  shared: [
    async ({ browserName: _ }, use) => {
      const server = await serveFounded();
      await use(server.url);
      await server.remove();
    },
    { scope: "worker" },
  ],
  baseURL: ({ shared }, use) => use(shared),
  storageState: ({ shared, signedIn }, use) => use(signedIn ? signedInAt(shared) : undefined),
});
