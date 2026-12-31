import { test, expect, type Page } from "./support/test";

import { aBookShaped } from "./support/book";
import { aNewProject, aSceneMade, API } from "./support/shell";
import {
  aBookInTheWritingView,
  addHere,
  asked,
  flow,
  gapBelow,
  heading,
  menuItem,
  newScene,
  openTheWritingView,
  projectOf,
  projectsOutline,
  saveState,
  scene,
  sceneActions,
  sectionActions,
  theBook,
} from "./support/writing";

const told = (page: Page) => page.locator(".toast.info");

const PAUSE_BETWEEN_STEPS = 700;

async function theShape(page: Page) {
  const outline = await projectsOutline(page);
  const sections: { section: string; title: string; parent: string | null }[] =
    outline.sections;
  const titleOf = (id: string | null) =>
    sections.find((section) => section.section === id)?.title ?? null;

  return sections.map((section) => [section.title, titleOf(section.parent)]);
}

async function aShapedBookInTheWritingView(
  page: Page,
  named: string,
  sections: { title: string; under?: string; after?: string }[],
) {
  await aNewProject(page, named);
  const shaped = await aBookShaped(page, sections);
  await openTheWritingView(page);

  return shaped;
}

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

test("a section nested with Tab is lifted back with ctrl+z, and nested again with ctrl+y", async ({
  page,
}) => {
  // given: two sections, the second nested with Tab
  await aShapedBookInTheWritingView(page, "NestedBack", [
    { title: "Part One" },
    { title: "Part Two", after: "Part One" },
  ]);
  await heading(page, "Part Two").click();
  await page.keyboard.press("Tab");
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Part Two", "Part One"],
    ]);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: it is at the top again
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Part Two", null],
    ]);
  await expect(told(page)).toContainText("Undone: nested “Part Two”.");

  // when: ctrl+y is pressed
  await page.keyboard.press("Control+y");

  // then: it is nested again
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Part Two", "Part One"],
    ]);
  await expect(told(page)).toContainText("Redone: nested “Part Two”.");
});

test("a section lifted with the ones after it is put back with them in one step", async ({
  page,
}) => {
  // given: a part of three chapters, the second lifted out, taking the third along
  await aShapedBookInTheWritingView(page, "LiftedBack", [
    { title: "Part One" },
    { title: "Chapter 1", under: "Part One" },
    { title: "Chapter 2", under: "Part One", after: "Chapter 1" },
    { title: "Chapter 3", under: "Part One", after: "Chapter 2" },
  ]);
  await heading(page, "Chapter 2").click();
  await page.keyboard.press("Shift+Tab");
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Chapter 1", "Part One"],
      ["Chapter 2", null],
      ["Chapter 3", "Chapter 2"],
    ]);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: all three chapters are in the part again, in their order
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Chapter 1", "Part One"],
      ["Chapter 2", "Part One"],
      ["Chapter 3", "Part One"],
    ]);
  await expect(told(page)).toContainText("Undone: lifted “Chapter 2”.");
});

test("a heading renamed in the flow gets its title back with ctrl+z, even before it was saved", async ({
  page,
}) => {
  // given: a section whose heading is being renamed
  await aShapedBookInTheWritingView(page, "RenamedBack", [{ title: "Part One" }]);
  await heading(page, "Part One").click();
  await page.keyboard.press("End");
  await page.keyboard.type(": The Loom");

  // when: ctrl+z is pressed at once, in the heading
  await page.keyboard.press("Control+z");

  // then: the heading reads as before
  await expect(heading(page, "Part One")).toHaveText("Part One");
  // and: the title is saved so
  await expect.poll(() => theShape(page)).toEqual([["Part One", null]]);
  await expect(told(page)).toContainText("Undone: renamed back to “Part One”.");
  // and: the caret stands at the end of the heading
  await expect
    .poll(() =>
      page.evaluate(() => {
        const chosen = window.getSelection()!;
        const heading = document.activeElement as HTMLElement;
        const before = document.createRange();
        before.selectNodeContents(heading);
        before.setEnd(chosen.anchorNode!, chosen.anchorOffset);
        return [heading.textContent, before.toString().length, chosen.isCollapsed];
      }),
    )
    .toEqual(["Part One", "Part One".length, true]);

  // when: ctrl+y is pressed
  await page.keyboard.press("Control+y");

  // then: the new title is back
  await expect(heading(page, "Part One: The Loom")).toBeVisible();
  await expect
    .poll(() => theShape(page))
    .toEqual([["Part One: The Loom", null]]);
});

test("a heading another author renamed since keeps their title, and the toast says so", async ({
  page,
}) => {
  // given: a section renamed in the flow
  const { outline, ids } = await aShapedBookInTheWritingView(page, "RenamedSince", [
    { title: "Part One" },
  ]);
  await heading(page, "Part One").click();
  await page.keyboard.press("End");
  await page.keyboard.type(" Draft");
  await page.keyboard.press("Enter");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await expect.poll(() => theShape(page)).toEqual([["Part One Draft", null]]);
  // and: another author renames it meanwhile
  const renamed = await page.request.patch(
    `${API}/outlines/${outline}/sections/${ids["Part One"]}`,
    { data: { title: "Their Part" } },
  );
  expect(renamed.ok(), await renamed.text()).toBe(true);
  await expect(heading(page, "Their Part")).toBeVisible();

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: the toast says it was renamed since
  await expect(told(page)).toContainText(
    "“Their Part” was renamed since. So that step was not undone.",
  );
  // and: their title stays
  await page.waitForTimeout(500);
  expect(await theShape(page)).toEqual([["Their Part", null]]);
});

async function theSectionIds(page: Page) {
  const outline = await projectsOutline(page);

  return outline.sections.map((section: { section: string }) => section.section);
}

test("a section removed from its menu comes back with its id, and goes again with ctrl+y", async ({
  page,
}) => {
  // given: three sections, the second removed from its menu
  await aShapedBookInTheWritingView(page, "RemovedBack", [
    { title: "Part One" },
    { title: "Part Two", after: "Part One" },
    { title: "Part Three", after: "Part Two" },
  ]);
  const ids = await theSectionIds(page);
  await sectionActions(page, "Part Two").click();
  await menuItem(page, "Remove section").click();
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Part Three", null],
    ]);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: it is back in its place, with its id
  await expect.poll(() => theSectionIds(page)).toEqual(ids);
  await expect(heading(page, "Part Two")).toBeVisible();
  await expect(told(page)).toContainText("Undone: removed “Part Two”.");

  // when: ctrl+y is pressed
  await page.keyboard.press("Control+y");

  // then: it is removed again
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Part Three", null],
    ]);
});

test("a section removed with its scenes and a chapter comes back holding them", async ({
  page,
}) => {
  // given: a part with a scene and a chapter, removed after the question
  await aNewProject(page, "RemovedWhole");
  const { outline, ids } = await aBookShaped(page, [
    { title: "Part One" },
    { title: "Chapter 1", under: "Part One" },
  ]);
  const sceneId = await aSceneMade(page);
  const attached = await page.request.post(`${API}/outlines/${outline}/attachments`, {
    data: {
      attachment: { kind: "scene", id: sceneId },
      section: ids["Part One"],
      after: null,
    },
  });
  expect(attached.ok(), await attached.text()).toBe(true);
  await openTheWritingView(page);
  await expect(scene(page, sceneId)).toBeVisible();
  await sectionActions(page, "Part One").click();
  await menuItem(page, "Remove section").click();
  await asked(page).getByRole("button", { name: "Remove", exact: true }).click();
  await expect.poll(() => theShape(page)).toEqual([["Chapter 1", null]]);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: the part holds its chapter again
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Chapter 1", "Part One"],
    ]);
  // and: its scene
  await expect
    .poll(() => theBook(page))
    .toEqual([
      ["Part One", [sceneId]],
      ["Chapter 1", []],
    ]);
});

test("chosen scenes and headings taken out together come back together in one step", async ({
  page,
}) => {
  // given: two sections of a scene each, the second's heading and scene chosen and taken out
  const made = await aBookInTheWritingView(page, "ChosenBack", {
    "Part One": 1,
    "Part Two": 1,
  });
  const [first] = made["Part One"];
  const [second] = made["Part Two"];
  await scene(page, second).click();
  await page.keyboard.type("Text.");
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.press("Shift+ArrowUp");
  await page.keyboard.press("Shift+ArrowUp");
  await page.keyboard.press("Delete");
  await asked(page).getByRole("button", { name: "Take out of the work" }).click();
  await expect.poll(() => theBook(page)).toEqual([["Part One", [first]]]);
  await expect(flow(page).getByRole("heading")).toHaveText(["Part One"]);
  await expect(scene(page, second)).toHaveCount(0);

  // when: ctrl+z is pressed once
  await page.keyboard.press("Control+z");

  // then: the section and its scene are back
  await expect
    .poll(() => theBook(page))
    .toEqual([
      ["Part One", [first]],
      ["Part Two", [second]],
    ]);
  await expect(told(page)).toContainText("Undone: removed what was chosen.");
});

async function aSectionBegunBelow(page: Page, id: string) {
  await addHere(gapBelow(page, id)).click();
  await menuItem(page, "New section").click();
  await expect(page.locator(":focus")).toHaveAttribute("role", "heading");
}

test("a section added in the flow is taken back with ctrl+z, and comes back with its id with ctrl+y, however quickly pressed", async ({
  page,
}) => {
  // given: two parts, a section added after the first one's scene and named
  const scenes = await aBookInTheWritingView(page, "AddedBack", {
    "Part One": 1,
    "Part Two": 0,
  });
  await aSectionBegunBelow(page, scenes["Part One"][0]);
  await page.keyboard.type("Interlude");
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Interlude", null],
      ["Part Two", null],
    ]);
  const ids = await theSectionIds(page);

  // when: ctrl+z is pressed twice at once, for its title and for adding it
  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+z");

  // then: it is gone
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Part Two", null],
    ]);
  await expect(told(page)).toContainText("Undone: added “Untitled section”.");

  // when: ctrl+y is pressed twice at once
  await page.keyboard.press("Control+y");
  await page.keyboard.press("Control+y");

  // then: it is back in its place, with its id and its title
  await expect.poll(() => theSectionIds(page)).toEqual(ids);
  await expect
    .poll(() => theShape(page))
    .toEqual([
      ["Part One", null],
      ["Interlude", null],
      ["Part Two", null],
    ]);
  await expect(heading(page, "Interlude")).toBeVisible();
});

test("a section added and filled since is not taken back, and the toast says so", async ({
  page,
}) => {
  // given: a section added after a scene, left untitled
  const scenes = await aBookInTheWritingView(page, "AddedFilled", { "Part One": 1 });
  await aSectionBegunBelow(page, scenes["Part One"][0]);
  await expect.poll(() => theSectionIds(page)).toHaveLength(2);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  // and: another author puts a scene into it meanwhile
  const outline = await theOutline(page);
  const added = outline.sections[1].section;
  const sceneId = await aSceneMade(page);
  const attached = await page.request.post(`${API}/outlines/${outline.id}/attachments`, {
    data: { attachment: { kind: "scene", id: sceneId }, section: added, after: null },
  });
  expect(attached.ok(), await attached.text()).toBe(true);
  await expect(flow(page).locator(`[data-scene="${sceneId}"]`)).toBeAttached();

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: the toast says something was put into it since
  await expect(told(page)).toContainText(
    "Something was put into “Untitled section” since. So that step was not undone.",
  );
  // and: it stays
  await page.waitForTimeout(500);
  expect(await theSectionIds(page)).toContain(added);
});

const scenesInTheFlow = (page: Page) =>
  flow(page)
    .locator("[data-scene]")
    .evaluateAll((shown) => [...new Set(shown.map((one) => one.getAttribute("data-scene")))]);

const sceneOnServerStatus = async (page: Page, id: string) =>
  (await page.request.get(`${API}/scenes/${id}`)).status();

async function deleted(page: Page, id: string) {
  await sceneActions(page, id).click();
  await menuItem(page, "Delete scene").click();
  await expect(told(page)).toContainText("went into the trash");
}

test("a scene deleted comes back in its place with ctrl+z, and goes again with ctrl+y", async ({
  page,
}) => {
  // given: three scenes, the middle one deleted
  const scenes = await aBookInTheWritingView(page, "TrashedBack", { "Part One": 3 });
  const [first, second, third] = scenes["Part One"];
  await deleted(page, second);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: it is back between the other two
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first, second, third]);
  await expect(told(page)).toContainText("Undone: deleted a scene.");
  // and: out of the trash on the server
  await expect.poll(() => sceneOnServerStatus(page, second)).toBe(200);

  // when: ctrl+y is pressed
  await page.keyboard.press("Control+y");

  // then: it goes into the trash again
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first, third]);
  await expect(told(page)).toContainText("Redone: deleted a scene.");
  await expect.poll(() => sceneOnServerStatus(page, second)).toBe(409);
  // and: the outline still keeps its place
  expect(await theBook(page)).toEqual([["Part One", [first, second, third]]]);
});

test("the toast's Undo walks the same step, so ctrl+y takes it again", async ({ page }) => {
  // given: a scene deleted
  const scenes = await aBookInTheWritingView(page, "TrashedToast", { "Part One": 2 });
  const [first, second] = scenes["Part One"];
  await deleted(page, first);

  // when: the toast's Undo is pressed
  await told(page).getByRole("button", { name: "Undo" }).click();

  // then: it is back
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first, second]);
  await expect(told(page)).toContainText("Undone: deleted a scene.");

  // when: ctrl+y is pressed
  await page.keyboard.press("Control+y");

  // then: it goes into the trash again
  await expect.poll(() => scenesInTheFlow(page)).toEqual([second]);
  await expect.poll(() => sceneOnServerStatus(page, first)).toBe(409);
});

test("a scene restored from the trash since is not restored again, and the toast says so", async ({
  page,
}) => {
  // given: a scene deleted
  const scenes = await aBookInTheWritingView(page, "TrashedSince", { "Part One": 2 });
  const [first, second] = scenes["Part One"];
  await deleted(page, first);
  // and: restored from the trash meanwhile
  const restored = await page.request.post(`${API}/scenes/${first}/restore`);
  expect(restored.ok(), await restored.text()).toBe(true);
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first, second]);

  // when: ctrl+z is pressed
  await page.keyboard.press("Control+z");

  // then: the toast says it is no longer in the trash
  await expect(told(page)).toContainText(
    "The scene is no longer in the trash. So that step was not undone.",
  );
  // and: the scene stays
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first, second]);
});

test("chosen scenes and headings moved to the trash together come back together in one step", async ({
  page,
}) => {
  // given: two sections of a scene each, the second's heading and scene chosen and moved to the trash
  const made = await aBookInTheWritingView(page, "ChosenTrashed", {
    "Part One": 1,
    "Part Two": 1,
  });
  const [first] = made["Part One"];
  const [second] = made["Part Two"];
  const ids = await theSectionIds(page);
  await scene(page, second).click();
  await page.keyboard.type("Text.");
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.press("Shift+ArrowUp");
  await page.keyboard.press("Shift+ArrowUp");
  await page.keyboard.press("Delete");
  await asked(page).getByRole("button", { name: "Move to trash" }).click();
  await expect(told(page)).toContainText("went into the trash");
  await expect(flow(page).getByRole("heading")).toHaveText(["Part One"]);
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first]);
  await expect.poll(() => sceneOnServerStatus(page, second)).toBe(409);

  // when: ctrl+z is pressed once
  await page.keyboard.press("Control+z");

  // then: the section is back with its id, and its scene in it
  await expect.poll(() => theSectionIds(page)).toEqual(ids);
  await expect(flow(page).getByRole("heading")).toHaveText(["Part One", "Part Two"]);
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first, second]);
  await expect(told(page)).toContainText("Undone: removed what was chosen.");
  // and: the scene is out of the trash, in its place
  await expect.poll(() => sceneOnServerStatus(page, second)).toBe(200);
  expect(await theBook(page)).toEqual([
    ["Part One", [first]],
    ["Part Two", [second]],
  ]);

  // when: ctrl+y is pressed
  await page.keyboard.press("Control+y");

  // then: both go again
  await expect(flow(page).getByRole("heading")).toHaveText(["Part One"]);
  await expect.poll(() => scenesInTheFlow(page)).toEqual([first]);
  await expect(told(page)).toContainText("Redone: removed what was chosen.");
  await expect.poll(() => sceneOnServerStatus(page, second)).toBe(409);
});

test("a new scene written in, undone and redone, holds its words in one paragraph", async ({
  page,
}) => {
  // given: a new scene begun between two scenes and written in
  const scenes = await aBookInTheWritingView(page, "NewSceneRedone", { "Part One": 2 });
  const [first] = scenes["Part One"];
  await addHere(gapBelow(page, first)).click();
  await menuItem(page, "New scene").click();
  await expect(newScene(page)).toBeFocused();
  await page.keyboard.type("Hier gehts weiter");
  await expect.poll(async () => (await theBook(page))[0][1].length).toBe(3);
  const made = (await theBook(page))[0][1][1];
  await expect(saveState(page)).toHaveText("All saved");
  await page.waitForTimeout(PAUSE_BETWEEN_STEPS);

  // when: the words are undone and redone
  await page.keyboard.press("Control+z");
  await expect(scene(page, made)).toHaveText("");
  await page.keyboard.press("Control+y");

  // then: the scene holds them in its one paragraph
  await expect(scene(page, made)).toHaveText("Hier gehts weiter");
  await page.waitForTimeout(500);
  await expect(scene(page, made).locator("p")).toHaveCount(1);
});
