import { test, expect, type Page } from "./support/test";

import { aWorkWithScenes } from "./support/work";
import { anotherAccount, letInAs } from "./support/members";
import {
  work,
  commentsColumn,
  madeForTheComment,
  onlyMade,
  selecting,
  sharing,
  toTheLastStep,
  toldToTheReadings,
} from "./support/reading";
import { aNewProject, API } from "./support/shell";
import { withAccounts } from "./support/signed-in";
import {
  menuItem,
  openTheWritingView,
  projectOf,
  scene,
  sectionActions,
} from "./support/writing";

test.skip(!withAccounts, "members and guests read only where there are accounts");

/// Submits the one draft waiting in the copy being read, as its reader confirms it.
async function theDraftSubmitted(page: Page) {
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  await expect(drafts.locator(".note")).toHaveCount(1);
  await drafts.getByRole("button", { name: "Submit 1 comment" }).click();
  await page
    .getByRole("dialog", { name: "Submit your feedback?" })
    .getByRole("button", { name: "Submit 1 comment" })
    .click();
  await expect(drafts).toHaveCount(0);
}

/// The words pointed at in the copy being read.
const pointedAt = (page: Page) =>
  page.evaluate(() => {
    const highlight = (
      CSS as unknown as { highlights: Map<string, Set<Range>> }
    ).highlights.get("pointed-at");

    return highlight ? [...highlight].map((words) => words.toString()) : [];
  });

/// The comments in the inspector of the scene, as the scene's flag opens it in the writing view.
async function commentsOnTheScene(page: Page, id: string) {
  await page
    .locator(`.scene-row[data-scene-row="${id}"]`)
    .getByRole("button", { name: "1 comment not done on this scene" })
    .click();

  return page
    .getByRole("complementary", { name: "This scene" })
    .getByRole("region", { name: "Comments" });
}

test("a reader member and a guest each comment on a passage, and the authors find both at their passages in the writing view", async ({
  page,
  browser,
}) => {
  // given: an owner's work of two sections, a scene written in each
  await aNewProject(page, "ReadingJourney");
  const scenes = await aWorkWithScenes(page, { "Part One": 1, "Part Two": 1 });
  const [harbour] = scenes["Part One"];
  const [market] = scenes["Part Two"];
  await openTheWritingView(page);
  const writing = page.url();
  const project = projectOf(page)!;
  await scene(page, harbour).click();
  await page.keyboard.type("The boats came in one by one.");
  await scene(page, market).click();
  await page.keyboard.type("Everybody bought the fish.");
  await toldToTheReadings(page, ["The boats came in one by one.", "Everybody bought the fish."]);
  // and: hedy, a reader member of the project
  const hedy = await anotherAccount(browser, "Hedy");
  await letInAs(page, hedy.context, hedy.email, project, "reader");
  await expect
    .poll(
      async () => (await hedy.context.request.get(`${API}/readings/live?project=${project}`)).status(),
      { message: "the readings hear of a new member from the members' messages" },
    )
    .toBe(200);

  // when: hedy reads the work
  const hedys = await hedy.context.newPage();
  await hedys.goto(writing.replace(/\/write.*$/, "/read"));
  // then: she reads what was written
  await expect(work(hedys)).toContainText("The boats came in one by one.");

  // when: she comments on a passage, the comment going into a copy made for it
  await selecting(hedys, "boats", "came");
  await work(hedys).getByRole("button", { name: "Comment", exact: true }).click();
  const asked = madeForTheComment(hedys);
  await asked.getByRole("textbox", { name: "Name of the copy" }).fill("Hedy's reading");
  await asked.getByRole("textbox", { name: "Your comment" }).click();
  await hedys.keyboard.type("Which boats?");
  await asked.getByRole("button", { name: "Make the copy and keep the draft" }).click();
  await expect(hedys).toHaveURL(/\/read\/[^/?]+$/);
  // and: she submits it
  await theDraftSubmitted(hedys);
  // then: it is given
  await expect(commentsColumn(hedys).getByRole("region", { name: "Comments given" })).toContainText(
    "Which boats?",
  );

  // when: the owner shares both sections as a reading copy from the first one's menu
  await page.goto(writing);
  await sectionActions(page, "Part One").click();
  await menuItem(page, "Share…").click();
  await sharing(page).getByRole("checkbox", { name: "Part Two" }).check();
  await sharing(page).getByLabel("Name of the copy").fill("For Priya");
  await toTheLastStep(page);
  await onlyMade(page);
  await sharing(page).getByRole("button", { name: "Make the copy" }).click();
  await expect(page).toHaveURL(/\/read\/copy_\w+$/);
  // and: makes a link to it, and copies the link
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();
  const links = page.getByRole("dialog", { name: "Links to “For Priya”" });
  await links.getByRole("button", { name: "New link" }).click();
  const making = page.getByRole("dialog", { name: "A new link" });
  await making.getByLabel("What it is for").fill("Priya");
  await making.getByRole("button", { name: "Make the link" }).click();
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await links.locator(".link").first().getByRole("button", { name: "Copy link" }).click();
  let link = "";
  await expect
    .poll(async () => (link = await page.evaluate(() => navigator.clipboard.readText())))
    .toMatch(/\/shared#[^/]+$/);

  // when: priya, who has no account, follows the link in a browser of her own and joins under her name
  const priyas = await (
    await browser.newContext({ storageState: { cookies: [], origins: [] } })
  ).newPage();
  await priyas.goto(link);
  await priyas.getByRole("radio", { name: /As a guest/ }).check();
  await priyas.getByLabel("Your name").fill("Priya");
  await priyas.getByRole("button", { name: "Start reading" }).click();
  await priyas.getByRole("link", { name: "Start reading" }).click();
  // then: she reads both sections shared
  await expect(priyas).toHaveURL(/\/guest\/reading$/);
  await expect(work(priyas)).toContainText("The boats came in one by one.");
  await expect(work(priyas)).toContainText("Everybody bought the fish.");

  // when: she comments on a passage in the second section
  await selecting(priyas, "bought", "fish");
  await work(priyas).getByRole("button", { name: "Comment", exact: true }).click();
  await expect(commentsColumn(priyas).getByRole("textbox", { name: "Your comment" })).toBeFocused();
  await priyas.keyboard.type("Which fish?");
  await priyas.keyboard.press("ControlOrMeta+Enter");
  // and: she submits it
  await theDraftSubmitted(priyas);
  // then: it is given
  await expect(commentsColumn(priyas).getByRole("region", { name: "Comments given" })).toContainText(
    "Which fish?",
  );

  // when: the owner opens the comments on the first scene in the writing view
  await page.goto(writing);
  const onTheHarbour = await commentsOnTheScene(page, harbour);
  // then: hedy's comment is there, under the copy it was given in, at its passage
  const inHedysCopy = onTheHarbour.getByRole("region", { name: "Hedy's reading" });
  await expect(inHedysCopy.locator(".note")).toHaveCount(1);
  await expect(inHedysCopy.locator(".note .quote")).toHaveText("“boats came”");
  await expect(inHedysCopy.locator(".note")).toContainText("Which boats?");

  // when: it is opened in its copy
  await inHedysCopy.getByRole("link", { name: "Open in the copy" }).click();
  // then: hedy's copy is read, the words of her passage pointed at
  await expect(page).toHaveURL(/\/read\/[^/?]+\?comment=/);
  await expect(page.locator(".reading-view .switcher")).toContainText("Hedy's reading");
  await expect.poll(() => pointedAt(page)).toEqual(["boats came"]);

  // when: the owner opens the comments on the second scene in the writing view
  await page.goto(writing);
  const onTheMarket = await commentsOnTheScene(page, market);
  // then: priya's comment is there, under the copy shared with her, at its passage
  const inPriyasCopy = onTheMarket.getByRole("region", { name: "For Priya" });
  await expect(inPriyasCopy.locator(".note")).toHaveCount(1);
  await expect(inPriyasCopy.locator(".note .quote")).toHaveText("“bought the fish”");
  await expect(inPriyasCopy.locator(".note")).toContainText("Which fish?");

  // when: it is opened in its copy
  await inPriyasCopy.getByRole("link", { name: "Open in the copy" }).click();
  // then: the copy shared with priya is read, the words of her passage pointed at
  await expect(page).toHaveURL(/\/read\/[^/?]+\?comment=/);
  await expect(page.locator(".reading-view .switcher")).toContainText("For Priya");
  await expect.poll(() => pointedAt(page)).toEqual(["bought the fish"]);

  await hedy.context.close();
  await priyas.context().close();
});
