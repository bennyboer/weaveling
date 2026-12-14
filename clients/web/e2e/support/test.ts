import { test as base, type BrowserContext } from "@playwright/test";

import { withAccounts } from "./signed-in";

export * from "@playwright/test";

/**
 * With accounts, every test is signed in as the same account, so a language kept for it in one test
 * would greet every test after it in that language, whatever the browser asks for.
 * So no language is kept for the account: each page keeps the one it speaks to itself.
 * A page that answers for the account's language itself is still asked first.
 * `test` does this for the context every test is given; a context or page made by hand,
 * such as with `browser.newPage()`, is handed here.
 */
export async function keepingNoLanguageForTheAccount(context: BrowserContext) {
  if (withAccounts) {
    await context.route("**/api/accounts/current/language", (route) =>
      route.fulfill({ status: 204 }),
    );
  }
}

/** Playwright's `test`, for every spec, keeping no language for the account. */
export const test = base.extend({
  context: async ({ context }, use) => {
    await keepingNoLanguageForTheAccount(context);
    await use(context);
  },
});
