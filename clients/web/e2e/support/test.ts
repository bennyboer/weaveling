import { test as base, type APIResponse, type BrowserContext } from "@playwright/test";

import { withAccounts } from "./signed-in";

export * from "@playwright/test";

/**
 * With accounts, every test is signed in as the same account, so a language kept for it in one test
 * would greet every test after it in that language, whatever the browser asks for.
 * So no language is kept for the account: each page keeps the one it speaks to itself.
 * Should one be kept all the same, its session is told without it, as CI once found the account speaking English
 * to every German browser after some test kept it, which no run on a developer's machine showed.
 * A page that answers for the account's language itself is still asked first.
 * `test` does this for every context, the one each test is given and those made by hand,
 * such as with `browser.newContext()` or `browser.newPage()`.
 */
export async function keepingNoLanguageForTheAccount(context: BrowserContext) {
  if (withAccounts) {
    await context.route("**/api/accounts/current/language", (route) =>
      route.fulfill({ status: 204 }),
    );
    await context.route("**/api/sessions/current", async (route) => {
      if (route.request().method() !== "GET") {
        return route.fallback();
      }
      const response = await route.fetch();
      if (!response.ok()) {
        return route.fulfill({ response });
      }

      return route.fulfill({ response, json: await sessionToldWithoutItsLanguage(response) });
    });
  }
}

/** The session the server told, without the language kept for the account, for a route that fetches it itself. */
export async function sessionToldWithoutItsLanguage(response: APIResponse) {
  const { language: _kept, ...told } = await response.json();

  return told;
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
