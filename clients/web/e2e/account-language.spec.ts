import { test, expect, type Page } from "@playwright/test";

import {
  ADA,
  HER_PASSWORD,
  aServerWithAccounts,
  signIn,
} from "./support/accounts";

const accountButton = (page: Page) =>
  page.getByRole("banner").getByRole("button", { name: /Ada Lovelace/ });

const spoken = (page: Page) =>
  page.evaluate(() => document.documentElement.getAttribute("lang"));

test("a language picked while signed in is kept with the account", async ({
  page,
}) => {
  // given: an author signed in, her account speaking English
  const server = await aServerWithAccounts(page);
  server.language = "en";
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(accountButton(page)).toBeVisible();

  // when: she picks German
  await page.getByRole("combobox", { name: "Language" }).selectOption("de");

  // then: the page speaks German
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Deine Projekte",
  );
  // and: her account keeps German, so her mails go out in it
  await expect.poll(() => server.languagesKept).toEqual(["de"]);
});

test("signing in speaks the account's language, whatever the browser asks for", async ({
  page,
}) => {
  // given: an account speaking German, on a browser asking for English
  const server = await aServerWithAccounts(page);
  server.language = "de";
  await page.goto("/");

  // when: she signs in
  await signIn(page, ADA.email, HER_PASSWORD);

  // then: the page speaks German
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Deine Projekte",
  );
  expect(await spoken(page)).toBe("de");
  // and: her account keeps what it had
  expect(server.languagesKept).toEqual([]);
});

test("an account without a language keeps the one the page speaks", async ({
  page,
}) => {
  // given: an account that never picked a language
  const server = await aServerWithAccounts(page);
  await page.goto("/");

  // when: she signs in on a page speaking English
  await signIn(page, ADA.email, HER_PASSWORD);

  // then: her account keeps English
  await expect.poll(() => server.languagesKept).toEqual(["en"]);
});

test.describe("a browser asking for German", () => {
  test.use({ locale: "de-DE" });

  test("signing up asks for its mail in the language of the page", async ({
    page,
  }) => {
    // given: a server with accounts
    const server = await aServerWithAccounts(page);
    await page.goto("/");

    // when: she signs up
    await page
      .getByRole("button", { name: "Noch kein Konto? Registrieren" })
      .click();
    await page.getByLabel("Dein Name").fill(ADA.name);
    await page.getByLabel("E-Mail-Adresse").fill(ADA.email);
    await page.getByLabel("Passwort").fill(HER_PASSWORD);
    await page
      .getByRole("button", { name: "Registrieren", exact: true })
      .click();

    // then: the mail with her code is asked for in German
    await expect.poll(() => server.askedIn).toEqual(["de"]);
  });
});
