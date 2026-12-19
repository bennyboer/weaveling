import { test, expect, type Page } from "./support/test";

import { aBookInTheWritingView, flow, projectOf, scene } from "./support/writing";
import { anotherAccount, letInAs } from "./support/members";
import { withAccounts } from "./support/signed-in";

test.skip(!withAccounts, "who is writing where is only told between accounts");

const writingHere = (page: Page, id: string) =>
  flow(page)
    .locator(".scene-row")
    .filter({ has: page.locator(`[data-scene="${id}"]`) })
    .getByRole("list", { name: "Writing here" });

test("another author shows in the margin of the scene where their cursor is, and is gone once they leave", async ({
  page,
  browser,
}) => {
  // given: a book of two scenes in the writing view
  const { "Part One": scenes } = await aBookInTheWritingView(page, "Presence", { "Part One": 2 });
  const project = projectOf(page)!;
  // and: grace, an author in it, writing in it too
  const grace = await anotherAccount(browser, "Grace");
  await letInAs(page, grace.context, grace.email, project, "author");
  const graces = await grace.context.newPage();
  await graces.goto(page.url());
  await expect(flow(graces)).toBeVisible();

  // when: grace puts her cursor into the second scene
  await scene(graces, scenes[1]).click();

  // then: the second scene shows her in its margin, by name
  await expect(writingHere(page, scenes[1]).getByRole("listitem")).toHaveAccessibleName(
    "Grace is writing here",
  );
  // and: the first scene shows nobody
  await expect(writingHere(page, scenes[0])).toHaveCount(0);
  // and: she does not see herself
  await expect(writingHere(graces, scenes[1])).toHaveCount(0);

  // when: she moves her cursor into the first scene
  await scene(graces, scenes[0]).click();

  // then: she shows there instead
  await expect(writingHere(page, scenes[0]).getByRole("listitem")).toHaveAccessibleName(
    "Grace is writing here",
  );
  await expect(writingHere(page, scenes[1])).toHaveCount(0);

  // when: she closes her tab
  await grace.context.close();

  // then: she is gone at once, not only once the others stop waiting for her
  await expect(writingHere(page, scenes[0])).toHaveCount(0, { timeout: 5_000 });
});
