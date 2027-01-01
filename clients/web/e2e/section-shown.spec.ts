import { test, expect, type Page } from "./support/test";

import { aNewProject, API, openTheBoard } from "./support/shell";
import { aWorkShaped, aWorkWithScenes } from "./support/work";
import {
  flow,
  openTheWritingView,
  rail,
  saveState,
  scene,
  wordCount,
} from "./support/writing";

const path = (page: Page) => page.getByRole("navigation", { name: "Path" });

const sectionShown = (page: Page) => path(page).getByTitle("Section shown");

const sections = (page: Page) =>
  path(page)
    .getByRole("navigation", { name: "Section shown" })
    .getByRole("link");

const headings = (page: Page) => flow(page).getByRole("heading");

const listed = (page: Page) =>
  rail(page)
    .locator("li")
    .evaluateAll((rows) =>
      rows.map(
        (row) =>
          `${(row as HTMLElement).style.getPropertyValue("--depth")} ${row.querySelector(".rail-entry")!.textContent}`,
      ),
    );

async function show(page: Page, named: string) {
  await sectionShown(page).click();
  await sections(page).filter({ hasText: named }).click();
  await expect(sectionShown(page)).toHaveText(named);
}

async function twoBooksWrittenIn(page: Page) {
  await aNewProject(page, "Landing");
  const scenes = await aWorkWithScenes(page, { "Book 1": 1, "Book 2": 1 });
  await openTheWritingView(page);
  await scene(page, scenes["Book 1"][0]).click();
  await page.keyboard.type("Salt on the window.");
  await expect(saveState(page)).toHaveText("All saved");

  return { first: scenes["Book 1"][0], second: scenes["Book 2"][0] };
}

const writingAt = (page: Page, scene: string) =>
  `${new URL(page.url()).pathname}?scene=${scene}`;

async function aTrilogyInTheWritingView(page: Page) {
  await aNewProject(page, "Trilogy");
  const shaped = await aWorkShaped(page, [
    { title: "Book 1" },
    { title: "Chapter One", under: "Book 1" },
    { title: "Book 2", after: "Book 1" },
  ]);
  await openTheWritingView(page);

  return shaped;
}

test("the path's step offers the whole work and every section, and keeps the pick in the address", async ({
  page,
}) => {
  // given: a work of two books, the first with a chapter, open in the writing view
  const { ids } = await aTrilogyInTheWritingView(page);

  // then: the path's step shows the whole work
  await expect(sectionShown(page)).toHaveText("The whole work");

  // when: the step is pressed
  await sectionShown(page).click();
  // then: it lists the whole work, then every section in reading order
  await expect(sections(page)).toHaveText([
    "The whole work",
    "Book 1",
    "Chapter One",
    "Book 2",
  ]);
  // and: the chapter sits further in than its book
  const book = (await sections(page).nth(1).locator("span").boundingBox())!;
  const chapter = (await sections(page).nth(2).locator("span").boundingBox())!;
  expect(chapter.x).toBeGreaterThan(book.x);

  // when: the second book is chosen
  await sections(page).filter({ hasText: "Book 2" }).click();
  // then: the address names it, the step too, and the list is closed
  await expect(page).toHaveURL(
    new RegExp(`/write\\?section=${ids["Book 2"]}$`),
  );
  await expect(sectionShown(page)).toHaveText("Book 2");
  await expect(sections(page)).toHaveCount(0);

  // when: the page is loaded again
  await page.reload();
  // then: the second book is still the one shown
  await expect(sectionShown(page)).toHaveText("Book 2");

  // when: the whole work is chosen
  await sectionShown(page).click();
  await sections(page).filter({ hasText: "The whole work" }).click();
  // then: the address names no section, and the step shows the whole work
  await expect(page).toHaveURL(/\/write$/);
  await expect(sectionShown(page)).toHaveText("The whole work");
});

test("the writing view opens again on the section last picked in this browser", async ({
  page,
}) => {
  // given: the second book picked in the writing view
  const { ids } = await aTrilogyInTheWritingView(page);
  await sectionShown(page).click();
  await sections(page).filter({ hasText: "Book 2" }).click();
  await expect(sectionShown(page)).toHaveText("Book 2");

  // when: the board is opened, and then the writing view again
  await openTheBoard(page);
  await openTheWritingView(page);

  // then: the second book is shown again, and the address names it
  await expect(page).toHaveURL(
    new RegExp(`/write\\?section=${ids["Book 2"]}$`),
  );
  await expect(sectionShown(page)).toHaveText("Book 2");

  // when: the whole work is chosen, and the writing view left and opened again
  await sectionShown(page).click();
  await sections(page).filter({ hasText: "The whole work" }).click();
  await openTheBoard(page);
  await openTheWritingView(page);

  // then: the whole work is shown, and the address names no section
  await expect(page).toHaveURL(/\/write$/);
  await expect(sectionShown(page)).toHaveText("The whole work");
});

test("the writing view shows only the section picked, with everything inside it", async ({
  page,
}) => {
  // given: a work of two books, the first with a chapter, open in the writing view
  await aTrilogyInTheWritingView(page);
  // then: every section is in the text
  await expect(headings(page)).toHaveText(["Book 1", "Chapter One", "Book 2"]);

  // when: the first book is picked
  await show(page, "Book 1");
  // then: the text shows the first book and its chapter, and not the second book
  await expect(headings(page)).toHaveText(["Book 1", "Chapter One"]);

  // when: the second book is picked
  await show(page, "Book 2");
  // then: the text shows the second book alone
  await expect(headings(page)).toHaveText(["Book 2"]);

  // when: the whole work is picked again
  await show(page, "The whole work");
  // then: every section is in the text again
  await expect(headings(page)).toHaveText(["Book 1", "Chapter One", "Book 2"]);
});

test("the contents list only the section shown, nested from it", async ({
  page,
}) => {
  // given: a work of two books, the first with a chapter, open in the writing view with its contents
  await aTrilogyInTheWritingView(page);
  await page.getByRole("button", { name: "Contents", exact: true }).click();
  await expect.poll(() => listed(page)).toEqual([
    "0 Book 1",
    "1 Chapter One",
    "0 Book 2",
  ]);

  // when: the first book is picked
  await show(page, "Book 1");
  // then: the contents list the first book and its chapter
  await expect.poll(() => listed(page)).toEqual(["0 Book 1", "1 Chapter One"]);

  // when: the chapter is picked
  await show(page, "Chapter One");
  // then: the contents list the chapter alone, nested from nothing
  await expect.poll(() => listed(page)).toEqual(["0 Chapter One"]);
});

test("the count of the whole counts the section shown", async ({ page }) => {
  // given: two books, with words written in a scene of each
  await aNewProject(page, "Counted");
  const scenes = await aWorkWithScenes(page, { "Book 1": 1, "Book 2": 1 });
  await openTheWritingView(page);
  await scene(page, scenes["Book 1"][0]).click();
  await page.keyboard.type("one two");
  await scene(page, scenes["Book 2"][0]).click();
  await page.keyboard.type("three");
  await expect(saveState(page)).toHaveText("All saved");

  // when: the second book is picked
  await show(page, "Book 2");
  // then: the count offers to count the section shown
  await expect(wordCount(page)).toHaveAttribute("title", "Count the section shown");

  // when: the count is switched
  await wordCount(page).click();
  // then: it counts the words of the second book alone
  await expect(wordCount(page)).toHaveText("1 word in “Book 2”");
  await expect(wordCount(page)).toHaveAttribute("title", "Count the section being written");

  // when: the whole work is picked again
  await show(page, "The whole work");
  // then: it counts every word of the work
  await expect(wordCount(page)).toHaveText("3 words in the work");
});

test("a section picked that is gone shows the whole work, and the pick is let go", async ({
  page,
}) => {
  // given: the second book of a work shown alone
  const { outline, ids } = await aTrilogyInTheWritingView(page);
  await show(page, "Book 2");
  await expect(headings(page)).toHaveText(["Book 2"]);

  // when: the second book is removed elsewhere
  const removed = await page.request.delete(
    `${API}/outlines/${outline}/sections/${ids["Book 2"]}`,
  );
  expect(removed.ok(), await removed.text()).toBe(true);

  // then: the whole work is shown, and the address names no section
  await expect(headings(page)).toHaveText(["Book 1", "Chapter One"]);
  await expect(page).toHaveURL(/\/write$/);
  await expect(sectionShown(page)).toHaveText("The whole work");

  // when: the writing view is left and opened again
  await openTheBoard(page);
  await openTheWritingView(page);
  // then: the whole work is still shown, as the browser let the pick go
  await expect(page).toHaveURL(/\/write$/);
  await expect(headings(page)).toHaveText(["Book 1", "Chapter One"]);
});

test("a link to a scene outside the section shown shows the whole work, and one inside keeps it", async ({
  page,
}) => {
  // given: two books, each with a scene, the second book picked in this browser
  const { first, second } = await twoBooksWrittenIn(page);
  await show(page, "Book 2");

  // when: a link to the scene of the first book is followed
  await page.goto(writingAt(page, first));
  // then: the whole work is shown, the scene is written in, and the address names neither
  await expect(headings(page)).toHaveText(["Book 1", "Book 2"]);
  await expect(scene(page, first)).toBeFocused();
  await expect(sectionShown(page)).toHaveText("The whole work");
  await expect(page).toHaveURL(/\/write$/);

  // when: the second book is picked again, and a link to its own scene is followed
  await show(page, "Book 2");
  await page.goto(writingAt(page, second));
  // then: the second book is still shown alone, with its scene written in
  await expect(sectionShown(page)).toHaveText("Book 2");
  await expect(headings(page)).toHaveText(["Book 2"]);
  await expect(scene(page, second)).toBeFocused();
  // and: the address drops the scene and keeps the section
  await expect(page).toHaveURL(/\/write\?section=[^&]+$/);
});

test("undoing a change outside the section shown shows the whole work first", async ({
  page,
}) => {
  // given: words written in the first book, and the second book shown alone
  const { first } = await twoBooksWrittenIn(page);
  await show(page, "Book 2");
  await expect(headings(page)).toHaveText(["Book 2"]);

  // when: undo is pressed
  await page.locator(".status-note .steps .undo").click();

  // then: the whole work is shown, with the words undone in the first book
  await expect(sectionShown(page)).toHaveText("The whole work");
  await expect(headings(page)).toHaveText(["Book 1", "Book 2"]);
  await expect(scene(page, first)).not.toContainText("Salt on the window.");
});
