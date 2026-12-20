import { test, expect, type Page } from "./support/test";

import {
  ADA,
  HER_PASSWORD,
  aServerWithAccounts,
  signIn,
  type Block,
  type Server,
} from "./support/accounts";

const THE_LOOM_KEPT_OUT: Block = {
  id: "block_1",
  subject: { kind: "project", id: "project_1", name: "The Loom" },
  from: "inviting",
};

const NO_MAIL_FROM_THE_INSTANCE: Block = {
  id: "block_3",
  subject: { kind: "instance" },
  from: "mailing",
};

const AN_UNNAMED_PROJECT_KEPT_OUT: Block = {
  id: "block_2",
  subject: { kind: "project", id: "project_2" },
  from: "inviting",
};

async function signedInKeepingOut(page: Page, blocks: Block[]): Promise<Server> {
  const server = await aServerWithAccounts(page);
  server.blocks = blocks;
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);
  await page.goto("/account/blocked");

  return server;
}

const keptOut = (page: Page) =>
  page.locator("section").filter({
    has: page.getByRole("heading", { name: "Projects that may not invite you" }),
  });

test("the projects kept from inviting are listed, each by its name where known", async ({
  page,
}) => {
  // given: two projects kept from inviting, one named
  await signedInKeepingOut(page, [THE_LOOM_KEPT_OUT, AN_UNNAMED_PROJECT_KEPT_OUT]);

  // then: both are listed, the unnamed one as a project
  const listed = keptOut(page).getByRole("listitem");
  await expect(listed).toHaveCount(2);
  await expect(listed.nth(0)).toContainText("The Loom");
  await expect(listed.nth(0)).toContainText("May neither invite you nor share anything with you");
  await expect(listed.nth(1)).toContainText("a project");
});

test("a project kept from inviting is allowed again", async ({ page }) => {
  // given: the loom kept from inviting
  const server = await signedInKeepingOut(page, [THE_LOOM_KEPT_OUT]);
  await expect(keptOut(page).getByRole("listitem")).toHaveCount(1);

  // when: it is allowed again
  await keptOut(page).getByRole("button", { name: "Allow again" }).click();

  // then: it is lifted and leaves the list, said so quietly
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText("The project may invite you again.");
  expect(server.allowedAgain).toEqual(["block_1"]);
  await expect(keptOut(page).getByRole("listitem")).toHaveCount(0);
  await expect(keptOut(page)).toContainText("None yet.");
});

test("with no project kept from inviting, it says how one comes to be", async ({ page }) => {
  // given: no project kept from inviting
  await signedInKeepingOut(page, []);

  // then: it says there is none, and how to keep one out
  await expect(keptOut(page)).toContainText(
    "None yet. You can block a project when you decline its invitation.",
  );
});

test("mail from the instance, blocked, is shown beside the projects and allowed again", async ({
  page,
}) => {
  // given: the loom kept from inviting, and mail from the instance blocked
  const server = await signedInKeepingOut(page, [THE_LOOM_KEPT_OUT, NO_MAIL_FROM_THE_INSTANCE]);
  const mail = page.locator("section").filter({
    has: page.getByRole("heading", { name: "Mail from this instance" }),
  });

  // then: the mail is shown as stopped, apart from the projects
  await expect(mail).toContainText(/No mail from /);
  await expect(keptOut(page).getByRole("listitem")).toHaveCount(1);

  // when: mail is asked for again
  await mail.getByRole("button", { name: "Mail me again" }).click();

  // then: its block is lifted, and the card goes, said so quietly
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "You get mail from this Weaveling instance again.",
  );
  expect(server.allowedAgain).toEqual(["block_3"]);
  await expect(mail).toHaveCount(0);
});

test("without mail from the instance blocked, nothing says so", async ({ page }) => {
  // given: only the loom kept from inviting
  await signedInKeepingOut(page, [THE_LOOM_KEPT_OUT]);
  await expect(keptOut(page).getByRole("listitem")).toHaveCount(1);

  // then: no card speaks of mail
  await expect(page.getByRole("heading", { name: "Mail from this instance" })).toHaveCount(0);
});

test("the account menu leads to what is blocked", async ({ page }) => {
  // given: an account signed in
  await aServerWithAccounts(page);
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);

  // when: they open their account and choose what is blocked
  await page.getByRole("banner").getByRole("button", { name: `Account: ${ADA.name}` }).click();
  await page.locator(".account .menu").getByRole("link", { name: "Blocked" }).click();

  // then: the page is open, with the projects kept from inviting, and the menu closed
  await expect(page).toHaveURL(/\/account\/blocked$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Blocked");
  await expect(
    page.getByRole("heading", { name: "Projects that may not invite you" }),
  ).toBeVisible();
  await expect(page.locator(".account .menu")).toHaveCount(0);
});
