import { test, expect, type Page } from "./support/test";

import {
  ADA,
  HER_PASSWORD,
  aServerWithAccounts,
  signIn,
  subscribedTo,
  toldOfNotices,
  type Noticed,
  type Server,
} from "./support/accounts";

const MADE_AN_AUTHOR: Noticed = {
  id: "notice_1",
  noted_at: "2026-10-30T09:00:00Z",
  about: { kind: "role-changed", project: "project_1", role: "author", by: "account_ada" },
  names: { account_ada: "Ada Lovelace", project_1: "Shared" },
};

const MADE_A_READER: Noticed = {
  id: "notice_2",
  noted_at: "2026-10-29T09:00:00Z",
  about: { kind: "role-changed", project: "project_2", role: "reader" },
};

const MENTIONED_BY_ADA: Noticed = {
  id: "notice_3",
  noted_at: "2026-10-31T09:00:00Z",
  about: { kind: "mentioned", project: "project_1", feedback: "feedback_1", by: "account_ada" },
  names: { account_ada: "Ada Lovelace", project_1: "Shared" },
};

const MENTIONED_BY_SOMEONE_GONE: Noticed = {
  id: "notice_4",
  noted_at: "2026-10-30T08:00:00Z",
  about: { kind: "mentioned", project: "project_2", feedback: "feedback_2", by: "account_gone" },
};

const MENTIONED_OUTSIDE_THE_PROJECT: Noticed = {
  id: "notice_7",
  noted_at: "2026-11-01T09:00:00Z",
  about: {
    kind: "mentioned",
    project: "project_3",
    feedback: "feedback_3",
    by: "account_ada",
    subject: { kind: "reading-copy", id: "reading_copy_3" },
  },
  names: { account_ada: "Ada Lovelace", project_3: "The Loom" },
};

const SHARED_BY_ADA: Noticed = {
  id: "notice_5",
  noted_at: "2026-12-09T09:00:00Z",
  about: {
    kind: "shared-with-you",
    project: "project_1",
    shared: { kind: "reading-copy", id: "reading_copy_1" },
    invitation: "invitation_1",
    token: "token_for_you",
    by: "account_ada",
  },
  names: { account_ada: "Ada Lovelace", project_1: "The Loom" },
};

const SHARED_BY_SOMEONE_GONE: Noticed = {
  id: "notice_6",
  noted_at: "2026-12-08T09:00:00Z",
  about: {
    kind: "shared-with-you",
    project: "project_2",
    shared: { kind: "reading-copy", id: "reading_copy_2" },
    invitation: "invitation_2",
    token: "token_too",
  },
};

const NOT_MAILED_TO_LENA: Noticed = {
  id: "notice_7",
  noted_at: "2026-12-09T10:00:00Z",
  about: {
    kind: "not-delivered",
    to: "lena@example.org",
    about: {
      kind: "shared-with-you",
      project: "project_1",
      shared: { kind: "reading-copy", id: "reading_copy_1" },
      invitation: "invitation_3",
      token: "token_for_lena",
    },
  },
  names: { project_1: "The Loom" },
};

const NOT_DELIVERED_INTO_THE_LOOM: Noticed = {
  id: "notice_8",
  noted_at: "2026-12-10T10:00:00Z",
  about: {
    kind: "not-delivered",
    to: "otto@example.org",
    about: {
      kind: "invited",
      into: { kind: "project", project: "project_1", role: "author" },
      invitation: "invitation_4",
      by: "account_ada",
    },
  },
  names: { project_1: "The Loom" },
};

const NOT_DELIVERED_INTO_THE_INSTANCE: Noticed = {
  id: "notice_9",
  noted_at: "2026-12-10T09:00:00Z",
  about: {
    kind: "not-delivered",
    to: "mia@example.org",
    about: { kind: "invited", into: { kind: "instance" }, invitation: "invitation_5" },
  },
};

const bell = (page: Page) => page.locator(".masthead .bell-button");
const notifications = (page: Page) => page.getByRole("dialog", { name: "Notifications" });

async function signedInNoticed(page: Page, notices: Noticed[]): Promise<Server> {
  const server = await aServerWithAccounts(page);
  server.notices = notices;
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);

  return server;
}

test("a role changed while one was away is in the bell, saying who changed it and where", async ({
  page,
}) => {
  // given: two roles changed while the author was away
  await signedInNoticed(page, [MADE_AN_AUTHOR, MADE_A_READER]);

  // then: the bell counts them
  await expect(bell(page)).toHaveAccessibleName("Notifications: 2 new");
  // when: it is opened
  await bell(page).click();

  // then: each says who changed it and where, when known
  const roles = notifications(page).locator("section", { hasText: "Roles" });
  await expect(roles.getByRole("listitem")).toHaveText([
    /Ada Lovelace made you an author of Shared\./,
    /You are now a reader of a project\./,
  ]);
});

test("a mention is in the bell, saying who mentioned one and where, leading to the comment", async ({
  page,
}) => {
  // given: two mentions while the author was away, and a role changed
  const server = await signedInNoticed(page, [
    MENTIONED_BY_ADA,
    MENTIONED_BY_SOMEONE_GONE,
    MADE_AN_AUTHOR,
  ]);

  // when: the bell is opened
  await bell(page).click();

  // then: the mentions are a group of their own, before the roles
  await expect(notifications(page).getByRole("heading", { level: 3 })).toHaveText([
    "Mentions",
    "Roles",
  ]);
  // and: each says who mentioned one and where, when known
  const mentions = notifications(page).locator("section", { hasText: "Mentions" });
  await expect(mentions.getByRole("listitem")).toHaveText([
    /Ada Lovelace mentioned you in a comment in Shared\./,
    /You were mentioned in a comment in a project\./,
  ]);

  // and: only the words naming the comment lead to it
  await expect(mentions.getByRole("link")).toHaveText(["in a comment", "in a comment"]);

  // when: the first is followed
  await mentions.getByRole("link").first().click();

  // then: it leads to the comment's own page
  await expect(page).toHaveURL(/\/projects\/project_1\/feedback\/feedback_1$/);
  // and: the bell is closed and the mention put away
  await expect(notifications(page)).toHaveCount(0);
  await expect.poll(() => server.dismissed).toEqual(["notice_3"]);
  await expect(bell(page)).toHaveAccessibleName("Notifications: 2 new");
});

test("a mention in a copy read from outside its project leads to the comment in that copy", async ({
  page,
}) => {
  // given: a mention in a copy the account joined as itself, outside its project
  const server = await signedInNoticed(page, [MENTIONED_OUTSIDE_THE_PROJECT]);

  // when: the bell is opened, and the mention followed
  await bell(page).click();
  const mentions = notifications(page).locator("section", { hasText: "Mentions" });
  await expect(mentions.getByRole("listitem")).toHaveText([
    /Ada Lovelace mentioned you in a comment in The Loom\./,
  ]);
  await mentions.getByRole("link").click();

  // then: it leads to the comment in the copy, read as the account itself
  await expect(page).toHaveURL(
    /\/shared-with-you\/reading-copy\/reading_copy_3\?feedback=feedback_3$/,
  );
  // and: the bell is closed and the mention put away
  await expect.poll(() => server.dismissed).toEqual(["notice_7"]);
});

test("a copy shared with one's address is in the bell, saying who shares it, leading to joining it", async ({
  page,
}) => {
  // given: two copies shared with the account's address, and a mention
  const server = await signedInNoticed(page, [
    SHARED_BY_ADA,
    SHARED_BY_SOMEONE_GONE,
    MENTIONED_BY_ADA,
  ]);

  // when: the bell is opened
  await bell(page).click();

  // then: what is shared is a group of its own, before the mentions
  await expect(notifications(page).getByRole("heading", { level: 3 })).toHaveText([
    "Shared with you",
    "Mentions",
  ]);
  // and: each says who shares it and of which work, when known
  const shared = notifications(page).locator("section", { hasText: "Shared with you" });
  await expect(shared.getByRole("listitem")).toHaveText([
    /Ada Lovelace shares a reading copy of The Loom with you\./,
    /Someone shares a reading copy of a project with you\./,
  ]);
  await expect(shared.getByRole("link")).toHaveText(["a reading copy", "a reading copy"]);

  // when: the first is followed
  await shared.getByRole("link").first().click();

  // then: it leads to joining the copy, the bell closed and the notice put away
  await expect(page).toHaveURL(/\/shared\/token_for_you$/);
  await expect(notifications(page)).toHaveCount(0);
  await expect.poll(() => server.dismissed).toEqual(["notice_5"]);
});

test("a link that could not be delivered is in the bell first, leading to the copy to pass it on by hand", async ({
  page,
}) => {
  // given: a link of the account's own that could not be delivered to lena, and a copy shared with it
  const server = await signedInNoticed(page, [SHARED_BY_ADA, NOT_MAILED_TO_LENA]);

  // when: the bell is opened
  await bell(page).click();

  // then: what could not be delivered is a group of its own, first
  await expect(notifications(page).getByRole("heading", { level: 3 })).toHaveText([
    "Could not be delivered",
    "Shared with you",
  ]);
  // and: it says for whom, to what, and what to do
  const unmailed = notifications(page).locator("section", { hasText: "Could not be delivered" });
  await expect(unmailed.getByRole("listitem")).toHaveText([
    /The invitation for lena@example\.org to a reading copy of The Loom could not be delivered\. Pass its link on by hand\./,
  ]);

  // when: it is followed
  await unmailed.getByRole("link", { name: "a reading copy" }).click();

  // then: it leads to the copy, the bell closed and the notice put away
  await expect(page).toHaveURL(/\/projects\/project_1\/read\/reading_copy_1$/);
  await expect(notifications(page)).toHaveCount(0);
  await expect.poll(() => server.dismissed).toEqual(["notice_7"]);
});

test("an invitation that could not be delivered leads to the invitations it is among", async ({
  page,
}) => {
  // given: an invitation into a project and one into the instance, neither delivered
  const server = await signedInNoticed(page, [
    NOT_DELIVERED_INTO_THE_LOOM,
    NOT_DELIVERED_INTO_THE_INSTANCE,
  ]);

  // when: the bell is opened
  await bell(page).click();

  // then: each says for whom, into what, and what to do
  const unmailed = notifications(page).locator("section", { hasText: "Could not be delivered" });
  await expect(unmailed.getByRole("listitem")).toHaveText([
    /The invitation for otto@example\.org to The Loom could not be delivered\. Withdraw it under the invitations and invite again later\./,
    /The invitation for mia@example\.org to this Weaveling instance could not be delivered\. Withdraw it under the invitations and invite again later\./,
  ]);

  // when: the one into the project is followed
  await unmailed.getByRole("link", { name: "the invitations" }).first().click();

  // then: it leads to the project's invitations, the bell closed and the notice put away
  await expect(page).toHaveURL(/\/projects\/project_1\/members\/invited$/);
  await expect(notifications(page)).toHaveCount(0);
  await expect.poll(() => server.dismissed).toEqual(["notice_8"]);
});

test("a mention is told in the reader's language", async ({ browser }) => {
  // given: a reader in german, mentioned twice
  const context = await browser.newContext({ locale: "de-DE" });
  const page = await context.newPage();
  const server = await aServerWithAccounts(page);
  server.notices = [MENTIONED_BY_ADA, MENTIONED_BY_SOMEONE_GONE];
  await page.goto("/");
  await page.getByLabel("E-Mail-Adresse").fill(ADA.email);
  await page.getByLabel("Passwort").fill(HER_PASSWORD);
  await page.getByRole("button", { name: "Anmelden", exact: true }).click();

  // when: the bell is opened
  await page.locator(".masthead .bell-button").click();

  // then: the mentions are told in german
  const told = page.getByRole("dialog", { name: "Benachrichtigungen" });
  await expect(told.getByRole("heading", { name: "Erwähnungen" })).toBeVisible();
  await expect(told.getByRole("listitem")).toHaveText([
    /Ada Lovelace hat dich in einem Kommentar in Shared erwähnt\./,
    /Du wurdest in einem Kommentar in einem Projekt erwähnt\./,
  ]);
  await context.close();
});

test.describe("in UTC", () => {
  test.use({ timezoneId: "UTC" });

  test("each notice says when it was noted", async ({ page }) => {
    // given: the bell open on a notice
    await signedInNoticed(page, [MADE_AN_AUTHOR]);
    await bell(page).click();

    // then: it says when it was noted
    const when = notifications(page).getByRole("listitem").locator("time");
    await expect(when).toHaveText("30 Oct 2026, 09:00");
    await expect(when).toHaveAttribute("datetime", "2026-10-30T09:00:00Z");
  });
});

test("a notice dismissed is put away for good", async ({ page }) => {
  // given: the bell open on two notices
  const server = await signedInNoticed(page, [MADE_AN_AUTHOR, MADE_A_READER]);
  await bell(page).click();

  // when: one is dismissed
  await notifications(page)
    .getByRole("listitem")
    .filter({ hasText: "Shared" })
    .getByRole("button", { name: "Dismiss" })
    .click();

  // then: it is put away for good
  await expect(notifications(page).getByRole("listitem")).toHaveCount(1);
  await expect(bell(page)).toHaveAccessibleName("Notifications: 1 new");
  expect(server.dismissed).toEqual(["notice_1"]);
});

test("dismissing what a project shared asks first and leaves the project free to invite again", async ({
  page,
}) => {
  // given: the bell open on what ada shared
  const server = await signedInNoticed(page, [SHARED_BY_ADA]);
  await bell(page).click();

  // when: it is dismissed
  await notifications(page).getByRole("button", { name: "Dismiss" }).click();

  // then: it asks first, the project left free to invite again
  await expect(notifications(page)).toContainText("Dismiss the notice?");
  await expect(
    notifications(page).getByRole("checkbox", { name: "Don't invite me to this project again" }),
  ).not.toBeChecked();
  // when: it is dismissed as asked
  await notifications(page).getByRole("button", { name: "Dismiss" }).click();

  // then: it is put away, the project not blocked
  await expect(notifications(page).getByRole("listitem")).toHaveCount(0);
  expect(server.dismissed).toEqual(["notice_5"]);
  expect(server.blocked).toEqual([]);
});

test("dismissing what a project shared can keep the project from inviting again", async ({
  page,
}) => {
  // given: the bell open on what ada shared, dismissing asked about
  const server = await signedInNoticed(page, [SHARED_BY_ADA]);
  await bell(page).click();
  await notifications(page).getByRole("button", { name: "Dismiss" }).click();

  // when: the project is not to invite again, and it is dismissed
  await notifications(page)
    .getByRole("checkbox", { name: "Don't invite me to this project again" })
    .check();
  await notifications(page).getByRole("button", { name: "Dismiss" }).click();

  // then: the project is blocked from inviting, and the notice put away
  await expect(notifications(page).getByRole("listitem")).toHaveCount(0);
  expect(server.blocked).toEqual([
    { subject: { kind: "project", id: "project_1" }, from: "inviting" },
  ]);
  expect(server.dismissed).toEqual(["notice_5"]);
});

test("dismissing what a project shared can be taken back", async ({ page }) => {
  // given: the bell open on what ada shared, dismissing asked about
  const server = await signedInNoticed(page, [SHARED_BY_ADA]);
  await bell(page).click();
  await notifications(page).getByRole("button", { name: "Dismiss" }).click();

  // when: it goes back
  await notifications(page).getByRole("button", { name: "Back" }).click();

  // then: the notice stays as it was, nothing done
  await expect(notifications(page).getByRole("listitem")).toHaveCount(1);
  await expect(notifications(page)).not.toContainText("Dismiss the notice?");
  expect(server.dismissed).toEqual([]);
  expect(server.blocked).toEqual([]);
});

test("a notice gone meanwhile is put away without a word", async ({ page }) => {
  // given: the bell open on a notice gone meanwhile
  const server = await signedInNoticed(page, [MADE_AN_AUTHOR]);
  await bell(page).click();
  server.notices = [];

  // when: it is dismissed
  await notifications(page).getByRole("button", { name: "Dismiss" }).click();

  // then: it is put away without a word
  await expect(notifications(page).getByRole("listitem")).toHaveCount(0);
  await expect(notifications(page).getByRole("alert")).toHaveCount(0);
});

test("a notice that cannot be put away says so and stays", async ({ page }) => {
  // given: the bell open on a notice that cannot be put away
  await signedInNoticed(page, [MADE_AN_AUTHOR]);
  await page.route(
    (url) => url.pathname.endsWith("/dismissed"),
    (route) => route.fulfill({ status: 500, json: { type: "unexpected" } }),
  );
  await bell(page).click();

  // when: it is dismissed
  await notifications(page).getByRole("button", { name: "Dismiss" }).click();

  // then: it says so and stays
  await expect(notifications(page).getByRole("alert")).toBeVisible();
  await expect(notifications(page).getByRole("listitem")).toHaveCount(1);
});

test("a role changed while the bell is open shows at once", async ({ page }) => {
  // given: the bell open with nothing new
  const server = await signedInNoticed(page, []);
  await bell(page).click();
  await expect(notifications(page)).toContainText("Nothing new just now.");
  await expect.poll(() => subscribedTo(server, "notifications").length).toBe(1);

  // when: a role is changed
  server.notices = [MADE_AN_AUTHOR];
  toldOfNotices(server, MADE_AN_AUTHOR.id);

  // then: it shows at once
  await expect(notifications(page).getByRole("listitem")).toHaveText([
    /Ada Lovelace made you an author of Shared\./,
  ]);
});

test("a changed role is told in the reader's language", async ({ browser }) => {
  // given: a reader in german, two roles changed
  const context = await browser.newContext({ locale: "de-DE" });
  const page = await context.newPage();
  const server = await aServerWithAccounts(page);
  server.notices = [MADE_AN_AUTHOR, MADE_A_READER];
  await page.goto("/");
  await page.getByLabel("E-Mail-Adresse").fill(ADA.email);
  await page.getByLabel("Passwort").fill(HER_PASSWORD);
  await page.getByRole("button", { name: "Anmelden", exact: true }).click();

  // when: the bell is opened
  await page.locator(".masthead .bell-button").click();

  // then: the changes are told in german
  const told = page.getByRole("dialog", { name: "Benachrichtigungen" });
  await expect(told.getByRole("heading", { name: "Rollen" })).toBeVisible();
  await expect(told.getByRole("listitem")).toHaveText([
    /Ada Lovelace hat deine Rolle in Shared zu Autor:in geändert\./,
    /Deine Rolle in einem Projekt ist jetzt Leser:in\./,
  ]);
  await context.close();
});

for (const width of [320, 1280]) {
  test(`a changed role and its Dismiss fit the bell at ${width}px`, async ({ page }) => {
    // given: a window of the given width
    await page.setViewportSize({ width, height: 800 });
    // and: the bell open on a notice
    await signedInNoticed(page, [MADE_AN_AUTHOR]);
    await bell(page).click();

    // then: the notice and its dismiss fit inside it
    const shown = (await notifications(page).boundingBox())!;
    const dismiss = (await notifications(page).getByRole("button", { name: "Dismiss" }).boundingBox())!;
    expect(shown.x).toBeGreaterThanOrEqual(0);
    expect(shown.x + shown.width).toBeLessThanOrEqual(width);
    expect(dismiss.x + dismiss.width).toBeLessThanOrEqual(shown.x + shown.width);
  });
}
