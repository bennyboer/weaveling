import { test, expect, type Page, type WebSocketRoute } from "./support/test";

import { routingLive } from "./support/live";
import { aBookInTheWritingView, holdingWhatIsWritten, saveState, scene } from "./support/writing";

const OWN = { build: "0a0a0a0a0a0a0a0a", builtAt: 1_000 };

const A_BEAT = 1_000;

/** The page names the build it runs, as a page handed out from a build's folder does. */
async function aPageOfItsOwnBuild(page: Page) {
  await page.addInitScript((own) => {
    new MutationObserver((_, watching) => {
      if (!document.head) {
        return;
      }
      watching.disconnect();
      const named = document.createElement("meta");
      named.name = "weaveling-build";
      named.content = own.build;
      named.dataset.builtAt = String(own.builtAt);
      document.head.append(named);
    }).observe(document, { childList: true, subtree: true });
  }, OWN);
}

/** Every live socket is greeted with this build, as the server it reaches would greet it. */
async function greetedWith(page: Page, build: string, builtAt: number) {
  const sockets: WebSocketRoute[] = [];
  await routingLive(page, {
    connecting: (socket) => {
      sockets.push(socket);
      socket.send(JSON.stringify({ told: "greeting", build, built_at: builtAt }));
      return true;
    },
  });

  return { sockets };
}

const offer = (page: Page) =>
  page.getByRole("status").filter({ hasText: "Weaveling was updated." });

async function markedAsNotReloaded(page: Page) {
  await page.evaluate(() => {
    (window as unknown as { notReloaded: boolean }).notReloaded = true;
  });
}

const reloaded = (page: Page) =>
  page.evaluate(() => !(window as unknown as { notReloaded?: boolean }).notReloaded);

test("a newer build served is offered, and Reload loads it", async ({ page }) => {
  // given: a page of its own build, whose server greets it with a later one
  await aPageOfItsOwnBuild(page);
  await greetedWith(page, "1b1b1b1b1b1b1b1b", 2_000);

  // when: the app opens
  await page.goto("/");

  // then: a reload is offered, which can be put off
  await expect(offer(page)).toBeVisible();
  await expect(offer(page).getByRole("button", { name: "Later" })).toBeVisible();

  // when: it is taken
  await markedAsNotReloaded(page);
  await offer(page).getByRole("button", { name: "Reload" }).click();

  // then: the page loads anew
  await expect.poll(() => reloaded(page)).toBe(true);
});

test("the build the page runs, or an earlier one, is offered nothing", async ({ page }) => {
  for (const [build, builtAt] of [
    [OWN.build, 2_000],
    ["2c2c2c2c2c2c2c2c", 500],
  ] as const) {
    // given: a page of its own build, greeted with the same build or one made earlier
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await aPageOfItsOwnBuild(page);
    await greetedWith(page, build, builtAt);

    // when: the app opens
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await page.waitForTimeout(A_BEAT);

    // then: nothing is offered
    await expect(offer(page), build).toHaveCount(0);
  }
});

test("a page that names no build of its own is offered nothing", async ({ page }) => {
  // given: a page as handed out while developing, greeted with a later build
  await greetedWith(page, "3d3d3d3d3d3d3d3d", 2_000);

  // when: the app opens
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.waitForTimeout(A_BEAT);

  // then: nothing is offered
  await expect(offer(page)).toHaveCount(0);
});

test("put off for later, the offer does not come again in that tab", async ({ page }) => {
  // given: a newer build offered
  await aPageOfItsOwnBuild(page);
  const live = await greetedWith(page, "4e4e4e4e4e4e4e4e", 2_000);
  await page.goto("/");
  await expect(offer(page)).toBeVisible();

  // when: it is put off for later
  await offer(page).getByRole("button", { name: "Later" }).click();

  // then: it goes
  await expect(offer(page)).toHaveCount(0);

  // when: the live socket opens again, and is greeted with that build again
  await live.sockets.at(-1)!.close({ code: 1001 });
  await expect.poll(() => live.sockets.length).toBeGreaterThan(1);
  await page.waitForTimeout(A_BEAT);

  // then: nothing is offered
  await expect(offer(page)).toHaveCount(0);
});

test("Reload waits until what is written reached the server", async ({ page }) => {
  // given: a newer build offered, while writing in a scene
  await aPageOfItsOwnBuild(page);
  await greetedWith(page, "5f5f5f5f5f5f5f5f", 2_000);
  const sync = await holdingWhatIsWritten(page);
  const scenes = await aBookInTheWritingView(page, "Reloading", { "Part One": 1 });
  await expect(offer(page)).toBeVisible();
  await expect(saveState(page)).toHaveText("All saved");
  // and: what is written next held back from the server
  sync.hold();
  await scene(page, scenes["Part One"][0]).click();
  await page.keyboard.type("Not yet sent.");
  await expect.poll(sync.held).toBeGreaterThan(0);

  // when: Reload is chosen
  await markedAsNotReloaded(page);
  await offer(page).getByRole("button", { name: "Reload" }).click();
  await page.waitForTimeout(A_BEAT);

  // then: the page waits
  expect(await reloaded(page), "nothing written has reached the server yet").toBe(false);

  // when: what is written is let through
  sync.release();

  // then: the page loads anew
  await expect.poll(() => reloaded(page)).toBe(true);
});

test("a view whose code the server no longer holds offers a reload in its place", async ({ page }) => {
  // given: the code of the trash view gone from the server, as after many deployments
  await page.route("**/split___trash_route_view_*.wasm", (route) => route.fulfill({ status: 404 }));

  // when: the trash is opened
  await page.goto("/trash");

  // then: in its place, the page says Weaveling was updated and offers a reload
  await expect(page.getByRole("heading", { name: "Weaveling was updated." })).toBeVisible();
  await expect(page.getByText("Reload the page to open this view.")).toBeVisible();

  // when: the reload is taken, the code there again
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await page.getByRole("button", { name: "Reload" }).click();

  // then: the trash opens
  await expect(page.getByRole("heading", { name: "Trash" })).toBeVisible();
});
