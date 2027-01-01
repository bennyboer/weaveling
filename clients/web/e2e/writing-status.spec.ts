import { test, expect, type Page } from "./support/test";

import { answeringRefusals, refused, seeingTheAlarm } from "./support/alarm";
import { aWorkShaped, aWorkWithScenes } from "./support/work";
import { aLooseScene, aNewProject, API } from "./support/shell";
import { aWorkInTheWritingView, asked, beginning, flow, heading, holding, holdingWhatIsWritten, menuItem, openTheWritingView, projectsOutline, savedTitles, saveState, scene, sceneActions, sceneOnServer, statusNote, theWork, wordCount } from "./support/writing";

async function savingUntilReleased(
  page: Page,
  held: Awaited<ReturnType<typeof holding>>,
) {
  await expect.poll(held.asked).toBeGreaterThan(0);
  await page.waitForTimeout(1000);
  await expect(
    saveState(page),
    "the change has not reached the server yet",
  ).toHaveText("Saving…");

  held.release();
  await expect(saveState(page)).toHaveText("All saved");
}

test("the status note sits in the status bar, at its right", async ({
  page,
}) => {
  // given: a work open in the writing view
  await aWorkInTheWritingView(page, "Noted", { "Part One": 1 });

  // when: the status note and the status bar are measured
  const note = (await statusNote(page).boundingBox())!;
  const bar = (await page.locator(".status-bar").boundingBox())!;
  const marks = (await page.locator(".status-bar .marks").boundingBox())!;

  // then: the note sits in the bar, at its right, just before the bar's own marks
  expect(note.y).toBeGreaterThanOrEqual(bar.y);
  expect(note.y + note.height).toBeLessThanOrEqual(bar.y + bar.height + 0.5);
  expect(note.x + note.width).toBeLessThanOrEqual(marks.x + 0.5);
  expect(marks.x - (note.x + note.width)).toBeLessThanOrEqual(16);
});

test("how the text looks while writing is set from the status note, and kept apart from how it reads", async ({
  page,
}) => {
  // given: a work open in the writing view, set up as usual
  await aWorkInTheWritingView(page, "WritingSetUp", { "Part One": 1 });
  const writing = page.locator("article.writing");
  await expect(writing).toHaveAttribute("data-text-size", "medium");

  // when: how the text looks is opened from the status note, and larger serif text chosen
  await statusNote(page).getByRole("button", { name: "How the text reads" }).click();
  const setUp = page.getByRole("dialog", { name: "How the text reads" });
  await expect(setUp).toBeInViewport();
  await setUp.getByRole("group", { name: "Text size" }).getByRole("button", { name: "Large", exact: true }).click();
  await setUp.getByRole("group", { name: "Font" }).getByRole("button", { name: "Serif" }).click();

  // then: the text being written looks so at once
  await expect(writing).toHaveAttribute("data-text-size", "large");
  await expect(writing).toHaveAttribute("data-font", "serif");
  await expect(writing).toHaveCSS("font-family", /Newsreader/);

  // when: the page is opened again
  await page.reload();

  // then: it still looks so, kept for writing alone, the reading view's set-up untouched
  await expect(writing).toHaveAttribute("data-text-size", "large");
  await expect(writing).toHaveAttribute("data-font", "serif");
  expect(
    await page.evaluate(() => [
      localStorage.getItem("weaveling.writing.text-size"),
      localStorage.getItem("weaveling.reading.text-size"),
    ]),
  ).toEqual(["large", null]);
});

test("the status note makes room for the alarm beside it", async ({ page }) => {
  // given: a change that was refused
  await seeingTheAlarm(page);
  await answeringRefusals(page, () => [refused(1)]);
  // and: a work open in the writing view, the alarm raised
  await aWorkInTheWritingView(page, "Alarmed", { "Part One": 1 });
  const alarm = page.getByRole("button", {
    name: "Changes that could not be applied",
  });
  await expect(alarm).toBeVisible();

  // when: the status note and the alarm are measured
  const note = (await statusNote(page).boundingBox())!;
  const raised = (await alarm.boundingBox())!;

  // then: the note ends before the alarm
  expect(note.x + note.width).toBeLessThan(raised.x);
});

test("the status note says Saving… until the server has stored what was written", async ({
  page,
}) => {
  // given: what is written held back from the server
  const sync = await holdingWhatIsWritten(page);
  // and: a scene open in the writing view, all saved
  const scenes = await aWorkInTheWritingView(page, "Saving", { "Part One": 1 });
  const written = scenes["Part One"][0];
  await expect(saveState(page)).toHaveText("All saved");

  // when: the scene is written in while held back
  sync.hold();
  await scene(page, written).click();
  await page.keyboard.type("Held back.");
  // then: the note says saving
  await expect(saveState(page)).toHaveText("Saving…");
  await expect.poll(sync.held).toBeGreaterThan(0);
  await page.waitForTimeout(1000);
  await expect(
    saveState(page),
    "nothing written has reached the server yet",
  ).toHaveText("Saving…");

  // when: what is written is let through
  sync.release();
  // then: the note says all saved
  await expect(saveState(page)).toHaveText("All saved");
  // and: it is stored
  const stored = await (
    await page.request.get(`${API}/scenes/${written}`)
  ).json();
  expect(stored.text, "All saved only once it is stored").toContain(
    "Held back.",
  );
});

test("a scene begun by typing is all saved once its first words are stored", async ({
  page,
}) => {
  // given: an empty section open in the writing view
  await aWorkInTheWritingView(page, "Begun saved", { "Part One": 0 });

  // when: a scene is begun by typing
  await beginning(page).click();
  await page.keyboard.type("The loom stood silent.");
  await expect(flow(page).locator(".scene .ProseMirror")).toContainText(
    "The loom stood silent.",
  );

  // then: the note says all saved
  await expect(saveState(page)).toHaveText("All saved");
  // and: its first words are stored
  const [begun] = (await projectsOutline(page)).sections[0].attachments;
  const stored = await (
    await page.request.get(`${API}/scenes/${begun.id}`)
  ).json();
  expect(stored.text, "All saved only once it is stored").toContain(
    "The loom stood silent.",
  );
});

test("a heading being typed is saving from the first key until the server has its title", async ({
  page,
}) => {
  // given: a section open in the writing view
  await aNewProject(page, "SavingHeading");
  await aWorkShaped(page, [{ title: "Part One" }]);
  await openTheWritingView(page);
  // and: its title held on its way to the server
  const held = await holding(page, "PATCH", "**/api/outlines/*/sections/*");

  // when: its heading is typed into
  await heading(page, "Part One").click();
  await page.keyboard.press("End");
  await page.keyboard.type(" and more");
  // then: the note says saving before the title is sent
  await expect(saveState(page)).toHaveText("Saving…");
  expect(held.asked(), "saving before the title is even sent").toBe(0);

  // and: until the server has it
  await savingUntilReleased(page, held);
  // and: the title is saved
  expect(await savedTitles(page)).toEqual(["Part One and more"]);
});

test("nothing in the status note moves as the saving comes and goes", async ({
  page,
}) => {
  // given: a section open in the writing view, its title held on its way to the server
  await aNewProject(page, "SteadyNote");
  await aWorkShaped(page, [{ title: "Part One" }]);
  await openTheWritingView(page);
  const held = await holding(page, "PATCH", "**/api/outlines/*/sections/*");
  const count = statusNote(page).locator(".word-count");
  const saved = statusNote(page).locator(".save-state");
  const placed = async () => {
    const [counted, told] = [(await count.boundingBox())!, (await saved.boundingBox())!];

    return [counted.x + counted.width, told.x];
  };
  // and: where the count ends and the saving begins while all is saved
  await expect(saveState(page)).toHaveText("All saved");
  const before = await placed();

  // when: the heading is typed into, so the note says saving
  await heading(page, "Part One").click();
  await page.keyboard.press("End");
  await page.keyboard.type("!");
  await expect(saveState(page)).toHaveText("Saving…");

  // then: they stay where they were
  expect(await placed()).toEqual(before);

  // when: the server has it
  await savingUntilReleased(page, held);

  // then: they are still there
  expect(await placed()).toEqual(before);
});

test("a scene renamed in the margin is saving until the server has its title", async ({
  page,
}) => {
  // given: a scene open in the writing view
  await aNewProject(page, "SavingTitle");
  const scenes = await aWorkWithScenes(page, { "Part One": 1 });
  const [arrival] = scenes["Part One"];
  await openTheWritingView(page);
  await expect(scene(page, arrival)).toBeVisible();
  // and: its title held on its way to the server
  const held = await holding(page, "PATCH", "**/api/scenes/*");

  // when: it is renamed in the margin
  await sceneActions(page, arrival).click();
  await menuItem(page, "Rename").click();
  await flow(page)
    .getByRole("textbox", { name: "Scene title" })
    .fill("The departure");
  await page.keyboard.press("Enter");
  // then: the note says saving
  await expect(saveState(page)).toHaveText("Saving…");

  // and: until the server has it
  await savingUntilReleased(page, held);
  // and: the title is saved
  expect((await (await sceneOnServer(page, arrival)).json()).title).toBe(
    "The departure",
  );
});

test("a change to the work's shape is saving until the server has made it", async ({
  page,
}) => {
  // given: a work of two scenes open in the writing view
  await aNewProject(page, "SavingShape");
  const scenes = await aWorkWithScenes(page, { "Part One": 2 });
  const [first, second] = scenes["Part One"];
  await openTheWritingView(page);
  await expect(scene(page, first)).toBeVisible();
  // and: changes to the work's shape held on their way to the server
  const held = await holding(
    page,
    "DELETE",
    "**/api/outlines/*/attachments/**",
  );

  // when: the first scene is taken out of the work
  await sceneActions(page, first).click();
  await menuItem(page, "Take out of the work").click();
  // then: the note says saving
  await expect(saveState(page)).toHaveText("Saving…");

  // and: until the server has it
  await savingUntilReleased(page, held);
  // and: the work is saved without it
  expect(await theWork(page)).toEqual([["Part One", [second]]]);
});

test("undo and redo stand in the middle of the note, whatever the count says", async ({
  page,
}) => {
  // given: two sections, the second with a long title, open in the writing view
  const scenes = await aWorkInTheWritingView(page, "SteadySteps", {
    "Part One": 1,
    "The long second part of the work": 1,
  });
  const steps = statusNote(page).locator(".steps");
  // and: the first section's scene written in
  await scene(page, scenes["Part One"][0]).click();
  await page.keyboard.type("Ende");
  await expect(wordCount(page)).toHaveText("1 word in “Part One”");
  const before = (await steps.boundingBox())!;

  // then: the steps stand in the middle of the note
  const note = (await statusNote(page).boundingBox())!;
  expect(Math.abs(before.x + before.width / 2 - (note.x + note.width / 2))).toBeLessThanOrEqual(1);

  // when: the second section's scene is written in, so the count names its long title
  await scene(page, scenes["The long second part of the work"][0]).click();
  await page.keyboard.type("Ende");
  await expect(wordCount(page)).toHaveText("1 word in “The long second part of the work”");

  // then: the steps have not moved
  expect(await steps.boundingBox()).toEqual(before);
});

test("the word count follows the section being written in, and counts the work on a click", async ({
  page,
}) => {
  // given: two sections of a scene each, open in the writing view
  const scenes = await aWorkInTheWritingView(page, "Counting", { "Part One": 1, "Part Two": 1 });

  // when: the first section's scene is written in
  await scene(page, scenes["Part One"][0]).click();
  await page.keyboard.type("The loom stood silent.");
  // then: the count is of that section
  await expect(wordCount(page)).toHaveText("4 words in “Part One”");

  // when: the second section's scene is written in
  await scene(page, scenes["Part Two"][0]).click();
  await page.keyboard.type("Ende");
  // then: the count is of the second
  await expect(wordCount(page)).toHaveText("1 word in “Part Two”");

  // when: the count is clicked
  await wordCount(page).click();
  // then: it counts the whole work
  await expect(wordCount(page)).toHaveText("5 words in the work");
  // when: it is clicked again
  await wordCount(page).click();
  // then: it counts the section again
  await expect(wordCount(page)).toHaveText("1 word in “Part Two”");
  await expect(saveState(page)).toHaveText("All saved");

  // when: the page is reloaded and the first heading clicked
  await page.reload();
  await heading(page, "Part One").click();
  // then: what was written before counts too
  await expect(
    wordCount(page),
    "what was written before counts too",
  ).toHaveText("4 words in “Part One”");
});

test("a section's word count takes in the sections nested in it", async ({
  page,
}) => {
  // given: a section with a scene and a nested section with one, and another section after
  await aNewProject(page, "CountingNested");
  const { outline, ids } = await aWorkShaped(page, [
    { title: "Part One" },
    { title: "Chapter 1", under: "Part One" },
    { title: "Part Two", after: "Part One" },
  ]);
  const placed: Record<string, string> = {};
  for (const title of ["Part One", "Chapter 1", "Part Two"]) {
    placed[title] = await aLooseScene(page);
    await page.request.post(`${API}/outlines/${outline}/attachments`, {
      data: {
        attachment: { kind: "scene", id: placed[title] },
        section: ids[title],
        after: null,
      },
    });
  }
  await openTheWritingView(page);

  // and: all three scenes written in
  await scene(page, placed["Part One"]).click();
  await page.keyboard.type("one two three");
  await scene(page, placed["Chapter 1"]).click();
  await page.keyboard.type("four five");
  await expect(wordCount(page)).toHaveText("2 words in “Chapter 1”");
  await scene(page, placed["Part Two"]).click();
  await page.keyboard.type("six");

  // when: the cursor goes into the outer section's heading
  await heading(page, "Part One").click();
  // then: its count takes in the nested one
  await expect(wordCount(page)).toHaveText("5 words in “Part One”");
  // when: the count is clicked
  await wordCount(page).click();
  // then: it counts the whole work
  await expect(wordCount(page)).toHaveText("6 words in the work");
});

test("before the cursor is anywhere, the word count counts the first section", async ({
  page,
}) => {
  // when: a work is opened in the writing view
  await aWorkInTheWritingView(page, "CountingFirst", { "Part One": 1, "Part Two": 0 });

  // then: the count is of the first section
  await expect(wordCount(page)).toHaveText("0 words in “Part One”");
});

test("on a phone the status bar holds undo and the count, and the tools wait in a sheet", async ({
  page,
}) => {
  // given: a work open in the writing view on a phone
  await page.setViewportSize({ width: 390, height: 844 });
  await aWorkInTheWritingView(page, "PhoneBar", { "Part One": 1 });
  const note = statusNote(page);
  const more = note.getByRole("button", { name: "More" });
  const focus = note.getByRole("button", { name: "Focus mode" });

  // then: undo, redo and the button for the tools are in the bar, each big enough for a finger
  for (const pressed of [note.locator(".undo"), note.locator(".redo"), more]) {
    await expect(pressed).toBeVisible();
    const size = (await pressed.boundingBox())!;
    expect(size.width).toBeGreaterThanOrEqual(44);
    expect(size.height).toBeGreaterThanOrEqual(44);
  }
  // and: the tools are out of sight
  await expect(focus).toBeHidden();

  // when: the button for the tools is pressed
  await more.click();

  // then: the tools show in a sheet above the bar, each named
  await expect(more).toHaveAttribute("aria-expanded", "true");
  await expect(focus).toBeVisible();
  const bar = (await page.locator(".status-bar").boundingBox())!;
  expect((await focus.boundingBox())!.y + 1).toBeLessThan(bar.y);
  await expect(note.getByRole("button", { name: "Writing settings" })).toBeVisible();

  // when: Escape is pressed
  await page.keyboard.press("Escape");

  // then: the sheet closes
  await expect(focus).toBeHidden();

  // when: focus mode is chosen from the sheet
  await more.click();
  await focus.click();

  // then: focus mode is on, and the sheet is closed
  await expect(note.locator(".enter-focus")).toHaveAttribute("aria-pressed", "true");
  await expect(more).toHaveAttribute("aria-expanded", "false");
});
