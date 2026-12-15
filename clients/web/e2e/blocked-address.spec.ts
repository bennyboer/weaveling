import { test, expect, type Page } from "./support/test";

import { ADA, HER_PASSWORD, aServerWithAccounts, signIn, type Block } from "./support/accounts";

const THE_LOOM_KEPT_OUT: Block = {
  id: "block_1",
  subject: { kind: "project", id: "project_1", name: "The Loom" },
  from: "inviting",
};

type AddressServer = {
  asked: { email: string; language?: string }[];
  allowedAgain: { block: string; token: string }[];
  handedOver: string[];
};

/** The server's answers about an address's blocks: a link asked for is always mailed,
 * and only the token given leads to the blocks given. */
async function anAddressKeepingOut(
  page: Page,
  blocks: Block[],
  known = "address-token",
): Promise<AddressServer> {
  await aServerWithAccounts(page);
  const server: AddressServer = { asked: [], allowedAgain: [], handedOver: [] };
  let kept = [...blocks];
  const nowhere = { status: 404, json: { code: "not-found", detail: "there is no such link" } };
  await page.route(
    (url) => url.pathname === "/api/blocks/address/link",
    async (route) => {
      server.asked.push(route.request().postDataJSON());
      await route.fulfill({ status: 202 });
    },
  );
  await page.route(
    (url) => url.pathname.startsWith("/api/blocks/address") && url.pathname !== "/api/blocks/address/link",
    async (route) => {
      const asked = new URL(route.request().url());
      const token = asked.searchParams.get("token") ?? "";
      if (token !== known) {
        await route.fulfill(nowhere);
        return;
      }
      if (asked.pathname === "/api/blocks/address/hand-over") {
        server.handedOver.push(token);
        kept = [];
        await route.fulfill({ status: 204 });
        return;
      }
      if (route.request().method() === "DELETE") {
        const block = asked.pathname.split("/").pop()!;
        server.allowedAgain.push({ block, token });
        kept = kept.filter((each) => each.id !== block);
        await route.fulfill({ status: 204 });
        return;
      }
      await route.fulfill({ json: { blocks: kept } });
    },
  );

  return server;
}

const keptOut = (page: Page) =>
  page.locator("section").filter({
    has: page.getByRole("heading", { name: "Projects that may not invite you" }),
  });

test("an address asks for a link and is told it was mailed, whatever it blocks", async ({
  page,
}) => {
  // given: the page for an address, opened signed out
  const server = await anAddressKeepingOut(page, []);
  await page.goto("/blocked/address");

  // when: an address asks for a link
  await page.getByRole("textbox", { name: "Your address" }).fill("lena@example.org");
  await page.getByRole("button", { name: "Mail me a link" }).click();

  // then: it is told the link was mailed to it, for a day
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Check your mail");
  await expect(page.getByRole("main")).toContainText(
    "We mailed a link to lena@example.org. It opens what this address blocks here, and works for one day.",
  );
  // and: the link was asked for in the language the page speaks
  expect(server.asked).toEqual([{ email: "lena@example.org", language: "en" }]);
});

test("a link is mailed again, or to another address", async ({ page }) => {
  // given: a link asked for lena's address
  const server = await anAddressKeepingOut(page, []);
  await page.goto("/blocked/address");
  await page.getByRole("textbox", { name: "Your address" }).fill("lena@example.org");
  await page.getByRole("button", { name: "Mail me a link" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Check your mail");

  // when: it is mailed again
  await page.getByRole("button", { name: "Mail it again" }).click();

  // then: it is asked for once more
  await expect.poll(() => server.asked.length).toBe(2);

  // when: another address is chosen
  await page.getByRole("button", { name: "Another address" }).click();

  // then: the address can be given anew, the last one still there
  await expect(page.getByRole("textbox", { name: "Your address" })).toHaveValue("lena@example.org");
});

test("an account is pointed to its own blocks", async ({ page }) => {
  // given: the page for an address
  await anAddressKeepingOut(page, []);
  await page.goto("/blocked/address");

  // then: whoever has an account is led to where its blocks are
  await expect(page.getByRole("link", { name: "Sign in" })).toHaveAttribute(
    "href",
    "/account/blocked",
  );
});

test("the link mailed lists what the address blocks, each allowed again", async ({ page }) => {
  // given: the loom kept out by the address
  const server = await anAddressKeepingOut(page, [THE_LOOM_KEPT_OUT]);

  // when: the link mailed to it is followed
  await page.goto("/blocked/address#address-token");

  // then: the loom is listed as blocked
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("What your address blocks");
  const listed = keptOut(page).getByRole("listitem");
  await expect(listed).toHaveCount(1);
  await expect(listed).toContainText("The Loom");

  // when: it is allowed again
  await keptOut(page).getByRole("button", { name: "Allow again" }).click();

  // then: it is lifted through the link, and nothing is left
  await expect(keptOut(page).getByRole("listitem")).toHaveCount(0);
  expect(server.allowedAgain).toEqual([{ block: "block_1", token: "address-token" }]);
  await expect(keptOut(page)).toContainText(
    "None. A project is blocked from the link in a mail it sent you, when you ask to be forgotten.",
  );
});

test("an account following the link keeps the address's blocks with it, and finds them there", async ({
  page,
}) => {
  // given: the loom kept out by the address, and ada signed in
  const server = await anAddressKeepingOut(page, [THE_LOOM_KEPT_OUT]);
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);

  // when: she follows the link mailed to the address
  await page.goto("/blocked/address#address-token");

  // then: she is offered to keep them with her account, named by its address
  const handing = page.locator("section").filter({
    has: page.getByRole("heading", { name: "Keep them with your account" }),
  });
  await expect(handing).toContainText(`You’re signed in as ${ADA.email}.`);

  // when: she moves them to her account
  await handing.getByRole("button", { name: "Move them to my account" }).click();

  // then: they are handed over through the link, and her own blocks are shown
  await expect(page).toHaveURL(/\/account\/blocked$/);
  expect(server.handedOver).toEqual(["address-token"]);
});

test("someone signed out is not offered to keep the blocks with an account", async ({ page }) => {
  // given: the loom kept out by the address
  await anAddressKeepingOut(page, [THE_LOOM_KEPT_OUT]);

  // when: the link is followed signed out
  await page.goto("/blocked/address#address-token");

  // then: the blocks are listed, and nothing offers to move them
  await expect(keptOut(page).getByRole("listitem")).toHaveCount(1);
  await expect(page.getByRole("heading", { name: "Keep them with your account" })).toHaveCount(0);
});

test("the link shows mail from the instance blocked by the address, and mails it again", async ({
  page,
}) => {
  // given: the address blocking mail from the instance
  const server = await anAddressKeepingOut(page, [
    { id: "block_3", subject: { kind: "instance" }, from: "mailing" },
  ]);

  // when: the link mailed to it is followed
  await page.goto("/blocked/address#address-token");

  // then: the mail is shown as stopped, and no project as blocked
  const mail = page.locator("section").filter({
    has: page.getByRole("heading", { name: "Mail from this instance" }),
  });
  await expect(mail).toContainText(/No mail from /);
  await expect(keptOut(page)).toContainText("None.");

  // when: mail is asked for again
  await mail.getByRole("button", { name: "Mail me again" }).click();

  // then: its block is lifted through the link
  await expect(mail).toHaveCount(0);
  expect(server.allowedAgain).toEqual([{ block: "block_3", token: "address-token" }]);
});

test("a link run out or cut short says so, and leads to asking anew", async ({ page }) => {
  // given: a link that leads nowhere
  await anAddressKeepingOut(page, [THE_LOOM_KEPT_OUT]);

  // when: it is followed
  await page.goto("/blocked/address#address-tok");

  // then: it says the link works no more
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("This link no longer works");

  // when: a new link is asked for
  await page.getByRole("link", { name: "Ask for a new link" }).click();

  // then: the address can be given
  await expect(page.getByRole("textbox", { name: "Your address" })).toBeVisible();
});

test.describe("a browser asking for German", () => {
  test.use({ locale: "de-DE" });

  test("the link is asked for in German", async ({ page }) => {
    // given: the page for an address, in German
    const server = await anAddressKeepingOut(page, []);
    await page.goto("/blocked/address");

    // when: an address asks for a link
    await page.getByRole("textbox", { name: "Deine Adresse" }).fill("lena@example.org");
    await page.getByRole("button", { name: "Schick mir einen Link" }).click();

    // then: the page says so in German, and the mail is asked for in German
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Schau in dein Postfach");
    expect(server.asked).toEqual([{ email: "lena@example.org", language: "de" }]);
  });
});
