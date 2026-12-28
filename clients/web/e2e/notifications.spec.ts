import { test, expect, type Page } from "./support/test";

import {
  ADA,
  HER_PASSWORD,
  aServerWithAccounts,
  signIn,
  endedOn,
  subscribedTo,
  toldOfMine,
  type Server,
  type ToYou,
} from "./support/accounts";

const SHARED: ToYou = {
  id: "invitation_7",
  project: "project_1",
  project_name: "Shared",
  role: "author",
  invited_by: "Grace Hopper",
  until: "2026-11-05T08:00:00Z",
};

const UNNAMED: ToYou = {
  id: "invitation_8",
  project: "project_2",
  role: "reader",
  until: "2026-11-05T08:00:00Z",
};

const bell = (page: Page) => page.locator(".masthead .bell-button");
const notifications = (page: Page) => page.getByRole("dialog", { name: "Notifications" });

async function signedInInvitedTo(page: Page, toYou: ToYou[]): Promise<Server> {
  const server = await aServerWithAccounts(page);
  server.toYou = toYou;
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);

  return server;
}

async function signedInInGermanInvitedTo(page: Page, toYou: ToYou[]): Promise<Server> {
  const server = await aServerWithAccounts(page);
  server.toYou = toYou;
  await page.goto("/");
  await page.getByLabel("E-Mail-Adresse").fill(ADA.email);
  await page.getByLabel("Passwort").fill(HER_PASSWORD);
  await page.getByRole("button", { name: "Anmelden", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Anmelden" })).toHaveCount(0);

  return server;
}

test("the bell tells how many invitations wait, and each says into what, from whom and as what", async ({
  page,
}) => {
  // given: an author invited into two projects, one unnamed
  await signedInInvitedTo(page, [SHARED, UNNAMED]);

  // then: the bell counts them
  await expect(bell(page)).toHaveAccessibleName("Notifications: 2 new");
  await expect(bell(page)).toContainText("2");
  // when: it is opened
  await bell(page).click();

  // then: each says into what, from whom when known, as what, and until when
  const listed = notifications(page).getByRole("listitem");
  await expect(listed).toHaveText([
    /Grace Hopper invites you into Shared as an author\.Open until 5 Nov 2026/,
    /You are invited into a project as a reader\.Open until 5 Nov 2026/,
  ]);
  // and: each is led by who invited, or by the bell where nobody is named
  await expect(listed.nth(0).locator(".avatar")).toHaveText("G");
  await expect(listed.nth(1).locator(".avatar.marked")).toBeVisible();
});

test("joining from the bell takes the invitation up and says so quietly", async ({
  page,
}) => {
  // given: the bell open on an invitation
  const server = await signedInInvitedTo(page, [SHARED]);
  await bell(page).click();

  // when: it is joined
  await notifications(page).getByRole("button", { name: "Join" }).click();

  // then: it is taken up, said so quietly
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "You joined Shared. It will appear in your list in a moment.",
  );
  expect(server.answered).toEqual(["accept:invitation_7"]);
  // and: the bell has nothing new
  await expect(notifications(page)).toContainText(
    "Nothing new just now.",
  );
  await expect(bell(page)).toHaveAccessibleName("Notifications");
});

test("joining an invitation a moment before it can be taken up joins it once it can", async ({
  page,
}) => {
  // given: the bell open on an invitation
  const server = await signedInInvitedTo(page, [SHARED]);
  await bell(page).click();
  // and: the first taking up refused, as the invitation is not yet one that can be taken up
  let tries = 0;
  await page.route(
    (url) => url.pathname.endsWith("/invitations/invitation_7/accept"),
    async (route) => {
      tries += 1;
      if (tries === 1) {
        return route.fulfill({
          status: 422,
          contentType: "application/problem+json",
          body: JSON.stringify({ type: "invitation-invalid", status: 422, detail: "invitation-invalid" }),
        });
      }
      return route.fallback();
    },
  );

  // when: it is joined
  await notifications(page).getByRole("button", { name: "Join" }).click();

  // then: it is joined
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "You joined Shared. It will appear in your list in a moment.",
  );
  expect(server.answered, "listed a moment before it could be taken up, it is taken up on trying again").toEqual([
    "accept:invitation_7",
  ]);
  // and: no refusal is shown
  await expect(notifications(page).getByRole("alert")).toHaveCount(0);
});

test("declining from the bell turns the invitation down and says so quietly", async ({
  page,
}) => {
  // given: the bell open on an invitation
  const server = await signedInInvitedTo(page, [SHARED]);
  await bell(page).click();

  // when: it is declined, the project left free to invite again
  await notifications(page).getByRole("button", { name: "Decline" }).click();
  await expect(notifications(page)).toContainText("Decline the invitation?");
  await expect(
    notifications(page).getByRole("checkbox", { name: "Don't invite me to this project again" }),
  ).not.toBeChecked();
  await notifications(page).getByRole("button", { name: "Decline" }).click();

  // then: it is turned down, said so quietly
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "You turned down the invitation to Shared.",
  );
  expect(server.answered).toEqual(["decline:invitation_7"]);
  // and: the project may still invite again
  expect(server.blocked).toEqual([]);
  // and: it leaves the bell
  await expect(notifications(page).getByRole("listitem")).toHaveCount(0);
});

test("declining from the bell can keep the project from inviting again", async ({
  page,
}) => {
  // given: the bell open on an invitation
  const server = await signedInInvitedTo(page, [SHARED]);
  await bell(page).click();

  // when: it is declined, and the project is not to invite again
  await notifications(page).getByRole("button", { name: "Decline" }).click();
  await notifications(page)
    .getByRole("checkbox", { name: "Don't invite me to this project again" })
    .check();
  await notifications(page).getByRole("button", { name: "Decline" }).click();

  // then: the project is blocked from inviting, and the invitation turned down
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "You turned down the invitation to Shared.",
  );
  expect(server.blocked).toEqual([
    { subject: { kind: "project", id: "project_1" }, from: "inviting" },
  ]);
  expect(server.answered).toEqual(["decline:invitation_7"]);
  await expect(notifications(page).getByRole("listitem")).toHaveCount(0);
});

test("declining from the bell asks first and can be taken back", async ({
  page,
}) => {
  // given: the bell open on an invitation, declining asked about
  const server = await signedInInvitedTo(page, [SHARED]);
  await bell(page).click();
  await notifications(page).getByRole("button", { name: "Decline" }).click();

  // when: it goes back
  await notifications(page).getByRole("button", { name: "Back" }).click();

  // then: the invitation waits as before, answered by nothing
  await expect(notifications(page).getByRole("button", { name: "Join" })).toBeVisible();
  await expect(notifications(page).getByRole("button", { name: "Decline" })).toBeVisible();
  expect(server.answered).toEqual([]);
  expect(server.blocked).toEqual([]);
});

test("an invitation that arrives while the bell is open shows at once", async ({
  page,
}) => {
  // given: the bell open with nothing new
  const server = await signedInInvitedTo(page, []);
  await bell(page).click();
  await expect(notifications(page)).toContainText(
    "Nothing new just now.",
  );
  await expect.poll(() => subscribedTo(server, "invitations").length).toBe(1);

  // when: an invitation arrives
  server.toYou = [SHARED];
  toldOfMine(server);

  // then: it shows at once
  await expect(notifications(page).getByRole("listitem")).toContainText("Shared");
  await expect(bell(page)).toHaveAccessibleName("Notifications: 1 new");
});

test("an invitation no longer there is refused in the bell and the others stay", async ({
  page,
}) => {
  // given: the bell open on two invitations, one no longer there
  const server = await signedInInvitedTo(page, [SHARED, UNNAMED]);
  await bell(page).click();
  server.toYou = [UNNAMED];

  // when: that one is joined
  await notifications(page)
    .getByRole("listitem")
    .filter({ hasText: "Shared" })
    .getByRole("button", { name: "Join" })
    .click();

  // then: it is refused
  await expect(notifications(page).getByRole("alert")).toBeVisible();
  expect(server.answered).toEqual([]);
});

test("the bell is there only while signed in, and stops following on signing out", async ({
  page,
}) => {
  // given: signed out
  const server = await aServerWithAccounts(page);
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  // then: there is no bell
  await expect(bell(page)).toHaveCount(0);
  // when: an author signs in
  await signIn(page, ADA.email, HER_PASSWORD);
  // then: the bell shows, following invitations
  await expect(bell(page)).toBeVisible();
  await expect.poll(() => subscribedTo(server, "invitations").length).toBe(1);

  // when: they sign out
  await page.getByRole("button", { name: "Account: Ada Lovelace" }).click();
  await page.locator(".menu").getByRole("button", { name: "Sign out" }).click();

  // then: the bell goes and nothing is followed
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await expect(bell(page)).toHaveCount(0);
  await expect.poll(() => subscribedTo(server, "invitations").length).toBe(0);
  await expect
    .poll(() => server.liveSockets.length, {
      message: "with nothing followed, the one socket is closed",
    })
    .toBe(0);
});

test("the bell speaks the reader's language", async ({ browser }) => {
  // given: a reader in german, invited
  const context = await browser.newContext({ locale: "de-DE" });
  const page = await context.newPage();
  const server = await signedInInGermanInvitedTo(page, [SHARED]);

  // then: the bell counts in german
  await expect(bell(page)).toHaveAccessibleName("Benachrichtigungen: 1 neu");
  // when: it is opened
  await bell(page).click();
  // then: the invitation is told in german
  await expect(page.getByRole("dialog", { name: "Benachrichtigungen" })).toContainText(
    "Grace Hopper lädt dich als Autor:in in Shared ein.",
  );
  // when: it is declined, asked in german
  await page.getByRole("button", { name: "Ablehnen" }).click();
  await expect(page.getByRole("dialog", { name: "Benachrichtigungen" })).toContainText(
    "Die Einladung ablehnen?",
  );
  await page.getByRole("button", { name: "Ablehnen" }).click();
  // then: that is told in german
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "Du hast die Einladung zu Shared abgelehnt.",
  );
  expect(server.answered).toEqual(["decline:invitation_7"]);
  await context.close();
});

for (const width of [1280, 320]) {
  test(`the bell's invitations fit the page at ${width}px`, async ({ page }) => {
    // given: a window of the given width
    await page.setViewportSize({ width, height: 800 });
    // and: an author invited
    await signedInInvitedTo(page, [SHARED]);

    // when: the bell is opened
    await bell(page).click();

    // then: it fits the page
    const shown = await notifications(page).boundingBox();
    expect(shown).not.toBeNull();
    expect(shown!.x).toBeGreaterThanOrEqual(0);
    expect(shown!.x + shown!.width).toBeLessThanOrEqual(width);
    // when: declining is asked about
    await notifications(page).getByRole("button", { name: "Decline" }).click();

    // then: what it asks fits within the bell
    const asked = await notifications(page).locator(".declining").boundingBox();
    expect(asked).not.toBeNull();
    expect(asked!.x + asked!.width).toBeLessThanOrEqual(shown!.x + shown!.width);
  });
}

test("a bell that fell behind is subscribed again at once and lists anew", async ({ page }) => {
  // given: a bell following invitations
  const server = await signedInInvitedTo(page, []);
  await expect.poll(() => subscribedTo(server, "invitations").length).toBe(1);
  const [asked, listed] = [server.subscribing, server.mineListed];

  // when: an invitation arrives while it falls behind
  server.toYou = [SHARED];
  endedOn(server, "invitations", "behind");

  // then: it subscribes again at once and lists anew
  await expect.poll(() => server.subscribing).toBe(asked + 1);
  await expect.poll(() => server.mineListed).toBeGreaterThan(listed);
  await expect(bell(page)).toHaveAccessibleName("Notifications: 1 new");
});

test("a bell the server knows nothing of yet asks again a moment later", async ({ page }) => {
  // given: a bell following invitations
  const server = await signedInInvitedTo(page, []);
  await expect.poll(() => subscribedTo(server, "invitations").length).toBe(1);
  const asked = server.subscribing;

  // when: the server knows nothing of it
  endedOn(server, "invitations", "not-there");

  // then: it subscribes again a moment later
  await expect.poll(() => server.subscribing, { timeout: 3000 }).toBe(asked + 1);
});

test("a bell turned away as one subscription too many asks again a moment later", async ({
  page,
}) => {
  // given: a bell following invitations
  const server = await signedInInvitedTo(page, []);
  await expect.poll(() => subscribedTo(server, "invitations").length).toBe(1);
  const asked = server.subscribing;

  // when: the socket follows as many subscriptions as it may already
  endedOn(server, "invitations", "too-many");

  // then: it subscribes again a moment later, once there may be room
  await expect.poll(() => server.subscribing, { timeout: 3000 }).toBe(asked + 1);
});

test("a bell no longer let in is not asked for again", async ({ page }) => {
  // given: a bell following invitations
  const server = await signedInInvitedTo(page, []);
  await expect.poll(() => subscribedTo(server, "invitations").length).toBe(1);
  const asked = server.subscribing;

  // when: it is no longer let in
  endedOn(server, "invitations", "access-lost");

  // then: it does not subscribe again
  await page.waitForTimeout(500);
  expect(server.subscribing).toBe(asked);
});

