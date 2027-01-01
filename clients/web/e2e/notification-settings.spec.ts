import { test, expect, type Page } from "./support/test";

import { ADA, HER_PASSWORD, aServerWithAccounts, signIn } from "./support/accounts";

type Channel = "bell" | "mail";

type Settings = {
  channels: Record<string, Channel[]>;
  chosen: { kind: string; channels: Channel[] }[];
  refusing: boolean;
};

async function signedInWithSettings(page: Page): Promise<Settings> {
  const settings: Settings = {
    channels: {
      mentioned: ["bell", "mail"],
      "feedback-given": ["bell", "mail"],
      replied: ["bell", "mail"],
      "shared-with-you": ["bell", "mail"],
      "invited-to-project": ["mail"],
      "role-changed": ["bell"],
    },
    chosen: [],
    refusing: false,
  };
  await aServerWithAccounts(page);
  await page.route(
    (url) => url.pathname === "/api/notifications/settings",
    (route) =>
      route.fulfill({
        json: {
          settings: Object.entries(settings.channels).map(([kind, channels]) => ({
            kind,
            channels,
          })),
        },
      }),
  );
  await page.route(
    (url) => url.pathname.startsWith("/api/notifications/settings/"),
    (route) => {
      if (settings.refusing) {
        return route.fulfill({ status: 500 });
      }
      const kind = new URL(route.request().url()).pathname.split("/")[4];
      const { channels } = route.request().postDataJSON() as { channels: Channel[] };
      settings.channels[kind] = channels;
      settings.chosen.push({ kind, channels });
      return route.fulfill({ status: 204 });
    },
  );
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await expect(page.getByRole("heading", { name: "Sign in" })).toHaveCount(0);

  return settings;
}

const way = (page: Page, kind: RegExp) => page.getByRole("combobox", { name: kind });

test("one chooses from one's account how to hear of each kind of notice, kept at once", async ({
  page,
}) => {
  // given: an author signed in, with the ways a new account starts with
  const settings = await signedInWithSettings(page);

  // when: they follow the notifications card on their account
  await page.goto("/account");
  await page.getByRole("link", { name: "Choose how you are told" }).click();

  // then: the settings say where mail goes
  await expect(page).toHaveURL(/\/account\/notifications$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Notifications");
  await expect(page.getByText(`Mail goes to ${ADA.email}, the address you sign in with.`)).toBeVisible();
  // and: each kind shows the way chosen for it
  await expect(way(page, /Someone mentions you/)).toHaveValue("bell-and-mail");
  await expect(way(page, /Feedback on something you watch/)).toHaveValue("bell-and-mail");
  await expect(way(page, /Replies to something you watch/)).toHaveValue("bell-and-mail");
  await expect(
    page.getByText("Comments for the members and for the readers. You watch the things you create automatically."),
  ).toBeVisible();
  await expect(way(page, /Something is shared with you/)).toHaveValue("bell-and-mail");
  await expect(way(page, /Your role changes/)).toHaveValue("bell");
  // and: four ways are offered
  await expect(way(page, /Your role changes/).getByRole("option")).toHaveText([
    "Bell",
    "Mail",
    "Bell and mail",
    "Nothing",
  ]);
  // and: an invitation, which waits in the bell anyway, is only mailed or not
  await expect(way(page, /You are invited to a project/)).toHaveValue("mail");
  await expect(way(page, /You are invited to a project/).getByRole("option")).toHaveText([
    "Mail",
    "Nothing",
  ]);

  // when: changed roles are to come by mail
  await way(page, /Your role changes/).selectOption({ label: "Mail" });

  // then: that choice alone is kept at once, and said to be saved
  await expect.poll(() => settings.chosen).toEqual([
    { kind: "role-changed", channels: ["mail"] },
  ]);
  await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
  await expect(way(page, /Your role changes/)).toHaveValue("mail");
});

test("a choice that cannot be kept says so and shows the way kept before", async ({ page }) => {
  // given: an author on their notification settings, the server failing to keep a choice
  const settings = await signedInWithSettings(page);
  await page.goto("/account/notifications");
  await expect(way(page, /Someone mentions you/)).toHaveValue("bell-and-mail");
  settings.refusing = true;

  // when: mentions are to come by nothing
  await way(page, /Someone mentions you/).selectOption({ label: "Nothing" });

  // then: a problem is shown
  await expect(page.getByRole("alert")).toBeVisible();
  // and: the way kept before shows again
  await expect(way(page, /Someone mentions you/)).toHaveValue("bell-and-mail");
});

test("a quiet note goes away on its own after a while, though not while the pointer rests on it", async ({
  page,
}) => {
  // given: an author on their notification settings, the clock in the test's hand
  await page.clock.install();
  await signedInWithSettings(page);
  await page.goto("/account/notifications");
  const saved = page.getByRole("status").filter({ hasText: "Saved." });

  // when: a choice is kept, and the pointer rests on the note it tells
  await way(page, /Your role changes/).selectOption({ label: "Mail" });
  await saved.hover();
  await page.clock.runFor(10_000);

  // then: the note stays
  await expect(saved).toBeVisible();

  // when: the pointer leaves it, and a while passes
  await page.mouse.move(0, 0);
  await page.clock.runFor(10_000);

  // then: the note is gone
  await expect(saved).toHaveCount(0);
});

test("the bell leads to the notification settings", async ({ page }) => {
  // given: an author signed in
  await signedInWithSettings(page);

  // when: they open the bell and follow its settings
  await page.getByRole("banner").getByRole("button", { name: /^Notifications/ }).click();
  await page.getByRole("link", { name: "Notification settings" }).click();

  // then: the settings are open, and the bell closed
  await expect(page).toHaveURL(/\/account\/notifications$/);
  await expect(page.getByRole("dialog", { name: "Notifications" })).toHaveCount(0);
});

test("the account menu leads to the notification settings", async ({ page }) => {
  // given: an author signed in
  await signedInWithSettings(page);

  // when: they open their account and choose its notifications
  await page.getByRole("banner").getByRole("button", { name: `Account: ${ADA.name}` }).click();
  await page.locator(".account .menu").getByRole("link", { name: "Notifications" }).click();

  // then: the settings are open, and the menu closed
  await expect(page).toHaveURL(/\/account\/notifications$/);
  await expect(page.locator(".account .menu")).toHaveCount(0);
});
