import { test, expect, type Page } from "./support/test";

import { API } from "./support/shell";
import {
  aBookInTheWritingView,
  flow,
  menuItem,
  projectOf,
  saveState,
  scene,
  sceneActions,
  theBook,
} from "./support/writing";

const told = (page: Page) => page.locator(".toast.info");

const PAUSE_BETWEEN_STEPS = 700;

const grip = (page: Page, id: string) =>
  flow(page)
    .locator(`.scene-row:has([data-scene="${id}"])`)
    .getByRole("button", { name: "Move scene" });

async function carriedBelow(page: Page, id: string, below: string) {
  await flow(page).locator(`.scene-row:has([data-scene="${id}"])`).hover();
  const held = (await grip(page, id).boundingBox())!;
  await page.mouse.move(held.x + held.width / 2, held.y + held.height / 2);
  await page.mouse.down();
  const under = (await flow(page).locator(`[data-scene="${below}"]`).boundingBox())!;
  await page.mouse.move(under.x, under.y + under.height + 24, { steps: 10 });
  await page.mouse.up();
}

async function theOutline(page: Page) {
  const opened = await page.request.post(`${API}/outlines`, {
    data: { project: projectOf(page) },
  });

  return (await opened.json()) as {
    id: string;
    sections: { section: string; title: string }[];
  };
}

async function writtenIn(page: Page, id: string, text: string) {
  await scene(page, id).click();
  await page.keyboard.press("End");
  await page.keyboard.type(text);
  await page.waitForTimeout(PAUSE_BETWEEN_STEPS);
}

test("ctrl+z walks back my own steps across the scenes, the last first", async ({
  page,
}) => {
  // given: two scenes, the first written in before the second
  const made = await aBookInTheWritingView(page, "Undone", { "Part One": 2 });
  const [first, second] = made["Part One"];
  await writtenIn(page, first, "The loom stood silent.");
  await writtenIn(page, second, "She came back.");

  // when: ctrl+z is pressed once
  await page.keyboard.press("Control+z");

  // then: the second scene's step is undone
  await expect(scene(page, second)).not.toContainText("She came back.");
  await expect(scene(page, first)).toContainText("The loom stood silent.");
  // and: a toast says so
  await expect(told(page)).toContainText("Undone: a change in");

  // when: ctrl+z is pressed again, the caret still in the second scene
  await page.keyboard.press("Control+z");

  // then: the first scene's step is undone too
  await expect(scene(page, first)).not.toContainText("The loom stood silent.");
  // and: the caret went there
  await expect(scene(page, first)).toBeFocused();
});

test("a step undone is taken again with ctrl+y, ctrl+shift+z or the toast", async ({
  page,
}) => {
  // given: a scene written in, and the step undone
  const made = await aBookInTheWritingView(page, "Redone", { "Part One": 1 });
  const [only] = made["Part One"];
  await writtenIn(page, only, "Dust settled.");
  await page.keyboard.press("Control+z");
  await expect(scene(page, only)).not.toContainText("Dust settled.");

  // when: the toast's redo is chosen
  await told(page).locator(".answer", { hasText: "Redo" }).click();

  // then: the step is taken again, in the scene's only paragraph
  await expect(scene(page, only)).toContainText("Dust settled.");
  await expect(scene(page, only).locator("p")).toHaveCount(1);
  // and: the toast offers to undo it
  await expect(told(page)).toContainText("Redone: a change in");
  await expect(told(page).locator(".answer", { hasText: "Undo" })).toBeVisible();

  // when: it is undone again and taken again with ctrl+y
  await page.keyboard.press("Control+z");
  await expect(scene(page, only)).not.toContainText("Dust settled.");
  await page.keyboard.press("Control+y");

  // then: the step is back
  await expect(scene(page, only)).toContainText("Dust settled.");

  // when: it is undone again and taken again with ctrl+shift+z
  await page.keyboard.press("Control+z");
  await expect(scene(page, only)).not.toContainText("Dust settled.");
  await page.keyboard.press("Control+Shift+z");

  // then: the step is back once more
  await expect(scene(page, only)).toContainText("Dust settled.");
});

test("a new step drops what could be redone", async ({ page }) => {
  // given: a scene with two steps, the last one undone
  const made = await aBookInTheWritingView(page, "Dropped", { "Part One": 1 });
  const [only] = made["Part One"];
  await writtenIn(page, only, "First.");
  await writtenIn(page, only, " Second.");
  await page.keyboard.press("Control+z");
  await expect(scene(page, only)).not.toContainText("Second.");

  // when: something new is written, and redo is asked for
  await writtenIn(page, only, " Third.");
  await page.keyboard.press("Control+y");

  // then: nothing comes back
  await expect(scene(page, only)).toContainText("First. Third.");
  await expect(scene(page, only)).not.toContainText("Second.");
});

test("a step in a scene let go far away is still undone, and the scene comes back into sight", async ({
  page,
}) => {
  // given: a long book written in at its start, all saved
  const made = await aBookInTheWritingView(page, "UndoneFar", { "Part One": 60 });
  const [first] = made["Part One"];
  await writtenIn(page, first, "The loom stood silent.");
  await expect(saveState(page)).toHaveText("All saved");
  // and: nobody writing, the window scrolled to the end
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  // and: the first scene let go
  await expect(flow(page).locator(`.scene.waiting[data-scene="${first}"]`)).toHaveCount(1);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: the scene is back in sight, its step undone, the cursor in it
  await expect(scene(page, first)).toBeInViewport();
  await expect(scene(page, first)).not.toContainText("The loom stood silent.");
  await expect(scene(page, first)).toBeFocused();
  // and: a toast says so
  await expect(told(page)).toContainText("Undone: a change in");
  // and: the server holds it undone
  await expect(saveState(page)).toHaveText("All saved");
  await expect
    .poll(async () => (await (await page.request.get(`${API}/scenes/${first}`)).json()).text)
    .toBe("");

  // when: the toast's redo is chosen
  await told(page).locator(".answer", { hasText: "Redo" }).click();

  // then: the step is taken again
  await expect(scene(page, first)).toContainText("The loom stood silent.");
  await expect(scene(page, first).locator("p")).toHaveCount(1);
});

test("undo and redo in the status bar walk the steps as the keys do", async ({ page }) => {
  // given: a scene in the writing view, nothing written yet
  const made = await aBookInTheWritingView(page, "Pressed", { "Part One": 1 });
  const [only] = made["Part One"];
  const undo = page.locator(".status-note .steps .undo");
  const redo = page.locator(".status-note .steps .redo");

  // then: there is nothing to undo or redo
  await expect(undo).toBeDisabled();
  await expect(redo).toBeDisabled();
  await expect(undo).toHaveAttribute("title", "Undo (Ctrl+Z)");

  // when: something is written
  await writtenIn(page, only, "Salt on the window.");

  // then: it can be undone, not redone
  await expect(undo).toBeEnabled();
  await expect(redo).toBeDisabled();

  // when: undo is pressed
  await undo.click();

  // then: the step is undone, and it can be redone
  await expect(scene(page, only)).not.toContainText("Salt on the window.");
  await expect(told(page)).toContainText("Undone: a change in");
  await expect(undo).toBeDisabled();
  await expect(redo).toBeEnabled();

  // when: redo is pressed
  await redo.click();

  // then: the step is back
  await expect(scene(page, only)).toContainText("Salt on the window.");
  await expect(undo).toBeEnabled();
  await expect(redo).toBeDisabled();
});

test("a scene carried elsewhere is carried back with ctrl+z, and again with ctrl+y", async ({
  page,
}) => {
  // given: a book of three scenes, the first carried below the third
  const made = await aBookInTheWritingView(page, "MovedBack", { "Part One": 3 });
  const [first, second, third] = made["Part One"];
  await carriedBelow(page, first, third);
  await expect
    .poll(() => theBook(page))
    .toEqual([["Part One", [second, third, first]]]);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: the scene is back where it was
  await expect
    .poll(() => theBook(page))
    .toEqual([["Part One", [first, second, third]]]);
  // and: a toast says so
  await expect(told(page)).toContainText("Undone: moved");

  // when: ctrl+y is pressed
  await page.keyboard.press("Control+y");

  // then: it is carried below the third again
  await expect
    .poll(() => theBook(page))
    .toEqual([["Part One", [second, third, first]]]);
  await expect(told(page)).toContainText("Redone: moved");
});

test("chosen scenes carried together come back together in one step", async ({ page }) => {
  // given: a book of four scenes, the first and second chosen and carried below the fourth
  const made = await aBookInTheWritingView(page, "MovedTogether", { "Part One": 4 });
  const [first, second, third, fourth] = made["Part One"];
  await scene(page, first).click();
  await page.keyboard.press("Shift+ArrowDown");
  await page.keyboard.press("Shift+ArrowDown");
  await carriedBelow(page, second, fourth);
  await expect
    .poll(() => theBook(page))
    .toEqual([["Part One", [third, fourth, first, second]]]);

  // when: ctrl+z is pressed once
  await page.keyboard.press("Control+z");

  // then: both are back where they were
  await expect
    .poll(() => theBook(page))
    .toEqual([["Part One", [first, second, third, fourth]]]);
  await expect(told(page)).toContainText("Undone: moved 2 scenes");
});

test("a scene taken out of the work is brought back in its place with ctrl+z", async ({
  page,
}) => {
  // given: a book of three scenes, the second taken out
  const made = await aBookInTheWritingView(page, "TakenBack", { "Part One": 3 });
  const [first, second, third] = made["Part One"];
  await sceneActions(page, second).click();
  await menuItem(page, "Take out of the work").click();
  await expect
    .poll(() => theBook(page))
    .toEqual([["Part One", [first, third]]]);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: it is back between the first and the third
  await expect
    .poll(() => theBook(page))
    .toEqual([["Part One", [first, second, third]]]);
  await expect(scene(page, second)).toBeVisible();
});

test("a scene another author moved since is not carried back, and the toast says so", async ({
  page,
}) => {
  // given: a book of two sections, a scene carried from the first into the second
  const made = await aBookInTheWritingView(page, "MovedSince", {
    "Part One": 2,
    "Part Two": 1,
  });
  const [first, second] = made["Part One"];
  const [other] = made["Part Two"];
  await carriedBelow(page, first, other);
  await expect
    .poll(() => theBook(page))
    .toEqual([
      ["Part One", [second]],
      ["Part Two", [other, first]],
    ]);
  // and: another author moves it back into the first section meanwhile
  const outline = await theOutline(page);
  const partOne = outline.sections.find((section) => section.title === "Part One")!;
  const moved = await page.request.post(`${API}/outlines/${outline.id}/attachments`, {
    data: {
      attachment: { kind: "scene", id: first },
      section: partOne.section,
      after: { kind: "scene", id: second },
    },
  });
  expect(moved.ok(), await moved.text()).toBe(true);
  await expect(
    flow(page).locator(".scene-row").nth(1).locator(`[data-scene="${first}"]`),
    "their move is shown before the undo",
  ).toHaveCount(1);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: the toast says the scene was moved since
  await expect(told(page)).toContainText("was moved since. So that step was not undone.");
  // and: nothing is moved
  await page.waitForTimeout(500);
  expect(await theBook(page)).toEqual([
    ["Part One", [second, first]],
    ["Part Two", [other]],
  ]);
  // and: there is nothing left to undo
  await expect(page.getByRole("button", { name: "Undo", exact: true })).toBeDisabled();
});
