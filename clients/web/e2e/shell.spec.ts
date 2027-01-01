import { test, expect } from "./support/test";

import { corkboard } from "./support/board";
import {
  aNewProject,
  API,
  captureIdea,
  openTheOutline,
  openThePool,
  openView,
  views,
  viewsSwitch,
} from "./support/shell";
import { withAccounts } from "./support/signed-in";
import { projectOf } from "./support/writing";

const OPERATORS_BAR =
  "the bar holds the rebuilds only for the operator, as whom these tests sign in without accounts";

const statusBar = (page: import("@playwright/test").Page) =>
  page.getByRole("contentinfo", { name: "Status" });

const laidOut = (page: import("@playwright/test").Page) =>
  page.evaluate(() => {
    const box = (of: string) => {
      const found = document.querySelector(of);
      if (!found) return null;
      const seen = found.getBoundingClientRect();
      return {
        left: Math.round(seen.left),
        top: Math.round(seen.top),
        width: Math.round(seen.width),
        height: Math.round(seen.height),
      };
    };

    return {
      window: { width: innerWidth, height: innerHeight },
      scrollHeight: document.documentElement.scrollHeight,
      masthead: box(".masthead"),
      path: box(".path"),
      statusBar: box(".status-bar"),
      corkboard: box(".corkboard"),
      column: box(":is(.column, .page)"),
      tray: box(".tray"),
    };
  });

test("the board fills the window between the masthead with its path and the status bar", async ({
  page,
}) => {
  test.skip(withAccounts, OPERATORS_BAR);
  // given: a project open on its board
  await aNewProject(page, "Filling");

  // when: the page is measured
  const seen = await laidOut(page);

  // then: the board fills the window between the masthead with its path and the status bar
  expect(seen.masthead!.width).toBe(seen.window.width);
  expect(seen.masthead!.top).toBe(0);
  expect(seen.path!.top).toBe(seen.masthead!.height);
  expect(seen.corkboard!.left).toBe(0);
  expect(seen.corkboard!.top).toBe(seen.path!.top + seen.path!.height);
  expect(seen.corkboard!.top + seen.corkboard!.height).toBe(
    seen.statusBar!.top,
  );
  expect(seen.corkboard!.width + seen.tray!.width).toBe(seen.window.width);
  expect(seen.scrollHeight).toBe(seen.window.height);
});

test("the status bar sits along the bottom of every view", async ({ page }) => {
  test.skip(withAccounts, OPERATORS_BAR);
  // expect: the status bar runs along the bottom of the projects, the board, the outline and the ideas
  const atTheBottom = async () => {
    await expect(statusBar(page)).toBeVisible();
    const seen = await laidOut(page);
    expect(seen.statusBar!.left).toBe(0);
    expect(seen.statusBar!.width).toBe(seen.window.width);
    expect(seen.statusBar!.top + seen.statusBar!.height).toBe(
      seen.window.height,
    );
  };

  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Your projects" }),
  ).toBeVisible();
  await atTheBottom();
  await aNewProject(page, "Footing");
  await atTheBottom();
  await openTheOutline(page);
  await atTheBottom();
  await openThePool(page);
  await atTheBottom();
});

test("the status bar never hides the end of a long page", async ({ page }) => {
  test.skip(withAccounts, OPERATORS_BAR);
  // given: a short window
  await page.setViewportSize({ width: 1000, height: 420 });
  // and: a page of many ideas
  await aNewProject(page, "Long");
  await openThePool(page);
  for (const nth of [1, 2, 3, 4, 5, 6, 7, 8]) {
    await captureIdea(page, `Thread ${nth}`);
  }

  // then: the status bar is in sight
  await expect(
    statusBar(page),
    "a long page must not push the bar out of sight",
  ).toBeInViewport();

  // when: the page is scrolled to its end
  await page.mouse.wheel(0, 5_000);

  // then: the status bar is still in sight
  const content = page.locator("main");
  await expect(statusBar(page)).toBeInViewport();
  // and: the page ends above it
  const contentSeen = (await content.boundingBox())!;
  const barSeen = (await statusBar(page).boundingBox())!;
  expect(
    contentSeen.y + contentSeen.height,
    "scrolled to the end, the page must end above the bar rather than under it",
  ).toBeLessThanOrEqual(barSeen.y + 1);
});

test("with nothing to tell there is no status bar, and the board reaches the window's foot", async ({
  page,
}) => {
  test.skip(!withAccounts, "without accounts the tests sign in as the operator, whose bar holds the rebuilds");

  // given: a project open on its board, for an author who is no operator
  await aNewProject(page, "Nothing to tell");

  // when: the page is measured
  const seen = await laidOut(page);

  // then: there is no status bar
  await expect(statusBar(page)).toBeHidden();
  // and: the board reaches the window's foot
  expect(seen.corkboard!.top + seen.corkboard!.height).toBe(seen.window.height);
  expect(seen.scrollHeight).toBe(seen.window.height);
});

test("the pool keeps a narrow column in the middle", async ({ page }) => {
  // given: a project open on its ideas
  await aNewProject(page, "Reading");
  await openThePool(page);

  // when: the page is measured
  const seen = await laidOut(page);

  // then: the ideas sit in a narrow column in the middle
  expect(seen.corkboard).toBeNull();
  expect(seen.column!.width).toBeLessThan(seen.window.width);
  expect(seen.column!.left).toBeGreaterThan(0);
  expect(seen.column!.left + seen.column!.width).toBe(
    seen.window.width - seen.column!.left,
  );
});

test("the switcher marks the view you are on", async ({ page }) => {
  // given: a project open on its board
  await aNewProject(page, "Switching");

  // then: the switcher marks the board
  await expect(views(page).getByRole("link", { name: "Board" })).toHaveClass(
    /here/,
  );
  await expect(
    views(page).getByRole("link", { name: "Ideas" }),
  ).not.toHaveClass(/here/);

  // when: the ideas are opened
  await openThePool(page);

  // then: the switcher marks the ideas
  await expect(views(page).getByRole("link", { name: "Ideas" })).toHaveClass(
    /here/,
  );
  await expect(
    views(page).getByRole("link", { name: "Board" }),
  ).not.toHaveClass(/here/);
});

test("the masthead centres its lettering, not just its boxes", async ({
  page,
}) => {
  // given: a project open
  await aNewProject(page, "Centred");

  // when: the masthead's lettering is measured, once what it shows of the account has come in,
  // leaving out the bell's count, a badge at its corner rather than lettering
  const measured = () =>
    page.evaluate(() => {
      const bar = document.querySelector(".masthead")!.getBoundingClientRect();
      const middle = (bar.top + bar.bottom - 1) / 2;

      return [...document.querySelectorAll(".masthead span:not(.bell-button .count)")].map((lettering) => {
        const seen = lettering.getBoundingClientRect();

        return {
          said: lettering.textContent,
          by: Math.abs((seen.top + seen.bottom) / 2 - middle),
        };
      });
    });

  // then: there is lettering to measure, and each sits in its middle
  await expect.poll(async () => (await measured()).length).toBeGreaterThan(2);
  await expect
    .poll(
      async () =>
        (await measured())
          .filter(({ by }) => by >= 1)
          .map(({ said }) => `"${said}" should sit in the middle of the masthead`),
      { message: "the masthead settles once the account's parts in it are laid out" },
    )
    .toEqual([]);
});

test("the masthead is there whether or not a project is open", async ({
  page,
}) => {
  // given: no project open
  await page.goto("/");

  // then: the masthead is there
  await expect(page.getByRole("banner")).toBeVisible();
  await expect(page.getByRole("link", { name: "All projects" })).toBeVisible();
  await expect(views(page)).toHaveCount(0);
  await expect(
    page.getByRole("heading", { name: "Your projects" }),
  ).toBeVisible();

  // when: a project is opened
  await aNewProject(page, "Everywhere");

  // then: the masthead is there too
  await expect(page.getByRole("banner")).toBeVisible();
  await expect(views(page)).toBeVisible();
});

test("the wordmark leads back to every project", async ({ page }) => {
  // given: a project open
  await aNewProject(page, "Wordmark");

  // when: the wordmark is clicked
  await page.getByRole("link", { name: "All projects" }).click();

  // then: every project is shown
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByPlaceholder("A working title…")).toBeVisible();
  await expect(corkboard(page)).toHaveCount(0);
});

for (const width of [375, 700, 900, 1100]) {
  test(`on a window ${width}px wide, the masthead fits without scrolling sideways`, async ({
    page,
  }) => {
    // given: a window of the given width
    await page.setViewportSize({ width, height: 700 });
    // and: a long-named project open in the writing view
    const title = await aNewProject(page, "A rather long name for a phone");
    await openView(page, "Write");
    await expect(page.getByRole("article", { name: "The work" })).toBeVisible();

    // when: the masthead is measured
    const seen = await page.evaluate(() => {
      const box = (of: string) =>
        document.querySelector(of)!.getBoundingClientRect();
      const inside = (of: string) => {
        if (!document.querySelector(of)) {
          return false;
        }
        const seen = box(of);
        return seen.width > 0 && seen.left >= 0 && seen.right <= innerWidth;
      };

      return {
        scrolled: document.documentElement.scrollWidth - innerWidth,
        logo: inside(".wordmark .mark"),
        name: box(".whose span").width,
        details: inside(".project-details-button"),
        views:
          inside(".views-button") ||
          [...document.querySelectorAll(".views .view")].every((view) =>
            inside(`.views a[href="${view.getAttribute("href")}"]`),
          ),
        theming: inside(".theming") || inside(".more-button"),
        speaking: inside(".speaking") || inside(".more-button"),
      };
    });

    // then: nothing reaches past the window
    expect(seen.scrolled, "nothing reaches past the window").toBe(0);
    // and: the name, details, views, theme and language all stay in reach
    expect(seen.logo).toBe(true);
    expect(seen.name, "the name keeps room to be read").toBeGreaterThan(90);
    expect(seen.details).toBe(true);
    expect(seen.views, "every view can be reached").toBe(true);
    expect(seen.theming, "the theme can be chosen").toBe(true);
    expect(seen.speaking, "the language can be chosen").toBe(true);
    // and: the full name is kept for the reader
    await expect(page.getByRole("heading", { level: 1 })).toHaveAttribute(
      "title",
      title,
    );
  });
}

for (const width of [375, 700, 1440]) {
  test(`on a window ${width}px wide, a short name sits right beside its details button`, async ({
    page,
  }) => {
    // given: a window of the given width
    await page.setViewportSize({ width, height: 700 });
    // and: a project with a short name
    await aNewProject(page, "x");
    await page.request.patch(`${API}/projects/${projectOf(page)}`, {
      data: { name: "Kurz" },
    });
    await page.reload();
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Kurz");

    // when: the masthead is measured
    const seen = await page.evaluate(() => {
      const name = document.createRange();
      name.selectNodeContents(document.querySelector(".whose span")!);
      const views = document.querySelector(".views")?.getBoundingClientRect();
      const bar = document.querySelector(".masthead")!.getBoundingClientRect();

      return {
        gap:
          document
            .querySelector(".project-details-button svg")!
            .getBoundingClientRect().left - name.getBoundingClientRect().right,
        tabs: views !== undefined,
        viewsFrom: views && views.left - bar.left,
        viewsTo: views && bar.right - views.right,
      };
    });

    // then: the name sits right beside its details button
    expect(seen.gap).toBeLessThanOrEqual(16);
    // and: on a phone there are no tabs, the path switching the views
    expect(seen.tabs, "tabs are shown beside the name").toBe(width > 480);
    // and: on a narrow window the views run the full width
    if (width > 480 && width < 900) {
      expect(seen.viewsFrom, "the views' row runs the full width").toBe(0);
      expect(seen.viewsTo, "the views' row runs the full width").toBe(0);
    }
  });
}

test("on a phone the views are switched from the path alone, its step naming the view open", async ({
  page,
}) => {
  // given: a phone-sized window and a project open on its board
  await page.setViewportSize({ width: 375, height: 700 });
  await aNewProject(page, "Pocket");
  const button = viewsSwitch(page);

  // then: the path's step names the view open, and no tabs are shown
  await expect(button).toHaveText("Board");
  await expect(button).toHaveAttribute("aria-current", "page");
  await expect(views(page).getByRole("link")).toHaveCount(0);

  // when: the button is pressed
  await button.click();
  // then: every view is listed
  await expect(views(page).getByRole("link")).toHaveText([
    "Write",
    "Read",
    "Comments",
    "Board",
    "Outline",
    "Ideas",
  ]);
  await expect(button).toHaveAttribute("aria-expanded", "true");

  // when: escape is pressed
  await page.keyboard.press("Escape");
  // then: the list closes
  await expect(views(page).getByRole("link")).toHaveCount(0);

  // when: the outline is chosen from the list
  await openView(page, "Outline");
  // then: the outline opens, the button names it, and the list is closed
  await expect(page).toHaveURL(/\/outline$/);
  await expect(button).toHaveText("Outline");
  await expect(views(page).getByRole("link")).toHaveCount(0);
});

test("on a phone a long path folds to its last two steps, and the fold lists the rest", async ({
  page,
}) => {
  // given: a phone-sized window and a project's scenes not in the work, four steps deep
  await page.setViewportSize({ width: 360, height: 700 });
  const title = await aNewProject(page, "Folding");
  await page.goto(page.url().replace(/\/board$/, "/write/loose"));
  const path = page.getByRole("navigation", { name: "Path" });

  // then: the path shows the fold and its last two steps, on one line
  await expect(path.getByRole("button", { name: "The rest of the path" })).toBeVisible();
  await expect(viewsSwitch(page)).toHaveText("Write");
  await expect(path.getByText("Not in the work")).toBeVisible();
  await expect(path.getByRole("link", { name: "Start" })).toBeHidden();
  await expect(path.getByRole("link", { name: title })).toBeHidden();
  expect((await path.boundingBox())!.height).toBeLessThan(50);

  // when: the fold is pressed
  await path.getByRole("button", { name: "The rest of the path" }).click();
  const folded = path.getByRole("navigation", { name: "The rest of the path" });
  // then: it lists the steps folded away, in order
  await expect(folded.getByRole("link")).toHaveText(["Start", title]);

  // when: the project is chosen from it
  await folded.getByRole("link", { name: title }).click();
  // then: its writing opens, the path folded to the writing view and the section shown
  await expect(page).toHaveURL(/\/write$/);
  await expect(path.getByRole("button", { name: "The rest of the path" })).toBeVisible();
  await expect(viewsSwitch(page)).toHaveText("Write");
  await expect(path.getByTitle("Section shown")).toHaveText("The whole work");
  await expect(path.getByRole("link", { name: title })).toBeHidden();
});

test("on a wide window a long path shows every step and no fold", async ({ page }) => {
  // given: a project's scenes not in the work, four steps deep, in a wide window
  const title = await aNewProject(page, "Unfolded");
  await page.goto(page.url().replace(/\/board$/, "/write/loose"));
  const path = page.getByRole("navigation", { name: "Path" });

  // then: every step shows, and the fold does not
  await expect(path.getByRole("link", { name: "Start" })).toBeVisible();
  await expect(path.getByRole("link", { name: title })).toBeVisible();
  await expect(path.getByRole("button", { name: "The rest of the path" })).toBeHidden();
});

test("beside the tabs, the path's step of the view open switches to another view", async ({
  page,
}) => {
  // given: a project open on its board in a wide window
  await aNewProject(page, "Wide");

  // when: the path's step is pressed, and the ideas chosen
  await viewsSwitch(page).click();
  await page
    .getByRole("navigation", { name: "Path" })
    .getByRole("link", { name: "Ideas", exact: true })
    .click();

  // then: the ideas open, the step names them, and the list is closed
  await expect(page).toHaveURL(/\/ideas$/);
  await expect(viewsSwitch(page)).toHaveText("Ideas");
  await expect(
    page
      .getByRole("navigation", { name: "Path" })
      .getByRole("link", { name: "Board" }),
  ).toHaveCount(0);
});

test("the writing view comes first among a project's views", async ({
  page,
}) => {
  // given: a project open
  await aNewProject(page, "Order");

  // then: the writing view comes first among its views
  await expect(views(page).getByRole("link")).toHaveText([
    "Write",
    "Read",
    "Comments",
    "Board",
    "Outline",
    "Ideas",
  ]);
});

for (const view of ["write", "read", "board", "outline", "ideas", "members"]) {
  test(`a project that is not there says so in its ${view} view, with none of its views above`, async ({
    page,
  }) => {
    // when: a view of a project that was never started is opened
    await page.goto(`/projects/gone-project_031VkO0hnpeQZUiAB7nDma/${view}`);

    // then: it says the project is no more, and leads back to the projects
    await expect(
      page.getByRole("heading", { name: "That project no longer exists." }),
    ).toBeVisible();
    await expect(views(page)).toHaveCount(0);
    await expect(page.locator(".whose")).toHaveCount(0);
    // when: the way back is followed
    await page.getByRole("link", { name: "To your projects" }).click();
    // then: the workspace shows
    await expect(page).toHaveURL(/\/$/);
  });
}

test("an address naming no project at all says there is nothing there, with none of a project's views above", async ({
  page,
}) => {
  // when: a project's view is opened under an id that is no id
  await page.goto("/projects/test-project_short/read");

  // then: it says nothing is at this address, and leads back to the projects
  await expect(
    page.getByRole("heading", {
      name: "There is nothing woven at this address.",
    }),
  ).toBeVisible();
  await expect(views(page)).toHaveCount(0);
  await expect(
    page.getByRole("link", { name: "To your projects" }),
  ).toBeVisible();
});
