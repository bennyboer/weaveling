import { test as base, type BrowserContext } from "@playwright/test";

import { withAccounts } from "./signed-in";

export * from "@playwright/test";

/**
 * With accounts, every test is signed in as the same account, so a language kept for it in one test
 * would greet every test after it in that language, whatever the browser asks for.
 * So no language is kept for the account: each page keeps the one it speaks to itself.
 * A page that answers for the account's language itself is still asked first.
 * `test` does this for every context, the one each test is given and those made by hand,
 * such as with `browser.newContext()` or `browser.newPage()`.
 */
export async function keepingNoLanguageForTheAccount(context: BrowserContext) {
  if (withAccounts) {
    await context.route("**/api/accounts/current/language", (route) =>
      route.fulfill({ status: 204 }),
    );
  }
}

/** Playwright's `test`, for every spec, keeping no language for the account in any context. */
export const test = base.extend<object, { keepingNoLanguage: void }>({
  keepingNoLanguage: [
    async ({ browser }, use) => {
      const made = browser.newContext.bind(browser);
      browser.newContext = async (options) => {
        const context = await made(options);
        await keepingNoLanguageForTheAccount(context);

        return context;
      };
      await use();
    },
    { scope: "worker", auto: true },
  ],
  context: async ({ context }, use) => {
    await keepingNoLanguageForTheAccount(context);
    await use(context);
  },
});
