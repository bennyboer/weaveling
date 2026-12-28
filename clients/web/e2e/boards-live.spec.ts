import { test, expect, type Page } from "./support/test";

import { cardNamed, corkboard, seenAt, waitingIdeas } from "./support/board";
import { aNewProject, API, catalogued } from "./support/shell";
import { projectOf } from "./support/writing";
import { heardOn, routingLive } from "./support/live";

async function anotherAuthor(
  page: Page,
  method: "post" | "patch" | "delete",
  path: string,
  data?: object,
) {
  const done = await page.request[method](`${API}${path}`, { data });
  expect(done.ok(), await done.text()).toBe(true);

  return done;
}

async function anIdea(page: Page, title: string) {
  const captured = await anotherAuthor(page, "post", "/ideas", {
    project: projectOf(page),
    title,
  });

  return (await captured.json()).id as string;
}

async function theBoard(page: Page) {
  const opened = await anotherAuthor(page, "post", "/boards", {
    project: projectOf(page),
  });

  return (await opened.json()).id as string;
}

const pinning = (idea: string, x: number, y: number) => ({
  idea,
  spot: { x, y },
  size: { width: 168, height: 84 },
});

async function aBoardFollowedLive(page: Page, named: string) {
  await aNewProject(page, named);
  const loom = await anIdea(page, "The loom remembers");
  await catalogued(page, ["The loom remembers"]);
  const board = await theBoard(page);
  await page.reload();
  await expect(waitingIdeas(page).getByText("The loom remembers")).toBeVisible();
  const told = new Promise<void>((resolve) => heardOn(page, "boards", resolve));
  await page.reload();
  await told;

  return { board, loom };
}

test("an idea another author pins appears on the board without a reload", async ({
  page,
}) => {
  // given: a board followed live, an idea waiting beside it
  const { board, loom } = await aBoardFollowedLive(page, "BoardLivePinned");

  // when: another author pins the idea
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(loom, 400, 200));

  // then: its card shows on the board
  await expect(cardNamed(page, "The loom remembers")).toBeVisible();
  // and: it no longer waits beside it
  await expect(waitingIdeas(page).getByText("The loom remembers")).toHaveCount(0);
});

test("a card another author moves goes where they put it", async ({ page }) => {
  // given: a board followed live with a card on it
  const { board, loom } = await aBoardFollowedLive(page, "BoardLiveMoved");
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(loom, 400, 200));
  await expect(cardNamed(page, "The loom remembers")).toBeVisible();
  const before = await seenAt(page, "The loom remembers");

  // when: another author moves the card
  await anotherAuthor(page, "patch", `/boards/${board}/ideas/${loom}`, {
    spot: { x: 600, y: 300 },
  });

  // then: it goes where they put it
  await expect
    .poll(async () => {
      const now = await seenAt(page, "The loom remembers");
      return { x: now.x - before.x, y: now.y - before.y };
    })
    .toEqual({ x: 200, y: 100 });
});

test("a card another author unpins goes back beside the board", async ({
  page,
}) => {
  // given: a board followed live with a card on it
  const { board, loom } = await aBoardFollowedLive(page, "BoardLiveUnpinned");
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(loom, 400, 200));
  await expect(cardNamed(page, "The loom remembers")).toBeVisible();

  // when: another author unpins it
  await anotherAuthor(page, "delete", `/boards/${board}/ideas/${loom}`);

  // then: it leaves the board
  await expect(corkboard(page).locator(".pinned")).toHaveCount(0);
  // and: waits beside it again
  await expect(waitingIdeas(page).getByText("The loom remembers")).toBeVisible();
});

test("a move made on a board another author changed meanwhile is made again on theirs, and both stand", async ({
  page,
}) => {
  // given: a board followed live with two cards on it
  const { board, loom } = await aBoardFollowedLive(page, "BoardLiveRaced");
  const shuttle = await anIdea(page, "The shuttle");
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(loom, 400, 200));
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(shuttle, 400, 400));
  await expect(cardNamed(page, "The loom remembers")).toBeVisible();
  await expect(cardNamed(page, "The shuttle")).toBeVisible();
  // and: another author moving the other card just as a move of mine goes out
  let mine = 0;
  await page.route(
    (url) => url.pathname === `/api/boards/${board}/ideas/${loom}`,
    async (route) => {
      if (route.request().method() !== "PATCH") {
        return route.fallback();
      }
      mine += 1;
      if (mine === 1) {
        await anotherAuthor(page, "patch", `/boards/${board}/ideas/${shuttle}`, {
          spot: { x: 600, y: 400 },
        });
      }
      await route.fallback();
    },
  );

  // when: I nudge my card
  await cardNamed(page, "The loom remembers").focus();
  await page.keyboard.press("ArrowRight");

  // then: my move is refused once, as made on a board that moved on, and made again
  await expect.poll(() => mine).toBe(2);
  // and: the board holds both moves
  await expect
    .poll(async () => {
      const held = (await (await page.request.post(`${API}/boards`, { data: { project: projectOf(page) } })).json())
        .ideas as { idea: string; spot: { x: number; y: number } }[];
      return held.map((pinned) => [pinned.idea, pinned.spot.x]).sort();
    })
    .toEqual([
      [loom, 405],
      [shuttle, 600],
    ].sort());
});

test("an idea captured and pinned elsewhere shows on the board by its name", async ({
  page,
}) => {
  // given: ideas not heard of live
  await routingLive(page, { withheld: ["ideas"] });
  // and: a board followed live
  const { board } = await aBoardFollowedLive(page, "BoardLiveUnknown");
  // and: an idea captured elsewhere
  const winter = await anIdea(page, "Winter comes early");
  await catalogued(page, ["The loom remembers", "Winter comes early"]);

  // when: another author pins it
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(winter, 400, 200));

  // then: its card shows by its name
  await expect(
    cardNamed(page, "Winter comes early"),
    "the board hears of the idea only through the pin, so it asks for the ideas again",
  ).toBeVisible();
});

test("an idea the list of ideas does not hold yet is asked for once per change, not in a loop", async ({
  page,
}) => {
  // given: ideas not heard of live
  await routingLive(page, { withheld: ["ideas"] });
  // and: a board followed live
  const { board } = await aBoardFollowedLive(page, "BoardLiveLagging");
  // and: an idea the list of ideas does not hold yet
  const winter = await anIdea(page, "Winter comes early");
  let asked = 0;
  await page.route(/\/api\/ideas\?project=/, async (route) => {
    asked += 1;
    const answer = await route.fetch();
    const page = await answer.json();
    const listed = {
      ...page,
      ideas: page.ideas.filter((idea: { id: string }) => idea.id !== winter),
    };
    await route.fulfill({ response: answer, json: listed });
  });

  // when: another author pins it
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(winter, 400, 200));
  await expect.poll(() => asked).toBeGreaterThan(0);
  await page.waitForTimeout(1500);

  // then: the ideas are asked for once more, not over and over
  expect(
    asked,
    "asked again once for the change that brought it, not over and over while the list lags",
  ).toBeLessThanOrEqual(2);
});

const openings = (page: Page) => {
  let opened = 0;
  page.on("request", (request) => {
    if (request.method() === "POST" && new URL(request.url()).pathname === "/api/boards") {
      opened += 1;
    }
  });

  return () => opened;
};

test("a change that follows on the board as held is taken in, without opening the board again", async ({
  page,
}) => {
  // given: a board followed live with a card on it
  const { board, loom } = await aBoardFollowedLive(page, "BoardLiveTakenIn");
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(loom, 400, 200));
  await expect(cardNamed(page, "The loom remembers")).toBeVisible();
  const opened = openings(page);
  const before = await seenAt(page, "The loom remembers");

  // when: another author moves the card
  await anotherAuthor(page, "patch", `/boards/${board}/ideas/${loom}`, {
    spot: { x: 600, y: 300 },
  });

  // then: the move is taken in
  await expect
    .poll(async () => (await seenAt(page, "The loom remembers")).x - before.x)
    .toBe(200);
  await page.waitForTimeout(500);
  // and: the board is not opened again
  expect(opened(), "the move was taken in as it came").toBe(0);
});

test("a change missed on the way opens the board again, and the board comes out right", async ({
  page,
}) => {
  // given: a board followed live with a card on it
  await aNewProject(page, "BoardLiveMissed");
  const loom = await anIdea(page, "The loom remembers");
  await catalogued(page, ["The loom remembers"]);
  const board = await theBoard(page);
  let passed = 0;
  await routingLive(page, {
    heard: {
      boards: (_told, pass) => {
        passed += 1;
        if (passed !== 3) {
          pass();
        }
      },
    },
  });
  await page.reload();
  await expect(waitingIdeas(page).getByText("The loom remembers")).toBeVisible();
  await expect.poll(() => passed, { message: "followed, told first where the board stands" }).toBe(1);
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(loom, 400, 200));
  await expect(cardNamed(page, "The loom remembers")).toBeVisible();
  const before = await seenAt(page, "The loom remembers");
  const opened = openings(page);

  // when: another author moves the card, a change missed on the way
  await anotherAuthor(page, "patch", `/boards/${board}/ideas/${loom}`, {
    spot: { x: 600, y: 300 },
  });
  // and: then resizes it
  await anotherAuthor(page, "patch", `/boards/${board}/ideas/${loom}`, {
    size: { width: 240, height: 120 },
  });

  // then: the card is both moved and resized
  await expect.poll(() => passed).toBeGreaterThanOrEqual(4);
  await expect
    .poll(async () => {
      const now = await seenAt(page, "The loom remembers");
      return { x: now.x - before.x, width: now.width };
    }, { message: "the move that was missed is there too, so the board was opened again" })
    .toEqual({ x: 200, width: Math.round(before.width * 240 / 168) });
  // and: the board was opened again
  expect(opened()).toBeGreaterThan(0);
});

test("a board is opened once, and a change made before it is followed is caught up as it connects", async ({
  page,
}) => {
  // given: a board shown but not yet followed
  await aNewProject(page, "BoardLiveHello");
  const loom = await anIdea(page, "The loom remembers");
  await catalogued(page, ["The loom remembers"]);
  const board = await theBoard(page);
  const live = await routingLive(page, { held: ["boards"] });
  const connect = () => live.release("boards");
  const opened = openings(page);
  await page.reload();
  await expect(waitingIdeas(page).getByText("The loom remembers")).toBeVisible();
  await expect.poll(opened, { message: "opened once, as the board is shown" }).toBe(1);

  // when: another author pins an idea before it is followed
  await anotherAuthor(page, "post", `/boards/${board}/ideas`, pinning(loom, 400, 200));
  // and: the board then connects
  connect();

  // then: the card shows
  await expect(
    cardNamed(page, "The loom remembers"),
    "told where the board stands, a newer version than held, the board is opened again",
  ).toBeVisible();
  // and: the board was opened once more
  expect(opened()).toBe(2);
});
