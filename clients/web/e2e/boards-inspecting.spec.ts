import { test, expect, type Page } from "./support/test";

import { cardNamed, corkboard, openTheIdea, select } from "./support/board";
import { anOpenProject, API, captureIdea, openTheBoard } from "./support/shell";

const inspector = (page: Page) =>
  page.getByRole("region", { name: "Inspector" });

const nameField = (page: Page) =>
  inspector(page).getByRole("textbox", { name: "Idea name" });

async function aBoardWith(page: Page, named: string, ideas: string[]) {
  await anOpenProject(page, named);
  for (const idea of ideas) {
    await captureIdea(page, idea);
  }
  await openTheBoard(page);
  for (const idea of ideas) {
    await page.getByRole("button", { name: `Pin ${idea}` }).click();
    await expect(cardNamed(page, idea)).toBeVisible();
  }
}

test("nothing is inspected until a card is selected", async ({ page }) => {
  // given: a board with a card, none selected
  await aBoardWith(page, "Unselected", ["The loom remembers"]);

  // then: nothing is inspected
  await expect(inspector(page)).toHaveCount(0);
});

test("selecting a card inspects its idea", async ({ page }) => {
  // given: a board with a card
  await aBoardWith(page, "Inspecting", ["The loom remembers"]);

  // when: the card is selected
  await select(page, "The loom remembers");

  // then: its idea is inspected
  await expect(nameField(page)).toHaveValue("The loom remembers");
  await expect(inspector(page).getByText("Not in the work yet")).toBeVisible();
});

test("the bare board puts the inspector away", async ({ page }) => {
  // given: a selected card, inspected
  await aBoardWith(page, "PutAway", ["The loom remembers"]);
  await select(page, "The loom remembers");
  await expect(inspector(page)).toBeVisible();

  // when: the bare board is clicked
  await corkboard(page).click({ position: { x: 5, y: 5 } });

  // then: the inspector goes
  await expect(inspector(page)).toHaveCount(0);
});

test("selecting another card inspects that one instead", async ({ page }) => {
  // given: two cards, the first selected
  await aBoardWith(page, "Switching", [
    "The loom remembers",
    "She never returned",
  ]);
  await select(page, "The loom remembers");
  await expect(nameField(page)).toHaveValue("The loom remembers");

  // when: the other is selected
  await select(page, "She never returned");

  // then: that one is inspected
  await expect(nameField(page)).toHaveValue("She never returned");
});

test("renaming in the inspector renames the card", async ({ page }) => {
  // given: a selected card
  await aBoardWith(page, "RenameDocked", ["The loom remembers"]);
  await select(page, "The loom remembers");

  // when: it is renamed in the inspector
  await nameField(page).fill("The loom forgets");
  await nameField(page).press("Enter");

  // then: the card carries the new name
  await expect(cardNamed(page, "The loom forgets")).toBeVisible();
  await expect(nameField(page)).toHaveValue("The loom forgets");
});

test("renaming the card in place renames it in the inspector", async ({
  page,
}) => {
  // given: a selected card, inspected
  await aBoardWith(page, "RenameCard", ["The loom remembers"]);
  await select(page, "The loom remembers");
  await expect(nameField(page)).toHaveValue("The loom remembers");

  // when: the card is renamed in place
  await page.getByRole("button", { name: "Rename The loom remembers" }).click();
  const field = page.getByRole("textbox", {
    name: "Rename The loom remembers",
  });
  await field.fill("The loom forgets");
  await field.press("Enter");

  // then: the inspector carries the new name
  await expect(corkboard(page).locator(".name")).toHaveText("The loom forgets");
  await expect(nameField(page)).toHaveValue("The loom forgets");
});

test("the inspector shows where the selected idea appears", async ({
  page,
}) => {
  // given: a card whose idea a scene draws on
  await aBoardWith(page, "Appears", ["The loom remembers"]);
  const project = new URL(page.url()).pathname.split("/")[2].split("-").pop();
  const { ideas } = await (
    await page.request.get(`${API}/ideas?project=${project}`)
  ).json();
  const made = await page.request.post(`${API}/scenes`, {
    data: { project },
  });
  const { id: scene } = await made.json();
  await page.request.patch(`${API}/scenes/${scene}`, {
    data: { title: "The clearing" },
  });
  await page.request.post(`${API}/scenes/${scene}/ideas`, {
    data: { idea: ideas[0].id },
  });

  // when: the card is selected
  await expect(async () => {
    await page.reload();
    await select(page, "The loom remembers");
    // then: the scene shows in the inspector
    await expect(
      inspector(page).getByRole("link", { name: "The clearing" }),
    ).toBeVisible({ timeout: 1_000 });
  }).toPass();
});

test("selecting another card does not show the last one's places while its own are on their way", async ({
  page,
}) => {
  // given: two cards, the first's idea drawn on by a scene and inspected
  await aBoardWith(page, "AppearsSwitching", ["The loom remembers", "The shuttle"]);
  const project = new URL(page.url()).pathname.split("/")[2].split("-").pop();
  const { ideas }: { ideas: { id: string; title: string }[] } = await (
    await page.request.get(`${API}/ideas?project=${project}`)
  ).json();
  const loom = ideas.find((idea) => idea.title === "The loom remembers")!.id;
  const shuttle = ideas.find((idea) => idea.title === "The shuttle")!.id;
  const made = await page.request.post(`${API}/scenes`, { data: { project } });
  const { id: scene } = await made.json();
  await page.request.patch(`${API}/scenes/${scene}`, { data: { title: "The clearing" } });
  await page.request.post(`${API}/scenes/${scene}/ideas`, { data: { idea: loom } });
  await expect(async () => {
    await page.reload();
    await select(page, "The loom remembers");
    await expect(inspector(page).getByRole("link", { name: "The clearing" })).toBeVisible({
      timeout: 1_000,
    });
  }).toPass();
  // and: the second's places slow to come
  await page.route(
    (url) => url.pathname === "/api/appearances" && url.searchParams.get("idea") === shuttle,
    () => {},
  );

  // when: the second is selected
  await select(page, "The shuttle");

  // then: it is inspected without the first one's places
  await expect(nameField(page)).toHaveValue("The shuttle");
  await expect(
    inspector(page).getByRole("link", { name: "The clearing" }),
    "the loom's places are not the shuttle's",
  ).toHaveCount(0);
});

test("an idea deleted in the inspector goes from the board and is told to be in the trash", async ({
  page,
}) => {
  // given: a selected card, inspected
  await aBoardWith(page, "DeleteDocked", ["The loom remembers", "She never returned"]);
  await select(page, "The loom remembers");
  await expect(nameField(page)).toHaveValue("The loom remembers");

  // when: the idea is deleted in the inspector
  await inspector(page).getByRole("button", { name: "Delete idea" }).click();

  // then: its card goes, and the inspector with it
  await expect(cardNamed(page, "The loom remembers")).toHaveCount(0);
  await expect(inspector(page)).toHaveCount(0);
  // and: the other card stays
  await expect(cardNamed(page, "She never returned")).toBeVisible();
  // and: a toast says where it went
  const told = page.locator(".toast.info");
  await expect(told).toContainText(
    "“The loom remembers” went into the trash. You can restore it there for 30 days.",
  );
  await expect(told.locator(".answer")).toHaveText(["Open trash", "Undo"]);
});

test("an idea deleted in the inspector lies in the trash until it is restored to the board", async ({
  page,
}) => {
  // given: an idea deleted in the inspector
  await aBoardWith(page, "TrashListed", ["The loom remembers"]);
  await select(page, "The loom remembers");
  await inspector(page).getByRole("button", { name: "Delete idea" }).click();
  await expect(cardNamed(page, "The loom remembers")).toHaveCount(0);

  // when: the trash is opened from the toast
  await page.locator(".toast.info .answer", { hasText: "Open trash" }).click();

  // then: the idea lies in it
  const trash = page.getByRole("list", { name: "Trash" });
  await expect(trash.getByText("The loom remembers")).toBeVisible();
  await expect(trash.getByText(/^Idea ·/)).toBeVisible();

  // when: it is restored
  await trash.getByRole("button", { name: "Restore" }).click();

  // then: the trash is empty
  await expect(page.getByText("Nothing is in the trash.")).toBeVisible();
  // and: the idea is back on the board
  await openTheBoard(page);
  await expect(cardNamed(page, "The loom remembers")).toBeVisible();
});

test("an idea deleted on its own page leads back to the ideas", async ({ page }) => {
  // given: an idea open on its own page
  await aBoardWith(page, "DeletePage", ["The loom remembers"]);
  await openTheIdea(page, "The loom remembers");
  await expect(page.getByRole("textbox", { name: "Idea name" })).toHaveValue(
    "The loom remembers",
  );

  // when: it is deleted
  await page.getByRole("button", { name: "Delete idea" }).click();

  // then: the ideas show again, without it
  await expect(page).toHaveURL(/\/ideas$/);
  await expect(page.getByRole("heading", { name: "Ideas", exact: true })).toBeVisible();
  await expect(page.getByRole("list", { name: "Ideas" }).getByText("The loom remembers")).toHaveCount(0);
  // and: a toast says where it went
  await expect(page.locator(".toast.info")).toContainText("“The loom remembers” went into the trash.");
});
