import { test, expect, type Page } from "@playwright/test";

import { aServerWithAccounts } from "./support/accounts";

type Chosen = { route: string; token: string };

async function unsubscribingAnswered(page: Page, known = "mail-token"): Promise<Chosen[]> {
  const chosen: Chosen[] = [];
  await page.route(
    (url) =>
      url.pathname === "/api/notifications/unsubscribe" ||
      url.pathname === "/api/notifications/resubscribe",
    async (route) => {
      const asked = route.request().postDataJSON() as { token: string };
      chosen.push({ route: new URL(route.request().url()).pathname, token: asked.token });
      if (asked.token !== known) {
        await route.fulfill({
          status: 404,
          json: { code: "not-found", detail: "there is no such link" },
        });
        return;
      }
      await route.fulfill({ status: 204 });
    },
  );

  return chosen;
}

test("the link at the end of a mail stops the mails at once", async ({ page }) => {
  // given: a link from the end of a mail, followed signed out
  await aServerWithAccounts(page);
  const chosen = await unsubscribingAnswered(page);

  // when: it is followed
  await page.goto("/unsubscribe#mail-token");

  // then: the mails stop, without anything more to do
  await expect(page.getByRole("heading", { name: /You get no more mails from/ })).toBeVisible();
  expect(chosen).toEqual([{ route: "/api/notifications/unsubscribe", token: "mail-token" }]);
});

test("mails stopped by a link come again, and stop again", async ({ page }) => {
  // given: the mails stopped by a link
  await aServerWithAccounts(page);
  const chosen = await unsubscribingAnswered(page);
  await page.goto("/unsubscribe#mail-token");

  // when: they are asked for again
  await page.getByRole("button", { name: "Mail me again" }).click();

  // then: they come again
  await expect(page.getByRole("heading", { name: /You get mails from .* again/ })).toBeVisible();
  expect(chosen.at(-1)).toEqual({
    route: "/api/notifications/resubscribe",
    token: "mail-token",
  });

  // when: they are stopped once more
  await page.getByRole("button", { name: "Stop the mails after all" }).click();

  // then: they stop again
  await expect(page.getByRole("heading", { name: /You get no more mails from/ })).toBeVisible();
  expect(chosen.at(-1)).toEqual({
    route: "/api/notifications/unsubscribe",
    token: "mail-token",
  });
});

test("a link that leads nowhere says so", async ({ page }) => {
  // given: a link cut short
  await aServerWithAccounts(page);
  await unsubscribingAnswered(page);

  // when: it is followed
  await page.goto("/unsubscribe#mail-tok");

  // then: it says the link leads nowhere
  await expect(
    page.getByRole("heading", { name: "This link doesn’t lead to anything" }),
  ).toBeVisible();
  await expect(page.getByText("Copy it from the mail once more, whole.")).toBeVisible();
});
