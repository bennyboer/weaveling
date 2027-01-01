import { test, expect, type Page } from "./support/test";

import { ADA, HER_PASSWORD, THE_CODE, aServerWithAccounts, signIn } from "./support/accounts";

type Invited =
  | { kind: "already-member"; project: string; subject: string }
  | {
      kind: "open";
      shared_by?: string;
      subject_name: string;
      open_until?: string;
      asks_password: boolean;
      email?: string;
      for_account?: boolean;
    }
  | { kind: "full" }
  | { kind: "closed" };

/// Answers what links lead to and joining them, as the guests feature would; a link not given leads nowhere.
/// A link asking a password lets in only whoever gives "weft".
async function linksAnswered(page: Page, links: Record<string, Invited>) {
  const joined: { as: string; asked: Record<string, unknown> }[] = [];
  await page.route(
    (url) => url.pathname === "/api/guests/invited-to",
    (route) => {
      const token = route.request().postDataJSON().token;
      const invited = links[token];
      return invited
        ? route.fulfill({ json: invited })
        : route.fulfill({ status: 404, json: { type: "not-found" } });
    },
  );
  await page.route(
    (url) => ["/api/guests/join", "/api/guests/join/as-account"].includes(url.pathname),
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

/// Chooses to read as a guest, as whoever follows a link signed out does first.
async function asAGuest(page: Page) {
  await page.getByRole("radio", { name: /As a guest/ }).check();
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
  await page.goto("/shared#lena-link");
  await asAGuest(page);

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
      asked: { token: "lena-link", name: "Priya", email: "priya@example.org", language: "en" },
    },
  ]);
  // and: she is given her own link to keep, mailed to her as well
  await expect(page.getByRole("heading", { name: "Your own link" })).toBeVisible();
  await expect(page.getByLabel("Your own link")).toHaveValue(
    new URL("/guest#priyas-own-token", page.url()).toString(),
  );
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toHaveText("We sent it to your email as well.");
});

test("a guest who leaves an address may ask to be told by mail when mentioned", async ({ page }) => {
  // given: a link to a copy, followed by someone signed out
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/shared#lena-link");
  await asAGuest(page);
  const box = page.getByLabel("Tell me by mail when someone mentions me");

  // then: nothing is asked of mentions without an address
  await page.getByLabel("Your name").fill("Priya");
  await expect(box).toHaveCount(0);

  // when: she leaves her address
  await page.getByLabel("Your email, if you like").fill("priya@example.org");

  // then: she is asked, the box unticked at first
  await expect(box).not.toBeChecked();

  // when: she ticks it and joins
  await box.check();
  await page.getByRole("button", { name: "Start reading" }).click();

  // then: she asked to be told of mentions by mail
  await expect(page.getByRole("heading", { name: "Your own link" })).toBeVisible();
  expect(joined).toEqual([
    {
      as: "guest",
      asked: {
        token: "lena-link",
        name: "Priya",
        email: "priya@example.org",
        consents: ["mentions-by-mail"],
        language: "en",
      },
    },
  ]);
});

test("a guest who leaves an address may allow the authors to invite them again", async ({ page }) => {
  // given: a link to a copy, followed by someone signed out
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/shared#lena-link");
  await asAGuest(page);
  const box = page.getByLabel("The authors may invite me again");

  // then: nothing is asked of it without an address
  await page.getByLabel("Your name").fill("Priya");
  await expect(box).toHaveCount(0);

  // when: she leaves her address
  await page.getByLabel("Your email, if you like").fill("priya@example.org");

  // then: she is asked, the box unticked at first
  await expect(box).not.toBeChecked();

  // when: she ticks it and joins
  await box.check();
  await page.getByRole("button", { name: "Start reading" }).click();

  // then: she allowed the authors to invite her again
  await expect(page.getByRole("heading", { name: "Your own link" })).toBeVisible();
  expect(joined).toEqual([
    {
      as: "guest",
      asked: {
        token: "lena-link",
        name: "Priya",
        email: "priya@example.org",
        consents: ["invite-again"],
        language: "en",
      },
    },
  ]);
});

test("a link made for an address fills it in, to be changed before joining", async ({ page }) => {
  // given: a link made for lena's address, followed by someone signed out
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, {
    "lena-link": { ...OPEN, email: "lena@example.org" },
  });
  await page.goto("/shared#lena-link");
  await asAGuest(page);

  // then: her address is filled in, and the page says where it came from
  const address = page.getByLabel("Your email, if you like");
  await expect(address).toHaveValue("lena@example.org");
  await expect(page.getByText("Filled in from your invitation.")).toBeVisible();

  // when: she gives another address and joins under her name
  await address.fill("lena.private@example.org");
  await page.getByLabel("Your name").fill("Lena");
  await page.getByRole("button", { name: "Start reading" }).click();

  // then: she joins with the address she gave
  expect(joined).toEqual([
    {
      as: "guest",
      asked: { token: "lena-link", name: "Lena", email: "lena.private@example.org", language: "en" },
    },
  ]);
});

test("a link passed on by hand leaves the address empty", async ({ page }) => {
  // given: a link made for no address
  await aServerWithAccounts(page);
  await linksAnswered(page, { "group-link": OPEN });
  await page.goto("/shared#group-link");
  await asAGuest(page);

  // then: nothing is filled in, and the page says why an address helps
  await expect(page.getByLabel("Your email, if you like")).toHaveValue("");
  await expect(page.getByText("Filled in from your invitation.")).toHaveCount(0);
});

test("a link asking a password lets nobody in with a wrong one", async ({ page }) => {
  // given: a link asking a password
  await aServerWithAccounts(page);
  await linksAnswered(page, { "group-link": { ...OPEN, asks_password: true } });
  await page.goto("/shared#group-link");
  await asAGuest(page);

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
    await page.goto(`/shared#${token}`);

    // then: it says so, naming neither who shared what nor offering to join
    await expect(page.getByRole("heading", { name: heading })).toBeVisible();
    await expect(page.getByText("Ada Lindqvist")).toHaveCount(0);
    await expect(page.getByLabel("Your name")).toHaveCount(0);
  });
}

test("someone signed out chooses how to read, none chosen at first: as a guest, or with their account, signing in on the link's page", async ({
  page,
}) => {
  // given: a link to a copy, followed by ada signed out
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/shared#lena-link");

  // then: she is asked how she wants to read, no way chosen yet, so nothing is asked of her
  const ways = page.getByRole("group", { name: "How do you want to read?" });
  await expect(ways.getByRole("radio")).toHaveCount(3);
  for (const way of await ways.getByRole("radio").all()) {
    await expect(way).not.toBeChecked();
  }
  await expect(page.getByLabel("Your name")).toHaveCount(0);

  // when: she chooses to read as a guest
  await asAGuest(page);

  // then: her name is asked
  await expect(page.getByLabel("Your name")).toBeVisible();

  // when: she chooses her account
  await ways.getByRole("radio", { name: /With your account/ }).check();

  // then: no name is asked, only that she signs in
  await expect(page.getByLabel("Your name")).toHaveCount(0);

  // when: she signs in, and chooses another way after all
  await page.getByRole("button", { name: "Sign in…" }).click();
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await page.getByRole("button", { name: "Choose another way" }).click();

  // then: the ways in are back
  await expect(ways).toBeVisible();

  // when: she signs in after all, on the link's page
  await ways.getByRole("radio", { name: /With your account/ }).check();
  await page.getByRole("button", { name: "Sign in…" }).click();
  await expect(
    page.getByText("Sign in to read “Chapters 1–3”. Then you read it as yourself."),
  ).toBeVisible();
  await signIn(page, ADA.email, HER_PASSWORD);

  // then: she stays on the link, offered to read as herself
  const asHerself = page.getByRole("button", { name: "Read as Ada Lovelace" });
  await expect(asHerself).toBeVisible();
  expect(new URL(page.url()).pathname).toBe("/shared");
  expect(new URL(page.url()).hash).toBe("#lena-link");

  // when: she reads as herself
  await asHerself.click();

  // then: she joined as her account, and reads it at once
  await expect(page).toHaveURL(/\/shared-with-you\/reading-copy\/copy_lena$/);
  expect(joined).toEqual([{ as: "account", asked: { token: "lena-link" } }]);
});

test("someone signed out signs up on the link's page, and reads as themselves once the code is confirmed", async ({
  page,
}) => {
  // given: a link to a copy, followed by ada signed out, who has no account yet
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/shared#lena-link");

  // when: she chooses a new account and signs up
  const ways = page.getByRole("group", { name: "How do you want to read?" });
  await ways.getByRole("radio", { name: /With a new account/ }).check();
  await page.getByRole("button", { name: "Sign up…" }).click();
  const told = page.getByText("Sign up to read “Chapters 1–3”. Then you read it as yourself.");
  await expect(told).toBeVisible();
  await page.getByLabel("Your name").fill(ADA.name);
  await page.getByLabel("Email address").fill(ADA.email);
  await page.getByLabel("Password").fill(HER_PASSWORD);
  await page.getByRole("button", { name: "Sign up", exact: true }).click();

  // then: she is asked the code from the mail, still on the link's page
  await expect(page.getByRole("heading", { name: "Confirm your address" })).toBeVisible();
  await expect(told).toBeVisible();

  // when: she enters the code
  await page.getByLabel("Code").fill(THE_CODE);

  // then: she is signed in at once, and offered to read as herself, still on the link
  const asHerself = page.getByRole("button", { name: "Read as Ada Lovelace" });
  await expect(asHerself).toBeVisible();
  expect(new URL(page.url()).pathname).toBe("/shared");
  expect(new URL(page.url()).hash).toBe("#lena-link");

  // when: she reads as herself
  await asHerself.click();

  // then: she joined as her new account, and reads it at once
  await expect(page).toHaveURL(/\/shared-with-you\/reading-copy\/copy_lena$/);
  expect(joined).toEqual([{ as: "account", asked: { token: "lena-link" } }]);
});

test("where signing up is closed, a link offers no new account, only a guest or an account there is", async ({
  page,
}) => {
  // given: a link to a copy on an instance taking new accounts by invitation only, followed signed out
  const server = await aServerWithAccounts(page);
  server.signingUp = "invitation";
  await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/shared#lena-link");

  // then: the ways in are a guest and an account there is, and nothing more
  const ways = page.getByRole("group", { name: "How do you want to read?" });
  await expect(ways.getByRole("radio")).toHaveCount(2);
  await expect(ways.getByRole("radio", { name: /With a new account/ })).toHaveCount(0);
  await expect(ways.getByRole("radio", { name: /With your account/ })).toBeVisible();
});

test("someone signed in joins as themselves, or as a guest instead", async ({ page }) => {
  // given: ada signed in, following a link to someone else's copy
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "lena-link": OPEN });
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);
  await page.goto("/shared#lena-link");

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

  // then: she joined as herself, with no link of her own to keep, and reads it at once where it is shared with her
  await expect(page).toHaveURL(/\/shared-with-you\/reading-copy\/copy_lena$/);
  expect(joined).toEqual([{ as: "account", asked: { token: "lena-link" } }]);
});

test("a link made for an account joins only as that account, signing in first", async ({ page }) => {
  // given: a link made for Ada's account, followed signed out, as from the mail of its notice
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, { "ada-link": { ...OPEN, for_account: true } });
  await page.goto("/shared#ada-link");

  // then: it tells who shares what, asks no name, and asks her to sign in
  await expect(page.getByRole("heading", { name: "Chapters 1–3" })).toBeVisible();
  await expect(page.getByLabel("Your name")).toHaveCount(0);
  await expect(
    page.getByText("This invitation was made for your account. Sign in, and you find it in"),
  ).toBeVisible();
  await expect(page.getByRole("link", { name: "Sign in" })).toHaveAttribute("href", "/");
  // and: no link of her own is offered again, as there is none
  await expect(page.getByText("Joined on another device?")).toHaveCount(0);

  // when: she signs in and follows it again
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);
  await page.goto("/shared#ada-link");

  // then: she may read as herself, and not join as a guest instead
  await expect(page.getByRole("button", { name: "Read as Ada Lovelace" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Join as a guest instead" })).toHaveCount(0);

  // when: she reads as herself
  await page.getByRole("button", { name: "Read as Ada Lovelace" }).click();

  // then: she joined as her account, and reads it at once
  await expect(page).toHaveURL(/\/shared-with-you\/reading-copy\/copy_lena$/);
  expect(joined).toEqual([{ as: "account", asked: { token: "ada-link" } }]);
});

test("what an account joined is shared with it, beside its projects, a copy closed for feedback greyed", async ({
  page,
}) => {
  // given: ada signed in, who joined the loom's copy, open until 17 December, and the ferryman's, closed since
  await aServerWithAccounts(page);
  await page.route(
    (url) => url.pathname === "/api/guests/joined",
    (route) =>
      route.fulfill({
        json: [
          {
            subject: "reading_copy:copy_loom",
            subject_name: "Chapters 1–3",
            work_name: "The Loom",
            shared_by: "Ada Lindqvist",
            open_until: "2099-12-17T12:00:00Z",
            joined_at: "2026-12-03T18:20:00Z",
          },
          {
            subject: "reading_copy:copy_ferryman",
            subject_name: "Part one",
            work_name: "Ferryman",
            open_until: "2026-11-28T12:00:00Z",
            joined_at: "2026-10-12T09:00:00Z",
          },
        ],
      }),
  );
  // and: two drafts of hers wait unsent in the loom's copy, counted as the feedback counts them
  const counted: string[] = [];
  const listedDrafts: string[] = [];
  await page.route(
    (url) => url.pathname === "/api/feedback/counts",
    (route) => {
      counted.push(new URL(route.request().url()).searchParams.get("subjects") ?? "");
      return route.fulfill({
        json: [{ id: "copy_loom", submitted: 0, not_done: 0, your_drafts: 2 }],
      });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/feedback/drafts",
    (route) => {
      listedDrafts.push(route.request().url());
      return route.fulfill({ json: [] });
    },
  );
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);

  // then: her projects are headed as hers, with what is shared with her beside them
  await expect(page.getByRole("heading", { name: "Your projects" })).toBeVisible();
  const shared = page.getByRole("link", { name: "Shared with you · 2" });
  await expect(shared).toBeVisible();

  // when: she switches to it
  await shared.click();

  // then: both copies are listed as reading copies, of whose work, shared by whom
  await expect(page).toHaveURL(/\/shared-with-you$/);
  await expect(page.getByRole("heading", { name: "Shared with you" })).toBeVisible();
  await expect(
    page.getByRole("navigation", { name: "Your lists" }).getByRole("link", { name: "Shared with you · 2" }),
  ).toHaveAttribute("aria-current", "page");
  const rows = page.locator(".shared li");
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText("Reading copy · shared by Ada Lindqvist");
  await expect(rows.nth(0)).toContainText("The Loom · Chapters 1–3");
  await expect(rows.nth(0)).toContainText("open for your feedback until 17 Dec 2099");
  await expect(rows.nth(0)).not.toHaveClass(/closed/);
  // and: its drafts not sent are counted on it, and the ferryman's has none to count
  await expect(rows.nth(0).locator(".chip.drafts")).toHaveText("2 drafts not sent");
  await expect(rows.nth(1).locator(".chip.drafts")).toHaveCount(0);
  // and: the drafts were counted in one question for every copy still open, not listed row by row
  expect(counted, "a closed copy takes no drafts, so only the open one is asked of").toEqual([
    "reading_copy:copy_loom",
  ]);
  expect(listedDrafts).toEqual([]);
  // and: the ferryman's, whose sharer is gone, is closed for feedback, greyed
  await expect(rows.nth(1)).toContainText("Reading copy");
  await expect(rows.nth(1)).not.toContainText("shared by");
  await expect(rows.nth(1)).toContainText("closed for feedback on 28 Nov 2026");
  await expect(rows.nth(1)).toHaveClass(/closed/);

  // when: she switches back
  await page.getByRole("link", { name: "Your projects" }).click();

  // then: her projects are shown again
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole("heading", { name: "Your projects" })).toBeVisible();
});

test("what is shared with an account says how far it was read on this device, marked read and not read again", async ({
  page,
}) => {
  // given: ada signed in, who read the loom's copy to 40 percent on this device, and the ferryman's not at all
  await aServerWithAccounts(page);
  await page.route(
    (url) => url.pathname === "/api/guests/joined",
    (route) =>
      route.fulfill({
        json: [
          {
            subject: "reading_copy:copy_loom",
            subject_name: "Chapters 1–3",
            work_name: "The Loom",
            joined_at: "2026-12-03T18:20:00Z",
          },
          {
            subject: "reading_copy:copy_ferryman",
            subject_name: "Part one",
            work_name: "Ferryman",
            joined_at: "2026-10-12T09:00:00Z",
          },
        ],
      }),
  );
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await page.evaluate(() =>
    localStorage.setItem("weaveling.read.copy_loom", JSON.stringify({ furthest: 40 })),
  );
  await page.getByRole("link", { name: "Shared with you · 2" }).click();

  // then: the loom's says how far it was read, the ferryman's nothing
  const [loom, ferryman] = [page.locator(".shared li").nth(0), page.locator(".shared li").nth(1)];
  await expect(loom).toContainText("40% read");
  await expect(ferryman).not.toContainText(/% read|Read to the end/);

  // when: the ferryman's is marked read
  await ferryman.getByRole("button", { name: "Mark as read" }).click();

  // then: it counts as read to the end, and may be marked not read again
  await expect(ferryman).toContainText("Read to the end");

  // when: it is marked not read again
  await ferryman.getByRole("button", { name: "Mark as not read" }).click();

  // then: it says nothing of how far it was read, here or once the page is read again
  await expect(ferryman).not.toContainText(/% read|Read to the end/);
  await page.reload();
  await expect(page.locator(".shared li").nth(1)).not.toContainText(/% read|Read to the end/);
  await expect(page.locator(".shared li").nth(0)).toContainText("40% read");
});

test("an account reads a copy shared with it as itself, in the guest's view under its own masthead", async ({
  page,
}) => {
  // given: ada signed in, who joined Lena's copy
  await aServerWithAccounts(page);
  await guestReadingAnswered(page, { signedIn: false });
  await feedbackAnswered(page);
  await page.route(
    (url) => url.pathname === "/api/guests/joined",
    (route) =>
      route.fulfill({
        json: [
          {
            subject: "reading_copy:copy_lena",
            subject_name: "Chapters 1–3",
            work_name: "The Loom",
            joined_at: "2026-12-03T18:20:00Z",
          },
        ],
      }),
  );
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await page.getByRole("link", { name: "Shared with you · 1" }).click();

  // when: she opens the copy
  await page.getByRole("link", { name: "The Loom · Chapters 1–3" }).click();

  // then: it opens in the guest's view
  await expect(page).toHaveURL(/\/shared-with-you\/reading-copy\/copy_lena$/);
  await expect(page.getByText("The shuttle flew across the loom.")).toBeVisible();
  await expect(page.locator(".copy-name")).toHaveText("Chapters 1–3");
  // and: under her own masthead, not a guest's
  await expect(page.getByRole("button", { name: "Account: Ada Lovelace" })).toBeVisible();
  await expect(page.locator(".masthead.guest")).toHaveCount(0);
  // and: nothing that leads into the project
  await expect(page.getByRole("link", { name: "Write" })).toHaveCount(0);
  await expect(page.locator(".switcher")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Share…" })).toHaveCount(0);
});

test("a subject of a kind not known, shared with an account, leads nowhere", async ({ page }) => {
  // given: ada signed in
  await aServerWithAccounts(page);
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);

  // when: she follows an address naming a kind of subject not known
  await page.goto("/shared-with-you/poster/poster_1");

  // then: it says it leads nowhere
  await expect(
    page.getByRole("heading", { name: "This link doesn’t lead to anything" }),
  ).toBeVisible();
});

test("a member of the project following a link is taken to the copy in the project", async ({
  page,
}) => {
  // given: ada signed in, following a link to a copy of her own project
  await aServerWithAccounts(page);
  const joined = await linksAnswered(page, {
    "own-link": { kind: "already-member", project: "project_loom", subject: "reading_copy:copy_loom" },
  });
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);

  // when: she follows it
  await page.goto("/shared#own-link");

  // then: she is taken to the copy in her project, joining nothing
  await expect(page).toHaveURL(/\/projects\/project_loom\/read\/copy_loom$/);
  expect(joined).toEqual([]);
});

test("an account that joined nothing sees its projects headed as ever", async ({ page }) => {
  // given: ada signed in, who joined nothing
  await aServerWithAccounts(page);
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);

  // then: her projects are headed as hers, with nothing to switch to
  await expect(page.getByRole("heading", { name: "Your projects" })).toBeVisible();
  await expect(page.getByRole("link", { name: /Shared with you/ })).toHaveCount(0);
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
  await page.route(
    (url) => url.pathname === "/api/guests/sessions/once",
    (route) =>
      ["once-token", "mention-token"].includes(route.request().postDataJSON().token)
        ? route.fulfill({
            json: {
              name: "Priya",
              subject: "reading_copy:copy_lena",
              subject_name: "Chapters 1–3",
            },
          })
        : route.fulfill({ status: 404, json: { type: "not-found" } }),
  );

  return resent;
}

test("a guest's own link brings them back as themselves, with their drafts waiting", async ({
  page,
}) => {
  // given: Priya's own link, opened on another device, signed out
  await aServerWithAccounts(page);
  await ownLinksAnswered(page);
  // and: two drafts of hers on the copy, as the feedback answers her
  await page.route(
    (url) => url.pathname === "/api/feedback/drafts",
    (route) =>
      route.fulfill({
        json: ["feedback_1", "feedback_2"].map((id) => ({
          id,
          about: {
            kind: "reading_copy",
            reading_copy: "copy_lena",
            place: { kind: "whole" },
          },
          comment: [],
          draft: true,
          by_you: true,
          written_at: "2026-12-03T10:00:00Z",
        })),
      }),
  );

  // when: it is followed
  await page.goto("/guest#priyas-own-token");

  // then: she is welcomed back, told what she reads and that her drafts wait
  await expect(page.getByRole("heading", { name: "Welcome back, Priya" })).toBeVisible();
  await expect(page.getByText("You are reading")).toBeVisible();
  await expect(page.getByText("Chapters 1–3", { exact: true })).toBeVisible();
  await expect(page.getByText("Your 2 drafts are waiting for you.")).toBeVisible();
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
    await page.goto(`/guest#${token}`);

    // then: it says so
    await expect(page.getByRole("heading", { name: heading })).toBeVisible();
  });
}

test("a link from a mail signs a guest in once", async ({ page }) => {
  // given: a link from a mail, followed signed out
  await aServerWithAccounts(page);
  await ownLinksAnswered(page);

  // when: it is followed
  await page.goto("/guest/sign-in#once-token");

  // then: she is welcomed as on her own link, told what she reads
  await expect(page.getByRole("heading", { name: "Welcome back, Priya" })).toBeVisible();
  await expect(page.getByText("Chapters 1–3", { exact: true })).toBeVisible();
});

test("a link from a mail about a reply mentioning a guest leads to it in its thread", async ({
  page,
}) => {
  // given: a link from a mail about Ada's reply mentioning Priya, followed signed out
  await aServerWithAccounts(page);
  await ownLinksAnswered(page);
  await guestReadingAnswered(page);
  const whole = { kind: "reading_copy", reading_copy: "copy_lena", place: { kind: "whole" } };
  const priyas = {
    id: "feedback_priya",
    about: whole,
    comment: [{ kind: "paragraph", runs: [{ kind: "text", text: "Lovely loom." }] }],
    draft: false,
    by_you: true,
    written_by: "Priya",
    by_a_guest: true,
    written_at: "2026-12-03T10:00:00Z",
    submitted_at: "2026-12-03T10:05:00Z",
    replies: 1,
  };
  const adas = {
    id: "feedback_ada",
    about: { kind: "feedback", feedback: "feedback_priya" },
    comment: [
      {
        kind: "paragraph",
        runs: [
          { kind: "mention", guest: "guest_priya", name: "Priya" },
          { kind: "text", text: " why so?" },
        ],
      },
    ],
    draft: false,
    by_you: false,
    written_by: "Ada",
    written_at: "2026-12-03T11:00:00Z",
    submitted_at: "2026-12-03T11:00:00Z",
  };
  await page.route(
    (url) => url.pathname === "/api/feedback/on",
    (route) => {
      const asked = new URL(route.request().url()).searchParams.get("subjects") ?? "";
      return route.fulfill({ json: asked.startsWith("feedback:") ? [adas] : [priyas] });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/feedback/pieces",
    (route) => {
      const ids = new URL(route.request().url()).searchParams.get("ids") ?? "";
      return route.fulfill({ json: [priyas, adas].filter((piece) => ids.includes(piece.id)) });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/feedback/drafts",
    (route) => route.fulfill({ json: [] }),
  );
  await page.goto("/guest/sign-in?feedback=feedback_ada#mention-token");

  // when: she opens the comment from her welcome
  await page.getByRole("link", { name: "Open the comment" }).click();

  // then: the guest's view opens at it
  await expect(page).toHaveURL(/\/guest\/reading\?feedback=feedback_ada$/);
  // and: the feedback column is open, her comment's thread open and Ada's reply pointed out there
  const column = page.getByRole("complementary", { name: "Feedback" });
  const reply = column
    .locator('.note[data-feedback="feedback_priya"]')
    .getByRole("region", { name: "Replies" })
    .locator('.reply[data-feedback="feedback_ada"]');
  await expect(reply).toContainText("@Priya why so?");
  await expect(reply).toHaveClass(/pointed-at/);
});

test("a link from a mail used already says it works no more", async ({ page }) => {
  // given: a link from a mail that signed in once already
  await aServerWithAccounts(page);
  await ownLinksAnswered(page);

  // when: it is followed again
  await page.goto("/guest/sign-in#used-token");

  // then: it says it leads nowhere, and that her own link still brings her back
  await expect(page.getByRole("heading", { name: "This link doesn’t lead to anything" })).toBeVisible();
  await expect(
    page.getByText("A link from a mail signs you in once, within seven days."),
  ).toBeVisible();
});

test("a guest who joined elsewhere has their own link sent again, told alike whether the address is known", async ({
  page,
}) => {
  // given: the link Priya joined by, on a device she never joined on
  await aServerWithAccounts(page);
  await linksAnswered(page, { "lena-link": OPEN });
  const resent = await ownLinksAnswered(page);
  await page.goto("/shared#lena-link");

  // when: she asks for her own link again, giving her address
  await page
    .getByRole("button", { name: "Joined on another device? Have your own link sent again" })
    .click();
  await page.getByLabel("The email you joined with").fill("priya@example.org");
  await page.getByRole("button", { name: "Send" }).click();

  // then: it is asked for through the link she joined by
  expect(resent).toEqual([{ token: "lena-link", email: "priya@example.org" }]);
  // and: she is told as anyone would be, whether the address is known or not
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toHaveText(
    "If you joined with that address, a new link is on its way.",
  );
});

/// Answers the guest's view as the guests and the readings would: Priya signed in as a guest, reading Lena's copy,
/// perhaps having left her address; or, with nobody signed in as a guest, or once she left, no session.
/// Tells what was asked of the guest's menu.
async function guestReadingAnswered(
  page: Page,
  {
    signedIn = true,
    leftEmail = true,
    mentionsByMail = false,
  }: { signedIn?: boolean; leftEmail?: boolean; mentionsByMail?: boolean } = {},
) {
  const asked: {
    renamed: string[];
    linksSent: number;
    left: number;
    mentions: boolean[];
    invitedAgain: boolean[];
    forgotten: { deleteComments: boolean }[];
  } = {
    renamed: [],
    linksSent: 0,
    left: 0,
    mentions: [],
    invitedAgain: [],
    forgotten: [],
  };
  const noSession = {
    status: 401,
    contentType: "application/problem+json",
    body: JSON.stringify({ type: "guests-no-session", detail: "no guest's session" }),
  };
  await page.route(
    (url) => url.pathname === "/api/guests/sessions/current",
    (route) => {
      if (route.request().method() === "DELETE") {
        asked.left += 1;
        signedIn = false;
        return route.fulfill({ status: 204 });
      }
      return signedIn
        ? route.fulfill({
            json: {
              name: "Priya",
              subject: "reading_copy:copy_lena",
              subject_name: "Chapters 1–3",
              left_email: leftEmail,
              consents: mentionsByMail ? ["mentions-by-mail"] : [],
            },
          })
        : route.fulfill(noSession);
    },
  );
  await page.route(
    (url) => url.pathname === "/api/guests/current/name",
    (route) => {
      asked.renamed.push(route.request().postDataJSON().name);
      return route.fulfill({ status: 204 });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/guests/current/link",
    (route) => {
      asked.linksSent += 1;
      return route.fulfill({ status: 202 });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/guests/current/consents/mentions-by-mail",
    (route) => {
      asked.mentions.push(route.request().postDataJSON().given);
      return route.fulfill({ status: 204 });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/guests/current",
    (route) => {
      const query = new URL(route.request().url()).searchParams;
      asked.forgotten.push({ deleteComments: query.get("delete_comments") === "true" });
      signedIn = false;
      return route.fulfill({ status: 204 });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/guests/current/consents/invite-again",
    (route) => {
      asked.invitedAgain.push(route.request().postDataJSON().given);
      return route.fulfill({ status: 204 });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/readings/copies/copy_lena",
    (route) =>
      route.fulfill({
        json: {
          copy: {
            id: "copy_lena",
            name: "Chapters 1–3",
            maker: "Ada Lindqvist",
            made_by_you: false,
            made_at: "2026-11-20T10:00:00Z",
            extent: { kind: "work" },
            open_until: null,
            deleted_on: null,
            open: true,
            may_change: false,
          },
          contents: {
            project: "project_loom",
            title: "The Loom",
            parts: [
              { kind: "section", section: "section_warp", depth: 0, title: "Warp" },
              {
                kind: "scene",
                scene: "scene_shuttle",
                blocks: [
                  {
                    kind: "paragraph",
                    runs: [
                      {
                        kind: "text",
                        text: "The shuttle flew across the loom.",
                        marks: { emphasis: false, strong: false, code: false, link: null },
                      },
                    ],
                  },
                  {
                    kind: "figure",
                    asset: "asset_map",
                    size: "medium",
                    caption: "The harbour map",
                  },
                ],
              },
            ],
          },
        },
      }),
  );

  await page.route(
    (url) => url.pathname === "/api/assets/asset_map/content",
    (route) =>
      route.fulfill({
        contentType: "image/png",
        body: Buffer.from(A_DOT, "base64"),
      }),
  );

  return asked;
}

/// A picture one pixel wide, as small as an image can be.
const A_DOT =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";

/// Answers the feedback on Lena's copy as the feedback would to Priya: her own drafts, and what she submitted.
/// Tells what was submitted.
async function feedbackAnswered(page: Page) {
  const pieces: Record<string, unknown>[] = [];
  const asked = { submitted: [] as string[] };
  await page.route(
    (url) => url.pathname === "/api/feedback",
    (route) => {
      const { about, comment } = route.request().postDataJSON();
      const piece = {
        id: `feedback_${pieces.length + 1}`,
        about,
        comment,
        draft: true,
        by_you: true,
        written_by: "Priya",
        written_at: "2026-12-03T10:00:00Z",
      };
      pieces.push(piece);
      return route.fulfill({ status: 201, json: piece });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/feedback/drafts",
    (route) => route.fulfill({ json: pieces.filter((piece) => piece.draft) }),
  );
  await page.route(
    (url) => url.pathname === "/api/feedback/on",
    (route) => route.fulfill({ json: pieces.filter((piece) => !piece.draft) }),
  );
  await page.route(
    (url) => url.pathname === "/api/feedback/submitted",
    (route) => {
      const { drafts } = route.request().postDataJSON();
      asked.submitted.push(...drafts);
      const sent = pieces
        .filter((piece) => drafts.includes(piece.id))
        .map((piece) =>
          Object.assign(piece, { draft: false, submitted_at: "2026-12-03T10:05:00Z" }),
        );
      return route.fulfill({ json: sent });
    },
  );

  return asked;
}

test("a guest comments on a scene, keeps it as a draft and submits it", async ({ page }) => {
  // given: Priya reading in the guest's view
  await aServerWithAccounts(page);
  await guestReadingAnswered(page);
  const asked = await feedbackAnswered(page);
  await page.goto("/guest/reading");
  await expect(page.getByText("The shuttle flew across the loom.")).toBeVisible();

  // when: she comments on the scene
  const scene = page.locator(".work .scene").first();
  await scene.hover();
  await scene.getByRole("button", { name: "Comment on this scene" }).click();
  const column = page.getByRole("complementary", { name: "Feedback" });
  await expect(
    column.getByRole("textbox", { name: "Your comment" }),
    "typed before the field took the focus, a space would press the button again",
  ).toBeFocused();
  await page.keyboard.type("Lovely loom.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: it is her draft
  const drafts = column.getByRole("region", { name: "Your drafts" });
  await expect(drafts.locator(".note")).toHaveCount(1);

  // when: she submits it
  await drafts.getByRole("button", { name: "Submit 1 comment" }).click();
  await page
    .getByRole("dialog", { name: "Submit your feedback?" })
    .getByRole("button", { name: "Submit 1 comment" })
    .click();

  // then: it is given, as she asked
  await expect(drafts).toHaveCount(0);
  await expect(column.getByRole("region", { name: "Feedback given" })).toContainText(
    "Lovely loom.",
  );
  expect(asked.submitted).toEqual(["feedback_1"]);
  // and: nothing of it leads into the project, nor is it offered by whoever gave it, as it is hers alone
  await expect(column.locator(".piece-links")).toHaveCount(0);
  await expect(column.getByRole("button", { name: "By reader" })).toHaveCount(0);
});

test("a guest finds the authors' comments for the readers beside her own, each naming who sees it, none of the authors' done", async ({
  page,
}) => {
  // given: Priya reading in the guest's view, the authors having left two comments for the readers,
  // one marked done, and her own comment marked done
  await aServerWithAccounts(page);
  await guestReadingAnswered(page);
  const piece = (id: string, visibility: string, done: boolean, text: string, hers: boolean) => ({
    id,
    about: { kind: "reading_copy", reading_copy: "copy_lena", place: { kind: "whole" } },
    visibility,
    comment: [{ kind: "paragraph", runs: [{ kind: "text", text }] }],
    draft: false,
    by_you: hers,
    by_a_guest: hers,
    written_by: hers ? "Priya" : "Ada",
    written_at: "2026-12-17T10:00:00Z",
    submitted_at: "2026-12-17T10:05:00Z",
    done,
  });
  await page.route(
    (url) => url.pathname === "/api/feedback/on",
    (route) =>
      route.fulfill({
        json: [
          piece("feedback_left", "readers", false, "Read this closely.", false),
          piece("feedback_settled", "readers", true, "Heard enough here.", false),
          piece("feedback_hers", "members", true, "The loom scene drags.", true),
        ],
      }),
  );

  // when: she reads
  await page.goto("/guest/reading");
  await expect(page.getByText("The shuttle flew across the loom.")).toBeVisible();
  const column = page.getByRole("complementary", { name: "Feedback" });
  if (!(await column.isVisible())) {
    await page.locator('.drawer-tab[aria-controls="reading-feedback"]').click();
  }

  // then: every comment stands in one list, the authors' both still to do, whether marked done or not
  const given = column.getByRole("region", { name: "Feedback given" });
  await expect(column.locator("section.given")).toHaveCount(1);
  await expect(given.getByRole("heading")).toHaveText("Feedback · 3");
  await expect(given.getByRole("button", { name: "Not done · 2" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await expect(given).toContainText("Read this closely.");
  await expect(given).toContainText("Heard enough here.");
  // and: the authors' name the readers as who sees them, nothing in them marked or to be marked done
  const theAuthors = given.locator(".note.for-the-readers");
  await expect(theAuthors.locator(".seen-mark")).toHaveText(["The readers", "The readers"]);
  await expect(theAuthors.locator(".done-toggle, .done-mark")).toHaveCount(0);

  // when: those done are shown
  await given.getByRole("button", { name: "Done · 1", exact: true }).click();

  // then: her own shows, seen by her and the authors
  const hers = given.locator('.note[data-feedback="feedback_hers"]');
  await expect(hers).toContainText("The loom scene drags.");
  await expect(hers.locator(".seen-mark")).toHaveText("You and the authors");

  // when: she narrows the comments to those seen by her and the authors
  const seenBy = page.getByRole("combobox", { name: /^Seen by/ });
  await expect(seenBy.locator("option")).toHaveText(["Anyone", "The readers", "You and the authors"]);
  await seenBy.selectOption("you-and-the-authors");

  // then: only her own is counted
  await expect(given.getByRole("heading")).toHaveText("Feedback · 1");
  // and: she is offered a comment on the whole copy, with no choice of who sees it
  await expect(column.getByRole("button", { name: "Comment on the whole copy" })).toBeVisible();
  await column.getByRole("button", { name: "Comment on the whole copy" }).click();
  await expect(column.getByRole("region", { name: "A new draft" })).toBeVisible();
  await expect(column.getByRole("group", { name: "Seen by" })).toHaveCount(0);
});

test("a guest replying to a comment for the readers is told only they and the authors see the reply, and nothing on their own comment", async ({
  page,
}) => {
  // given: Priya reading in the guest's view, the authors' comment for the readers and her own comment given
  await aServerWithAccounts(page);
  await guestReadingAnswered(page);
  const piece = (id: string, visibility: string, by: string, mine: boolean) => ({
    id,
    about: { kind: "reading_copy", reading_copy: "copy_lena", place: { kind: "whole" } },
    visibility,
    comment: [{ kind: "paragraph", runs: [{ kind: "text", text: `Said by ${by}.` }] }],
    draft: false,
    by_you: mine,
    written_by: by,
    written_at: "2026-12-17T10:00:00Z",
    submitted_at: "2026-12-17T10:05:00Z",
  });
  await page.route(
    (url) => url.pathname === "/api/feedback/on",
    (route) => {
      const subjects = new URL(route.request().url()).searchParams.get("subjects") ?? "";
      if (subjects.startsWith("feedback:")) {
        return route.fulfill({ json: [] });
      }

      return route.fulfill({
        json: [
          piece("feedback_for_the_readers", "readers", "Ada", false),
          piece("feedback_hers", "members", "Priya", true),
        ],
      });
    },
  );
  await page.goto("/guest/reading");
  await expect(page.getByText("The shuttle flew across the loom.")).toBeVisible();
  const column = page.getByRole("complementary", { name: "Feedback" });
  if (!(await column.isVisible())) {
    await page.locator('.drawer-tab[aria-controls="reading-feedback"]').click();
  }

  // when: she begins a reply to the comment for the readers, and one to her own comment
  const replyTo = async (id: string) => {
    const note = column.locator(`.note[data-feedback="${id}"]`);
    await note.getByRole("button", { name: "Reply to this comment" }).click();

    return note.locator(".reply");
  };
  const toTheOneForTheReaders = await replyTo("feedback_for_the_readers");
  const toHerOwn = await replyTo("feedback_hers");

  // then: the reply to the one for the readers says only she and the authors see it, her own comment's nothing
  await expect(toTheOneForTheReaders.locator(".read-by")).toHaveText(
    "Only you and the authors see your reply.",
  );
  await expect(toHerOwn.getByRole("textbox")).toBeVisible();
  await expect(toHerOwn.locator(".read-by")).toHaveCount(0);
});

test("a guest sees the figures of the copy they read", async ({ page }) => {
  // given: Priya reading in the guest's view, her copy showing a map
  await aServerWithAccounts(page);
  await guestReadingAnswered(page);

  // when: she opens the guest's view
  await page.goto("/guest/reading");

  // then: the map is shown, its picture loaded
  const map = page.getByRole("figure", { name: "The harbour map" }).locator("img");
  await expect(map).toBeVisible();
  await expect
    .poll(() => map.evaluate((shown: HTMLImageElement) => shown.naturalWidth))
    .toBeGreaterThan(0);
  await expect(page.locator("figcaption")).toHaveText("The harbour map");
});

test("a guest goes on reading the one copy they joined, with nothing else of the project", async ({
  page,
}) => {
  // given: Priya's own link, followed on another device
  await aServerWithAccounts(page);
  await ownLinksAnswered(page);
  await guestReadingAnswered(page);
  await page.goto("/guest#priyas-own-token");

  // when: she goes on reading
  await page.getByRole("link", { name: "Go on reading" }).click();

  // then: the copy she joined opens in the guest's view, under her name
  await expect(page).toHaveURL(/\/guest\/reading$/);
  await expect(page.getByRole("heading", { name: "The Loom" })).toBeVisible();
  await expect(page.getByText("The shuttle flew across the loom.")).toBeVisible();
  await expect(page.locator(".copy-name")).toHaveText("Chapters 1–3");
  await expect(page.locator(".masthead .guest-name")).toHaveText("Priya");
  // and: nothing of the project is offered, neither its views, other copies nor sharing
  await expect(page.getByRole("link", { name: "Weaveling" })).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Write" })).toHaveCount(0);
  await expect(page.locator(".switcher")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Share…" })).toHaveCount(0);
});

test("a guest who just joined starts reading in the guest's view", async ({ page }) => {
  // given: Priya, who just joined through a link
  await aServerWithAccounts(page);
  await linksAnswered(page, { "lena-link": OPEN });
  await guestReadingAnswered(page);
  await page.goto("/shared#lena-link");
  await asAGuest(page);
  await page.getByLabel("Your name").fill("Priya");
  await page.getByRole("button", { name: "Start reading" }).click();
  await expect(page.getByRole("heading", { name: "Your own link" })).toBeVisible();

  // when: she starts reading
  await page.getByRole("link", { name: "Start reading" }).click();

  // then: the copy opens in the guest's view
  await expect(page).toHaveURL(/\/guest\/reading$/);
  await expect(page.getByText("The shuttle flew across the loom.")).toBeVisible();
});

test("the guest's view without a guest's session says how to come back", async ({ page }) => {
  // given: nobody signed in as a guest on this device
  await aServerWithAccounts(page);
  await guestReadingAnswered(page, { signedIn: false });

  // when: the guest's view is opened
  await page.goto("/guest/reading");

  // then: it says to follow one's own link
  await expect(
    page.getByRole("heading", { name: "You aren’t reading as a guest here" }),
  ).toBeVisible();
});

test("a guest changes their name and has their own link sent again from their menu", async ({
  page,
}) => {
  // given: Priya reading in the guest's view, having left her address
  await aServerWithAccounts(page);
  const asked = await guestReadingAnswered(page);
  await page.goto("/guest/reading");

  // when: she changes her name from her menu
  await page.getByRole("button", { name: "Menu for Priya" }).click();
  await page.locator(".menu").getByRole("button", { name: "Change your name" }).click();
  await page.getByRole("dialog").getByLabel("Your name").fill("Priya R.");
  await page.getByRole("button", { name: "Save" }).click();

  // then: she goes by it from now on
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Menu for Priya R." })).toHaveText("Priya R.");
  expect(asked.renamed).toEqual(["Priya R."]);

  // when: she has her own link sent again
  await page.getByRole("button", { name: "Menu for Priya R." }).click();
  await page.locator(".menu").getByRole("button", { name: "Send my link again" }).click();

  // then: she is told it is on its way, the one before works no more, and her other devices are signed out
  await expect(
    page.getByText(
      "A new link is on its way to your email. The one before no longer works, and your other devices are signed out.",
    ),
  ).toBeVisible();
  expect(asked.linksSent).toBe(1);
});

test("a guest who left an address turns mails of mentions on and off from their menu", async ({
  page,
}) => {
  // given: Priya reading in the guest's view, having left her address and asked for no mails of mentions
  await aServerWithAccounts(page);
  const asked = await guestReadingAnswered(page);
  await page.goto("/guest/reading");
  await page.getByRole("button", { name: "Menu for Priya" }).click();
  const mentions = page.locator(".menu").getByRole("button", { name: "Mail me when I am mentioned" });

  // then: her menu shows them off
  await expect(mentions).toHaveAttribute("aria-pressed", "false");

  // when: she turns them on
  await mentions.click();

  // then: they are on, and she is told so
  await expect(mentions).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText("We’ll mail you when someone mentions you.")).toBeVisible();
  expect(asked.mentions).toEqual([true]);
});

test("a guest who left an address allows the authors to invite them again from their menu", async ({
  page,
}) => {
  // given: Priya reading in the guest's view, having left her address
  await aServerWithAccounts(page);
  const asked = await guestReadingAnswered(page);
  await page.goto("/guest/reading");
  await page.getByRole("button", { name: "Menu for Priya" }).click();
  const inviteAgain = page.locator(".menu").getByRole("button", { name: "Authors may invite me again" });

  // then: her menu shows it not allowed
  await expect(inviteAgain).toHaveAttribute("aria-pressed", "false");

  // when: she allows it
  await inviteAgain.click();

  // then: it is allowed, and she is told so
  await expect(inviteAgain).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText("The authors may invite you again.")).toBeVisible();
  expect(asked.invitedAgain).toEqual([true]);
});

test("a guest asks to be forgotten from their menu, and confirms it", async ({ page }) => {
  // given: Priya reading in the guest's view
  await aServerWithAccounts(page);
  const asked = await guestReadingAnswered(page);
  await page.goto("/guest/reading");

  // when: she asks to be forgotten, but cancels
  await page.getByRole("button", { name: "Menu for Priya" }).click();
  await page.locator(".menu").getByRole("button", { name: "Forget me" }).click();
  const asking = page.getByRole("dialog", { name: "Leave and be forgotten?" });
  await expect(asking).toContainText("Your comments stay with the authors, without your name, unless you delete them below.");
  await asking.getByRole("button", { name: "Cancel" }).click();

  // then: nothing is forgotten
  await expect(asking).toHaveCount(0);
  expect(asked.forgotten).toEqual([]);

  // when: she asks again, and confirms
  await page.getByRole("button", { name: "Menu for Priya" }).click();
  await page.locator(".menu").getByRole("button", { name: "Forget me" }).click();
  await expect(asking.getByRole("checkbox", { name: "Delete my comments" })).not.toBeChecked();
  await asking.getByRole("button", { name: "Forget me" }).click();

  // then: she is forgotten, her comments kept, and told so
  await expect(page.getByRole("heading", { name: "You are forgotten" })).toBeVisible();
  expect(asked.forgotten).toEqual([{ deleteComments: false }]);
});

test("a guest forgotten from their menu can also delete their comments", async ({ page }) => {
  // given: Priya reading in the guest's view
  await aServerWithAccounts(page);
  const asked = await guestReadingAnswered(page);
  await page.goto("/guest/reading");

  // when: she asks to be forgotten with her comments, and confirms
  await page.getByRole("button", { name: "Menu for Priya" }).click();
  await page.locator(".menu").getByRole("button", { name: "Forget me" }).click();
  const asking = page.getByRole("dialog", { name: "Leave and be forgotten?" });
  await expect(asking).toContainText("Replies from others stay.");
  await asking.getByRole("checkbox", { name: "Delete my comments" }).check();
  await asking.getByRole("button", { name: "Forget me" }).click();

  // then: she is forgotten, her comments asked to be deleted
  await expect(page.getByRole("heading", { name: "You are forgotten" })).toBeVisible();
  expect(asked.forgotten).toEqual([{ deleteComments: true }]);
});

/// Answers the link that forgets a guest, knowing one token.
/// Tells which tokens were sent, and whether each asked to keep the project from inviting again.
async function forgettingAnswered(
  page: Page,
  known = "forget-token",
): Promise<{ token: string; block: boolean; deleteComments: boolean }[]> {
  const sent: { token: string; block: boolean; deleteComments: boolean }[] = [];
  await page.route(
    (url) => url.pathname === "/api/guests/forget",
    (route) => {
      const asked = route.request().postDataJSON() as {
        token: string;
        block: boolean;
        delete_comments: boolean;
      };
      const token = asked.token;
      sent.push({
        token,
        block: asked.block,
        deleteComments: asked.delete_comments,
      });
      return token === known
        ? route.fulfill({ status: 204 })
        : route.fulfill({ status: 404, json: { type: "not-found", detail: "no such link" } });
    },
  );

  return sent;
}

test("the link in an invitation mail forgets its guest once they confirm", async ({ page }) => {
  // given: the link from an invitation mail, followed signed out
  await aServerWithAccounts(page);
  const sent = await forgettingAnswered(page);
  await page.goto("/guest/forget#forget-token");

  // then: it says what forgetting means, and forgets nothing yet
  await expect(page.getByRole("heading", { name: "Leave and be forgotten?" })).toBeVisible();
  await expect(page.getByText("This cannot be undone.", { exact: false })).toBeVisible();
  expect(sent).toEqual([]);

  // and: the project is left free to invite again, and the comments are kept
  await expect(
    page.getByRole("checkbox", { name: "Don't invite me to this work again" }),
  ).not.toBeChecked();
  await expect(page.getByRole("checkbox", { name: "Delete my comments" })).not.toBeChecked();

  // when: they confirm
  await page.getByRole("button", { name: "Forget me" }).click();

  // then: they are forgotten, and told so
  await expect(page.getByRole("heading", { name: "You are forgotten" })).toBeVisible();
  expect(sent).toEqual([{ token: "forget-token", block: false, deleteComments: false }]);
});

test("the link in an invitation mail can also keep the project from inviting again", async ({
  page,
}) => {
  // given: the link from an invitation mail, followed signed out
  await aServerWithAccounts(page);
  const sent = await forgettingAnswered(page);
  await page.goto("/guest/forget#forget-token");
  // and: told that only a fingerprint of the address is kept for it
  await expect(
    page.getByText("only a fingerprint of your address is kept", { exact: false }),
  ).toBeVisible();

  // when: the project is not to invite again, and they confirm
  await page.getByRole("checkbox", { name: "Don't invite me to this work again" }).check();
  await page.getByRole("button", { name: "Forget me" }).click();

  // then: they are forgotten, the project asked to keep from inviting them
  await expect(page.getByRole("heading", { name: "You are forgotten" })).toBeVisible();
  expect(sent).toEqual([{ token: "forget-token", block: true, deleteComments: false }]);
});

test("the link in an invitation mail can also delete the guest's comments", async ({ page }) => {
  // given: the link from an invitation mail, followed signed out
  await aServerWithAccounts(page);
  const sent = await forgettingAnswered(page);
  await page.goto("/guest/forget#forget-token");

  // when: their comments are to go too, and they confirm
  await page.getByRole("checkbox", { name: "Delete my comments" }).check();
  await page.getByRole("button", { name: "Forget me" }).click();

  // then: they are forgotten, their comments asked to be deleted
  await expect(page.getByRole("heading", { name: "You are forgotten" })).toBeVisible();
  expect(sent).toEqual([{ token: "forget-token", block: false, deleteComments: true }]);
});

test("a link to forget a guest that leads nowhere says so", async ({ page }) => {
  // given: a link cut short
  await aServerWithAccounts(page);
  await forgettingAnswered(page);
  await page.goto("/guest/forget#forget-tok");

  // when: they confirm
  await page.getByRole("button", { name: "Forget me" }).click();

  // then: it says the link leads nowhere
  await expect(
    page.getByRole("heading", { name: "This link doesn’t lead to anything" }),
  ).toBeVisible();
  await expect(page.getByText("The link to forget you is not complete.", { exact: false })).toBeVisible();
});

test("a guest is told what they chose in their language", async ({ browser }) => {
  // given: Priya reading in german in the guest's view, having left her address
  const context = await browser.newContext({ locale: "de-DE" });
  const page = await context.newPage();
  await aServerWithAccounts(page);
  await guestReadingAnswered(page);
  await page.goto("/guest/reading");
  await page.getByRole("button", { name: "Menü für Priya" }).click();

  // when: she allows the authors to invite her again
  await page.locator(".menu").getByRole("button", { name: "Wieder einladen erlaubt" }).click();

  // then: she is told so in german
  await expect(
    page.getByText("Die Autorinnen und Autoren dürfen dich wieder einladen."),
  ).toBeVisible();
  await context.close();
});

test("a guest who left no address is offered no link again, and leaves on this device", async ({
  page,
}) => {
  // given: Priya reading in the guest's view, having left no address
  await aServerWithAccounts(page);
  const asked = await guestReadingAnswered(page, { leftEmail: false });
  await page.goto("/guest/reading");

  // when: she opens her menu
  await page.getByRole("button", { name: "Menu for Priya" }).click();

  // then: no link can be sent to her
  await expect(page.locator(".menu").getByRole("button", { name: "Send my link again" })).toHaveCount(0);
  await expect(page.locator(".menu").getByRole("button", { name: "Mail me when I am mentioned" })).toHaveCount(0);
  await expect(page.locator(".menu").getByRole("button", { name: "Authors may invite me again" })).toHaveCount(0);

  // when: she leaves on this device
  await page.locator(".menu").getByRole("button", { name: "Leave on this device" }).click();

  // then: her session here ends, and she is told how to come back
  await expect(
    page.getByRole("heading", { name: "You aren’t reading as a guest here" }),
  ).toBeVisible();
  expect(asked.left).toBe(1);
});

test("whoever followed a guest's own link not theirs leaves on this device", async ({ page }) => {
  // given: Priya's own link, followed by someone else
  await aServerWithAccounts(page);
  await ownLinksAnswered(page);
  const asked = await guestReadingAnswered(page);
  await page.goto("/guest#priyas-own-token");
  await expect(page.getByRole("heading", { name: "Welcome back, Priya" })).toBeVisible();

  // when: they say it is not them
  await page.getByRole("button", { name: "Not you?" }).click();

  // then: the session begun here ends
  await expect(
    page.getByRole("heading", { name: "You aren’t reading as a guest here" }),
  ).toBeVisible();
  expect(asked.left).toBe(1);
});

test("a guest reads the authors' reply to their feedback, mentioning her, and replies in turn", async ({
  page,
}) => {
  // given: Priya reading in the guest's view, her feedback given, and Ada's reply to it, mentioning her
  await aServerWithAccounts(page);
  await guestReadingAnswered(page);
  const whole = { kind: "reading_copy", reading_copy: "copy_lena", place: { kind: "whole" } };
  const replies: Record<string, unknown>[] = [
    {
      id: "feedback_ada",
      about: { kind: "feedback", feedback: "feedback_priya" },
      comment: [
        {
          kind: "paragraph",
          runs: [
            { kind: "mention", guest: "guest_priya", name: "Priya" },
            { kind: "text", text: " why so?" },
          ],
        },
      ],
      draft: false,
      by_you: false,
      written_by: "Ada",
      written_at: "2026-12-03T11:00:00Z",
      submitted_at: "2026-12-03T11:00:00Z",
    },
  ];
  await page.route(
    (url) => url.pathname === "/api/feedback/on",
    (route) => {
      const asked = new URL(route.request().url()).searchParams.get("subjects") ?? "";
      return route.fulfill({
        json: asked.startsWith("feedback:")
          ? replies
          : [
              {
                id: "feedback_priya",
                about: whole,
                comment: [{ kind: "paragraph", runs: [{ kind: "text", text: "Lovely loom." }] }],
                draft: false,
                by_you: true,
                written_by: "Priya",
                by_a_guest: true,
                written_at: "2026-12-03T10:00:00Z",
                submitted_at: "2026-12-03T10:05:00Z",
                replies: replies.length,
              },
            ],
      });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/feedback/drafts",
    (route) => route.fulfill({ json: [] }),
  );
  await page.route(
    (url) => url.pathname === "/api/feedback",
    (route) => {
      const { about, comment } = route.request().postDataJSON();
      const reply = {
        id: `feedback_reply_${replies.length}`,
        about,
        comment,
        draft: false,
        by_you: true,
        written_by: "Priya",
        by_a_guest: true,
        written_at: "2026-12-03T12:00:00Z",
        submitted_at: "2026-12-03T12:00:00Z",
      };
      replies.push(reply);
      return route.fulfill({ status: 201, json: reply });
    },
  );
  await page.goto("/guest/reading");
  const opening = page.locator('.drawer-tab[aria-controls="reading-feedback"]');
  if ((await opening.getAttribute("aria-expanded")) === "false") {
    await opening.click();
  }
  const column = page.getByRole("complementary", { name: "Feedback" });
  const hers = column.locator('.note[data-feedback="feedback_priya"]');
  await expect(hers).toContainText("Lovely loom.");

  // when: she opens the replies to it
  await hers.getByRole("button", { name: "1 reply" }).click();

  // then: she reads Ada's
  const thread = hers.getByRole("region", { name: "Replies" });
  await expect(thread.locator(".reply")).toHaveCount(1);
  await expect(thread.locator(".reply").first()).toContainText("Ada");
  await expect(thread.locator(".reply").first()).toContainText("@Priya why so?");
  // and: her mention names her, leading to no page, as a guest has none
  await expect(thread.locator(".reply").first().locator(".mention")).toHaveText("@Priya");
  await expect(thread.locator(".reply").first().locator("a.mention")).toHaveCount(0);

  // when: she replies in turn
  await thread.getByRole("button", { name: "Reply to this comment" }).click();
  await expect(thread.getByRole("textbox", { name: "Your comment" })).toBeFocused();
  await page.keyboard.type("The boats.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: her reply is in the thread too
  await expect(thread.locator(".reply")).toHaveCount(2);
  await expect(thread.locator(".reply").last()).toContainText("The boats.");
});
