import { test, expect, type Page } from "@playwright/test";

import { ADA, HER_PASSWORD, aServerWithAccounts, signIn } from "./support/accounts";

type Invited =
  | {
      kind: "open";
      shared_by?: string;
      subject_name: string;
      open_until?: string;
      asks_password: boolean;
    }
  | { kind: "full" }
  | { kind: "closed" };

/// Answers what links lead to and joining them, as the guests feature would; a link not given leads nowhere.
/// A link asking a password lets in only whoever gives "weft".
async function linksAnswered(page: Page, links: Record<string, Invited>) {
  const joined: { as: string; asked: Record<string, unknown> }[] = [];
  await page.route(
    (url) => url.pathname.startsWith("/api/guests/invitations/"),
    (route) => {
      const token = new URL(route.request().url()).pathname.split("/").pop()!;
      const invited = links[token];
      return invited
        ? route.fulfill({ json: invited })
        : route.fulfill({ status: 404, json: { type: "not-found" } });
    },
  );
  await page.route(
    (url) => url.pathname.startsWith("/api/guests/join"),
    (route) => {
      const asked = route.request().postDataJSON();
      const asAccount = new URL(route.request().url()).pathname.endsWith("/as-account");
      joined.push({ as: asAccount ? "account" : "guest", asked });
      const invited = links[asked.token];
      if (invited?.kind === "open" && invited.asks_password && asked.password !== "weft") {
        return route.fulfill({
          status: 403,
          contentType: "application/problem+json",
          body: JSON.stringify({
            type: "guests-password-wrong",
            detail: "the password does not fit",
          }),
        });
      }
      return route.fulfill({
        status: 201,
        json: {
          subject: "reading_copy:copy_lena",
          subject_name: "Chapters 1–3",
          personal_link: asAccount ? undefined : "priyas-own-token",
          mailed: Boolean(asked.email),
        },
      });
    },
  );

  return joined;
}

const OPEN: Invited = {
  kind: "open",
  shared_by: "Ada Lindqvist",
  subject_name: "Chapters 1–3",
  asks_password: false,
};

test("someone without an account joins through a link under a name, and is given their own link", async ({
  page,
}) => {
  // given: a link to a copy, followed by someone signed out
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/shared/lena-link");

  // then: it tells who shares what, and asks no password
  await expect(page.getByText("Ada Lindqvist shares with you")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Chapters 1–3" })).toBeVisible();
  await expect(page.getByLabel("Password")).toHaveCount(0);
  // and: nothing is begun without a name
  await expect(page.getByRole("button", { name: "Start reading" })).toBeDisabled();

  // when: Priya joins under her name, leaving her address
  await page.getByLabel("Your name").fill("Priya");
  await page.getByLabel("Your email, if you like").fill("priya@example.org");
  await page.getByRole("button", { name: "Start reading" }).click();

  // then: she joined as a guest, as she asked
  expect(joined).toEqual([
    {
      as: "guest",
      asked: { token: "lena-link", name: "Priya", email: "priya@example.org" },
    },
  ]);
  // and: she is given her own link to keep, mailed to her as well
  await expect(page.getByRole("heading", { name: "Your own link" })).toBeVisible();
  await expect(page.getByLabel("Your own link")).toHaveValue(
    new URL("/guest/priyas-own-token", page.url()).toString(),
  );
  await expect(page.getByRole("status")).toHaveText("We sent it to your email as well.");
});

test("a link asking a password lets nobody in with a wrong one", async ({ page }) => {
  // given: a link asking a password
  await aServerWithAccounts(page);
  await linksAnswered(page, { "group-link": { ...OPEN, asks_password: true } });
  await page.goto("/shared/group-link");

  // when: the wrong password is given
  await page.getByLabel("Password").fill("warp");
  await page.getByLabel("Your name").fill("Jonas");
  await page.getByRole("button", { name: "Start reading" }).click();

  // then: it says so, and lets nobody in
  await expect(page.getByRole("alert")).toContainText("That password doesn’t fit.");
  await expect(page.getByRole("heading", { name: "Your own link" })).toHaveCount(0);

  // when: the right one is given
  await page.getByLabel("Password").fill("weft");
  await page.getByRole("button", { name: "Start reading" }).click();

  // then: Jonas is in
  await expect(page.getByRole("heading", { name: "Your own link" })).toBeVisible();
});

for (const [token, heading] of [
  ["nowhere", "This link doesn’t lead to anything"],
  ["full", "This link lets nobody else in"],
  ["closed", "This is closed"],
] as const) {
  test(`a link that lets nobody in says only that: ${token}`, async ({ page }) => {
    // given: a link that lets nobody in
    await aServerWithAccounts(page);
    await linksAnswered(page, {
      full: { kind: "full" },
      closed: { kind: "closed" },
    });

    // when: it is followed
    await page.goto(`/shared/${token}`);

    // then: it says so, naming neither who shared what nor offering to join
    await expect(page.getByRole("heading", { name: heading })).toBeVisible();
    await expect(page.getByText("Ada Lindqvist")).toHaveCount(0);
    await expect(page.getByLabel("Your name")).toHaveCount(0);
  });
}

test("someone signed in joins as themselves, or as a guest instead", async ({ page }) => {
  // given: ada signed in, following a link to someone else's copy
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);
  await page.goto("/shared/lena-link");

  // then: she is offered to read as herself
  const asHerself = page.getByRole("button", { name: "Read as Ada Lovelace" });
  await expect(asHerself).toBeVisible();
  await expect(page.getByLabel("Your name")).toHaveCount(0);

  // when: she would rather join as a guest
  await page.getByRole("button", { name: "Join as a guest instead" }).click();
  // then: she is asked a name as any guest is
  await expect(page.getByLabel("Your name")).toBeVisible();

  // when: she comes back and reads as herself
  await page.reload();
  await asHerself.click();

  // then: she joined as herself, with no link of her own to keep
  expect(joined).toEqual([{ as: "account", asked: { token: "lena-link" } }]);
  await expect(page.getByRole("status")).toHaveText("You joined “Chapters 1–3”.");
});

/// Answers a guest's own link as the guests feature would: Priya's, one that leads nowhere, one shut out.
async function ownLinksAnswered(page: Page) {
  const resent: Record<string, unknown>[] = [];
  await page.route(
    (url) => url.pathname === "/api/guests/sessions",
    (route) => {
      const { token } = route.request().postDataJSON();
      if (token === "nowhere") {
        return route.fulfill({ status: 404, json: { type: "not-found" } });
      }
      if (token === "shut-out") {
        return route.fulfill({
          status: 403,
          contentType: "application/problem+json",
          body: JSON.stringify({ type: "guests-shut-out", detail: "the guest was shut out" }),
        });
      }
      return route.fulfill({
        json: {
          name: "Priya",
          subject: "reading_copy:copy_lena",
          subject_name: "Chapters 1–3",
          drafts: 2,
        },
      });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/guests/links/resend",
    (route) => {
      resent.push(route.request().postDataJSON());
      return route.fulfill({ status: 202 });
    },
  );

  return resent;
}

test("a guest's own link brings them back as themselves, with their drafts waiting", async ({
  page,
}) => {
  // given: Priya's own link, opened on another device, signed out
  await aServerWithAccounts(page);
  await ownLinksAnswered(page);

  // when: it is followed
  await page.goto("/guest/priyas-own-token");

  // then: she is welcomed back, told what she reads and that her drafts wait
  await expect(page.getByRole("heading", { name: "Welcome back, Priya" })).toBeVisible();
  await expect(
    page.getByText("You are reading “Chapters 1–3”. Your 2 drafts are waiting for you."),
  ).toBeVisible();
});

for (const [token, heading] of [
  ["nowhere", "This link doesn’t lead to anything"],
  ["shut-out", "You can’t read this any more"],
] as const) {
  test(`a guest's own link that lets them in no more says so: ${token}`, async ({ page }) => {
    // given: a guest's own link that lets them in no more
    await aServerWithAccounts(page);
    await ownLinksAnswered(page);

    // when: it is followed
    await page.goto(`/guest/${token}`);

    // then: it says so
    await expect(page.getByRole("heading", { name: heading })).toBeVisible();
  });
}

test("a guest who joined elsewhere has their own link sent again, told alike whether the address is known", async ({
  page,
}) => {
  // given: the link Priya joined by, on a device she never joined on
  await aServerWithAccounts(page);
  await linksAnswered(page, { "lena-link": OPEN });
  const resent = await ownLinksAnswered(page);
  await page.goto("/shared/lena-link");

  // when: she asks for her own link again, giving her address
  await page
    .getByRole("button", { name: "Joined on another device? Have your own link sent again" })
    .click();
  await page.getByLabel("The email you joined with").fill("priya@example.org");
  await page.getByRole("button", { name: "Send" }).click();

  // then: it is asked for through the link she joined by
  expect(resent).toEqual([{ token: "lena-link", email: "priya@example.org" }]);
  // and: she is told as anyone would be, whether the address is known or not
  await expect(page.getByRole("status")).toHaveText(
    "If you joined with that address, a new link is on its way.",
  );
});
