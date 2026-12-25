import { test, expect, type Page } from "@playwright/test";

const A_PIXEL = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
  "base64",
);

const note = (page: Page) =>
  page.getByRole("complementary", { name: "About this demo" });
const badge = (page: Page) =>
  page.getByRole("button", { name: "Show the note about the demo" });
const flow = (page: Page) => page.getByRole("article", { name: "The work" });

/// Fails the test on any error the page throws, such as a panic of the client or of the app in the page.
function failingOnPageErrors(page: Page): string[] {
  const thrown: string[] = [];
  page.on("pageerror", (error) => thrown.push(error.message));

  return thrown;
}

/// Opens the demo and waits until its projects are listed, which they are once the live socket to the app in the page is open.
async function theDemo(page: Page) {
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Your projects" }),
  ).toBeVisible();
  await expect(page.getByText("Loading…")).toHaveCount(0, { timeout: 30_000 });
  await expect(page.locator(".demo-loading")).toHaveCount(0);
}

/// Creates a project from the projects list, and opens its writing view.
async function aProjectToWriteIn(page: Page, named: string) {
  await page.getByPlaceholder("A working title…").fill(named);
  await page.getByRole("button", { name: "Create", exact: true }).click();
  await page.getByRole("button", { name: "Create project" }).click();
  await page
    .getByRole("link", { name: new RegExp(named) })
    .first()
    .click();
  await expect(flow(page)).toBeVisible();
}

test("the demo says it is one, folds that into a badge, and says it again after a reload", async ({
  page,
}) => {
  const thrown = failingOnPageErrors(page);

  // given: the demo, just opened
  await theDemo(page);
  // then: a note says it is the demo, and leads to weaveling.de in a tab of its own
  await expect(note(page)).toContainText(
    "Your work is kept only in this browser.",
  );
  const link = note(page).getByRole("link", { name: "Go to weaveling.de" });
  await expect(link).toHaveAttribute("href", "https://weaveling.de");
  await expect(link).toHaveAttribute("target", "_blank");

  // when: the note is hidden
  await note(page).getByRole("button", { name: "Hide" }).click();
  // then: a badge stands in its place, holding the focus
  await expect(note(page)).toHaveCount(0);
  await expect(badge(page)).toBeFocused();

  // when: the page is reloaded
  await page.reload();
  // then: the note is there again, as a reload shows it anew
  await expect(note(page)).toBeVisible();
  await expect(badge(page)).toHaveCount(0);
  expect(thrown).toEqual([]);
});

test("a project is made, written in and kept by the app in the page", async ({
  page,
}) => {
  const thrown = failingOnPageErrors(page);

  // given: a new project open in the writing view of the demo
  await theDemo(page);
  await aProjectToWriteIn(page, "The loom");

  // when: its first section is named and its first scene written
  await flow(page).getByRole("heading").click();
  await page.keyboard.type("The thread");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });
  await page.keyboard.press("ArrowDown");
  await page.keyboard.type("Ada sat at the loom and counted the threads.");
  // then: everything is saved
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });

  // when: the projects are opened, and the project again
  await page.getByRole("link", { name: "All projects" }).click();
  await page
    .getByRole("link", { name: /The loom/ })
    .first()
    .click();
  // then: the app in the page still holds what was written
  await expect(
    flow(page).getByRole("heading", { name: "The thread", exact: true }),
  ).toBeVisible();
  await expect(flow(page)).toContainText(
    "Ada sat at the loom and counted the threads.",
  );
  expect(thrown).toEqual([]);
});

test("an image uploaded in the demo shows in the scene", async ({ page }) => {
  const thrown = failingOnPageErrors(page);

  // given: a scene being written in the demo, on a line of its own
  await theDemo(page);
  await aProjectToWriteIn(page, "Pictured");
  await flow(page).getByRole("heading").click();
  await page.keyboard.type("Pictures");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });
  await page.keyboard.press("ArrowDown");
  await page.keyboard.type("A loom, drawn.");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });
  await page.keyboard.press("Enter");

  // when: an image is uploaded from the dialog and chosen
  await page.getByRole("button", { name: "Insert" }).click();
  await page.getByRole("menuitem", { name: "Image…" }).click();
  const choosing = page.getByRole("dialog", { name: "Insert an image" });
  const chooser = page.waitForEvent("filechooser");
  await choosing.getByRole("button", { name: "Upload new…" }).click();
  await (
    await chooser
  ).setFiles([{ name: "pixel.png", mimeType: "image/png", buffer: A_PIXEL }]);
  await expect(choosing.locator(".image-sending")).toHaveCount(0, {
    timeout: 15_000,
  });
  await choosing.locator(".image-offered").first().click();

  // then: the scene shows it, from the bytes the app in the page holds
  const shown = flow(page).locator("figure.figure img");
  await expect(shown).toHaveAttribute("src", /^blob:/);
  await expect
    .poll(() => shown.evaluate((image: HTMLImageElement) => image.naturalWidth))
    .toBe(1);
  expect(thrown).toEqual([]);
});

test("switching to the reading view keeps what was written", async ({
  page,
  isMobile,
}) => {
  const thrown = failingOnPageErrors(page);

  // given: a heading written in the demo
  await theDemo(page);
  await aProjectToWriteIn(page, "Switched");
  await flow(page).getByRole("heading").click();
  await page.keyboard.type("Kept across views");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });

  // when: the reading view is chosen, on a phone from the list of views
  if (isMobile) {
    await page.locator(".views-button").click();
  }
  await page.getByRole("link", { name: "Read", exact: true }).click();

  // then: the page was not loaded again, so the work is still there to read
  await expect(page).toHaveURL(/\/read$/);
  await expect(
    page.getByRole("heading", { name: "Kept across views", exact: true }),
  ).toBeVisible();
  expect(thrown).toEqual([]);
});

test("an image begins a new scene from the + on its line, Enter leaves its caption, and its size is set", async ({
  page,
  isMobile,
}) => {
  const thrown = failingOnPageErrors(page);

  // given: a section just written, with the caret on the line its first scene begins on
  await theDemo(page);
  await aProjectToWriteIn(page, "Begun");
  await flow(page).getByRole("heading").click();
  await page.keyboard.type("Pictures");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });
  await page.keyboard.press("ArrowDown");

  // when: an image is uploaded from the + on that line and chosen
  await page
    .locator(".opening-line")
    .getByRole("button", { name: "Insert" })
    .click();
  const offered = page
    .locator(".opening-line")
    .getByRole("menuitem", { name: "Image…" });
  await expect(offered).toBeInViewport({ ratio: 1 });
  await offered.click();
  const choosing = page.getByRole("dialog", { name: "Insert an image" });
  const chooser = page.waitForEvent("filechooser");
  await choosing.getByRole("button", { name: "Upload new…" }).click();
  await (
    await chooser
  ).setFiles([{ name: "pixel.png", mimeType: "image/png", buffer: A_PIXEL }]);
  await expect(choosing.locator(".image-sending")).toHaveCount(0, {
    timeout: 15_000,
  });
  await choosing.locator(".image-offered").first().click();
  // and: a caption is typed, then Enter, then more words
  const figure = flow(page).locator("figure.figure");
  await expect(figure).toBeVisible();
  await page.keyboard.type("A loom");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Drawn by hand.");

  // then: the caption holds only itself, and the words after Enter begin a line below the image
  await expect(figure.locator("figcaption")).toHaveText(["A loom"]);
  await expect(figure.locator("xpath=following-sibling::p[1]")).toHaveText(
    "Drawn by hand.",
  );

  // when: the image is chosen, and Small pressed in its toolbar
  await (isMobile
    ? figure.locator("img").tap()
    : figure.locator("img").click());
  const sizes = page.getByRole("toolbar", { name: "Image" });
  await expect(sizes).toBeInViewport({ ratio: 1 });
  await sizes.getByRole("button", { name: "Small" }).click();

  // then: the image is small
  await expect(figure).toHaveAttribute("data-size", "small");
  expect(thrown).toEqual([]);
});

test("a project written in the demo is there after a reload", async ({
  page,
}) => {
  const thrown = failingOnPageErrors(page);

  // given: a project written in it
  await theDemo(page);
  await aProjectToWriteIn(page, "Kept");
  await flow(page).getByRole("heading").click();
  await page.keyboard.type("The thread");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });
  await page.keyboard.press("ArrowDown");
  await page.keyboard.type("Ada sat at the loom and counted the threads.");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });

  // when: the page is reloaded once the snapshot had a moment to be written
  await page.waitForTimeout(2_000);
  await theDemo(page);

  // then: the project is still listed
  await page.getByRole("link", { name: /Kept/ }).first().click();
  // and: what was written in it is still there
  await expect(
    flow(page).getByRole("heading", { name: "The thread", exact: true }),
  ).toBeVisible();
  await expect(flow(page)).toContainText(
    "Ada sat at the loom and counted the threads.",
  );
  expect(thrown).toEqual([]);
});

test("leaving before a change is kept asks first", async ({ page }) => {
  const thrown = failingOnPageErrors(page);

  // given: a project just named
  await theDemo(page);
  await aProjectToWriteIn(page, "Unkept");
  await flow(page).getByRole("heading").click();
  await page.keyboard.type("The thread");
  await expect(page.locator(".status-note")).toContainText("All saved", {
    timeout: 15_000,
  });

  // when: the page is reloaded before the change is kept
  const asked = page.waitForEvent("dialog");
  const reloading = page.reload({ timeout: 5_000 }).then(
    () => "left",
    () => "stayed",
  );
  const dialog = await asked;
  // then: the browser asks before leaving
  expect(dialog.type()).toBe("beforeunload");

  // when: staying on the page
  await dialog.dismiss();
  // then: the page and what was written stay
  expect(await reloading).toBe("stayed");
  await expect(
    flow(page).getByRole("heading", { name: "The thread", exact: true }),
  ).toBeVisible();

  // when: the page is reloaded once the change is kept
  await page.waitForTimeout(2_000);
  await theDemo(page);
  // then: it is left without asking, and the project is still there
  await page
    .getByRole("link", { name: /Unkept/ })
    .first()
    .click();
  await expect(
    flow(page).getByRole("heading", { name: "The thread", exact: true }),
  ).toBeVisible();
  expect(thrown).toEqual([]);
});

async function theKeptSnapshot(page: Page): Promise<string | undefined> {
  return page.evaluate(
    () =>
      new Promise<string | undefined>((resolve) => {
        const opening = indexedDB.open("weaveling-demo", 1);
        opening.onsuccess = () => {
          const shelf = opening.result
            .transaction("snapshots")
            .objectStore("snapshots");
          const reading = shelf.get("latest");
          reading.onsuccess = () => resolve(reading.result);
          reading.onerror = () => resolve(undefined);
        };
        opening.onerror = () => resolve(undefined);
      }),
  );
}

test("a change is kept at once while the page is hidden", async ({ page }) => {
  const thrown = failingOnPageErrors(page);

  // given: a project open in it
  await theDemo(page);
  await aProjectToWriteIn(page, "Hidden");
  await flow(page).getByRole("heading").click();
  // and: the page hidden, as when turning to another app
  await page.evaluate(() => {
    Object.defineProperty(document, "hidden", {
      value: true,
      configurable: true,
    });
    Object.defineProperty(document, "visibilityState", {
      value: "hidden",
      configurable: true,
    });
    document.dispatchEvent(new Event("visibilitychange"));
  });

  // and: every change made so far kept
  await page.waitForTimeout(1_500);

  // when: the section is named in one keystroke
  await page.keyboard.press("T");
  // then: the name is kept sooner than the moment the demo would wait for more changes
  await expect
    .poll(async () => (await theKeptSnapshot(page))?.includes('"title":"T"'), {
      timeout: 900,
      intervals: [50],
    })
    .toBe(true);
  expect(thrown).toEqual([]);
});

test("starting afresh forgets the work kept in this browser", async ({
  page,
}) => {
  const thrown = failingOnPageErrors(page);

  // given: a project kept in this browser
  await theDemo(page);
  await aProjectToWriteIn(page, "Forgotten");
  await page.waitForTimeout(2_000);

  // when: the demo is started afresh, and that is confirmed
  page.once("dialog", (dialog) => dialog.accept());
  const reloaded = page.waitForEvent("load");
  await note(page).getByRole("button", { name: "Start afresh" }).click();
  await reloaded;

  // then: the demo starts with the project gone
  await theDemo(page);
  await expect(page.getByRole("link", { name: /Forgotten/ })).toHaveCount(0);
  expect(thrown).toEqual([]);
});
