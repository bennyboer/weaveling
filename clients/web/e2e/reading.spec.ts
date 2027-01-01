import { test, expect, type Page } from "./support/test";

import { ADA, HER_PASSWORD, aServerWithAccounts, signIn } from "./support/accounts";
import { aWorkShaped, aWorkWithScenes } from "./support/work";
import { followedOn, routingLive } from "./support/live";
import {
  work,
  commentsColumn,
  commentsTab,
  madeForTheComment,
  next,
  onlyMade,
  openTheReadingView,
  readable,
  sectionsKnownToTheReadings,
  selecting,
  sharing,
  switcher,
  toTheLastStep,
  toldToTheReadings,
  whatToRead,
} from "./support/reading";
import {
  aNewProject,
  API,
  aSceneMade,
  scenesCatalogued,
  openView,
  views,
} from "./support/shell";
import {
  heading,
  menuItem,
  openTheWritingView,
  projectOf,
  projectsOutline,
  rail,
  scene,
  sceneActions,
  sectionActions,
  titled,
} from "./support/writing";

const contents = (page: Page) =>
  page.getByRole("complementary", { name: "Contents" });

const contentsTab = (page: Page) =>
  page.locator('.drawer-tab[aria-controls="reading-contents"]');

/// A chapter with two scenes, and a part under it with one, each scene with nothing written yet.
async function aWorkOfThreeScenes(page: Page) {
  const { outline, ids } = await aWorkShaped(page, [
    { title: "Morning" },
    { title: "The market", under: "Morning" },
  ]);
  const placed = { harbour: "", wall: "", stalls: "" };
  for (const [named, section, behind] of [
    ["harbour", "Morning", null],
    ["wall", "Morning", "harbour"],
    ["stalls", "The market", null],
  ] as const) {
    placed[named] = await aSceneMade(page);
    const attached = await page.request.post(
      `${API}/outlines/${outline}/attachments`,
      {
        data: {
          attachment: { kind: "scene", id: placed[named] },
          section: ids[section],
          after: behind ? { kind: "scene", id: placed[behind] } : null,
        },
      },
    );
    expect(attached.ok(), await attached.text()).toBe(true);
  }
  await scenesCatalogued(page, Object.values(placed));

  return placed;
}

/// A work of three scenes, written in the writing view: one with words in italics, one plain, and one in bold.
async function aWorkWritten(page: Page, named: string) {
  const title = await aNewProject(page, named);
  const placed = await aWorkOfThreeScenes(page);
  await openTheWritingView(page);

  await scene(page, placed.harbour).click();
  await page.keyboard.type("The boats came in ");
  await page.keyboard.press("ControlOrMeta+I");
  await page.keyboard.type("one by one");
  await page.keyboard.press("ControlOrMeta+I");
  await page.keyboard.type(", their lamps swinging.");
  await scene(page, placed.wall).click();
  await page.keyboard.type("Hedy counted them from the wall.");
  await scene(page, placed.stalls).click();
  await page.keyboard.press("ControlOrMeta+B");
  await page.keyboard.type("Everybody bought the fish.");
  await toldToTheReadings(page, [
    "one by one",
    "Hedy counted them from the wall.",
    "Everybody bought the fish.",
  ]);

  return { title, placed };
}

test("the reading view shows the work as it was written, with its sections and scenes", async ({
  page,
}) => {
  // given: a work written in the writing view
  const { title } = await aWorkWritten(page, "Reading");

  // when: its reading view is opened
  await openTheReadingView(page);

  // then: the work is shown under its project's name
  await expect(
    work(page).getByRole("heading", { level: 1, name: title }),
  ).toBeVisible();
  // and: its sections are headings at their depth
  await expect(
    work(page).getByRole("heading", { level: 2, name: "Morning" }),
  ).toBeVisible();
  await expect(
    work(page).getByRole("heading", { level: 3, name: "The market" }),
  ).toBeVisible();
  // and: its scenes are shown with their marks
  await expect(work(page)).toContainText(
    "The boats came in one by one, their lamps swinging.",
  );
  await expect(work(page).locator("em")).toHaveText("one by one");
  await expect(work(page).locator("strong")).toHaveText(
    "Everybody bought the fish.",
  );
  // and: a break stands between the two scenes of the chapter, and nowhere else
  await expect(work(page).getByRole("separator")).toHaveCount(1);
  // and: the Read tab is the one shown
  await expect(
    views(page).getByRole("link", { name: "Read", exact: true }),
  ).toHaveClass(/here/);
});

test("the contents name only the sections, and lead to them", async ({
  page,
}) => {
  // given: a written work's reading view in a short window
  await page.setViewportSize({ width: 1200, height: 500 });
  await aWorkWritten(page, "ReadingContents");
  await openTheReadingView(page);

  // expect: the contents list the sections and no scene
  await expect(contents(page).locator(".rail-entry")).toHaveText([
    "Morning",
    "The market",
  ]);

  // when: a section is chosen in the contents
  await contents(page).getByRole("button", { name: "The market" }).click();

  // then: its heading is brought into view
  await expect(
    work(page).getByRole("heading", { name: "The market" }),
  ).toBeInViewport();
});

test("the contents are open at first, and stay as they were left apart from the writing view's", async ({
  page,
}) => {
  // given: a project's reading view opened for the first time
  await aNewProject(page, "ReadingDrawer");
  await aWorkShaped(page, [{ title: "Morning" }]);
  await readable(page);
  await openTheReadingView(page);

  // expect: its contents are open
  await expect(contents(page)).toBeVisible();

  // when: they are closed and the view is opened again
  await contentsTab(page).click();
  await expect(contents(page)).toBeHidden();
  await page.reload();
  await expect(work(page)).toBeVisible();

  // then: they are still closed
  await expect(contents(page)).toBeHidden();
  await expect(contentsTab(page)).toHaveAttribute("aria-expanded", "false");

  // when: the writing view's contents are opened, and the reading view is opened again
  await openTheWritingView(page);
  await page.locator('.drawer-tab[aria-controls="work-rail"]').click();
  await openTheReadingView(page);

  // then: the reading view's contents are still closed
  await expect(contents(page)).toBeHidden();
});

test("a project whose outline was never opened reads as its name alone", async ({
  page,
}) => {
  // given: a new project, its work never shaped
  const title = await aNewProject(page, "ReadingEmpty");
  await readable(page);

  // when: its reading view is opened
  await openTheReadingView(page);

  // then: the work shows its name and nothing else
  await expect(
    work(page).getByRole("heading", { level: 1, name: title }),
  ).toBeVisible();
  await expect(work(page).getByRole("heading", { level: 2 })).toHaveCount(0);
});

const saying = (words: string) => [
  {
    kind: "paragraph",
    runs: [
      {
        kind: "text",
        text: words,
        marks: { emphasis: false, strong: false, code: false, link: null },
      },
    ],
  },
];

test("a scene's text told while reading is swapped in, and the rest of the work stays as it is", async ({
  page,
}) => {
  // given: a written work's reading view, its other scenes marked as drawn
  const live = await routingLive(page);
  const { placed } = await aWorkWritten(page, "ReadingLiveText");
  await openTheReadingView(page);
  const drawn = (scene: string) =>
    work(page).locator(`[data-scene="${scene}"]`);
  for (const scene of [placed.harbour, placed.stalls]) {
    await drawn(scene).evaluate((held) =>
      held.setAttribute("data-drawn", "once"),
    );
  }

  // when: another author's change to one scene is told
  live.tell("readings", {
    version: 1,
    event: {
      kind: "text",
      scene: placed.wall,
      blocks: saying("Hedy counted them twice."),
    },
  });

  // then: that scene reads as told
  await expect(drawn(placed.wall)).toHaveText("Hedy counted them twice.");
  // and: the other scenes were not drawn again
  for (const scene of [placed.harbour, placed.stalls]) {
    await expect(drawn(scene)).toHaveAttribute("data-drawn", "once");
  }
});

test("the work's sections and title told while reading are shown as told", async ({
  page,
}) => {
  // given: a written work's reading view
  const live = await routingLive(page);
  const { placed } = await aWorkWritten(page, "ReadingLiveOutline");
  await openTheReadingView(page);

  // when: its sections are told rearranged, the market first and the morning under it, and its title anew
  live.tell("readings", {
    version: 1,
    event: {
      kind: "outline",
      sections: [
        {
          section: "section_market",
          depth: 0,
          title: "The market",
          scenes: [placed.stalls],
        },
        {
          section: "section_morning",
          depth: 1,
          title: "Morning",
          scenes: [placed.wall, placed.harbour],
        },
      ],
    },
  });
  live.tell("readings", {
    version: 2,
    event: { kind: "title", title: "The Loom, Again" },
  });

  // then: the work is laid out as told, under its new title
  await expect(work(page).getByRole("heading", { level: 1 })).toHaveText(
    "The Loom, Again",
  );
  await expect(work(page).getByRole("heading", { level: 2 })).toHaveText([
    "The market",
  ]);
  await expect(work(page).getByRole("heading", { level: 3 })).toHaveText([
    "Morning",
  ]);
  await expect(work(page).locator("[data-scene]")).toHaveText([
    "Everybody bought the fish.",
    "Hedy counted them from the wall.",
    "The boats came in one by one, their lamps swinging.",
  ]);
  // and: the contents follow
  await expect(contents(page).locator(".rail-entry")).toHaveText([
    "The market",
    "Morning",
  ]);
});

test("a scene placed in the work since it was read has the work read again", async ({
  page,
}) => {
  // given: a written work's reading view
  const live = await routingLive(page);
  const { placed } = await aWorkWritten(page, "ReadingLivePlaced");
  await openTheReadingView(page);

  // when: its sections are told holding a scene it was never told the text of
  const readAgain = page.waitForRequest((asked) =>
    asked.url().includes("/api/readings/live?"),
  );
  live.tell("readings", {
    version: 1,
    event: {
      kind: "outline",
      sections: [
        {
          section: "section_morning",
          depth: 0,
          title: "Morning",
          scenes: [placed.harbour, "scene_placed_since"],
        },
      ],
    },
  });

  // then: the work is read again
  await readAgain;
});

test("a reader sees the work as its author writes it, the words and the sections", async ({
  page,
}) => {
  // given: a written work, its reading view open in another tab
  const { placed } = await aWorkWritten(page, "ReadingFollowed");
  const reader = await page.context().newPage();
  await reader.goto(page.url().replace(/\/write$/, "/read"));
  await expect(
    work(reader).getByText("Hedy counted them from the wall."),
  ).toBeVisible();

  let readAgain = 0;
  reader.on("request", (asked) => {
    if (asked.url().includes("/api/readings/live?")) {
      readAgain += 1;
    }
  });

  // when: the author writes on in a scene
  await scene(page, placed.wall).click();
  await page.keyboard.press("End");
  await page.keyboard.type(" Twice.");

  // then: the reader sees the words as they settle, without reading again
  await expect(
    work(reader).locator(`[data-scene="${placed.wall}"]`),
  ).toHaveText("Hedy counted them from the wall. Twice.", { timeout: 15_000 });

  expect(
    readAgain,
    "a changed text is told whole, so the work is not read again",
  ).toBe(0);

  // when: the author adds a chapter
  const outline = (await projectsOutline(page)).id;
  const added = await page.request.post(`${API}/outlines/${outline}/sections`, {
    data: { title: "Evening", under: null, after: null },
  });
  expect(added.status()).toBe(201);

  // then: the reader sees it
  await expect(
    work(reader).getByRole("heading", { level: 2, name: "Evening" }),
  ).toBeVisible({ timeout: 15_000 });
});

const DAY = 86_400_000;

const daysFromNow = (days: number) =>
  new Date(Date.now() + days * DAY).toISOString();

/// Submits one's drafts on a copy together, as the client does: by the ids of the drafts it shows.
/// The drafts each page made through the API, so they are submitted once the drafts' list shows every one:
/// the list is kept by a listener, and catches up a moment after a draft is made.
const draftsMade = new WeakMap<Page, string[]>();

/// Waits until every draft made is listed, as the list hears of each a moment after it is begun; tells those listed.
async function draftsListed(page: Page, copy: string) {
  const made = draftsMade.get(page) ?? [];
  let shown: { id: string }[] = [];
  await expect
    .poll(
      async () => {
        const drafts = await page.request.get(
          `${API}/comments/drafts?subjects=reading_copy:${copy}`,
        );
        expect(drafts.ok(), await drafts.text()).toBe(true);
        shown = await drafts.json();

        return made.filter((id) => !shown.some((draft) => draft.id === id));
      },
      { message: "every draft made is listed" },
    )
    .toEqual([]);

  return shown;
}

async function draftsSubmitted(page: Page, copy: string) {
  const shown = await draftsListed(page, copy);
  draftsMade.set(page, []);
  const submitted = await page.request.post(`${API}/comments/submitted`, {
    data: { drafts: shown.map((draft) => draft.id) },
  });
  if (submitted.ok()) {
    await expect
      .poll(
        async () => {
          const given = await page.request.get(
            `${API}/comments/on?subjects=reading_copy:${copy}`,
          );
          const listed: { id: string }[] = given.ok() ? await given.json() : [];

          return shown.filter((draft) => !listed.some((piece) => piece.id === draft.id));
        },
        { message: "every draft submitted is listed as given" },
      )
      .toEqual([]);
  }

  return submitted;
}

/// Makes a reading copy of the project, once the readings know as much of the work as it holds.
async function aCopyMade(
  page: Page,
  copy: {
    name: string;
    shared: object;
    open_until: string | null;
    deleted_on: string | null;
  },
) {
  await expect(async () => {
    const made = await page.request.post(`${API}/readings/copies`, {
      data: { project: projectOf(page), ...copy },
    });
    expect(made.status(), await made.text()).toBe(201);
  }, "the readings learn of the outline from its messages").toPass();
}

/// Waits until the project's copies are listed under these names, newest first.
/// The list is kept from the copies' messages, so it lags a moment behind a change.
async function copiesListed(page: Page, names: string[]) {
  await expect
    .poll(
      async () => {
        const listed = await page.request.get(
          `${API}/readings/copies?project=${projectOf(page)}`,
        );

        return listed.ok()
          ? (await listed.json()).map((copy: { name: string }) => copy.name)
          : [];
      },
      { message: "the readings list a copy once they hear it was made" },
    )
    .toEqual(names);
}

/// A project's reading view, the work shaped but nothing written, with two copies:
/// an older one of its section, closed and kept for good, and a newer one of the whole work, open.
async function aReadingView(page: Page, named: string) {
  const title = await aNewProject(page, named);
  const { ids } = await aWorkShaped(page, [{ title: "Morning" }]);
  await readable(page);
  await aCopyMade(page, {
    name: "First draft, part one",
    shared: { kind: "sections", first: ids["Morning"], last: ids["Morning"] },
    open_until: daysFromNow(-10),
    deleted_on: null,
  });
  await aCopyMade(page, {
    name: "Draft for Lena",
    shared: { kind: "work" },
    open_until: daysFromNow(28),
    deleted_on: daysFromNow(88),
  });
  await copiesListed(page, ["Draft for Lena", "First draft, part one"]);
  await openTheReadingView(page);

  return title;
}

type Link = {
  id: string;
  for: "anyone" | "address" | "known_guest" | "account";
  name?: string;
  known?: boolean;
  purpose?: string;
  token?: string;
  joined: number;
  at_most?: number;
  asks_password: boolean;
  issued_at: string;
  withdrawn_at?: string;
  email?: string;
};

/// Answers the guests' links in the test, as the suite's server has no accounts and so no guests;
/// a link is made as asked, the newest first, and withdrawn ones listed last without their token.
/// Links may be made for addresses only where `mails`.
async function linksAnswered(
  page: Page,
  links: Link[],
  { mails = true, copyHeardOf = true } = {},
) {
  const made: object[] = [];
  await page.route(
    (url) => url.pathname === "/api/guests/status",
    (route) => route.fulfill({ json: { mails } }),
  );
  await page.route(
    (url) => url.pathname === "/api/guests/invitations",
    async (route) => {
      if (route.request().method() === "POST") {
        const asked = route.request().postDataJSON();
        made.push(asked);
        const issuing = (purpose?: string, at_most?: number, email?: string): Link => ({
          id: `link_${links.length + 1}`,
          for: email ? "address" : "anyone",
          purpose,
          token: `token-${links.length + 1}`,
          joined: 0,
          at_most,
          asks_password: Boolean(asked.password),
          issued_at: new Date().toISOString(),
          email,
        });
        if (asked.for === "people" && !copyHeardOf) {
          return route.fulfill({ status: 202, json: [] });
        }
        if (asked.for === "people") {
          const issued = (asked.emails as string[]).map((email) => {
            const link = issuing(undefined, undefined, email);
            links.unshift(link);
            return { invitation: link };
          });
          return route.fulfill({ status: 201, json: issued });
        }
        const link = issuing(asked.purpose, asked.at_most);
        links.unshift(link);
        return route.fulfill({ status: 201, json: [{ invitation: link }] });
      }
      const working = links.filter((link) => !link.withdrawn_at);
      const withdrawn = links.filter((link) => link.withdrawn_at);
      return route.fulfill({ json: [...working, ...withdrawn] });
    },
  );
  await page.route(
    (url) => /^\/api\/guests\/invitations\/[^/]+\/mail$/.test(url.pathname),
    (route) => {
      const id = new URL(route.request().url()).pathname.split("/")[4];
      made.push({ mailed_again: id });
      return route.fulfill({ status: 204 });
    },
  );
  await page.route(
    (url) => /^\/api\/guests\/invitations\/[^/]+\/withdrawn$/.test(url.pathname),
    (route) => {
      const id = new URL(route.request().url()).pathname.split("/")[4];
      const link = links.find((known) => known.id === id)!;
      link.withdrawn_at = new Date().toISOString();
      delete link.token;
      return route.fulfill({ status: 204 });
    },
  );

  return made;
}

const aLink = (n: number, at_most?: number): Link => ({
  id: `link_${n}`,
  for: "anyone",
  purpose: `Reader ${n}`,
  token: `token-${n}`,
  joined: at_most ?? 2,
  at_most,
  asks_password: false,
  issued_at: new Date(Date.now() - n * DAY).toISOString(),
});

/// A signed-in member's reading view, a copy of the work chosen, with the role given in the project.
async function aCopyReadAs(page: Page, named: string, role: string) {
  const server = await aServerWithAccounts(page);
  await page.goto("/");
  await signIn(page, ADA.email, HER_PASSWORD);
  await aReadingView(page, named);
  server.memberships = [{ project: projectOf(page), role }];
  await page.reload();
  await switcher(page).click();
  await whatToRead(page).getByRole("link", { name: /Draft for Lena/ }).click();
  await expect(switcher(page)).toContainText("Draft for Lena");
}

const linksDialog = (page: Page) =>
  page.getByRole("dialog", { name: "Links to “Draft for Lena”" });

test("an owner makes a link to a copy, for some and with a password, copies it, and withdraws one once asked", async ({
  page,
}) => {
  // given: an owner reading a copy that has five links, one of them withdrawn
  const links = [1, 2, 3, 4].map((n) => aLink(n, n === 1 ? 1 : undefined));
  links.push({ ...aLink(5), token: undefined, withdrawn_at: new Date().toISOString() });
  const made = await linksAnswered(page, links);
  await aCopyReadAs(page, "ReadingLinks", "owner");

  // when: the copy's links are opened
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // then: the four newest that work are listed, the rest folded away
  const listed = linksDialog(page).locator(".link");
  await expect(listed.locator("b")).toHaveText(["Reader 1", "Reader 2", "Reader 3", "Reader 4"]);
  await expect(listed.first()).toContainText("1 of 1 joined");
  await expect(listed.nth(1)).toContainText("2 joined");
  // when: all are shown
  await linksDialog(page)
    .getByRole("button", { name: "Show all 5 links, 1 of them withdrawn" })
    .click();
  // then: the withdrawn one is last, with nothing to copy
  await expect(listed).toHaveCount(5);
  await expect(listed.last()).toContainText("withdrawn");
  await expect(listed.last().getByRole("button")).toHaveCount(0);

  // when: a new link is made for at most three, asking a password
  await linksDialog(page).getByRole("button", { name: "New link" }).click();
  const making = page.getByRole("dialog", { name: "A new link" });
  await making.getByLabel("What it is for").fill("Beta readers");
  await making.getByRole("button", { name: "At most" }).click();
  await making.getByLabel("At most this many").fill("3");
  await making.getByLabel("Ask for a password").check();
  await making.getByLabel("The password").fill("weft");
  await making.getByRole("button", { name: "Make the link" }).click();

  // then: it is asked for as given, and listed first
  expect(made).toEqual([
    {
      subject: expect.stringMatching(/^reading_copy:/),
      for: "anyone",
      purpose: "Beta readers",
      at_most: 3,
      password: "weft",
    },
  ]);
  await expect(listed.first()).toContainText("Beta readers");
  await expect(listed.first()).toContainText("0 of 3 joined");
  await expect(listed.first()).toContainText("asks a password");

  // when: its link is copied
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await listed.first().getByRole("button", { name: "Copy link" }).click();
  // then: the clipboard holds the address it leads to
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe(new URL("/shared#token-6", page.url()).toString());

  // when: another is withdrawn, once asked
  const second = listed.filter({ hasText: "Reader 2" });
  await second.getByRole("button", { name: "Withdraw" }).click();
  await expect(second).toContainText("Nobody joins through it any more");
  await second.getByRole("button", { name: "Withdraw for good" }).click();

  // then: it is withdrawn, with nothing left to copy
  await expect(second).toContainText("withdrawn");
  await expect(second.getByRole("button")).toHaveCount(0);
});

test("an owner invites guests by email, each to a link of their own, and is told they are on their way", async ({
  page,
}) => {
  // given: an owner reading a copy with one link
  const made = await linksAnswered(page, [aLink(1)]);
  await aCopyReadAs(page, "ReadingInvites", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // when: guests are to be invited by email, and two addresses are typed, one of them none
  await linksDialog(page).getByRole("button", { name: "Invite by email" }).click();
  const inviting = page.getByRole("dialog", { name: "Invite by email" });
  const addresses = inviting.getByLabel("Email addresses or known guests");
  await addresses.pressSequentially("lena@example.org, jonas@example ");

  // then: each is shown on its own, the broken one told, and nothing may be sent
  await expect(inviting.locator(".address")).toHaveText(["lena@example.org×", "jonas@example×"]);
  await expect(inviting).toContainText("“jonas@example” is not an email address.");
  const sending = inviting.getByRole("button", { name: /Send .*invitation/ });
  await expect(sending).toBeDisabled();

  // when: the broken one is removed, a third is typed, and a password is asked
  await inviting.getByRole("button", { name: "Remove jonas@example" }).click();
  await addresses.pressSequentially("priya@example.org");
  await inviting.getByLabel("Ask for a password").check();

  // then: the owner is told to pass the password on themselves
  await expect(inviting.getByRole("note")).toContainText("Tell them the password yourself");

  // when: the password is given and the invitations are sent
  await inviting.getByLabel("The password").fill("weft");
  await inviting.getByRole("button", { name: "Send 2 invitations" }).click();

  // then: they are asked for as given
  expect(made).toEqual([
    {
      subject: expect.stringMatching(/^reading_copy:/),
      for: "people",
      emails: ["lena@example.org", "priya@example.org"],
      language: "en",
      password: "weft",
    },
  ]);
  // and: each address has its own link on top, for one person
  const listed = linksDialog(page).locator(".link");
  await expect(listed.locator("b")).toHaveText([
    "lena@example.org",
    "priya@example.org",
    "Reader 1",
  ]);
  await expect(listed.first()).toContainText("for one person");
  await expect(listed.first()).not.toContainText("mailed");
  // and: the owner is told they are on their way
  await expect(linksDialog(page).getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "2 invitations are on their way.",
  );
});

test("invitations by email go out in the language picked, starting as the one the owner uses", async ({
  page,
}) => {
  // given: an owner reading a copy, inviting by email
  const made = await linksAnswered(page, [aLink(1)]);
  await aCopyReadAs(page, "ReadingInvitesInGerman", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();
  await linksDialog(page).getByRole("button", { name: "Invite by email" }).click();
  const inviting = page.getByRole("dialog", { name: "Invite by email" });

  // then: the language of the invitation starts as the one the owner uses Weaveling in
  const language = inviting.getByLabel("Language of the invitation");
  await expect(language).toHaveValue("en");

  // when: German is picked and lena is invited
  await language.selectOption("de");
  await inviting.getByLabel("Email addresses or known guests").pressSequentially("lena@example.org");
  await inviting.getByRole("button", { name: "Send the invitation" }).click();

  // then: the invitation is asked for in German
  await expect
    .poll(() => made)
    .toEqual([
      {
        subject: expect.stringMatching(/^reading_copy:/),
        for: "people",
        emails: ["lena@example.org"],
        language: "de",
      },
    ]);
});

test("known guests are suggested by name while inviting by email, and picked beside the addresses typed", async ({
  page,
}) => {
  // given: an owner reading a copy, priya and priyanka known, and pia in the copy already
  const made = await linksAnswered(page, [aLink(1)]);
  await knownGuestsAnswered(page, [
    {
      id: "known_priya",
      name: "Priya",
      with_account: true,
      copies: ["Chapters 1–3"],
      last_contacted_at: "2026-11-20T10:00:00Z",
    },
    {
      id: "known_priyanka",
      name: "Priyanka",
      with_account: false,
      copies: ["Chapters 1–3"],
      last_contacted_at: "2026-11-28T10:00:00Z",
      invited_address: "priyanka@example.org",
    },
    {
      id: "known_pia",
      name: "Pia",
      with_account: false,
      copies: ["Draft for Lena"],
      last_contacted_at: "2026-12-14T10:00:00Z",
      in_subject: "joined",
    },
  ]);
  await whoJoinedAnswered(page, []);
  await aCopyReadAs(page, "ReadingSuggestsKnown", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();
  await linksDialog(page).getByRole("button", { name: "Invite by email" }).click();
  const inviting = page.getByRole("dialog", { name: "Invite by email" });
  const field = inviting.getByLabel("Email addresses or known guests");
  const suggested = inviting.getByRole("group", { name: "Known guests" });

  // when: the start of a name is typed
  await field.pressSequentially("p");

  // then: those known by it are suggested, with how they are reached, but not pia, who is in the copy
  await expect(suggested.locator(".suggestion .name")).toHaveText(["Priya", "Priyanka"]);
  await expect(suggested.locator(".suggestion").first()).toContainText("has an account");

  // when: an address of someone known is typed instead
  await field.fill("");
  await field.pressSequentially("priyanka@example.org");
  // then: nobody is suggested, as only names are matched
  await expect(suggested).toHaveCount(0);

  // when: priya is picked by her name, and lena's address typed beside her
  await field.fill("");
  await field.pressSequentially("pri");
  await suggested.getByRole("button", { name: /^Priya / }).click();
  await field.pressSequentially("lena@example.org");

  // then: priya is held by her name, and told she is invited in her own language
  await expect(inviting.locator(".known-pick")).toHaveText(/Priya/);
  await expect(inviting).toContainText("Known guests are told in the language they joined with.");

  // when: both are invited
  await inviting.getByRole("button", { name: "Send 2 invitations" }).click();

  // then: lena is asked for by her address, priya by her id alone
  await expect
    .poll(() => made)
    .toEqual([
      {
        subject: expect.stringMatching(/^reading_copy:/),
        for: "people",
        emails: ["lena@example.org"],
        language: "en",
        known: ["known_priya"],
      },
    ]);
});

const forAddress = (n: number, email: string, joined = 0): Link => ({
  ...aLink(n),
  for: "address",
  purpose: undefined,
  at_most: undefined,
  joined,
  email,
});

test("links to known guests show whom they are for, an account's told by a notice and not to be copied", async ({
  page,
}) => {
  // given: links for priyanka's address, known, for prim at an address of her own, and for priya's account
  await linksAnswered(page, [
    { ...forAddress(1, "priyanka@example.org"), known: true },
    { ...aLink(2), for: "known_guest", purpose: undefined, at_most: undefined, joined: 0, name: "Prim" },
    { ...aLink(3), for: "account", purpose: undefined, at_most: undefined, joined: 0, name: "Priya" },
  ]);
  await whoJoinedAnswered(page, []);
  await knownGuestsAnswered(page, []);
  await aCopyReadAs(page, "ReadingKnownLinks", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();
  const listed = linksDialog(page).locator(".link");
  const named = (name: string) =>
    listed.filter({ has: page.locator(".what > b").getByText(name, { exact: true }) });

  // then: priyanka's is shown by the address invited, as a known guest's, and may be copied
  await expect(named("priyanka@example.org")).toContainText("known guest");
  await expect(named("priyanka@example.org").getByRole("button", { name: "Copy link" })).toBeVisible();
  // and: prim's by her name alone, as a known guest's, mailed again to her own address if asked
  await expect(named("Prim")).toContainText("known guest");
  await expect(named("Prim")).not.toContainText("@");
  await expect(named("Prim").getByRole("button", { name: "Mail again" })).toBeVisible();
  // and: priya's by her name, told by a notice, withdrawn but never copied nor mailed again
  const priya = named("Priya");
  await expect(priya).toContainText("told by a notice");
  await expect(priya.getByRole("button", { name: "Copy link" })).toHaveCount(0);
  await expect(priya.getByRole("button", { name: "Mail again" })).toHaveCount(0);
  await expect(priya.getByRole("button", { name: "Withdraw" })).toBeVisible();
});

test("an owner mails a link again to its address while nobody joined through it", async ({
  page,
}) => {
  // given: a link for lena nobody joined through yet, one for tomas who joined, and one passed on by hand
  const made = await linksAnswered(page, [
    forAddress(1, "lena@example.org"),
    forAddress(2, "tomas@example.net", 1),
    aLink(3),
  ]);
  await aCopyReadAs(page, "ReadingMailAgain", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // then: only lena's link may be mailed again
  const listed = linksDialog(page).locator(".link");
  const lena = listed.filter({ hasText: "lena@example.org" });
  await expect(lena).toContainText("for one person");
  await expect(listed.getByRole("button", { name: "Mail again" })).toHaveCount(1);

  // when: mailing it again is chosen
  await lena.getByRole("button", { name: "Mail again" }).click();

  // then: the owner is asked first, and nothing is mailed yet
  await expect(lena).toContainText("Mail the invitation to lena@example.org again?");
  expect(made).toEqual([]);

  // when: the owner keeps it as it is, then chooses again and agrees
  await lena.getByRole("button", { name: "Cancel" }).click();
  await expect(lena.getByRole("button", { name: "Mail again" })).toBeVisible();
  await lena.getByRole("button", { name: "Mail again" }).click();
  await lena.getByRole("button", { name: "Mail it again" }).click();

  // then: it is asked for that link
  await expect.poll(() => made).toEqual([{ mailed_again: "link_1" }]);
});

test("on a phone a link offers its copying and keeps the rest in a menu", async ({ page }) => {
  // given: an owner on a phone, reading a copy with a link for lena nobody joined through yet
  await page.setViewportSize({ width: 390, height: 844 });
  await linksAnswered(page, [forAddress(1, "lena@example.org")]);
  await aCopyReadAs(page, "ReadingPhoneLinks", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // then: the link shows its copying, and the rest is behind its menu
  const lena = linksDialog(page).locator(".link").first();
  await expect(lena.getByRole("button", { name: "Copy link" })).toBeVisible();
  await expect(lena.getByRole("button", { name: "Withdraw" })).toBeHidden();

  // when: its menu is opened
  await lena.getByRole("button", { name: "More for lena@example.org" }).click();

  // then: it offers mailing again and withdrawing
  const menu = lena.locator(".menu");
  await expect(menu.getByRole("button")).toHaveText(["Mail again", "Withdraw"]);

  // when: withdrawing is chosen
  await menu.getByRole("button", { name: "Withdraw" }).click();

  // then: it is asked first, and the menu is closed
  await expect(lena).toContainText("Nobody joins through it any more");
  await expect(lena.locator(".menu")).toHaveCount(0);
});

test("guests are not offered to be invited by email where the instance mails nobody", async ({
  page,
}) => {
  // given: an owner reading a copy, on an instance that mails nobody
  await linksAnswered(page, [aLink(1)], { mails: false });
  await aCopyReadAs(page, "ReadingNoMail", "owner");

  // when: the copy's links are opened
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // then: a link may be made, but nobody is invited by email
  await expect(linksDialog(page).getByRole("button", { name: "New link" })).toBeVisible();
  await expect(linksDialog(page).getByRole("button", { name: "Invite by email" })).toHaveCount(0);
});

type Joined = {
  guest: string;
  name?: string;
  with_account: boolean;
  left_email: boolean;
  through: { purpose: string } | { address: string };
  joined_at: string;
  shut_out_at?: string;
};

/// Answers who joined a copy, as the guests would; shutting out, letting back in and sending a new link
/// are kept and told, the new link's mail going out but to those named in `unmailed`.
async function whoJoinedAnswered(page: Page, joined: Joined[], { unmailed = [] as string[] } = {}) {
  const asked: string[] = [];
  await page.route(
    (url) => /^\/api\/guests\/[^/]+\/link$/.test(url.pathname),
    (route) => {
      const guest = new URL(route.request().url()).pathname.split("/")[3];
      asked.push(`sent again ${guest}`);
      return route.fulfill({ json: { mailed: !unmailed.includes(guest) } });
    },
  );
  await page.route(
    (url) => url.pathname === "/api/guests",
    (route) => route.fulfill({ json: joined }),
  );
  await page.route(
    (url) => /^\/api\/guests\/[^/]+\/shut-out$/.test(url.pathname),
    (route) => {
      const guest = new URL(route.request().url()).pathname.split("/")[3];
      const shut = route.request().method() === "PUT";
      asked.push(`${shut ? "shut out" : "let back in"} ${guest}`);
      const someone = joined.find((known) => known.guest === guest)!;
      if (shut) someone.shut_out_at = new Date().toISOString();
      else delete someone.shut_out_at;
      return route.fulfill({ status: 204 });
    },
  );

  return asked;
}

type Known = {
  id: string;
  name?: string;
  with_account: boolean;
  copies: string[];
  last_contacted_at: string;
  invited_address?: string;
  in_subject?: "invited" | "joined";
};

/// Answers the known guests of a copy's project, as the guests would.
/// Forgetting one is kept and told, as `known_lena` or, forgotten entirely, as `known_lena entirely`.
async function knownGuestsAnswered(page: Page, known: Known[]) {
  const removed: string[] = [];
  await page.route(
    (url) => url.pathname === "/api/guests/known",
    (route) =>
      route.fulfill({
        json: known.filter((someone) => !removed.some((gone) => gone.startsWith(someone.id))),
      }),
  );
  await page.route(
    (url) => url.pathname.startsWith("/api/guests/known/"),
    (route) => {
      const [, , , , id, entirely] = new URL(route.request().url()).pathname.split("/");
      removed.push(entirely ? `${id} ${entirely}` : id);
      return route.fulfill({ status: 204 });
    },
  );

  return removed;
}

test("an owner sees the known guests, and removes one once asked", async ({ page }) => {
  // given: an owner reading a copy, priya invited by her address, marta with her account, and lena
  await linksAnswered(page, [aLink(1)]);
  const removed = await knownGuestsAnswered(page, [
    {
      id: "known_priya",
      name: "Priya",
      with_account: false,
      copies: ["Chapters 1–3", "Chapters 4–6"],
      last_contacted_at: "2026-11-20T10:00:00Z",
      invited_address: "priya@example.org",
    },
    {
      id: "known_marta",
      name: "Marta Weiss",
      with_account: true,
      copies: ["Chapters 1–3"],
      last_contacted_at: "2026-11-21T10:00:00Z",
    },
    {
      id: "known_lena",
      name: "Lena",
      with_account: false,
      copies: ["Chapters 1–3"],
      last_contacted_at: "2026-11-22T10:00:00Z",
    },
  ]);
  await whoJoinedAnswered(page, []);
  await aCopyReadAs(page, "ReadingKnownGuests", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // when: the known guests are shown
  await linksDialog(page).getByRole("tab", { name: "Known guests · 3" }).click();

  // then: each is listed by name, with the copies they read and when they were last contacted
  const known = linksDialog(page).locator(".known .link");
  await expect(known.locator(".what > b")).toHaveText(["Priya", "Marta Weiss", "Lena"]);
  await expect(known.nth(0)).toContainText("read Chapters 1–3");
  await expect(known.nth(0)).toContainText("read Chapters 4–6");
  await expect(known.nth(0)).toContainText("last contacted");
  // and: the address only where the owners invited it, and an account as such
  await expect(known.nth(0)).toContainText("priya@example.org");
  await expect(known.nth(1)).toContainText("has an account");
  await expect(known.nth(2)).not.toContainText("@");

  // when: lena is to be removed, and the owner thinks again
  const lena = known.filter({ has: page.getByText("Lena", { exact: true }) });
  await lena.getByRole("button", { name: "Remove" }).click();
  const removing = page.getByRole("dialog", { name: "Remove Lena?" });
  await expect(removing).toContainText("They keep reading where they joined");
  await expect(removing).toContainText("As if they asked to be forgotten");
  await removing.getByRole("button", { name: "Keep them" }).click();
  // then: the list is back, and nothing was asked of the guests
  await expect(known.locator(".what > b")).toHaveText(["Priya", "Marta Weiss", "Lena"]);
  expect(removed).toEqual([]);

  // when: she is removed after all, only from this list
  await lena.getByRole("button", { name: "Remove" }).click();
  await removing.getByRole("button", { name: "Only from this list" }).click();

  // then: she is gone from the list
  await expect(known.locator(".what > b")).toHaveText(["Priya", "Marta Weiss"]);
  expect(removed).toEqual(["known_lena"]);

  // when: marta is removed entirely
  const marta = known.filter({ hasText: "Marta Weiss" });
  await marta.getByRole("button", { name: "Remove" }).click();
  await page
    .getByRole("dialog", { name: "Remove Marta Weiss?" })
    .getByRole("button", { name: "Entirely" })
    .click();

  // then: she is gone too, forgotten entirely
  await expect(known.locator(".what > b")).toHaveText(["Priya"]);
  expect(removed).toEqual(["known_lena", "known_marta entirely"]);
});

test("an owner invites a known guest to the copy from their row, and sees who is invited or in it already", async ({
  page,
}) => {
  // given: an owner reading a copy, priya known from another copy, lena invited to this one, and jonas in it
  const made = await linksAnswered(page, [aLink(1)]);
  await knownGuestsAnswered(page, [
    {
      id: "known_priya",
      name: "Priya",
      with_account: true,
      copies: ["Chapters 1–3"],
      last_contacted_at: "2026-11-20T10:00:00Z",
    },
    {
      id: "known_lena",
      name: "Lena",
      with_account: false,
      copies: ["Chapters 1–3"],
      last_contacted_at: "2026-11-22T10:00:00Z",
      in_subject: "invited",
    },
    {
      id: "known_jonas",
      name: "Jonas",
      with_account: false,
      copies: ["Chapters 1–3", "Draft for Lena"],
      last_contacted_at: "2026-12-14T10:00:00Z",
      in_subject: "joined",
    },
  ]);
  await whoJoinedAnswered(page, []);
  await aCopyReadAs(page, "ReadingKnownInvite", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // when: the known guests are shown
  await linksDialog(page).getByRole("tab", { name: "Known guests · 3" }).click();
  const known = linksDialog(page).locator(".known .link");

  // then: priya may be invited to this copy, lena is invited already, and jonas is in it
  const named = (name: string) => known.filter({ has: page.getByText(name, { exact: true }) });
  const priya = named("Priya");
  const invite = priya.getByRole("button", { name: "Invite to Draft for Lena" });
  await expect(invite).toBeVisible();
  await expect(named("Lena")).toContainText("Invited");
  await expect(named("Jonas")).toContainText("In Draft for Lena");
  await expect(known.getByRole("button", { name: /^Invite to/ })).toHaveCount(1);

  // when: priya is invited
  await invite.click();

  // then: she is asked for by her id alone, and shows as invited
  await expect(priya).toContainText("Invited");
  await expect(invite).toHaveCount(0);
  expect(made).toEqual([
    { subject: expect.any(String), for: "people", emails: [], known: ["known_priya"] },
  ]);
});

test("on a phone, a known guest is removed from the menu beside them", async ({ page }) => {
  // given: an owner on a phone, reading a copy whose project knows lena
  await page.setViewportSize({ width: 360, height: 800 });
  await linksAnswered(page, [aLink(1)]);
  await whoJoinedAnswered(page, []);
  const removed = await knownGuestsAnswered(page, [
    {
      id: "known_lena",
      name: "Lena",
      with_account: false,
      copies: ["Chapters 1–3"],
      last_contacted_at: "2026-11-22T10:00:00Z",
    },
  ]);
  await aCopyReadAs(page, "ReadingKnownOnPhone", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // when: the known guests are shown
  await linksDialog(page).getByRole("tab", { name: "Known 1" }).click();
  const lena = linksDialog(page).locator(".known .link").filter({ hasText: "Lena" });

  // then: removing her is offered in a menu, not as a button of its own
  await expect(lena.getByRole("button", { name: "Remove" })).toBeHidden();

  // when: she is removed through the menu, once asked
  await lena.getByRole("button", { name: "More for Lena" }).click();
  await lena.locator(".menu").getByRole("button", { name: "Remove" }).click();
  await page
    .getByRole("dialog", { name: "Remove Lena?" })
    .getByRole("button", { name: "Only from this list" })
    .click();

  // then: she is gone
  await expect(linksDialog(page).locator(".known .link")).toHaveCount(0);
  expect(removed).toEqual(["known_lena"]);
});

test("an owner is told when nobody can be invited again yet", async ({ page }) => {
  // given: an owner reading a copy, nobody known yet
  await linksAnswered(page, [aLink(1)]);
  await knownGuestsAnswered(page, []);
  await whoJoinedAnswered(page, []);
  await aCopyReadAs(page, "ReadingNoKnownGuests", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // when: the known guests are shown
  await linksDialog(page).getByRole("tab", { name: "Known guests · 0" }).click();

  // then: it says how guests come to be known
  await expect(linksDialog(page)).toContainText("Nobody can be invited again yet.");
});

test("an owner sees who joined through the links, and shuts one out once asked and lets them back in", async ({
  page,
}) => {
  // given: an owner reading a copy that lena, marta with her account and jonas joined
  await linksAnswered(page, [aLink(1)]);
  const asked = await whoJoinedAnswered(page, [
    {
      guest: "guest_lena",
      name: "Lena",
      with_account: false,
      left_email: true,
      through: { purpose: "Reader 1" },
      joined_at: "2026-11-17T10:00:00Z",
    },
    {
      guest: "guest_of_marta",
      name: "Marta Weiss",
      with_account: true,
      left_email: false,
      through: { purpose: "Reader 1" },
      joined_at: "2026-11-20T10:00:00Z",
    },
    {
      guest: "guest_jonas",
      name: "Jonas",
      with_account: false,
      left_email: false,
      through: { purpose: "Reader 1" },
      joined_at: "2026-11-21T10:00:00Z",
    },
  ]);
  await aCopyReadAs(page, "ReadingWhoJoined", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();

  // when: who joined is shown
  await linksDialog(page).getByRole("tab", { name: "Who joined · 3" }).click();

  // then: each is listed by name, with the link they came through and how they are reached
  const joined = linksDialog(page).locator(".joined .link");
  await expect(joined.locator("b")).toHaveText(["Lena", "Marta Weiss", "Jonas"]);
  await expect(joined.nth(0)).toContainText("through “Reader 1”");
  await expect(joined.nth(0)).toContainText("reachable by email");
  await expect(joined.nth(1)).toContainText("has an account");
  await expect(joined.nth(2)).toContainText("no email");

  // when: jonas is to be shut out, and the owner thinks again
  const jonas = joined.filter({ hasText: "Jonas" });
  await jonas.getByRole("button", { name: "Shut out" }).click();
  await expect(jonas).toContainText("Shut Jonas out?");
  await expect(jonas).toContainText("dropped after 7 days, unless you let them back in");
  await jonas.getByRole("button", { name: "Keep them" }).click();
  // then: nothing was asked of the guests
  expect(asked).toEqual([]);

  // when: he is shut out after all
  await jonas.getByRole("button", { name: "Shut out" }).click();
  await jonas.getByRole("button", { name: "Shut out" }).last().click();

  // then: he is shut out, and may be let back in
  await expect(jonas).toContainText("shut out");
  await jonas.getByRole("button", { name: "Let back in" }).click();
  await expect(jonas.getByRole("button", { name: "Shut out" })).toBeVisible();
  expect(asked).toEqual(["shut out guest_jonas", "let back in guest_jonas"]);
});

test("an owner sends a guest who left an address a new link once asked, and is told whether it went out", async ({
  page,
}) => {
  // given: lena and priya who left addresses, priya's mail failing, jonas who left none, and marta shut out
  await linksAnswered(page, [aLink(1)]);
  const someone = (guest: string, name: string, left_email: boolean): Joined => ({
    guest,
    name,
    with_account: false,
    left_email,
    through: { purpose: "Reader 1" },
    joined_at: "2026-11-17T10:00:00Z",
  });
  const asked = await whoJoinedAnswered(
    page,
    [
      someone("guest_lena", "Lena", true),
      someone("guest_priya", "Priya", true),
      someone("guest_jonas", "Jonas", false),
      { ...someone("guest_marta", "Marta", true), shut_out_at: "2026-11-20T10:00:00Z" },
    ],
    { unmailed: ["guest_priya"] },
  );
  await aCopyReadAs(page, "ReadingSendAgain", "owner");
  await page.locator(".reading-bar").getByRole("button", { name: "Share…" }).click();
  await linksDialog(page).getByRole("tab", { name: "Who joined · 4" }).click();

  // then: only lena and priya may be sent their link again
  const joined = linksDialog(page).locator(".joined .link");
  await expect(joined.getByRole("button", { name: "Send their link again" })).toHaveCount(2);
  const lena = joined.filter({ hasText: "Lena" });
  const priya = joined.filter({ hasText: "Priya" });

  // when: lena is to be sent a new link, and the owner thinks again
  await lena.getByRole("button", { name: "Send their link again" }).click();
  await expect(lena).toContainText("Send Lena a new link?");
  await expect(lena).toContainText("signed out on every device");
  await lena.getByRole("button", { name: "Cancel" }).click();
  // then: nothing was asked of the guests
  expect(asked).toEqual([]);

  // when: lena and priya are each sent one after all
  for (const guest of [lena, priya]) {
    await guest.getByRole("button", { name: "Send their link again" }).click();
    await guest.getByRole("button", { name: "Send it again" }).click();
  }

  // then: lena's went out, priya's did not
  await expect(lena).toContainText("new link sent");
  await expect(priya).toContainText("not mailed");
  expect(asked).toEqual(["sent again guest_lena", "sent again guest_priya"]);
});

test("only an owner or an author shares a copy by links", async ({ page }) => {
  // given: a reader of the project reading a copy they may change
  await linksAnswered(page, []);
  await watchingAnswered(page, false);
  await aCopyReadAs(page, "ReadingNoLinks", "reader");
  const bar = page.getByRole("toolbar", { name: "This copy" });

  // then: the bar above it offers no sharing, only watching, how the text reads and the copy's menu
  await expect(bar.getByRole("button")).toHaveText(["Watching", "Aa", ""]);
  await expect(bar.getByRole("button", { name: "Share…" })).toHaveCount(0);

  // when: the copy's menu is opened
  await bar.getByRole("button", { name: "More about this copy" }).click();

  // then: it holds no sharing either
  await expect(page.locator(".tools-menu").getByRole("button", { name: "Rename…" })).toBeVisible();
  await expect(page.locator(".tools-menu").getByRole("button", { name: "Share…" })).toHaveCount(0);
});

/// Answers whether you watch the copy, as asked, and keeps every change asked for; a change fails where asked to.
async function watchingAnswered(page: Page, watching: boolean, { failing = false } = {}) {
  const asked: string[] = [];
  await page.route(
    (url) => url.pathname === "/api/comments/watching",
    (route) => {
      const method = route.request().method();
      const subject = new URL(route.request().url()).searchParams.get("subject");
      if (method === "GET") {
        return route.fulfill({ json: { watching } });
      }
      asked.push(`${method} ${subject?.split(":")[0]}`);
      return failing
        ? route.fulfill({ status: 500, json: { detail: "Something went wrong." } })
        : route.fulfill({ status: 204 });
    },
  );

  return asked;
}

test("an owner finds watching, sharing and the copy's menu on the right of the bar above a copy", async ({
  page,
}) => {
  // given: an owner reading a copy, watching it
  await linksAnswered(page, []);
  await watchingAnswered(page, true);
  await aCopyReadAs(page, "ReadingCopyBar", "owner");

  // then: the bar holds watching, pressed, then sharing, how the text reads, then the copy's menu
  const bar = page.getByRole("toolbar", { name: "This copy" });
  await expect(bar.getByRole("button")).toHaveText(["Watching", "Share…", "Aa", ""]);
  await expect(bar.getByRole("button", { name: "Watching" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await expect(bar.getByRole("button").last()).toHaveAccessibleName("More about this copy");
});

test("a member watches a copy from the bar above it, and stops again", async ({ page }) => {
  // given: a reader of the project reading a copy they do not watch
  const asked = await watchingAnswered(page, false);
  await aCopyReadAs(page, "ReadingWatching", "reader");
  const watching = page
    .getByRole("toolbar", { name: "This copy" })
    .getByRole("button", { name: "Watching" });
  await expect(watching).toHaveAttribute("aria-pressed", "false");

  // when: watching is pressed
  await watching.click();

  // then: it is pressed, and watching the copy is asked for
  await expect(watching).toHaveAttribute("aria-pressed", "true");
  await expect.poll(() => asked).toEqual(["PUT reading_copy"]);

  // when: it is pressed again
  await watching.click();

  // then: it is let go, and stopping is asked for
  await expect(watching).toHaveAttribute("aria-pressed", "false");
  await expect.poll(() => asked).toEqual(["PUT reading_copy", "DELETE reading_copy"]);
});

test("watching a copy goes back where the change fails", async ({ page }) => {
  // given: a reader reading a copy they do not watch, every change failing
  await watchingAnswered(page, false, { failing: true });
  await aCopyReadAs(page, "ReadingWatchingFails", "reader");
  const watching = page
    .getByRole("toolbar", { name: "This copy" })
    .getByRole("button", { name: "Watching" });

  // when: watching is pressed
  await watching.click();

  // then: it is let go again
  await expect(watching).toHaveAttribute("aria-pressed", "false");
});

test("the switcher marks the copies you watch", async ({ page }) => {
  // given: a reader reading a copy they do not watch, asked which they watch once it is opened
  const asked = await watchingAnswered(page, false);
  await aCopyReadAs(page, "ReadingWatchedMarked", "reader");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await page.route(
    (url) => url.pathname === "/api/comments/watched",
    (route) => {
      const subjects = new URL(route.request().url()).searchParams.get("subjects")!.split(",");
      const watched = asked.at(-1) === "PUT reading_copy" ? [`reading_copy:${copy}`] : [];
      return route.fulfill({ json: subjects.filter((subject) => watched.includes(subject)) });
    },
  );
  const marks = whatToRead(page).locator(".chip.watched");

  // when: the switcher is opened
  await switcher(page).click();

  // then: no copy is marked
  await expect(whatToRead(page).locator(".entry")).toHaveCount(3);
  await expect(marks).toHaveCount(0);

  // when: the copy is watched, and the switcher opened again
  await switcher(page).click();
  await expect(whatToRead(page)).toHaveCount(0);
  await page
    .getByRole("toolbar", { name: "This copy" })
    .getByRole("button", { name: "Watching" })
    .click();
  await expect.poll(() => asked).toEqual(["PUT reading_copy"]);
  await switcher(page).click();

  // then: the copy is marked as watched, and no other
  const watched = whatToRead(page).locator(".entry", {
    has: page.locator(".chip.watched"),
  });
  await expect(watched).toHaveCount(1);
  await expect(watched.locator(".name")).toHaveText("Draft for Lena");
  await expect(marks).toHaveText("You watch this copy.");
  await expect(marks).toHaveAttribute("title", "You watch this copy.");
});

test("how the text reads is set up from the bar above it, kept on this device, and set back to the defaults", async ({
  page,
}) => {
  // given: a project's live work being read, set up as usual
  await aReadingView(page, "ReadingSetUp");
  const view = page.locator(".reading-view");
  await expect(view).toHaveAttribute("data-text-size", "medium");
  await expect(work(page)).not.toHaveCSS("font-family", /Newsreader/);

  // when: how the text reads is opened, and larger serif text in wide, loose lines is chosen
  const aa = page.getByRole("button", { name: "How the text reads" });
  await aa.click();
  const setUp = page.getByRole("dialog", { name: "How the text reads" });
  const chosen = [
    ["Text size", "Larger"],
    ["Font", "Serif"],
    ["Line width", "Wide"],
    ["Line spacing", "Loose"],
  ];
  for (const [setting, option] of chosen) {
    await setUp.getByRole("group", { name: setting }).getByRole("button", { name: option }).click();
  }

  // then: the text reads so at once, each choice pressed
  for (const [setting, option] of chosen) {
    await expect(
      setUp.getByRole("group", { name: setting }).getByRole("button", { name: option }),
    ).toHaveAttribute("aria-pressed", "true");
  }
  const readsSo = async () => {
    await expect(view).toHaveAttribute("data-text-size", "larger");
    await expect(view).toHaveAttribute("data-font", "serif");
    await expect(view).toHaveAttribute("data-line-width", "wide");
    await expect(view).toHaveAttribute("data-line-spacing", "loose");
    await expect(work(page)).toHaveCSS("font-family", /Newsreader/);
  };
  await readsSo();

  // when: the page is read again
  await page.reload();

  // then: it still reads so
  await readsSo();

  // when: it is set back to the defaults
  await aa.click();
  await setUp.getByRole("button", { name: "Back to the defaults" }).click();

  // then: it reads as usual again, and there is nothing more to set back
  await expect(view).toHaveAttribute("data-text-size", "medium");
  await expect(view).toHaveAttribute("data-font", "sans");
  await expect(view).toHaveAttribute("data-line-width", "medium");
  await expect(view).toHaveAttribute("data-line-spacing", "normal");
  await expect(setUp.getByRole("button", { name: "Back to the defaults" })).toBeDisabled();
});

/// Forgets on this device where any copy was left off, so a copy opens at its top.
async function nowhereLeftOff(page: Page) {
  await page.evaluate(() =>
    Object.keys(localStorage)
      .filter((kept) => kept.startsWith("weaveling.read."))
      .forEach((kept) => localStorage.removeItem(kept)),
  );
}

/// Keeps on this device that the copy being read was read to a share of it, and left off at its first block.
async function leftOffAtTheFirstBlock(page: Page, furthest: number) {
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await page.evaluate(
    ([copy, furthest]) => {
      const block = document.querySelector(".reading-view .work [data-scene] [data-block]")!;
      const place = {
        scene: block.closest("[data-scene]")!.getAttribute("data-scene"),
        block: block.getAttribute("data-block"),
        section: "Morning",
      };
      localStorage.setItem(`weaveling.read.${copy}`, JSON.stringify({ furthest, place }));
    },
    [copy, furthest] as const,
  );
}

test("a copy opened again goes back to where its reader left off, says so once, and leads to the beginning", async ({
  page,
}) => {
  // given: a copy being read, whose reader left off in its first section
  await aCopyOfAWorkWritten(page, "ReadingLeftOff");
  await leftOffAtTheFirstBlock(page, 40);

  // when: it is opened again
  await page.reload();

  // then: it says it went back to where its reader left off
  const back = page.getByRole("status").filter({ hasText: "Back where you left off" });
  await expect(back).toHaveText(/Back where you left off, in “Morning”\./);

  // when: the reader would rather start at the beginning
  await back.getByRole("button", { name: "Start at the beginning" }).click();

  // then: it says so no more, and the top of the copy is in sight
  await expect(back).toHaveCount(0);
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
});

test("a copy opened at a comment stays there rather than going back", async ({ page }) => {
  // given: a copy being read, whose reader left off in its first section
  await aCopyOfAWorkWritten(page, "ReadingLeftOffPointed");
  await leftOffAtTheFirstBlock(page, 40);

  // when: it is opened at a comment
  await page.goto(`${page.url()}?comment=comment_elsewhere`);

  // then: it says nothing of going back
  await expect(work(page)).toBeVisible();
  await expect(page.getByText("Back where you left off")).toHaveCount(0);
});

test("a copy is marked read from its menu, and not read again, and the switcher says how far it was read", async ({
  page,
}) => {
  // given: a copy being read, part of it in sight
  await aCopyOfAWorkWritten(page, "ReadingMarkedRead");
  await expect(switcher(page)).toContainText(/\d+% read/);

  // when: it is marked read from its menu
  await copyTools(page).click();
  await page.locator(".tools-menu").getByRole("button", { name: "Mark as read" }).click();

  // then: it counts as read to the end, in the switcher and its list alike
  await expect(switcher(page)).toContainText("Read to the end");
  await switcher(page).click();
  await expect(
    whatToRead(page).locator(".entry", { hasText: "As written" }).locator(".chip.how-far"),
  ).toHaveText("Read to the end");
  await switcher(page).click();

  // when: it is marked not read again
  await copyTools(page).click();
  await page.locator(".tools-menu").getByRole("button", { name: "Mark as not read" }).click();

  // then: the switcher says nothing of how far it was read
  await expect(switcher(page)).not.toContainText(/% read|Read to the end/);
});

test("the switcher lists the live work and every reading copy, with when each closes and is deleted", async ({
  page,
}) => {
  // given: a project's reading view
  await aReadingView(page, "ReadingSwitcher");

  // expect: the switcher marks the live work as live
  await expect(switcher(page).locator(".when")).toHaveText("Live");

  // when: the switcher is opened
  await switcher(page).click();

  // then: the live work is listed first, as what is read
  await expect(switcher(page)).toHaveAttribute("aria-expanded", "true");
  const entries = whatToRead(page).locator(".entry");
  await expect(entries.first()).toContainText("The work as it is now");
  await expect(entries.first()).toHaveAttribute("aria-current", "true");
  // and: then every copy, newest first, with who made it and what it holds
  await expect(
    whatToRead(page).getByRole("heading", { name: "Reading copies · 2" }),
  ).toBeVisible();
  await expect(whatToRead(page).locator(".entry .name")).toHaveText([
    "The work as it is now",
    "Draft for Lena",
    "First draft, part one",
  ]);
  await expect(whatToRead(page).locator(".entry .meta")).toHaveText([
    "You · the whole work",
    "You · one section",
  ]);
  // and: whether each is open, and when it is deleted
  await expect(entries.nth(1)).toContainText("Open until");
  await expect(entries.nth(2)).toContainText("Closed");
  await expect(entries.nth(2)).toContainText("Kept for good");
});

test("a copy chosen is read as it was frozen, and the live work is a choice away", async ({
  page,
}) => {
  // given: a project's reading view, its copies made of the work's one section
  const title = await aReadingView(page, "ReadingCopy");
  // and: a section added to the work since
  const outline = (await projectsOutline(page)).id;
  const added = await page.request.post(`${API}/outlines/${outline}/sections`, {
    data: { title: "Evening", under: null, after: null },
  });
  expect(added.status()).toBe(201);
  await expect(
    work(page).getByRole("heading", { level: 2, name: "Evening" }),
  ).toBeVisible({ timeout: 15_000 });

  // when: a copy is chosen
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /Draft for Lena/ })
    .click();

  // then: it is read, named in the switcher, with when it was frozen and how long it is open
  await expect(page).toHaveURL(/\/read\/copy_\w+$/);
  await expect(switcher(page)).toContainText("Draft for Lena");
  await expect(switcher(page).locator(".when")).toHaveText(
    /^Frozen .* · open until .* · deleted on .*$/,
  );
  // and: it holds the work as it stood, without the section added since
  await expect(
    work(page).getByRole("heading", { level: 2, name: "Morning" }),
  ).toBeVisible();
  await expect(
    work(page).getByRole("heading", { level: 2, name: "Evening" }),
  ).toHaveCount(0);
  // and: the path names it a reading copy
  await expect(page.getByRole("navigation", { name: "Path" })).toContainText(
    "Reading copy",
  );

  // when: the live work is chosen again
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /The work as it is now/ })
    .click();

  // then: the live work is read, with the section added since
  await expect(page).toHaveURL(/\/read$/);
  await expect(
    work(page).getByRole("heading", { level: 1, name: title }),
  ).toBeVisible();
  await expect(
    work(page).getByRole("heading", { level: 2, name: "Evening" }),
  ).toBeVisible();
});

test("Escape closes the switcher and hands the focus back to it", async ({
  page,
}) => {
  // given: a project's reading view, the switcher open
  await aReadingView(page, "ReadingSwitcherKeys");
  await switcher(page).click();
  await whatToRead(page).locator(".entry").first().focus();

  // when: Escape is pressed
  await page.keyboard.press("Escape");

  // then: the list is gone and the switcher has the focus
  await expect(whatToRead(page)).toBeHidden();
  await expect(switcher(page)).toBeFocused();
  await expect(switcher(page)).toHaveAttribute("aria-expanded", "false");
});

test("on a phone, the contents start closed and open from a bar above the text, with no tab over it", async ({
  page,
}) => {
  // given: a project's reading view on a phone
  await page.setViewportSize({ width: 375, height: 700 });
  await aReadingView(page, "ReadingPhone");

  // then: no tab lies over the text, the button sits above it, named
  await expect(contentsTab(page)).toBeHidden();
  const toggle = page.getByRole("button", { name: "Contents", exact: true });
  const text = (await work(page).boundingBox())!;
  const seen = (await toggle.boundingBox())!;
  expect(seen.y, "it sits above the text").toBeLessThan(text.y);
  await expect(toggle).toHaveText("Contents");

  // and: the contents start closed, as they would lie over the text
  await expect(contents(page)).toBeHidden();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");

  // when: it is pressed
  await toggle.click();

  // then: they show, and the button says so
  await expect(contents(page)).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
});

async function openTheShareDialog(page: Page) {
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("button", { name: "Share a reading copy" })
    .click();
  await expect(sharing(page)).toBeVisible();
}

function copyAskedFor(page: Page) {
  return page.waitForRequest(
    (asked) =>
      asked.method() === "POST" && asked.url().endsWith("/api/readings/copies"),
  );
}

test("the share dialog asks for the work's outline alone, not its whole text, to offer its sections", async ({
  page,
}) => {
  // given: a project's reading view, with what it asks of the readings heard
  await aReadingView(page, "ReadingShareOutline");
  const outlineAsked = page.waitForRequest((asked) =>
    asked.url().includes("/api/readings/live/outline?"),
  );
  let workAsked = 0;
  page.on("request", (asked) => {
    if (asked.url().includes("/api/readings/live?")) {
      workAsked += 1;
    }
  });

  // when: the share dialog is opened
  await openTheShareDialog(page);

  // then: it asked for the outline
  await outlineAsked;
  // and: it read no work of its own, as naming the sections needs no text
  expect(workAsked, "the reading view was read before the dialog opened").toBe(0);
});

test("an author shares the whole work as a reading copy, and is taken to it", async ({
  page,
}) => {
  // given: a project's reading view, the share dialog open
  await aReadingView(page, "ReadingShare");
  await openTheShareDialog(page);

  // expect: the copy is named for the day, the whole work shared
  const name = sharing(page).getByLabel("Name of the copy");
  await expect(name).toHaveValue(/^Reading copy, /);
  await expect(sharing(page).getByRole("radio", { name: /^The whole work/ })).toBeChecked();

  // when: it is named, taken through the steps, and made
  await name.fill("For Lena");
  await toTheLastStep(page);
  const asked = copyAskedFor(page);
  await onlyMade(page);
  await sharing(page).getByRole("button", { name: "Make the copy" }).click();

  // then: the whole work is asked for under that name, closing before it is deleted
  const made = (await asked).postDataJSON();
  expect(made.name).toBe("For Lena");
  expect(made.shared).toEqual({ kind: "work" });
  expect(Date.parse(made.open_until)).toBeLessThan(Date.parse(made.deleted_on));
  // and: the dialog is gone and the copy is read
  await expect(sharing(page)).toBeHidden();
  await expect(page).toHaveURL(/\/read\/copy_\w+$/);
  await expect(switcher(page)).toContainText("For Lena");
});

/// Names the language the project's work is written in, and waits until the readings know it.
async function writtenIn(page: Page, language: string) {
  const changed = await page.request.put(`${API}/projects/${projectOf(page)}/details`, {
    data: { language, description: "" },
  });
  expect(changed.ok()).toBe(true);
  await expect
    .poll(
      async () => {
        const live = await page.request.get(`${API}/readings/live?project=${projectOf(page)}`);

        return live.ok() ? (await live.json()).language : null;
      },
      { message: "the readings learn of the work's language from the project's details" },
    )
    .toBe(language);
}

test("the reading view marks the work's language: the live work's as it is, a copy's as it was made", async ({
  page,
}) => {
  // given: a work written in French, a copy of it made, and then the work written in German
  await aNewProject(page, "ReadingLanguage");
  await aWorkShaped(page, [{ title: "Matin" }]);
  await readable(page);
  await writtenIn(page, "fr");
  await aCopyMade(page, {
    name: "Pour Léna",
    shared: { kind: "work" },
    open_until: daysFromNow(28),
    deleted_on: daysFromNow(88),
  });
  await copiesListed(page, ["Pour Léna"]);
  await writtenIn(page, "de");

  // when: the live work is read
  await openTheReadingView(page);

  // then: it is marked German
  await expect(work(page)).toHaveAttribute("lang", "de");

  // when: the copy is read
  await switcher(page).click();
  await whatToRead(page).getByRole("link", { name: /Pour Léna/ }).click();
  await expect(switcher(page)).toContainText("Pour Léna");

  // then: it is marked French, as the work was when the copy was made
  await expect(work(page)).toHaveAttribute("lang", "fr");
});

test("the share dialog's steps keep the focus on Next and Back, and tell each step as it comes", async ({
  page,
}) => {
  // given: a project's reading view, the share dialog open on its first step
  await aReadingView(page, "ReadingShareFocus");
  await openTheShareDialog(page);
  const told = sharing(page).locator(".wizard-step");
  await expect(told).toHaveAttribute("aria-live", "polite");
  await expect(told).toContainText("Step 1 of 3");

  // when: Next is pressed from the keyboard
  const next = sharing(page).getByRole("button", { name: "Next" });
  await next.focus();
  await page.keyboard.press("Enter");

  // then: the second step is told, and the focus stays on Next
  await expect(told).toContainText("Step 2 of 3");
  await expect(next).toBeFocused();

  // when: Back is pressed from the keyboard
  const back = sharing(page).getByRole("button", { name: "Back" });
  await back.focus();
  await page.keyboard.press("Enter");

  // then: the first step is told, and the focus stays on the same button, now Cancel
  await expect(told).toContainText("Step 1 of 3");
  await expect(sharing(page).getByRole("button", { name: "Cancel" })).toBeFocused();

  // when: Next is pressed until the last step, where it gives way
  await next.focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");

  // then: the last step is told, and the focus is on its words rather than lost
  await expect(told).toContainText("Step 3 of 3");
  await expect(told).toBeFocused();
});

test("sections in a row are shared from the first ticked to the last", async ({
  page,
}) => {
  // given: a work of four sections, its share dialog open on sections in a row
  await aNewProject(page, "ReadingShareSections");
  const { ids } = await aWorkShaped(page, [
    { title: "One" },
    { title: "Two", after: "One" },
    { title: "Three", after: "Two" },
    { title: "Four", after: "Three" },
  ]);
  await readable(page);
  await openTheReadingView(page);
  await openTheShareDialog(page);
  await sharing(page).getByRole("radio", { name: /^Sections in a row/ }).check();

  // when: the first and the third are ticked
  await sharing(page).getByRole("checkbox", { name: "One" }).check();
  await sharing(page).getByRole("checkbox", { name: "Three" }).check();

  // then: the second is taken in, the fourth not
  for (const [title, ticked] of [
    ["One", true],
    ["Two", true],
    ["Three", true],
    ["Four", false],
  ] as const) {
    await expect(
      sharing(page).getByRole("checkbox", { name: title }),
    ).toBeChecked({
      checked: ticked,
    });
  }
  await expect(sharing(page)).toContainText("3 sections chosen.");

  // when: the copy is made
  await toTheLastStep(page);
  const asked = copyAskedFor(page);
  await onlyMade(page);
  await sharing(page).getByRole("button", { name: "Make the copy" }).click();

  // then: the run from the first to the third is asked for
  expect((await asked).postDataJSON().shared).toEqual({
    kind: "sections",
    first: ids["One"],
    last: ids["Three"],
  });
});

test("a copy open with no end closes when it is deleted, unless it is kept for good", async ({
  page,
}) => {
  // given: a project's share dialog, on how long
  await aReadingView(page, "ReadingShareTimes");
  await openTheShareDialog(page);
  await next(page).click();
  const open = sharing(page).getByRole("group", { name: "Open for feedback" });
  const kept = sharing(page).getByRole("group", {
    name: "Deleted with its comments",
  });

  // when: it is to be open with no end, and deleted after 90 days
  await open.getByRole("button", { name: "No end" }).click();

  // then: it is open until the day it is deleted
  const deletedOn = (await sharing(page)
    .getByText(/^On .*\. Members can read it/)
    .textContent())!.match(/^On (.*)\. Members/)![1];
  await expect(
    sharing(page).getByText(
      `Until ${deletedOn}. Its readers can read and comment until then.`,
    ),
  ).toBeVisible();

  // when: it is kept for good
  await kept.getByRole("button", { name: "Keep for good" }).click();

  // then: it is open with no end
  await expect(sharing(page).getByText(/^With no end\./)).toBeVisible();
  await expect(
    sharing(page).getByText("Kept for good, with its comments."),
  ).toBeVisible();
});

test("a copy is made in three steps, the last summing up the others and leading back to them", async ({
  page,
}) => {
  // given: a project's share dialog
  await aReadingView(page, "ReadingShareSteps");
  await openTheShareDialog(page);

  // then: it is on its first step, nothing to go back to
  await expect(sharing(page)).toContainText("Step 1 of 3 · What you share");
  await expect(sharing(page).getByRole("button", { name: "Back" })).toHaveCount(0);

  // when: sections in a row are chosen
  await sharing(page).getByRole("radio", { name: /^Sections in a row/ }).check();

  // then: it cannot go on until they are ticked
  await expect(next(page)).toBeDisabled();

  // when: the whole work is chosen after all, and it goes on to how long
  await sharing(page).getByRole("radio", { name: /^The whole work/ }).check();
  await next(page).click();
  await expect(sharing(page)).toContainText("Step 2 of 3 · How long");
  await sharing(page)
    .getByRole("group", { name: "Open for feedback" })
    .getByRole("button", { name: "7 days" })
    .click();

  // and: back to the first step and on again
  await sharing(page).getByRole("button", { name: "Back" }).click();
  await expect(sharing(page).getByRole("radio", { name: /^The whole work/ })).toBeChecked();
  await toTheLastStep(page);

  // then: the last step sums up what was chosen, each part leading back
  const chosen = sharing(page).getByRole("list", { name: "What you chose" });
  await expect(chosen.getByRole("button")).toHaveText([
    /^SharedThe whole workChange$/,
    /^Open until.*Change$/,
    /^Deleted on.*Change$/,
  ]);
  // and: that it asks who reads it
  await expect(sharing(page)).toContainText("Step 3 of 3 · Who reads it");

  // when: how long it is open is followed back
  await chosen.getByRole("button", { name: /^Open until / }).click();

  // then: it is on how long again, as it was left
  await expect(sharing(page)).toContainText("Step 2 of 3 · How long");
  await expect(
    sharing(page)
      .getByRole("group", { name: "Open for feedback" })
      .getByRole("button", { name: "7 days" }),
  ).toHaveAttribute("aria-pressed", "true");
});

test("people named on the last step are invited into the copy once it is made, and told so quietly", async ({
  page,
}) => {
  // given: an instance that mails guests, which hears of a copy only a moment after it is made,
  // and a project's share dialog on its last step
  const invited = await linksAnswered(page, [], { mails: true, copyHeardOf: false });
  await aReadingView(page, "ReadingShareInvite");
  await openTheShareDialog(page);
  await toTheLastStep(page);

  // then: sharing it now stands chosen, but nobody is named yet, so it cannot be made, and asks no language
  await expect(
    sharing(page).getByRole("radio", { name: /^Share it with readers now/ }),
  ).toBeChecked();
  await expect(
    sharing(page).getByRole("button", { name: "Make the copy and invite", exact: true }),
  ).toBeDisabled();
  await expect(sharing(page).getByLabel("Language of the invitation")).toHaveCount(0);

  // when: two addresses are typed
  await sharing(page)
    .getByLabel("Email addresses or known guests")
    .pressSequentially("lena@example.org otto@example.org");

  // then: the language is asked, and the button says whom it invites
  await expect(sharing(page).getByLabel("Language of the invitation")).toBeVisible();
  const making = sharing(page).getByRole("button", { name: "Make the copy and invite 2" });
  await expect(making).toBeEnabled();

  // when: the copy is made
  const asked = copyAskedFor(page);
  await making.click();
  await asked;

  // then: it is opened, and both are invited into it, in the language the author uses
  await expect(page).toHaveURL(/\/read\/copy_\w+$/);
  const copy = page.url().split("/").pop()!;
  await expect.poll(() => invited.length).toBe(1);
  expect(invited[0]).toMatchObject({
    for: "people",
    emails: ["lena@example.org", "otto@example.org"],
    language: "en",
  });
  expect(JSON.stringify(invited[0])).toContain(copy);
  // and: a quiet note tells so
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toContainText(
    "The copy is made and 2 people are invited.",
  );
});

test("a copy only made, to comment first, invites nobody, though people were named before", async ({
  page,
}) => {
  // given: an instance that mails guests, and a project's share dialog on its last step
  const invited = await linksAnswered(page, [], { mails: true });
  await aReadingView(page, "ReadingShareOnlyMade");
  await openTheShareDialog(page);
  await toTheLastStep(page);

  // when: an address is typed, and then only making the copy chosen
  await sharing(page)
    .getByLabel("Email addresses or known guests")
    .pressSequentially("lena@example.org ");
  await onlyMade(page);

  // then: the field to name readers goes away, and the button only makes the copy
  await expect(sharing(page).getByLabel("Email addresses or known guests")).toHaveCount(0);
  const making = sharing(page).getByRole("button", { name: "Make the copy", exact: true });
  await expect(making).toBeEnabled();

  // when: the copy is made
  await making.click();

  // then: it is opened, and nobody is invited
  await expect(page).toHaveURL(/\/read\/copy_\w+$/);
  await expect(page.getByRole("status").filter({ hasText: /\S/ })).toHaveCount(0);
  expect(invited).toHaveLength(0);
});

test("where nobody could be invited, sharing now is greyed out and says why, and only making the copy stands chosen", async ({
  page,
}) => {
  // given: an instance that mails nobody, no known guest with an account
  await linksAnswered(page, [], { mails: false });
  await knownInProjectAnswered(page, [PRIM_BY_ADDRESS]);
  await aReadingView(page, "ReadingShareNobodyReached");
  await openTheShareDialog(page);

  // when: the last step is reached
  await toTheLastStep(page);

  // then: sharing now cannot be chosen, and says why
  const now = sharing(page).getByRole("radio", { name: /^Share it with readers now/ });
  await expect(now).toBeDisabled();
  await expect(sharing(page)).toContainText(
    "This instance sends no mail and no known guest has an account. Nobody can be invited yet.",
  );
  // and: only making the copy stands chosen, the button making it
  await expect(
    sharing(page).getByRole("radio", { name: /^Only make it, I want to comment first/ }),
  ).toBeChecked();
  await expect(
    sharing(page).getByRole("button", { name: "Make the copy", exact: true }),
  ).toBeEnabled();
});

/// Answers the known guests of the project a copy is being made of, before the copy is there.
async function knownInProjectAnswered(page: Page, known: object[]) {
  await page.route(
    (url) => url.pathname === "/api/guests/known" && url.searchParams.has("project"),
    (route) => route.fulfill({ json: known }),
  );
}

const PRIYA_WITH_AN_ACCOUNT = {
  id: "known_priya",
  name: "Priya",
  with_account: true,
  copies: ["Draft 1"],
  last_contacted_at: "2026-12-01T09:00:00Z",
};

const PRIM_BY_ADDRESS = {
  id: "known_prim",
  name: "Prim",
  with_account: false,
  copies: ["Draft 1"],
  last_contacted_at: "2026-12-02T09:00:00Z",
};

test("a known guest of the project is picked by name on the last step and invited into the copy made", async ({
  page,
}) => {
  // given: an instance that mails guests, priya and prim known to the project, the share dialog on its last step
  const invited = await linksAnswered(page, [], { mails: true });
  await knownInProjectAnswered(page, [PRIYA_WITH_AN_ACCOUNT, PRIM_BY_ADDRESS]);
  await aReadingView(page, "ReadingShareKnown");
  await openTheShareDialog(page);
  await toTheLastStep(page);

  // when: the start of a name is typed
  await sharing(page).getByLabel("Email addresses or known guests").pressSequentially("pri");

  // then: both are suggested, by name
  const suggested = sharing(page).getByRole("group", { name: "Known guests" });
  await expect(suggested.getByRole("button")).toHaveText([/^Priya/, /^Prim/]);

  // when: priya is picked, and the copy made
  await suggested.getByRole("button", { name: /^Priya/ }).click();
  await sharing(page).getByRole("button", { name: "Make the copy and invite 1" }).click();

  // then: she is invited into it as the known guest she is
  await expect.poll(() => invited.length).toBe(1);
  expect(invited[0]).toMatchObject({ for: "people", emails: [], known: ["known_priya"] });
});

test("where the instance mails nobody, only known guests with an account are offered, and no address", async ({
  page,
}) => {
  // given: an instance that mails nobody, priya known with an account and prim by address
  const invited = await linksAnswered(page, [], { mails: false });
  await knownInProjectAnswered(page, [PRIYA_WITH_AN_ACCOUNT, PRIM_BY_ADDRESS]);
  await aReadingView(page, "ReadingShareNoMail");
  await openTheShareDialog(page);
  await toTheLastStep(page);
  const field = sharing(page).getByRole("textbox", { name: "Known guests with an account" });

  // when: an address is typed
  await field.pressSequentially("lena@example.org ");

  // then: it cannot be invited, and the copy cannot be made with it
  await expect(sharing(page)).toContainText("This instance sends no mail, so addresses cannot be invited.");
  await expect(sharing(page).getByRole("button", { name: /^Make the copy/ })).toBeDisabled();

  // when: it is taken out, and the start of a name typed
  await sharing(page).getByRole("button", { name: "Remove lena@example.org" }).click();
  await field.pressSequentially("pri");

  // then: only priya, who has an account, is offered
  const suggested = sharing(page).getByRole("group", { name: "Known guests" });
  await expect(suggested.getByRole("button")).toHaveText([/^Priya/]);

  // when: she is picked and the copy made
  await suggested.getByRole("button", { name: /^Priya/ }).click();
  await sharing(page).getByRole("button", { name: "Make the copy and invite 1" }).click();

  // then: she is invited, told by a notice
  await expect.poll(() => invited.length).toBe(1);
  expect(invited[0]).toMatchObject({ emails: [], known: ["known_priya"] });
});

test("scenes in a row are shared from the first ticked to the last, across their sections", async ({
  page,
}) => {
  // given: two chapters of titled scenes, the share dialog open on scenes in a row
  await aNewProject(page, "ReadingShareScenes");
  const scenes = await aWorkWithScenes(page, { Morning: 2, Market: 1 });
  const [harbour, wall] = scenes["Morning"];
  const [stalls] = scenes["Market"];
  for (const [scene, title] of [
    [harbour, "At the harbour"],
    [wall, "On the wall"],
    [stalls, "The stalls"],
  ]) {
    await titled(page, scene, title);
  }
  await readable(page);
  await openTheReadingView(page);
  await openTheShareDialog(page);
  await sharing(page).getByRole("radio", { name: /^Scenes in a row/ }).check();

  // expect: the scenes stand under their sections, which cannot be ticked
  await expect(sharing(page).locator(".tree li.heading")).toHaveText([
    "Morning",
    "Market",
  ]);
  await expect(sharing(page).getByRole("checkbox")).toHaveCount(3);

  // when: the first and the last scene are ticked
  await sharing(page).getByRole("checkbox", { name: "At the harbour" }).check();
  await sharing(page).getByRole("checkbox", { name: "The stalls" }).check();

  // then: the scene between is taken in, across the chapters
  await expect(
    sharing(page).getByRole("checkbox", { name: "On the wall" }),
  ).toBeChecked();
  await expect(sharing(page)).toContainText("3 scenes chosen.");

  // when: the copy is made
  await toTheLastStep(page);
  const asked = copyAskedFor(page);
  await onlyMade(page);
  await sharing(page).getByRole("button", { name: "Make the copy" }).click();

  // then: the run from the first scene to the last is asked for
  expect((await asked).postDataJSON().shared).toEqual({
    kind: "scenes",
    first: harbour,
    last: stalls,
  });
});

test("a section is shared as a reading copy from its menu in the writing view, with the sections under it", async ({
  page,
}) => {
  // given: a part with a chapter under it, and a part after, open in the writing view
  await aNewProject(page, "ShareFromSection");
  const { ids } = await aWorkShaped(page, [
    { title: "One" },
    { title: "Within", under: "One" },
    { title: "Two", after: "One" },
  ]);
  await readable(page);
  await sectionsKnownToTheReadings(page, ["One", "Within", "Two"]);
  await openTheWritingView(page);

  // when: the first part's menu shares it
  await sectionActions(page, "One").click();
  await menuItem(page, "Share…").click();

  // then: the dialog opens on sections in a row, the part and the chapter under it ticked
  await expect(
    sharing(page).getByRole("radio", { name: /^Sections in a row/ }),
  ).toBeChecked();
  for (const [title, ticked] of [
    ["One", true],
    ["Within", true],
    ["Two", false],
  ] as const) {
    await expect(
      sharing(page).getByRole("checkbox", { name: title }),
    ).toBeChecked({ checked: ticked });
  }

  // when: the copy is made
  await toTheLastStep(page);
  const asked = copyAskedFor(page);
  await onlyMade(page);
  await sharing(page).getByRole("button", { name: "Make the copy" }).click();

  // then: the part and the chapter are asked for, and the copy is read
  expect((await asked).postDataJSON().shared).toEqual({
    kind: "sections",
    first: ids["One"],
    last: ids["Within"],
  });
  await expect(page).toHaveURL(/\/read\/copy_\w+$/);
});

test("a scene is shared as a reading copy from its menu in the writing view, and the choice can still change", async ({
  page,
}) => {
  // given: two chapters of titled scenes open in the writing view
  await aNewProject(page, "ShareFromScene");
  const scenes = await aWorkWithScenes(page, { Morning: 2, Market: 1 });
  const [harbour, wall] = scenes["Morning"];
  const [stalls] = scenes["Market"];
  for (const [each, title] of [
    [harbour, "At the harbour"],
    [wall, "On the wall"],
    [stalls, "The stalls"],
  ]) {
    await titled(page, each, title);
  }
  await readable(page);
  await openTheWritingView(page);

  // when: the second scene's menu shares it
  await sceneActions(page, wall).click();
  await menuItem(page, "Share…").click();

  // then: the dialog opens on scenes in a row, that scene alone ticked
  await expect(
    sharing(page).getByRole("radio", { name: /^Scenes in a row/ }),
  ).toBeChecked();
  await expect(
    sharing(page).getByRole("checkbox", { name: "On the wall" }),
  ).toBeChecked();
  await expect(sharing(page)).toContainText("One scene chosen.");

  // when: the next scene is ticked too, and the copy made
  await sharing(page).getByRole("checkbox", { name: "The stalls" }).check();
  await toTheLastStep(page);
  const asked = copyAskedFor(page);
  await onlyMade(page);
  await sharing(page).getByRole("button", { name: "Make the copy" }).click();

  // then: the run from the scene to the one ticked is asked for
  expect((await asked).postDataJSON().shared).toEqual({
    kind: "scenes",
    first: wall,
    last: stalls,
  });
});

const copyTools = (page: Page) =>
  page.getByRole("button", { name: "More about this copy" });

/// A project's reading view on its newest copy, which the one person without accounts may change.
async function aCopyRead(page: Page, named: string) {
  await aReadingView(page, named);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /Draft for Lena/ })
    .click();
  await expect(switcher(page)).toContainText("Draft for Lena");
}

test("whoever may change a copy renames it from its menu", async ({ page }) => {
  // given: a copy being read
  await aCopyRead(page, "ReadingRename");

  // when: it is renamed from its menu
  await copyTools(page).click();
  await page.locator(".tools-menu").getByRole("button", { name: "Rename…" }).click();
  const renaming = page.getByRole("dialog", { name: "Rename the copy" });
  const name = renaming.getByLabel("Name of the copy");
  await expect(name).toHaveValue("Draft for Lena");
  await name.fill("For Lena, again");
  const asked = page.waitForRequest(
    (sent) => sent.method() === "PUT" && sent.url().endsWith("/name"),
  );
  await renaming.getByRole("button", { name: "Rename", exact: true }).click();

  // then: the new name is asked for, and the copy is read under it
  expect((await asked).postDataJSON()).toEqual({ name: "For Lena, again" });
  await expect(renaming).toBeHidden();
  await expect(switcher(page)).toContainText("For Lena, again");
  // and: it is still named so when read again
  await page.reload();
  await expect(switcher(page)).toContainText("For Lena, again");
});

test("a copy deleted from its menu is gone, and the live work is read", async ({
  page,
}) => {
  // given: a copy being read
  await aCopyRead(page, "ReadingDelete");

  // when: it is deleted from its menu, as the dialog warns
  await copyTools(page).click();
  await page.locator(".tools-menu").getByRole("button", { name: "Delete…" }).click();
  const deleting = page.getByRole("dialog", { name: "Delete the copy?" });
  await expect(deleting).toContainText(
    "“Draft for Lena” is deleted for good, with all its comments.",
  );
  const asked = page.waitForRequest((sent) => sent.method() === "DELETE");
  await deleting.getByRole("button", { name: "Delete for good" }).click();

  // then: it is deleted, and the live work is read
  expect((await asked).url()).toMatch(/\/api\/readings\/copies\/copy_/);
  await expect(page).toHaveURL(/\/read$/);
  await expect(page.locator(".reading-view .chip.live")).toBeVisible();
  // and: only the other copy is listed, even when the page is read again
  await copiesListed(page, ["First draft, part one"]);
  await page.reload();
  await switcher(page).click();
  await expect(whatToRead(page).locator(".entry .name")).toHaveText([
    "The work as it is now",
    "First draft, part one",
  ]);
});

test("the copy's menu and the switcher's list close at a click beside them", async ({
  page,
}) => {
  // given: a copy being read, its menu open
  await aCopyRead(page, "ReadingClickAway");
  await copyTools(page).click();
  await expect(page.locator(".tools-menu")).toBeVisible();

  // when: the page beside it is clicked
  await page.mouse.click(1200, 450);

  // then: the menu is gone
  await expect(page.locator(".tools-menu")).toBeHidden();
  await expect(copyTools(page)).toHaveAttribute("aria-expanded", "false");

  // when: the switcher's list is opened, and the page beside it clicked
  await switcher(page).click();
  await expect(whatToRead(page)).toBeVisible();
  await page.mouse.click(1200, 450);

  // then: the list is gone too
  await expect(whatToRead(page)).toBeHidden();
});

test("the contents fold away the sections under a section, one by one or all at once", async ({
  page,
}) => {
  // given: a work of a part with two chapters under it, and a part with none
  await aNewProject(page, "ReadingFolding");
  await aWorkShaped(page, [
    { title: "Part One" },
    { title: "Threads", under: "Part One" },
    { title: "The Market", under: "Part One", after: "Threads" },
    { title: "Part Two", after: "Part One" },
  ]);
  await readable(page);
  await openTheReadingView(page);
  const entries = contents(page).locator(".rail-entry");
  const unfoldAll = contents(page).getByRole("button", {
    name: "Unfold all",
    exact: true,
  });
  const foldAll = contents(page).getByRole("button", {
    name: "Fold all",
    exact: true,
  });

  // expect: every section shows, and only a part with chapters under it can be folded
  await expect(entries).toHaveText([
    "Part One",
    "Threads",
    "The Market",
    "Part Two",
  ]);
  await expect(contents(page).locator(".fold")).toHaveCount(1);
  await expect(unfoldAll).toBeDisabled();

  // when: everything is folded
  await foldAll.click();

  // then: the chapters are gone, and nothing more can be folded
  await expect(entries).toHaveText(["Part One", "Part Two"]);
  await expect(foldAll).toBeDisabled();

  // when: the first part is unfolded by itself
  await contents(page)
    .getByRole("button", { name: /Part One/, expanded: false })
    .click();

  // then: its chapters show again
  await expect(entries).toHaveText([
    "Part One",
    "Threads",
    "The Market",
    "Part Two",
  ]);
  await expect(unfoldAll).toBeDisabled();
});

test("whoever may change a copy extends its dates, which only move later", async ({
  page,
}) => {
  // given: a copy being read, open for four more weeks and deleted in about three months
  await aCopyRead(page, "ReadingExtend");

  // when: its dates are to be extended
  await copyTools(page).click();
  await page.locator(".tools-menu").getByRole("button", { name: "Extend dates…" }).click();
  const extending = page.getByRole("dialog", { name: "Extend the dates" });
  const extend = extending.getByRole("button", { name: "Extend", exact: true });

  // then: nothing is changed until something is chosen
  await expect(extend).toBeDisabled();

  // when: it is opened 30 days more and kept a year more
  await extending
    .getByRole("group", { name: "Open for feedback" })
    .getByRole("button", { name: "30 days more" })
    .click();
  await extending
    .getByRole("group", { name: "Deleted with its comments" })
    .getByRole("button", { name: "A year more" })
    .click();
  const asked = page.waitForRequest(
    (sent) => sent.method() === "PUT" && sent.url().endsWith("/times"),
  );
  await extend.click();

  // then: later times are asked for, closing before the copy is deleted
  const times = (await asked).postDataJSON();
  const days = (moment: string) =>
    (Date.parse(moment) - Date.now()) / 86_400_000;
  expect(days(times.open_until)).toBeGreaterThan(55);
  expect(days(times.deleted_on)).toBeGreaterThan(450);
  // and: the copy is read with them
  await expect(extending).toBeHidden();
  await expect(switcher(page).locator(".when")).toContainText("open until");
});

test("a copy kept for good offers no deletion to extend", async ({ page }) => {
  // given: the older copy, closed and kept for good, being read
  await aReadingView(page, "ReadingExtendKept");
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /First draft, part one/ })
    .click();

  // when: its dates are to be extended
  await copyTools(page).click();
  await page.locator(".tools-menu").getByRole("button", { name: "Extend dates…" }).click();
  const extending = page.getByRole("dialog", { name: "Extend the dates" });

  // then: it may be opened again, but its deletion has nothing later to go to
  await expect(
    extending.getByRole("group", { name: "Open for feedback" }),
  ).toBeVisible();
  await expect(
    extending.getByRole("group", { name: "Deleted with its comments" }),
  ).toHaveCount(0);
  await expect(extending).toContainText("Kept for good, with its comments.");
});

/// A draft written through the API on the copy being read, saying one plain sentence.
/// Drafts in the copy being read, asking again while the comments have not heard of the copy yet, as the client does.
/// Waits until the drafts' list shows it, as a page reloaded next reads the list, which catches up a moment after.
async function aDraftOn(page: Page, place: object, saying: string) {
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  let answered = "";
  await expect
    .poll(
      async () => {
        const drafted = await page.request.post(`${API}/comments`, {
          data: {
            about: { kind: "reading_copy", reading_copy: copy, place },
            text: [
              { kind: "paragraph", runs: [{ kind: "text", text: saying }] },
            ],
          },
        });
        answered = await drafted.text();
        if (drafted.status() === 201) {
          draftsMade.set(page, [
            ...(draftsMade.get(page) ?? []),
            JSON.parse(answered).id,
          ]);
        }
        return drafted.status() === 409 &&
          answered.includes("comments-reading-copy-unknown")
          ? "not heard of yet"
          : drafted.status();
      },
      { message: answered },
    )
    .toBe(201);
  await draftsListed(page, copy);
}

/// The first section of the copy being read, as it was frozen.
async function aSectionOfTheCopy(page: Page) {
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const read = await (
    await page.request.get(`${API}/readings/copies/${copy}`)
  ).json();

  return read.contents.parts.find(
    (part: { kind: string }) => part.kind === "section",
  ).section as string;
}

test("a copy's comments list your drafts, each with what it is about, and one deleted is gone", async ({
  page,
}) => {
  // given: a copy being read, its comments closed where it and the contents do not both fit beside the text
  await aCopyRead(page, "ReadingDrafts");
  await expect(commentsTab(page)).toHaveAttribute("aria-expanded", "false");

  // when: the comments are opened
  await commentsTab(page).click();

  // then: there are no drafts yet
  await expect(commentsColumn(page)).toBeVisible();
  await expect(
    commentsColumn(page).getByRole("region", { name: "Your drafts" }),
  ).toHaveCount(0);

  // when: drafts are written on the whole copy and on its section
  await aDraftOn(page, { kind: "whole" }, "The ending lands.");
  await aDraftOn(
    page,
    { kind: "section", section: await aSectionOfTheCopy(page) },
    "Morning drags a little.",
  );
  await page.reload();

  // then: they are listed as your drafts, which only you see, each saying what it is about
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  await expect(drafts).toContainText("Your drafts · 2");
  await expect(drafts).toContainText("only you see these");
  await expect(drafts.locator(".note")).toHaveCount(2);
  await expect(drafts.locator(".note").first()).toContainText(
    "On the whole copy",
  );
  await expect(drafts.locator(".note").first()).toContainText(
    "The ending lands.",
  );
  await expect(drafts.locator(".note").nth(1)).toContainText("On “Morning”");

  // when: the first is deleted
  await drafts
    .locator(".note")
    .first()
    .getByRole("button", { name: "Delete this draft" })
    .click();

  // then: only the other is left, even when the page is read again
  await expect(drafts.locator(".note")).toHaveCount(1);
  await page.reload();
  await expect(
    commentsColumn(page).getByRole("region", { name: "Your drafts" }),
  ).toContainText("Morning drags a little.");
});

test("the live work has no comments column, as comments are given on a copy", async ({
  page,
}) => {
  // given: a project's live work being read
  await aReadingView(page, "ReadingLiveNoComments");

  // expect: no comments beside it, nor a tab to open it
  await expect(commentsTab(page)).toHaveCount(0);
});

test("a copy's contents and its comments never lie over each other, however wide either is drawn", async ({
  page,
}) => {
  // given: a copy being read on a wide window, with its contents and its comments open
  await page.setViewportSize({ width: 1440, height: 800 });
  await aCopyRead(page, "ReadingDrawersApart");
  const contentsPane = page.getByRole("complementary", { name: "Contents" });
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  await expect(contentsPane).toBeVisible();
  await expect(commentsColumn(page)).toBeVisible();

  // when: the comments are drawn far over to the left
  const handle = page.getByRole("separator", { name: "Resize the comments" });
  const at = (await handle.boundingBox())!;
  const y = at.y + Math.min(at.height / 2, 200);
  await page.mouse.move(at.x + at.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(at.x - 400, y, { steps: 4 });
  await page.mouse.move(at.x - 900, y, { steps: 4 });
  await page.mouse.up();

  // then: it stops short of the contents, leaving some of the page in sight between them
  const left = (await contentsPane.boundingBox())!;
  const right = (await commentsColumn(page).boundingBox())!;
  expect(left.x + left.width, "the drawers never overlap").toBeLessThanOrEqual(
    right.x - 160,
  );
});

/// A copy being read, its comments open.
async function aCopysComments(page: Page, named: string) {
  await aCopyRead(page, named);
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  await expect(commentsColumn(page)).toBeVisible();
}

const commentField = (page: Page) =>
  commentsColumn(page).getByRole("textbox", { name: "Your comment" });

/// The comments on the copy being read, as the server keeps it: what was submitted, then your drafts.
/// It waits until the server keeps as many as are awaited, since a draft is shown before it is kept.
async function draftsKept(page: Page, awaited: number) {
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  let kept: { text: unknown; about: unknown }[] = [];
  await expect
    .poll(async () => {
      kept = [];
      for (const route of ["on", "drafts"]) {
        const listed = await page.request.get(
          `${API}/comments/${route}?subjects=reading_copy:${copy}`,
        );
        expect(listed.ok(), await listed.text()).toBe(true);
        kept.push(...(await listed.json()));
      }

      return kept.length;
    })
    .toBe(awaited);

  return kept;
}

test("a comment on the whole copy is written with bold, italics and paragraphs, and kept as a draft", async ({
  page,
}) => {
  // given: a copy's comments, a comment begun on the whole copy
  await aCopysComments(page, "ReadingCommentWhole");
  await commentsColumn(page)
    .getByRole("button", { name: "Comment on the whole copy" })
    .click();
  await expect(
    commentsColumn(page).getByRole("region", { name: "A new draft" }),
  ).toContainText("On the whole copy");
  const save = commentsColumn(page).getByRole("button", { name: "Save the draft" });

  // expect: nothing said cannot be saved
  await expect(save).toBeDisabled();

  // when: a sentence is written with a word in bold and one in italics, and a second paragraph
  await commentField(page).click();
  await page.keyboard.type("The ending ");
  await page.keyboard.press("ControlOrMeta+B");
  await page.keyboard.type("lands");
  await page.keyboard.press("ControlOrMeta+B");
  await page.keyboard.type(", ");
  await commentsColumn(page).getByRole("button", { name: "Italic" }).click();
  await page.keyboard.type("truly");
  await commentsColumn(page).getByRole("button", { name: "Italic" }).click();
  await page.keyboard.type(".");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Keep it.");
  await save.click();

  // then: it is listed as your draft, drawn as written
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  await expect(drafts.locator(".note")).toHaveCount(1);
  await expect(drafts.locator(".note strong")).toHaveText("lands");
  await expect(drafts.locator(".note em")).toHaveText("truly");
  await expect(drafts.locator(".note .comment p")).toHaveText([
    "The ending lands, truly.",
    "Keep it.",
  ]);
  // and: kept on the server as blocks and runs, about the whole copy
  const [kept] = await draftsKept(page, 1);
  expect(kept.about).toMatchObject({
    kind: "reading_copy",
    place: { kind: "whole" },
  });
  expect(kept.text).toEqual([
    {
      kind: "paragraph",
      runs: [
        { kind: "text", text: "The ending " },
        { kind: "text", text: "lands", strong: true },
        { kind: "text", text: ", " },
        { kind: "text", text: "truly", emphasis: true },
        { kind: "text", text: "." },
      ],
    },
    { kind: "paragraph", runs: [{ kind: "text", text: "Keep it." }] },
  ]);
});

test("a link is set on what is selected, and an address that leads nowhere safe is refused", async ({
  page,
}) => {
  // given: a comment begun with a word to link
  await aCopysComments(page, "ReadingCommentLink");
  await commentsColumn(page)
    .getByRole("button", { name: "Comment on the whole copy" })
    .click();
  await commentField(page).click();
  await page.keyboard.type("See here");
  await page.keyboard.press("Shift+ArrowLeft");
  await page.keyboard.press("Shift+ArrowLeft");
  await page.keyboard.press("Shift+ArrowLeft");
  await page.keyboard.press("Shift+ArrowLeft");

  // when: a script is given as the address
  await commentsColumn(page).getByRole("button", { name: "Link" }).click();
  const address = commentsColumn(page).getByRole("textbox", {
    name: "Address of the link",
  });
  await address.fill("javascript:alert(1)");
  await address.press("Enter");

  // then: it is refused
  await expect(commentsColumn(page).getByRole("alert")).toHaveText(
    "Only web addresses and email addresses can be links.",
  );

  // when: a web address is given without its scheme
  await address.fill("example.org/notes");
  await address.press("Enter");
  await commentsColumn(page).getByRole("button", { name: "Save the draft" }).click();

  // then: the word links to it as a web address
  await expect(
    commentsColumn(page).locator(".drafts .note a", { hasText: "here" }),
  ).toHaveAttribute("href", "https://example.org/notes");
  const [kept] = await draftsKept(page, 1);
  expect(kept.text).toEqual([
    {
      kind: "paragraph",
      runs: [
        { kind: "text", text: "See " },
        { kind: "text", text: "here", link: "https://example.org/notes" },
      ],
    },
  ]);
});

test("a draft is changed in place, its formatting kept, and Escape leaves it as it was", async ({
  page,
}) => {
  // given: a draft with a word in bold
  await aCopysComments(page, "ReadingCommentChange");
  await aDraftOn(page, { kind: "whole" }, "First thought.");
  await page.reload();
  const note = commentsColumn(page).locator(".drafts .note");
  await expect(note).toContainText("First thought.");

  // when: it is changed, and Escape pressed
  await note.getByRole("button", { name: "Change this draft" }).click();
  await expect(commentField(page)).toHaveText("First thought.");
  await commentField(page).press("End");
  await page.keyboard.type(" Not this.");
  await page.keyboard.press("Escape");

  // then: it is as it was
  await expect(note.locator(".comment")).toHaveText("First thought.");

  // when: it is changed again and saved
  await note.getByRole("button", { name: "Change this draft" }).click();
  await commentField(page).press("End");
  await page.keyboard.type(" Second thought.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: it says the new words, even when the page is read again
  await expect(note.locator(".comment")).toHaveText(
    "First thought. Second thought.",
  );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await expect
    .poll(
      async () =>
        JSON.stringify(
          await (
            await page.request.get(`${API}/comments/drafts?subjects=reading_copy:${copy}`)
          ).json(),
        ),
      { message: "the drafts' list is kept by a listener, and catches up a moment after a change" },
    )
    .toContain("Second thought.");
  await page.reload();
  await expect(commentsColumn(page).locator(".drafts .note .comment")).toHaveText(
    "First thought. Second thought.",
  );
});

test("what is pasted into a comment keeps only what a comment can hold", async ({
  page,
}) => {
  // given: a comment begun
  await aCopysComments(page, "ReadingCommentPaste");
  await commentsColumn(page)
    .getByRole("button", { name: "Comment on the whole copy" })
    .click();
  await commentField(page).click();

  // when: markup is pasted, a heading, words in bold, a script's link and an image among it
  await commentField(page).evaluate((field) => {
    const data = new DataTransfer();
    data.setData(
      "text/html",
      '<h1>Loud</h1><p>Very <b>bold</b> <a href="javascript:alert(1)">trap</a></p><img src=x onerror=alert(1)>',
    );
    data.setData("text/plain", "Loud Very bold trap");
    field.dispatchEvent(
      new ClipboardEvent("paste", {
        clipboardData: data,
        bubbles: true,
        cancelable: true,
      }),
    );
  });

  // then: the heading is a paragraph of its words, the bold is kept, and neither the script's link nor the image is
  await expect(commentField(page).locator("p")).toHaveText([
    "Loud",
    "Very bold trap",
  ]);
  await expect(commentField(page).locator("strong")).toHaveText("bold");
  await expect(commentField(page).locator("h1, img, a")).toHaveCount(0);
});

test("a comment holds lists begun as they are typed, broken lines, and undoes what was typed", async ({
  page,
}) => {
  // given: a comment begun
  await aCopysComments(page, "ReadingCommentLists");
  await commentsColumn(page)
    .getByRole("button", { name: "Comment on the whole copy" })
    .click();
  await commentField(page).click();

  // when: a list is typed as one, left by an empty item, a numbered one after it, and a line broken
  await page.keyboard.type("- first");
  await page.keyboard.press("Enter");
  await page.keyboard.type("second");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await page.keyboard.type("1. one");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Line");
  await page.keyboard.press("Shift+Enter");
  // and: after a pause, more typed and undone, as typing close together is undone together
  await page.waitForTimeout(700);
  await page.keyboard.type("broken, oops");
  await page.keyboard.press("ControlOrMeta+Z");
  await commentsColumn(page).getByRole("button", { name: "Save the draft" }).click();

  // then: it is kept as two lists and a paragraph with its line broken, without what was undone
  await expect(commentsColumn(page).locator(".drafts .note ul li")).toHaveText([
    "first",
    "second",
  ]);
  const [kept] = await draftsKept(page, 1);
  expect(kept.text).toEqual([
    {
      kind: "list",
      ordered: false,
      items: [
        [{ kind: "text", text: "first" }],
        [{ kind: "text", text: "second" }],
      ],
    },
    { kind: "list", ordered: true, items: [[{ kind: "text", text: "one" }]] },
    {
      kind: "paragraph",
      runs: [{ kind: "text", text: "Line" }, { kind: "break" }],
    },
  ]);
});

/// A copy of a written work being read, its section and scenes there to be commented on.
async function aCopyOfAWorkWritten(page: Page, named: string) {
  await aWorkWritten(page, named);
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
}

/// The guests who joined a copy, as answered, none by default.
async function joinedAnswered(page: Page, joined: object[] = []) {
  await page.route(
    (url) => url.pathname === "/api/guests",
    (route) => route.fulfill({ json: joined }),
  );
}

/// Opens the comments beside the text, where it is closed.
async function commentsOpened(page: Page) {
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
}

test("a copy nobody reads yet says so to its owner in its empty column, points to comments for the readers, and is shared from there", async ({
  page,
}) => {
  // given: an owner reading a copy nobody is invited to and no guest joined
  await linksAnswered(page, []);
  await joinedAnswered(page);
  await aCopyReadAs(page, "ReadingNobodyReads", "owner");
  await commentsOpened(page);

  // then: its empty column says nobody reads it yet, and how to leave comments for the readers first
  const nobody = commentsColumn(page).locator(".nobody-reads");
  await expect(nobody.getByRole("heading")).toHaveText("Nobody reads this copy yet");
  await expect(nobody).toContainText("Select a passage, choose Comment, then The readers.");

  // when: sharing it is asked for there
  await nobody.getByRole("button", { name: "Share…" }).click();

  // then: the copy's links open, as from its menu
  await expect(linksDialog(page)).toBeVisible();

  // when: they are closed again
  await linksDialog(page).getByRole("button", { name: "Close dialog" }).click();

  // then: the column still points to sharing it
  await expect(linksDialog(page)).toHaveCount(0);
  await expect(nobody.getByRole("button", { name: "Share…" })).toBeVisible();
});

test("once a link to a copy stands, its empty column only says nothing is said about it yet", async ({
  page,
}) => {
  // given: an owner reading a copy a link to which stands
  await linksAnswered(page, [aLink(1)]);
  await joinedAnswered(page);
  await aCopyReadAs(page, "ReadingSomebodyInvited", "owner");
  await commentsOpened(page);

  // then: its empty column says only that nothing is said yet
  await expect(commentsColumn(page).locator(".nothing-yet")).toHaveText(
    "Nothing said about this copy yet.",
  );
  await expect(commentsColumn(page).locator(".nobody-reads")).toHaveCount(0);
});

test("for a reader member, a copy nobody reads yet only says nothing is said about it yet", async ({
  page,
}) => {
  // given: a reader member reading a copy nobody is invited to
  await linksAnswered(page, []);
  await joinedAnswered(page);
  await aCopyReadAs(page, "ReadingNobodyReadsReader", "reader");
  await commentsOpened(page);

  // then: the empty column says only that nothing is said yet
  await expect(commentsColumn(page).locator(".nothing-yet")).toHaveText(
    "Nothing said about this copy yet.",
  );
  await expect(commentsColumn(page).locator(".nobody-reads")).toHaveCount(0);
});

test("comments a guest gave is marked as a guest's", async ({ page }) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingGuestMarked");
  const copy = new URL(page.url()).pathname.split("/").pop();
  // and: Priya's comments given on it, as a guest, and the reader's own
  await page.route(
    (url) => url.pathname === "/api/comments/on",
    (route) =>
      route.fulfill({
        json: [
          {
            id: "comment_priya",
            about: { kind: "reading_copy", reading_copy: copy, place: { kind: "whole" } },
            text: [{ kind: "paragraph", runs: [{ kind: "text", text: "Lovely boats." }] }],
            draft: false,
            by_you: false,
            written_by: "Priya",
            by_a_guest: true,
            written_at: "2026-12-03T10:00:00Z",
            submitted_at: "2026-12-03T10:05:00Z",
          },
          {
            id: "comment_yours",
            about: { kind: "reading_copy", reading_copy: copy, place: { kind: "whole" } },
            text: [{ kind: "paragraph", runs: [{ kind: "text", text: "Mine." }] }],
            draft: false,
            by_you: true,
            written_at: "2026-12-03T10:00:00Z",
            submitted_at: "2026-12-03T10:05:00Z",
          },
        ],
      }),
  );

  // when: the copy's comments are read
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }

  // then: Priya's piece is marked as a guest's, and the reader's own is not
  const priyas = commentsColumn(page).locator('.note[data-comments="comment_priya"]');
  await expect(priyas.locator(".who b")).toHaveText("Priya");
  await expect(priyas.locator(".guest-mark")).toHaveText("Guest");
  await expect(
    commentsColumn(page).locator('.note[data-comments="comment_yours"] .guest-mark'),
  ).toHaveCount(0);
});

test("a comment whose words went with its writer keeps its place, its replies still read", async ({
  page,
}) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingErased");
  const copy = new URL(page.url()).pathname.split("/").pop();
  // and: a comment given on it whose words were erased, Lena's reply on it, and a reply erased too
  const wrote = (text: string) => [{ kind: "paragraph", runs: [{ kind: "text", text }] }];
  await page.route(
    (url) => url.pathname === "/api/comments/on",
    (route) => {
      const subjects = new URL(route.request().url()).searchParams.get("subjects") ?? "";
      const at = { written_at: "2026-12-03T10:00:00Z", submitted_at: "2026-12-03T10:05:00Z" };
      if (subjects.startsWith("comment:")) {
        return route.fulfill({
          json: [
            {
              id: "comment_lenas",
              about: { kind: "comment", comment: "comment_erased" },
              text: wrote("Still a fair point."),
              draft: false,
              by_you: false,
              written_by: "Lena",
              ...at,
            },
            {
              id: "comment_erased_reply",
              about: { kind: "comment", comment: "comment_erased" },
              text: [],
              draft: false,
              by_you: false,
              erased: true,
              ...at,
            },
          ],
        });
      }

      return route.fulfill({
        json: [
          {
            id: "comment_erased",
            about: { kind: "reading_copy", reading_copy: copy, place: { kind: "whole" } },
            text: [],
            draft: false,
            by_you: false,
            erased: true,
            replies: 2,
            ...at,
          },
        ],
      });
    },
  );

  // when: the copy's comments are read
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }

  // then: the comment is in its place, saying only that it was deleted, naming nobody
  const erased = commentsColumn(page).locator('.note[data-comments="comment_erased"]');
  await expect(erased.locator(".comment").first()).toHaveText("Comment deleted");
  await expect(erased.locator(".who b").first()).toHaveText("Deleted");

  // when: its replies are opened
  const thread = erased.getByRole("region", { name: "Replies" });
  await thread.getByRole("button", { name: "2 replies" }).click();

  // then: Lena's reply reads as she wrote it, and offers a reply to it
  const lenas = thread.locator('.reply[data-comments="comment_lenas"]');
  await expect(lenas.locator(".comment")).toHaveText("Still a fair point.");
  await expect(lenas.getByRole("button", { name: "Reply to this reply" })).toBeVisible();
  // and: the reply erased says only that it was deleted, offering nothing to reply to
  const erasedReply = thread.locator('.reply[data-comments="comment_erased_reply"]');
  await expect(erasedReply.locator(".comment")).toHaveText("Comment deleted");
  await expect(erasedReply.locator(".who b")).toHaveText("Deleted");
  await expect(erasedReply.getByRole("button", { name: "Reply to this reply" })).toHaveCount(0);
});

test("a section or a scene of a copy is commented on from the text, the comments opening for it", async ({
  page,
}) => {
  // given: a copy of a written work, its comments closed
  await aCopyOfAWorkWritten(page, "ReadingCommentHere");
  await expect(commentsTab(page)).toHaveAttribute("aria-expanded", "false");

  // when: its first section is commented on from beside its heading
  const morning = work(page).locator(".section-head", {
    has: page.getByRole("heading", { name: "Morning", exact: true }),
  });
  await morning.hover();
  await morning.getByRole("button", { name: "Comment on “Morning”" }).click();

  // then: the comments opens on a new draft about that section
  const drafting = commentsColumn(page).getByRole("region", { name: "A new draft" });
  await expect(drafting).toContainText("On “Morning”");
  await page.keyboard.type("The opening drags.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // when: the first scene is commented on from beside it
  const firstScene = work(page).locator(".scene").first();
  await firstScene.hover();
  await firstScene
    .getByRole("button", { name: "Comment on this scene" })
    .click();
  await expect(drafting).toContainText("On a scene in “Morning”");
  await page.keyboard.type("Lovely boats.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: both are your drafts, each about what it was begun on
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  await expect(drafts.locator(".note .on")).toHaveText([
    "On “Morning”",
    "On a scene in “Morning”",
  ]);
  const kept = await draftsKept(page, 2);
  expect(kept.map((draft) => draft.about)).toEqual([
    {
      kind: "reading_copy",
      reading_copy: expect.any(String),
      place: { kind: "section", section: expect.any(String) },
    },
    {
      kind: "reading_copy",
      reading_copy: expect.any(String),
      place: { kind: "scene", scene: expect.any(String) },
    },
  ]);
});

test("on the live work a scene offers a comment, which first asks to make a copy for it, and nothing is made when put off", async ({
  page,
}) => {
  // given: a written work's live work being read
  await aWorkWritten(page, "ReadingLiveCommentHere");
  await openTheReadingView(page);
  await expect(work(page)).toContainText("Hedy counted them from the wall.");

  // when: a scene is commented on
  await work(page)
    .getByRole("button", { name: "Comment on this scene" })
    .first()
    .click();

  // then: it asks first to make a copy of the whole work, open 30 days and deleted after 90
  const asked = madeForTheComment(page);
  await expect(asked).toContainText("On a scene in");
  await expect(
    asked.getByRole("textbox", { name: "Name of the copy" }),
  ).toHaveValue(/^Reading copy, /);
  await expect(asked).toContainText("30 days, until");
  await expect(asked).toContainText("after 90 days, on");

  // when: it is put off
  await asked.getByRole("button", { name: "Cancel" }).click();

  // then: nothing is made
  await expect(asked).toHaveCount(0);
  await copiesListed(page, []);
  await expect(page).toHaveURL(/\/read$/);
});

test("a passage selected in a copy is commented on from the offer beside it", async ({
  page,
}) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingCommentPassage");

  // when: a word is chosen by double-clicking it
  await work(page).getByText("The boats came in").dblclick();

  // then: commenting on it is offered
  const offer = work(page).getByRole("button", {
    name: "Comment",
    exact: true,
  });
  await expect(offer).toBeVisible();

  // when: the chosen word is clicked again, which lets the selection go
  const word = await page.evaluate(() => {
    const box = window.getSelection()!.getRangeAt(0).getBoundingClientRect();

    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  });
  await page.mouse.click(word.x, word.y);

  // then: the offer goes with it
  await expect(offer).toHaveCount(0);

  // when: a stretch is selected and commented on
  await selecting(page, "came in", "one by one");
  await offer.click();

  // then: the comments opens on a draft about that passage, quoting it
  const drafting = commentsColumn(page).getByRole("region", { name: "A new draft" });
  await expect(drafting.locator(".quote")).toHaveText("“came in one by one”");
  await page.keyboard.type("Lovely rhythm.");
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect(commentsColumn(page).locator(".drafts .note .quote")).toHaveText(
    "“came in one by one”",
  );
  // and: it is kept as a stretch of the scene's first block, counted in characters
  const [kept] = await draftsKept(page, 1);
  expect(kept.about).toEqual({
    kind: "reading_copy",
    reading_copy: expect.any(String),
    place: {
      kind: "passage",
      scene: expect.any(String),
      block_path: [0],
      from: 10,
      to: 28,
      quote: "came in one by one",
    },
  });
  // and: nothing is offered once the selection is gone
  await expect(offer).toHaveCount(0);

  // when: german is chosen
  await page.getByRole("combobox", { name: "Language" }).selectOption("de");

  // then: the passage is quoted as german quotes it
  await expect(
    page.locator(".reading-comments .drafts .note .quote"),
  ).toHaveText("„came in one by one“");
});

/// Comments for the readers drafted answered as the server will once it keeps them: a draft of a comment for the readers, as it was asked for.
async function forTheReadersDrafted(page: Page) {
  const asked: { about: unknown; text: unknown }[] = [];
  await page.route(
    (url) => url.pathname === "/api/comments",
    (route) => {
      const body = route.request().postDataJSON();
      if (body.visibility !== "readers") {
        return route.fallback();
      }
      asked.push(body);
      return route.fulfill({
        json: {
          id: `comment_for_the_readers_${asked.length}`,
          about: body.about,
          visibility: "readers",
          text: body.text,
          draft: true,
          by_you: true,
          written_at: "2026-12-17T10:00:00Z",
        },
      });
    },
  );

  return asked;
}

test("an author comments on a passage for the readers, chosen in the new draft, drafted to be submitted for every reader", async ({
  page,
}) => {
  // given: a copy of a written work, comments for the readers answered as drafted
  await aCopyOfAWorkWritten(page, "ReadingForTheReadersPassage");
  const asked = await forTheReadersDrafted(page);

  // when: a stretch is selected
  await selecting(page, "came in", "one by one");

  // then: only a comment is offered
  await expect(
    work(page).getByRole("button", { name: "Comment", exact: true }),
  ).toBeVisible();
  await expect(work(page).getByRole("button", { name: "Comment for the readers", exact: true })).toHaveCount(0);

  // when: the comment is begun
  await work(page).getByRole("button", { name: "Comment", exact: true }).click();

  // then: a new draft opens on the passage, seen by the members unless the readers are chosen
  const drafting = commentsColumn(page).getByRole("region", { name: "A new draft" });
  await expect(drafting.locator(".quote")).toHaveText("“came in one by one”");
  const seenBy = drafting.getByRole("group", { name: "Seen by" });
  await expect(seenBy.getByRole("button", { name: "The members" })).toHaveAttribute("aria-pressed", "true");
  await expect(drafting).not.toHaveClass(/for-the-readers/);
  await expect(
    commentsColumn(page).getByRole("textbox", { name: "Your comment" }),
  ).toBeFocused();

  // when: the readers are chosen
  await seenBy.getByRole("button", { name: "The readers" }).click();

  // then: it says every reader will see it, in the readers' colour
  await expect(seenBy.getByRole("button", { name: "The readers" })).toHaveAttribute("aria-pressed", "true");
  await expect(drafting).toContainText("Every reader of this copy sees it once submitted");
  await expect(drafting).toHaveClass(/for-the-readers/);

  // when: it is written and saved
  await commentsColumn(page).getByRole("textbox", { name: "Your comment" }).click();
  await page.keyboard.type("Too slow?");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: it is drafted for the readers on the passage
  await expect.poll(() => asked.length).toBe(1);
  expect(asked[0].about).toMatchObject({
    kind: "reading_copy",
    place: { kind: "passage", quote: "came in one by one" },
  });
  // and: it waits with the drafts, naming the readers as who sees it, the button submitting it as a comment
  const drafts = commentsColumn(page).locator(".drafts");
  await expect(drafts.locator(".note.for-the-readers .seen-mark")).toHaveText("The readers");
  await expect(drafts.locator(".submit")).toHaveText("Submit 1 comment");
  await expect(drafts).toContainText(
    "Every reader of this copy sees those for the readers, guests too.",
  );
});

test("a member comments on a passage for themselves alone, chosen in the new draft, grey and dashed", async ({
  page,
}) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingOnlyMe");

  // when: a stretch is selected and a comment begun on it
  await selecting(page, "came in", "one by one");
  await work(page).getByRole("button", { name: "Comment", exact: true }).click();

  // then: the draft offers the members, the readers and only me
  const drafting = commentsColumn(page).getByRole("region", { name: "A new draft" });
  const seenBy = drafting.getByRole("group", { name: "Seen by" });
  await expect(seenBy.getByRole("button")).toHaveText(["The members", "The readers", "Only me"]);

  // when: only me is chosen
  await seenBy.getByRole("button", { name: "Only me" }).click();

  // then: it says only its writer sees it, grey and dashed
  await expect(seenBy.getByRole("button", { name: "Only me" })).toHaveAttribute("aria-pressed", "true");
  await expect(drafting).toContainText("Only you see it, even once submitted.");
  await expect(drafting).toHaveClass(/only-me/);

  // when: it is written and saved
  await commentsColumn(page).getByRole("textbox", { name: "Your comment" }).click();
  await page.keyboard.type("Check the tides.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: the server keeps it as a draft for its writer alone on the passage
  const copy = new URL(page.url()).pathname.split("/").pop();
  await expect
    .poll(async () =>
      (
        await (
          await page.request.get(`${API}/comments/drafts?subjects=reading_copy:${copy}`)
        ).json()
      ).map((draft: { visibility: string; about: { place: { quote?: string } } }) => [
        draft.visibility,
        draft.about.place.quote,
      ]),
    )
    .toEqual([["private", "came in one by one"]]);
  // and: it waits with the drafts, naming only me as who sees it
  const drafts = commentsColumn(page).locator(".drafts");
  await expect(drafts.locator(".note.only-me .seen-mark")).toHaveText("Only me");

  // when: submitting is asked for
  await drafts.locator(".submit").click();

  // then: the question says only its writer will see it
  const asked = page.getByRole("dialog", { name: "Submit your feedback?" });
  await expect(asked).toContainText("Only you see your comment marked Only me, even once submitted.");

  // when: it is submitted
  await asked.getByRole("button", { name: "Submit 1 comment" }).click();

  // then: it is given, still named as seen only by you
  const given = commentsColumn(page).getByRole("region", { name: "Comments given" });
  await expect(given.locator(".note.only-me .seen-mark")).toHaveText("Only me");
  await expect(given).toContainText("Check the tides.");
});

test("its writer changes who sees a comment given, either way, until someone else replied", async ({
  page,
}) => {
  // given: a comment given on a copy, seen by the members
  await aCopyOfAWorkWritten(page, "ReadingSeenByChanged");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(page, { kind: "whole" }, "Check the tides.");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await page.reload();
  await commentsOpened(page);
  const note = commentsColumn(page)
    .getByRole("region", { name: "Comments given" })
    .locator(".note");
  const seenBy = note.getByRole("combobox", { name: "Seen by" });

  // then: its writer finds who sees it, offered every way a new draft offers
  await expect(seenBy.locator("option")).toHaveText(["The members", "The readers", "Only me"]);
  await expect(seenBy).toHaveValue("members");

  // when: only me is chosen
  await seenBy.selectOption({ label: "Only me" });

  // then: the comment is seen only by its writer, grey and dashed, and the server keeps it so
  await expect(note).toHaveClass(/only-me/);
  await expect(note.locator(".seen-mark")).toHaveText("Only me");
  await expect
    .poll(async () =>
      (
        await (await page.request.get(`${API}/comments/on?subjects=reading_copy:${copy}`)).json()
      ).map((piece: { visibility: string }) => piece.visibility),
    )
    .toEqual(["private"]);

  // when: someone else replied to it, told in its listing, as the suite's server knows nobody else to reply
  await page.route(
    (url) => url.pathname === "/api/comments/on",
    async (route) => {
      const response = await route.fetch();
      const listed = (await response.json()) as object[];
      return route.fulfill({
        response,
        json: listed.map((piece) => ({ ...piece, replied_to_by_others: true })),
      });
    },
  );
  await page.reload();
  await commentsOpened(page);

  // then: who sees it stays as it is, and says why
  await expect(seenBy).toBeDisabled();
  await expect(note).toContainText("Someone else replied, so who sees it stays as it is.");
});

test("an author comments on the whole copy for the readers, kept as seen by the readers", async ({
  page,
}) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingForTheReadersWhole");
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }

  // when: a comment on the whole copy is begun for the readers, written and saved
  await commentsColumn(page)
    .getByRole("button", { name: "Comment on the whole copy" })
    .click();
  await commentsColumn(page)
    .getByRole("group", { name: "Seen by" })
    .getByRole("button", { name: "The readers" })
    .click();
  await commentsColumn(page).getByRole("textbox", { name: "Your comment" }).click();
  await page.keyboard.type("Read it in one go, please.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: it waits among the drafts as one for the readers on the whole copy
  const drafts = commentsColumn(page).locator(".drafts");
  await expect(drafts.locator(".note.for-the-readers")).toContainText("Read it in one go, please.");
  await expect(drafts.locator(".submit")).toHaveText("Submit 1 comment");
  // and: the server keeps it as seen by the readers
  const copy = new URL(page.url()).pathname.split("/").pop();
  await expect
    .poll(
      async () =>
        (
          await (
            await page.request.get(`${API}/comments/drafts?subjects=reading_copy:${copy}`)
          ).json()
        ).map((draft: { visibility: string; about: { place: unknown } }) => [
          draft.visibility,
          draft.about.place,
        ]),
      { message: "the drafts' list is kept by a listener, and catches up a moment after a draft is made" },
    )
    .toEqual([["readers", { kind: "whole" }]]);
  // and: commenting on the whole copy is offered again
  await expect(
    commentsColumn(page).getByRole("button", { name: "Comment on the whole copy" }),
  ).toBeVisible();
});

test("drafts for the members and for the readers are submitted together, the button counting every comment", async ({
  page,
}) => {
  // given: a copy of a written work, with a draft of a comment and one of a comment for the readers
  await aCopyOfAWorkWritten(page, "ReadingForTheReadersSubmit");
  const copy = new URL(page.url()).pathname.split("/").pop();
  const wrote = (text: string) => [{ kind: "paragraph", runs: [{ kind: "text", text }] }];
  const draft = (id: string, visibility: string, text: string) => ({
    id,
    about: { kind: "reading_copy", reading_copy: copy, place: { kind: "whole" } },
    visibility,
    text: wrote(text),
    draft: true,
    by_you: true,
    written_at: "2026-12-17T10:00:00Z",
  });
  const drafted = [
    draft("comment_comment", "members", "Slow start."),
    draft("comment_for_the_readers", "readers", "Read it in one go."),
  ];
  await page.route(
    (url) => url.pathname === "/api/comments/drafts",
    (route) => route.fulfill({ json: drafted }),
  );
  let submitted: string[] = [];
  await page.route(
    (url) => url.pathname === "/api/comments/submitted",
    (route) => {
      submitted = route.request().postDataJSON().drafts;
      return route.fulfill({
        json: drafted.map((each) => ({
          ...each,
          draft: false,
          submitted_at: "2026-12-17T10:05:00Z",
        })),
      });
    },
  );
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }

  // then: only the one for the readers is in their colour, and the button counts both
  const drafts = commentsColumn(page).locator(".drafts");
  await expect(drafts.locator(".note.for-the-readers")).toHaveCount(1);
  await expect(drafts.locator(".submit")).toHaveText("Submit 2 comments");

  // when: they are submitted
  await drafts.locator(".submit").click();
  const asking = page.getByRole("dialog", { name: "Submit your feedback?" });

  // then: the question tells who sees each, counted
  await expect(asking).toContainText("Once submitted, your comment is visible to everyone");
  await expect(asking).toContainText(
    "Every reader of this copy sees your comment for the readers, guests too.",
  );

  // when: it is confirmed
  await asking.getByRole("button", { name: "Submit 2 comments" }).click();

  // then: both are submitted together
  await expect.poll(() => submitted).toEqual(["comment_comment", "comment_for_the_readers"]);
  await expect(drafts).toHaveCount(0);
});

test("comments for the readers and for the members stand in one list, each naming who sees it, those for the readers no comments left to do", async ({
  page,
}) => {
  // given: a copy of a written work, with a comment for the readers left, a comment for the readers done, and a comment given
  await aCopyOfAWorkWritten(page, "ReadingForTheReadersGiven");
  const copy = new URL(page.url()).pathname.split("/").pop();
  const lastScene = await work(page).locator(".scene").last().getAttribute("data-scene");
  const given = (id: string, visibility: string, done: boolean, text: string, place: object) => ({
    id,
    about: { kind: "reading_copy", reading_copy: copy, place },
    visibility,
    text: [{ kind: "paragraph", runs: [{ kind: "text", text }] }],
    draft: false,
    by_you: false,
    written_by: visibility === "readers" ? "Ada" : "Hedy",
    written_at: "2026-12-17T10:00:00Z",
    submitted_at: "2026-12-17T10:05:00Z",
    done,
  });
  await page.route(
    (url) => url.pathname === "/api/comments/on",
    (route) =>
      route.fulfill({
        json: [
          given("comment_left", "readers", false, "Read this closely.", {
            kind: "passage",
            scene: lastScene,
            block_path: [0],
            from: 0,
            to: 9,
            quote: "Everybody",
          }),
          given("comment_settled", "readers", true, "Heard enough here.", { kind: "whole" }),
          given("comment_hedy", "members", false, "Slow start.", { kind: "whole" }),
        ],
      }),
  );
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }

  // then: every comment given stands in one list, those not done shown
  const given_ = commentsColumn(page).getByRole("region", { name: "Comments given" });
  await expect(commentsColumn(page).locator("section.given")).toHaveCount(1);
  await expect(given_.getByRole("heading")).toHaveText("Comments · 3");
  await expect(given_.getByRole("button", { name: "Not done · 2" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await expect(given_).toContainText("Read this closely.");
  await expect(given_).toContainText("Slow start.");
  // and: each names who sees it, the one for the readers in their colour
  const left = given_.locator('.note[data-comments="comment_left"]');
  await expect(left).toHaveClass(/for-the-readers/);
  await expect(left.locator(".seen-mark")).toHaveText("The readers");
  const hedys = given_.locator('.note[data-comments="comment_hedy"]');
  await expect(hedys).not.toHaveClass(/for-the-readers/);
  await expect(hedys.locator(".seen-mark")).toHaveText("The members");
  // and: the passage for the readers is painted in their colour, not as the members' comments
  await expect
    .poll(() => page.evaluate(() => CSS.highlights.get("comments-readers")?.size ?? 0))
    .toBe(1);
  expect(await page.evaluate(() => CSS.highlights.get("comments-given")?.size ?? 0)).toBe(0);
  // and: the comment for the readers on the last scene counts as nothing left to do in the contents
  await expect(contents(page).locator(".not-done")).toHaveCount(0);

  // when: those done are shown
  await given_.getByRole("button", { name: "Done · 1", exact: true }).click();

  // then: the one done shows instead
  await expect(given_).toContainText("Heard enough here.");
  await expect(given_).not.toContainText("Read this closely.");

  // when: the list is folded
  await given_.getByRole("button", { name: "Comments · 3" }).click();

  // then: only its heading is left
  await expect(given_.locator(".note")).toHaveCount(0);
  await expect(given_.getByRole("button", { name: "Comments · 3" })).toHaveAttribute(
    "aria-expanded",
    "false",
  );
});

test("the comments are narrowed to those seen by the readers, by the members or only by you, in the column and in the text", async ({
  page,
}) => {
  // given: a copy of a written work, a comment for the readers, one for the members and your own alone on the same passage
  await aCopyOfAWorkWritten(page, "ReadingSeenBy");
  const copy = new URL(page.url()).pathname.split("/").pop();
  const lastScene = await work(page).locator(".scene").last().getAttribute("data-scene");
  const given = (id: string, visibility: string, text: string) => ({
    id,
    about: {
      kind: "reading_copy",
      reading_copy: copy,
      place: { kind: "passage", scene: lastScene, block_path: [0], from: 0, to: 9, quote: "Everybody" },
    },
    visibility,
    text: [{ kind: "paragraph", runs: [{ kind: "text", text }] }],
    draft: false,
    by_you: false,
    written_by: visibility === "readers" ? "Ada" : "Hedy",
    written_at: "2026-12-17T10:00:00Z",
    submitted_at: "2026-12-17T10:05:00Z",
    done: false,
  });
  await page.route(
    (url) => url.pathname === "/api/comments/on",
    (route) =>
      route.fulfill({
        json: [
          given("comment_ada", "readers", "Read this closely."),
          given("comment_hedy", "members", "Slow start."),
          { ...given("comment_own", "private", "Check the tides."), by_you: true, written_by: "You" },
        ],
      }),
  );
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  const painted = (name: string) =>
    page.evaluate((name) => CSS.highlights.get(name)?.size ?? 0, name);

  // then: the column's head offers who the comments are seen by, anyone at first
  const seenBy = page.getByRole("combobox", { name: /^Seen by/ }).first();
  await expect(seenBy.locator("option")).toHaveText(["Anyone", "The readers", "The members", "Only me"]);
  await expect(seenBy).toHaveValue("");
  const given_ = commentsColumn(page).getByRole("region", { name: "Comments given" });
  await expect(given_.getByRole("heading")).toHaveText("Comments · 3");

  // when: those seen by the readers are chosen
  await seenBy.selectOption("readers");

  // then: only the one for the readers is listed and painted in the text
  await expect(given_.getByRole("heading")).toHaveText("Comments · 1");
  await expect(given_).toContainText("Read this closely.");
  await expect(given_).not.toContainText("Slow start.");
  await expect.poll(() => painted("comments-readers")).toBe(1);
  await expect.poll(() => painted("comments-given")).toBe(0);

  // when: those seen by the members are chosen
  await seenBy.selectOption("members");

  // then: only the one for the members is listed and painted in the text
  await expect(given_.getByRole("heading")).toHaveText("Comments · 1");
  await expect(given_).toContainText("Slow start.");
  await expect(given_).not.toContainText("Read this closely.");
  await expect.poll(() => painted("comments-readers")).toBe(0);
  await expect.poll(() => painted("comments-given")).toBe(1);
  await expect.poll(() => painted("comments-only-me")).toBe(0);

  // when: those seen only by you are chosen
  await seenBy.selectOption("only-me");

  // then: only your own is listed, named as seen only by you and painted grey in the text
  await expect(given_.getByRole("heading")).toHaveText("Comments · 1");
  await expect(given_).toContainText("Check the tides.");
  await expect(given_.locator(".note.only-me .seen-mark")).toHaveText("Only me");
  await expect.poll(() => painted("comments-only-me")).toBe(1);
  await expect.poll(() => painted("comments-given")).toBe(0);
});

test("an author comments on a section for the readers from its comment button, kept as seen by the readers there", async ({
  page,
}) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingForTheReadersHere");
  const morning = work(page).locator(".section-head", {
    has: page.getByRole("heading", { name: "Morning", exact: true }),
  });
  const button = morning.getByRole("button", { name: "Comment on “Morning”" });

  // when: the button beside its first heading is clicked
  await morning.hover();
  await button.click();

  // then: a new draft on the section is begun at once, no menu between
  const drafting = commentsColumn(page).getByRole("region", { name: "A new draft" });
  await expect(drafting).toContainText("On “Morning”");
  await expect(work(page).locator(".comment-here-menu")).toHaveCount(0);

  // when: the readers are chosen, and it is written and saved
  await drafting.getByRole("group", { name: "Seen by" }).getByRole("button", { name: "The readers" }).click();
  await commentsColumn(page).getByRole("textbox", { name: "Your comment" }).click();
  await page.keyboard.type("The storm comes back later.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: it is kept as seen by the readers on the section
  const copy = new URL(page.url()).pathname.split("/").pop();
  await expect
    .poll(async () =>
      (
        await (
          await page.request.get(`${API}/comments/drafts?subjects=reading_copy:${copy}`)
        ).json()
      ).map((draft: { visibility: string; about: { place: { kind: string } } }) => [
        draft.visibility,
        draft.about.place.kind,
      ]),
    )
    .toEqual([["readers", "section"]]);
  // and: the button is filled, as a draft lies there
  await expect(button).toHaveClass(/drafted/);
});

test("on a phone a scene's comment button begins a comment at once, who sees it chosen in the draft", async ({
  page,
}) => {
  // given: a copy of a written work, read on a phone
  await aCopyOfAWorkWritten(page, "ReadingForTheReadersHerePhone");
  await page.setViewportSize({ width: 390, height: 844 });
  await page.reload();
  const firstScene = work(page).locator(".scene").first();

  // when: its comment button is tapped
  await firstScene.getByRole("button", { name: "Comment on this scene" }).click();

  // then: a new draft on the scene is begun, offering who sees it
  const drafting = commentsColumn(page).getByRole("region", { name: "A new draft" });
  await expect(drafting).toContainText("On a scene in “Morning”");
  await expect(drafting.getByRole("group", { name: "Seen by" })).toBeVisible();
});

/// The copy's comments answered as given: a guest's comment, a comment for the readers, and a member's comment,
/// each with its thread, the one for the readers holding a guest's reply where asked.
async function threadsAnswered(page: Page, aGuestRepliedToTheOneForTheReaders: boolean) {
  const copy = new URL(page.url()).pathname.split("/").pop();
  const at = { written_at: "2026-12-17T10:00:00Z", submitted_at: "2026-12-17T10:05:00Z" };
  const wrote = (text: string) => [{ kind: "paragraph", runs: [{ kind: "text", text }] }];
  const piece = (id: string, visibility: string, by: string, guest: boolean, text: string) => ({
    id,
    about: { kind: "reading_copy", reading_copy: copy, place: { kind: "whole" } },
    visibility,
    text: wrote(text),
    draft: false,
    by_you: false,
    written_by: by,
    by_a_guest: guest,
    replies: id === "comment_for_the_readers" && aGuestRepliedToTheOneForTheReaders ? 1 : 0,
    ...at,
  });
  await page.route(
    (url) => url.pathname === "/api/comments/on",
    (route) => {
      const subjects = new URL(route.request().url()).searchParams.get("subjects") ?? "";
      if (subjects === "comment:comment_for_the_readers" && aGuestRepliedToTheOneForTheReaders) {
        return route.fulfill({
          json: [
            {
              id: "comment_priyas_reply",
              about: { kind: "comment", comment: "comment_for_the_readers" },
              text: wrote("A little vague."),
              draft: false,
              by_you: false,
              written_by: "Priya",
              by_a_guest: true,
              ...at,
            },
          ],
        });
      }
      if (subjects.startsWith("comment:")) {
        return route.fulfill({ json: [] });
      }

      return route.fulfill({
        json: [
          piece("comment_priyas", "members", "Priya", true, "Lovely boats."),
          piece("comment_for_the_readers", "readers", "Otto", false, "Read this closely."),
          piece("comment_hedys", "members", "Hedy", false, "Slow start."),
        ],
      });
    },
  );
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
}

/// Begins a reply to a piece in the column, and answers with where it is written.
async function replyBegunTo(page: Page, piece: string) {
  const note = commentsColumn(page).locator(`.note[data-comments="${piece}"]`);
  await note.getByRole("button", { name: "Reply to this comment" }).click();

  return note.locator(".reply");
}

test("the reply field says where a guest reads the reply, and nothing where none does", async ({
  page,
}) => {
  // given: a copy, its comments holding a guest's comment, a comment for the readers nobody replied to yet, and a member's comment
  await aCopyOfAWorkWritten(page, "ReadingReplyReadBy");
  await threadsAnswered(page, false);

  // when: a reply to the guest's comment is begun
  const toPriya = await replyBegunTo(page, "comment_priyas");

  // then: it says that she reads it
  await expect(toPriya.locator(".read-by")).toHaveText(
    "Priya is a guest and reads your reply too.",
  );

  // when: replies to the comment for the readers and to the member's comment are begun
  const toTheOneForTheReaders = await replyBegunTo(page, "comment_for_the_readers");
  const toHedy = await replyBegunTo(page, "comment_hedys");

  // then: neither says anything, as no guest reads them
  await expect(toTheOneForTheReaders.getByRole("textbox")).toBeVisible();
  await expect(toTheOneForTheReaders.locator(".read-by")).toHaveCount(0);
  await expect(toHedy.getByRole("textbox")).toBeVisible();
  await expect(toHedy.locator(".read-by")).toHaveCount(0);
});

test("once a guest replied to a comment for the readers, the reply field says guests see a reply only where it names them", async ({
  page,
}) => {
  // given: a copy, its comment for the readers replied to by a guest
  await aCopyOfAWorkWritten(page, "ReadingReplyReadByNamed");
  await threadsAnswered(page, true);

  // when: a reply to the comment for the readers is begun
  const toTheOneForTheReaders = await replyBegunTo(page, "comment_for_the_readers");

  // then: it says guests see it only where it names them
  await expect(toTheOneForTheReaders.locator(".read-by")).toHaveText(
    "Guests reading this copy see your reply only where you name them with @.",
  );
});

test("a passage in a figure's caption is commented on like one in the text", async ({
  page,
}) => {
  // given: a copy of a written work whose first scene ends in a figure with a caption
  await page.route(
    (url) => /^\/api\/readings\/copies\/[^/]+$/.test(url.pathname),
    async (route) => {
      const answered = await route.fetch();
      const copy = await answered.json();
      const first = copy.contents.parts.find((part: { kind: string }) => part.kind === "scene");
      first.blocks.push({
        kind: "figure",
        asset: "asset_harbour",
        size: "medium",
        caption: "The harbour at dusk",
      });
      await route.fulfill({ response: answered, json: copy });
    },
  );
  await aCopyOfAWorkWritten(page, "ReadingCommentCaption");
  await expect(work(page).locator("figcaption")).toHaveText("The harbour at dusk");

  // when: words of the caption are selected
  await selecting(page, "harbour", "dusk");

  // then: commenting on them is offered, and the draft quotes them
  await work(page).getByRole("button", { name: "Comment", exact: true }).click();
  const drafting = commentsColumn(page).getByRole("region", { name: "A new draft" });
  await expect(drafting.locator(".quote")).toHaveText("“harbour at dusk”");
  await expect(commentField(page)).toBeFocused();
  await page.keyboard.type("Lovely picture.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // and: it is kept as a stretch of the figure, the block after the scene's paragraph
  const [kept] = await draftsKept(page, 1);
  expect(kept.about.place).toEqual({
    kind: "passage",
    scene: expect.any(String),
    block_path: [1],
    from: 4,
    to: 19,
    quote: "harbour at dusk",
  });
});

test("a passage selected across blocks is cut at the end of its first block", async ({
  page,
}) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingCommentAcross");

  // when: a stretch from one scene into the next is selected and commented on
  await selecting(page, "their lamps", "Hedy counted");
  await work(page)
    .getByRole("button", { name: "Comment", exact: true })
    .click();

  // then: the passage ends where its first block ends
  await expect(
    commentsColumn(page)
      .getByRole("region", { name: "A new draft" })
      .locator(".quote"),
  ).toHaveText("“their lamps swinging.”");
});

test("a passage commented on in the live work goes into a copy made for it, the draft kept there", async ({
  page,
}) => {
  // given: a written work's live work being read
  await aWorkWritten(page, "ReadingLivePassage");
  await openTheReadingView(page);
  await expect(work(page)).toContainText("The boats came in");

  // when: a passage is selected and commented on
  await selecting(page, "boats", "came");
  await work(page)
    .getByRole("button", { name: "Comment", exact: true })
    .click();
  const asked = madeForTheComment(page);
  await expect(asked.locator(".quote")).toHaveText("“boats came”");
  await asked
    .getByRole("textbox", { name: "Name of the copy" })
    .fill("For Lena");
  await asked.getByRole("textbox", { name: "Your comment" }).click();
  await page.keyboard.type("Which boats?");
  await asked
    .getByRole("button", { name: "Make the copy and keep the draft" })
    .click();

  // then: the copy is made and read, the draft kept in it about the passage
  await expect(page).toHaveURL(/\/read\/[^/]+$/);
  await expect(switcher(page)).toContainText("For Lena");
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  await expect(drafts.locator(".note")).toHaveCount(1);
  await expect(drafts.locator(".note .quote")).toHaveText("“boats came”");
  await expect(drafts.locator(".note .comment")).toHaveText("Which boats?");
});

test("an author comments on a passage in the live work for the readers, kept as seen by the readers in a copy made for it", async ({
  page,
}) => {
  // given: a written work's live work being read
  await aWorkWritten(page, "ReadingLiveForTheReaders");
  await openTheReadingView(page);
  await expect(work(page)).toContainText("The boats came in");

  // when: a passage is selected and commented on
  await selecting(page, "boats", "came");
  await work(page).getByRole("button", { name: "Comment", exact: true }).click();

  // then: it asks to make a copy for the comment, offering who sees it
  const asked = page.getByRole("dialog", { name: "Your comment goes into a reading copy" });
  await expect(asked.locator(".quote")).toHaveText("“boats came”");

  // when: the readers are chosen, the comment written and the copy made
  await asked.getByRole("group", { name: "Seen by" }).getByRole("button", { name: "The readers" }).click();
  await asked.getByRole("textbox", { name: "Your comment" }).click();
  await page.keyboard.type("Read these closely.");
  await asked
    .getByRole("button", { name: "Make the copy and keep the draft" })
    .click();

  // then: the copy is read, the draft kept in it for the readers on the passage
  await expect(page).toHaveURL(/\/read\/[^/]+$/);
  const copy = new URL(page.url()).pathname.split("/").pop();
  await expect
    .poll(async () =>
      (
        await (
          await page.request.get(`${API}/comments/drafts?subjects=reading_copy:${copy}`)
        ).json()
      ).map((draft: { visibility: string; about: { place: { kind: string } } }) => [
        draft.visibility,
        draft.about.place.kind,
      ]),
    )
    .toEqual([["readers", "passage"]]);
});

test("a passage whose scene changed before its copy was made is kept on the scene, and said so", async ({
  page,
}) => {
  // given: a written work's live work being read, a passage in its first scene asked to be commented on
  const { placed } = await aWorkWritten(page, "ReadingLiveChanged");
  await openTheReadingView(page);
  await expect(work(page)).toContainText("The boats came in");
  await selecting(page, "boats", "came");
  await work(page)
    .getByRole("button", { name: "Comment", exact: true })
    .click();
  const asked = madeForTheComment(page);
  await asked.getByRole("textbox", { name: "Your comment" }).click();
  await page.keyboard.type("Which boats?");

  // when: an author changes that scene meanwhile
  const writer = await page.context().newPage();
  await writer.goto(page.url().replace(/\/read$/, "/write"));
  await scene(writer, placed.harbour).focus();
  await writer.keyboard.press("ControlOrMeta+Home");
  await writer.keyboard.type("At dusk ");
  await expect(work(page)).toContainText("At dusk The boats came in");
  await writer.close();
  // and: the copy is made
  await asked
    .getByRole("button", { name: "Make the copy and keep the draft" })
    .click();

  // then: the draft is about the whole scene, and it is said why
  await expect(page).toHaveURL(/\/read\/[^/]+$/);
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: "The scene changed before the copy was made" }),
  ).toBeVisible();
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  await expect(drafts.locator(".note")).toContainText("On a scene in");
  await expect(drafts.locator(".note .comment")).toHaveText("Which boats?");
});

test("a passage selected by touch is offered once the selection rests", async ({
  page,
}) => {
  // given: a copy of a written work
  await aCopyOfAWorkWritten(page, "ReadingCommentTouch");

  // when: a stretch is selected as touch selects it, letting go of nothing the page hears
  await selecting(page, "came in", "one by one", false);

  // then: commenting on it is offered once the selection rests
  await expect(
    work(page).getByRole("button", { name: "Comment", exact: true }),
  ).toBeVisible();
});

test("a draft leads to the place in the copy it is about", async ({ page }) => {
  // given: a copy of a written work, with a draft on its last scene's first paragraph, and one on its first section
  await aCopyOfAWorkWritten(page, "ReadingPointAt");
  const lastScene = await work(page)
    .locator(".scene")
    .last()
    .getAttribute("data-scene");
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: lastScene,
      block_path: [0],
      from: 0,
      to: 9,
      quote: "Everybody",
    },
    "Who is everybody?",
  );
  await aDraftOn(
    page,
    { kind: "section", section: await aSectionOfTheCopy(page) },
    "Slow start.",
  );
  await nowhereLeftOff(page);
  await page.setViewportSize({ width: 1400, height: 360 });
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  const passage = work(page).locator(
    `.scene[data-scene="${lastScene}"] [data-block="0"]`,
  );
  await expect(passage).not.toBeInViewport();

  // when: the passage's quote is followed
  await commentsColumn(page).getByRole("button", { name: "“Everybody”" }).click();

  // then: its block comes into sight, and its own words are painted a moment, as they pulse
  await expect(passage).toBeInViewport();
  const painted = () =>
    page.evaluate(() => {
      const highlight = (
        CSS as unknown as { highlights: Map<string, Set<Range>> }
      ).highlights.get("pointed-at");

      return highlight ? [...highlight].map((words) => words.toString()) : [];
    });
  await expect.poll(painted).toEqual(["Everybody"]);
  await expect(passage).toHaveClass(/pointing/);
  // and: the paint goes once the pulse is over
  await expect.poll(painted, { timeout: 4_000 }).toEqual([]);
  await expect(passage).not.toHaveClass(/pointing/);

  // when: the section's draft is followed
  await commentsColumn(page).getByRole("button", { name: "On “Morning”" }).click();

  // then: the section's heading comes into sight, pulsing as a whole
  const heading = work(page).getByRole("heading", {
    name: "Morning",
    exact: true,
  });
  await expect(heading).toBeInViewport();
  await expect(heading).toHaveClass(/pointed-at/);

  // when: the passage is followed, and the section again a second after, while the passage still pulses
  await commentsColumn(page).getByRole("button", { name: "“Everybody”" }).click();
  await expect.poll(painted).toEqual(["Everybody"]);
  await page.waitForTimeout(1_000);
  await commentsColumn(page).getByRole("button", { name: "On “Morning”" }).click();

  // then: the passage stops at once, and the section pulses its whole time, not cut short by the passage's end
  expect(await painted()).toEqual([]);
  await page.waitForTimeout(1_200);
  await expect(heading).toHaveClass(/pointed-at/);
  await expect(heading).not.toHaveClass(/pointed-at/, { timeout: 2_000 });
});

test("your drafts' passages are marked in the copy's text, and no more once deleted or the copy is left", async ({
  page,
}) => {
  // given: a copy of a written work, with drafts on two passages and one on a section
  await aCopyOfAWorkWritten(page, "ReadingDraftsMarked");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[scenes.length - 1],
      block_path: [0],
      from: 0,
      to: 9,
      quote: "Everybody",
    },
    "Who is everybody?",
  );
  await aDraftOn(
    page,
    { kind: "section", section: await aSectionOfTheCopy(page) },
    "Slow start.",
  );

  // when: the copy is read again
  await page.reload();
  await expect(work(page)).toContainText("Everybody bought the fish.");

  // then: the two passages are marked, and nothing for the section
  const marked = () =>
    page.evaluate(() => {
      const highlight = (
        CSS as unknown as { highlights: Map<string, Set<Range>> }
      ).highlights.get("comments-draft");

      return highlight ? [...highlight].map((words) => words.toString()) : [];
    });
  await expect.poll(marked).toEqual(["boats", "Everybody"]);

  // when: one of them is deleted
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  await commentsColumn(page)
    .locator(".drafts .note", { hasText: "Which boats?" })
    .getByRole("button", { name: "Delete this draft" })
    .click();

  // then: only the other is marked
  await expect.poll(marked).toEqual(["Everybody"]);

  // when: the live work is read instead
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /The work as it is now/ })
    .click();
  await expect(page).toHaveURL(/\/read$/);

  // then: nothing is marked
  await expect.poll(marked).toEqual([]);
});

test("a section or scene you have a draft about keeps its comment button marked, leading to that draft, and no more once the draft is deleted", async ({
  page,
}) => {
  // given: a copy of a written work, with a draft on its first scene
  await aCopyOfAWorkWritten(page, "ReadingDraftButtons");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  await aDraftOn(page, { kind: "scene", scene: scenes[0] }, "Lovely opening.");

  // when: the copy is read again
  await page.reload();
  await expect(work(page)).toContainText("Everybody bought the fish.");

  // then: only that scene's button is marked
  const marked = work(page).locator(".comment-here.drafted");
  await expect(marked).toHaveCount(1);
  await expect(
    work(page).locator(`.scene[data-scene="${scenes[0]}"] > .comment-here`),
  ).toHaveClass(/drafted/);

  // when: the marked button is clicked
  await work(page)
    .locator(`.scene[data-scene="${scenes[0]}"] > .comment-here`)
    .click();

  // then: the draft there is opened to be changed and pointed at, and no new one begun
  await expect(commentField(page)).toHaveText("Lovely opening.");
  await expect(commentsColumn(page).locator(".composer")).toHaveCount(1);
  await expect(
    commentsColumn(page).locator(".drafts .note", { hasText: "Lovely opening." }),
  ).toHaveClass(/pointed-at/);
  await page.keyboard.press("Escape");

  // when: the draft is deleted
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  await commentsColumn(page)
    .locator(".drafts .note", { hasText: "Lovely opening." })
    .getByRole("button", { name: "Delete this draft" })
    .click();

  // then: no button is marked any more
  await expect(marked).toHaveCount(0);
});

test("a reading copy that is not there says so, with none of the project's views above", async ({
  page,
}) => {
  // given: a copy of a written work, read
  await aCopyOfAWorkWritten(page, "ReadingCopyGone");
  const read = page.url();

  // when: a copy of that project that is not there is opened instead
  await page.goto(
    read.replace(/[^/]+$/, "reading-copy_031VkO0hnpeQZUiAB7nDma"),
  );

  // then: it says the copy is no more, and leads back to the projects
  await expect(
    page.getByRole("heading", { name: "That reading copy no longer exists." }),
  ).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Views" })).toHaveCount(0);
  await expect(
    page.getByRole("link", { name: "To your projects" }),
  ).toBeVisible();

  // when: the copy that is there is opened again
  await page.goto(read);

  // then: it is read as before
  await expect(switcher(page)).toContainText("As written");
});

test("your drafts are submitted together, then shown as comments given, not done, by reader and edited once changed", async ({
  page,
}) => {
  // given: a copy of a written work, with two drafts of yours
  await aCopyOfAWorkWritten(page, "ReadingSubmitted");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  await aDraftOn(page, { kind: "whole" }, "Lovely.");
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  const given = commentsColumn(page).getByRole("region", { name: "Comments given" });
  await expect(drafts.locator(".note")).toHaveCount(2);
  await expect(given).toHaveCount(0);

  // when: submitting is asked for, then put off
  await drafts.getByRole("button", { name: "Submit 2 comments" }).click();
  const asked = page.getByRole("dialog", { name: "Submit your feedback?" });
  await expect(asked).toContainText("visible to everyone in the project");
  await asked.getByRole("button", { name: "Not yet" }).click();
  // then: nothing is submitted
  await expect(asked).toHaveCount(0);
  await expect(drafts.locator(".note")).toHaveCount(2);

  // when: they are submitted after all
  await drafts.getByRole("button", { name: "Submit 2 comments" }).click();
  await asked.getByRole("button", { name: "Submit 2 comments" }).click();

  // then: no drafts are left, and both are comments given, not done
  await expect(drafts).toHaveCount(0);
  await expect(
    given.getByRole("heading", { name: "Comments · 2" }),
  ).toBeVisible();
  await expect(
    given.getByRole("button", { name: "Not done · 2" }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(given.locator(".note")).toHaveCount(2);
  await expect(given.locator(".note").first().locator(".who")).toContainText(
    "You",
  );
  // and: they are kept so, read again
  await expect
    .poll(async () =>
      (await draftsKept(page, 2)).every(
        (piece) => !(piece as { draft: boolean }).draft,
      ),
    )
    .toBe(true);

  // when: what is done is shown
  await given.getByRole("button", { name: "Done · 0" }).click();
  // then: nothing is
  await expect(given.getByText("Nothing marked done yet.")).toBeVisible();
  await expect(given.locator(".note")).toHaveCount(0);

  // when: each reader's is shown
  await given.getByRole("button", { name: "By reader" }).click();
  // then: both are yours, together
  const yours = given.getByRole("region", { name: "You" });
  await expect(yours.locator(".note")).toHaveCount(2);

  // when: one is changed
  const lovely = yours.locator(".note", { hasText: "Lovely." });
  await lovely.getByRole("button", { name: "Change this comment" }).click();
  await expect(commentField(page)).toHaveText("Lovely.");
  await commentField(page).press("End");
  await page.keyboard.type(" Truly.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: it says so, and is marked edited
  const changed = yours.locator(".note", { hasText: "Lovely. Truly." });
  await expect(changed.locator(".who")).toContainText("edited");

  // when: it is deleted
  await changed.getByRole("button", { name: "Delete this comment" }).click();
  // then: one is left
  await expect(
    given.getByRole("heading", { name: "Comments · 1" }),
  ).toBeVisible();
});

test("comments given are marked in the text with a line of its own, and counted in the contents by section", async ({
  page,
}) => {
  // given: a copy of a written work, with comments given on two passages and a section, and a draft
  await aCopyOfAWorkWritten(page, "ReadingGivenMarked");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[scenes.length - 1],
      block_path: [0],
      from: 0,
      to: 9,
      quote: "Everybody",
    },
    "Who is everybody?",
  );
  await aDraftOn(
    page,
    { kind: "section", section: await aSectionOfTheCopy(page) },
    "Slow start.",
  );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 10,
      to: 14,
      quote: "came",
    },
    "Still a draft.",
  );

  // when: the copy is read again
  await page.reload();
  await expect(work(page)).toContainText("Everybody bought the fish.");

  // then: the passages given are marked as given, and the draft as a draft
  const marked = (name: string) => () =>
    page.evaluate((name) => {
      const highlight = (
        CSS as unknown as { highlights: Map<string, Set<Range>> }
      ).highlights.get(name);

      return highlight ? [...highlight].map((words) => words.toString()) : [];
    }, name);
  await expect.poll(marked("comments-given")).toEqual(["boats", "Everybody"]);
  await expect.poll(marked("comments-draft")).toEqual(["came"]);
  await expect.poll(marked("comments-done")).toEqual([]);
  // and: the contents count what is not done in each section
  if ((await contentsTab(page).getAttribute("aria-expanded")) === "false") {
    await contentsTab(page).click();
  }
  await expect(contents(page).locator(".rail-entry .not-done")).toHaveText([
    "2",
    "1",
  ]);
  await expect(
    contents(page)
      .getByRole("button", { name: /Morning/ })
      .locator(".not-done"),
  ).toHaveAttribute("aria-label", "2 comments not done");
});

test("the switcher shows how much of each copy's comments are not done, and your drafts waiting on it", async ({
  page,
}) => {
  // given: a copy of a written work, with two comments given on it and one draft of yours
  await aCopyOfAWorkWritten(page, "ReadingCopiesCounted");
  await aDraftOn(page, { kind: "whole" }, "Lovely.");
  await aDraftOn(
    page,
    { kind: "section", section: await aSectionOfTheCopy(page) },
    "Slow start.",
  );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await aDraftOn(page, { kind: "whole" }, "One more thought.");
  await draftsListed(page, copy);

  // when: what to read is chosen
  await switcher(page).click();

  // then: the copy says how much is not done, and that a draft of yours waits on it
  const entry = whatToRead(page).getByRole("link", { name: /As written/ });
  await expect(entry.locator(".chip.not-done")).toHaveText("2 not done");
  await expect(entry.locator(".chip.drafts")).toHaveText("1 draft of yours");
  // and: the live work says nothing of comments
  await expect(
    whatToRead(page)
      .getByRole("link", { name: /The work as it is now/ })
      .locator(".chip.not-done"),
  ).toHaveCount(0);
});

test("comments given are marked done and not done again, its mark in the text and its count following", async ({
  page,
}) => {
  // given: a copy of a written work, with a comment given on a passage in its first scene
  await aCopyOfAWorkWritten(page, "ReadingMarkedDone");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  const given = commentsColumn(page).getByRole("region", { name: "Comments given" });
  const marked = (name: string) => () =>
    page.evaluate((name) => {
      const highlight = (
        CSS as unknown as { highlights: Map<string, Set<Range>> }
      ).highlights.get(name);

      return highlight ? [...highlight].map((words) => words.toString()) : [];
    }, name);
  await expect.poll(marked("comments-given")).toEqual(["boats"]);

  // when: it is marked done
  await given.locator(".note").getByRole("button", { name: "Done" }).click();

  // then: nothing is left to do, and it is done
  await expect(
    given.getByRole("button", { name: "Not done · 0" }),
  ).toBeVisible();
  await expect(given.getByText("Nothing left to do.")).toBeVisible();
  await given.getByRole("button", { name: "Done · 1" }).click();
  await expect(
    given.locator(".note").getByRole("button", { name: "Done" }),
  ).toHaveAttribute("aria-pressed", "true");
  // and: its words are marked as done
  await expect.poll(marked("comments-done")).toEqual(["boats"]);
  await expect.poll(marked("comments-given")).toEqual([]);
  // and: the contents count nothing left in its section
  if ((await contentsTab(page).getAttribute("aria-expanded")) === "false") {
    await contentsTab(page).click();
  }
  await expect(contents(page).locator(".rail-entry .not-done")).toHaveCount(0);

  // when: it is marked not done again
  await given.locator(".note").getByRole("button", { name: "Done" }).click();

  // then: it is left to do again
  await expect(
    given.getByRole("button", { name: "Not done · 1" }),
  ).toBeVisible();
  await expect.poll(marked("comments-given")).toEqual(["boats"]);
});

test("a scene's comments are in its inspector in the writing view, in one list naming each one's copy, marked done there and opened in its copy", async ({
  page,
}) => {
  // given: a copy of a written work, with a passage of its first scene and the scene itself commented on
  const { placed } = await aWorkWritten(page, "WritingSceneComments");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: placed.harbour,
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  await aDraftOn(page, { kind: "scene", scene: placed.harbour }, "Slow start.");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);

  // when: the writing view is opened
  await openView(page, "Write");

  // then: the scene is flagged with its two comments not done, and no other
  const flag = page
    .locator(`.scene-row[data-scene-row="${placed.harbour}"]`)
    .getByRole("button", { name: "2 comments not done on this scene" });
  await expect(flag).toBeVisible();
  await expect(page.locator(".comments-flag")).toHaveCount(1);

  // when: focus mode is gone into
  await scene(page, placed.harbour).click();
  await page.keyboard.press("Control+Shift+F");
  // then: the flag is out of sight, as everything but the text is
  await expect(flag).toBeHidden();
  // when: it is left
  await page.keyboard.press("Control+Shift+F");
  // then: the flag is back
  await expect(flag).toBeVisible();

  // when: the flag is followed
  await flag.click();

  // then: its comments are there, each naming the copy it was given in
  const given = page
    .getByRole("complementary", { name: "This scene" })
    .getByRole("region", { name: "Comments" });
  await expect(
    given.getByRole("heading", { name: "Comments · 2" }),
  ).toBeVisible();
  const inCopy = given;
  await expect(inCopy.locator(".note")).toHaveCount(2);
  await expect(inCopy.locator(".note .in-copy")).toHaveText([
    /in “As written”/,
    /in “As written”/,
  ]);
  await expect(inCopy.locator(".note").first().locator(".quote")).toHaveText(
    "“boats”",
  );
  await expect(inCopy.locator(".note").nth(1)).toContainText(
    "On the whole scene",
  );
  // and: each opens in its copy
  await expect(
    inCopy
      .locator(".note")
      .first()
      .getByRole("link", { name: "Open in the copy" }),
  ).toHaveAttribute("href", new RegExp(`/read/${copy}\\?comment=`));

  // when: one is marked done
  await inCopy
    .locator(".note")
    .first()
    .getByRole("button", { name: "Done" })
    .click();

  // then: one is left to do, and what is done is put away
  await expect(
    given.getByRole("heading", { name: "Comments · 1" }),
  ).toBeVisible();
  await expect(
    page.locator(
      `.scene-row[data-scene-row="${placed.harbour}"] .comments-flag`,
    ),
  ).toHaveText("1");
  await expect(inCopy.locator(".note")).toHaveCount(1);
  await expect(inCopy.locator(".note")).toContainText("Slow start.");

  // when: what is done is shown
  await given.getByRole("button", { name: "Show done · 1" }).click();

  // then: it is there again, marked done
  await expect(inCopy.locator(".note")).toHaveCount(2);
  await expect(
    inCopy.locator(".note").first().getByRole("button", { name: "Done" }),
  ).toHaveAttribute("aria-pressed", "true");

  // when: the passage is opened in its copy
  await inCopy
    .locator(".note")
    .first()
    .getByRole("link", { name: "Open in the copy" })
    .click();

  // then: the copy is read, its words pointed at
  await expect(page).toHaveURL(new RegExp(`/read/${copy}\\?comment=`));
  await expect
    .poll(() =>
      page.evaluate(() => {
        const highlight = (
          CSS as unknown as { highlights: Map<string, Set<Range>> }
        ).highlights.get("pointed-at");

        return highlight ? [...highlight].map((words) => words.toString()) : [];
      }),
    )
    .toEqual(["boats"]);
});

test("a scene's inspector holds the live work's comments beside its copies', narrowed to those seen by whoever is chosen", async ({
  page,
}) => {
  // given: a copy of a written work with its first scene commented on, and, as the server will tell them,
  // a comment of yours on a passage of the live scene that only you see, and one of Lena's on it for the members
  const { placed } = await aWorkWritten(page, "WritingLiveComments");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(page, { kind: "scene", scene: placed.harbour }, "Slow start.");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const project = page.url().match(/project_[0-9A-Za-z]+/)![0];
  const onTheLiveWork = (
    id: string,
    visibility: string,
    place: object,
    said: string,
    byYou: boolean,
  ) => ({
    id,
    about: { kind: "live_work", project, place },
    visibility,
    text: [{ kind: "paragraph", runs: [{ kind: "text", text: said }] }],
    draft: false,
    by_you: byYou,
    ...(byYou ? {} : { written_by: "Lena" }),
    written_at: new Date().toISOString(),
    submitted_at: new Date().toISOString(),
  });
  await page.route(
    (url) =>
      url.pathname === "/api/comments/on" &&
      (url.searchParams.get("places") ?? "").includes(`scene:${placed.harbour}`),
    async (route) => {
      const found = await route.fetch();
      const given = (await found.json()) as object[];
      return route.fulfill({
        json: [
          ...given,
          onTheLiveWork(
            "comment_live_mine",
            "private",
            { kind: "passage", scene: placed.harbour, quote: "their lamps swinging" },
            "Name the lamps later.",
            true,
          ),
          onTheLiveWork(
            "comment_live_lena",
            "members",
            { kind: "scene", scene: placed.harbour },
            "Why the boats?",
            false,
          ),
        ],
      });
    },
  );

  // when: the writing view is opened, and the scene's inspector
  await openView(page, "Write");
  await page
    .locator(`.scene-row[data-scene-row="${placed.harbour}"]`)
    .getByRole("button", { name: /comments? not done on this scene/ })
    .click();

  // then: the copy's comment and the live work's two are in one list, each saying who sees it
  const given = page
    .getByRole("complementary", { name: "This scene" })
    .getByRole("region", { name: "Comments" });
  await expect(
    given.getByRole("heading", { name: "Comments · 3" }),
  ).toBeVisible();
  const notes = given.locator(".note");
  await expect(notes).toHaveCount(3);
  await expect(notes.nth(0)).toContainText("Slow start.");
  await expect(notes.nth(0).locator(".in-copy")).toContainText("As written");
  await expect(notes.nth(1).locator(".quote")).toHaveText("“their lamps swinging”");
  await expect(notes.nth(1).locator(".seen-mark")).toHaveText("Only me");
  await expect(notes.nth(1).locator(".in-copy")).toHaveCount(0);
  await expect(notes.nth(2)).toContainText("On the whole scene");
  await expect(notes.nth(2).locator(".seen-mark")).toHaveText("The members");

  // when: only what the author alone sees is chosen
  const seenBy = given.getByRole("combobox", { name: /^Seen by/ });
  await seenBy.selectOption({ label: "Only me" });
  // then: only the private comment is shown
  await expect(notes).toHaveCount(1);
  await expect(notes).toContainText("Name the lamps later.");

  // when: what the members see is chosen
  await seenBy.selectOption({ label: "The members" });
  // then: the copy's comment and Lena's are
  await expect(notes).toHaveCount(2);
  await expect(notes.nth(1)).toContainText("Why the boats?");

  // when: anyone is chosen again
  await seenBy.selectOption({ label: "Anyone" });
  // then: all three are back
  await expect(notes).toHaveCount(3);
});

test("a section's own comments are in its inspector, and the writing view's contents count what is not done", async ({
  page,
}) => {
  // given: a copy of a written work, its first section and a scene of it commented on
  const { placed } = await aWorkWritten(page, "WritingSectionComments");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(
    page,
    { kind: "section", section: await aSectionOfTheCopy(page) },
    "Slow start.",
  );
  await aDraftOn(page, { kind: "scene", scene: placed.harbour }, "Lovely.");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);

  // when: the writing view is opened, its contents shown
  await openView(page, "Write");
  const contentsTab = page.locator('.drawer-tab[aria-controls="work-rail"]');
  if ((await contentsTab.getAttribute("aria-expanded")) === "false") {
    await contentsTab.click();
  }

  // then: the section counts its own and its scene's, the scene its own
  await expect(
    rail(page)
      .getByRole("button", { name: /^Morning/ })
      .locator(".not-done"),
  ).toHaveText("2");
  await rail(page).getByRole("button", { name: "Unfold all" }).click();
  await expect(rail(page).locator(".rail-scene .not-done")).toHaveText(["1"]);

  // when: the contents are put away again
  await contentsTab.click();

  // and: the section's heading is flagged with its own comment, its scene with its own
  const sectionFlag = page.getByRole("button", {
    name: "1 comment not done on this section",
  });
  await expect(sectionFlag).toBeVisible();
  await expect(page.locator(".comments-flag")).toHaveCount(2);

  // when: the section's flag is followed
  await sectionFlag.click();

  // then: its own comments are there, and not the scene's
  const given = page
    .getByRole("complementary", { name: "This section" })
    .getByRole("region", { name: "Comments" });
  await expect(given.locator(".note")).toHaveCount(1);
  await expect(given.locator(".note")).toContainText("On the whole section");
  await expect(given.locator(".note")).toContainText("Slow start.");
});

test("on a phone, a heading's words stop short of its comments flag", async ({
  page,
}) => {
  // given: a phone
  await page.setViewportSize({ width: 390, height: 800 });
  // and: a copy of a written work, its first section commented on
  await aWorkWritten(page, "WritingSectionFlagOnAPhone");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(
    page,
    { kind: "section", section: await aSectionOfTheCopy(page) },
    "Slow start.",
  );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);

  // when: the writing view is opened
  await openView(page, "Write");
  const flag = page.getByRole("button", {
    name: "1 comment not done on this section",
  });
  await expect(flag).toBeVisible();

  // then: the heading's words end before its flag begins
  const { words, flagged } = await flag.evaluate((shown) => {
    const heading = shown.closest(".heading-row")!.querySelector(".heading")!;
    const box = heading.getBoundingClientRect();

    return {
      words: box.right - parseFloat(getComputedStyle(heading).paddingRight),
      flagged: shown.getBoundingClientRect().left,
    };
  });
  expect(words, "the heading's words stop short of its flag").toBeLessThanOrEqual(flagged);
});

/// The words a highlight paints, as the page holds them.
const painted = (page: Page, name: string) => () =>
  page.evaluate((name) => {
    const highlight = (
      CSS as unknown as { highlights: Map<string, Set<Range>> }
    ).highlights.get(name);

    return highlight ? [...highlight].map((words) => words.toString()) : [];
  }, name);

/// The middle of the first stretch of words painted under a name, where a pointer rests on it.
async function overTheMark(page: Page, name: string) {
  return page.evaluate((name) => {
    const highlight = (
      CSS as unknown as { highlights: Map<string, Set<Range>> }
    ).highlights.get(name)!;
    const box = [...highlight][0].getBoundingClientRect();

    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  }, name);
}

/// A copy of a written work, its words "boats" commented on twice, both given.
async function aCopyWithBoatsCommentedOnTwice(page: Page, named: string) {
  await aCopyOfAWorkWritten(page, named);
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) => all.map((scene) => scene.getAttribute("data-scene")!));
  const boats = {
    kind: "passage",
    scene: scenes[0],
    block_path: [0],
    from: 4,
    to: 9,
    quote: "boats",
  };
  await aDraftOn(page, boats, "Which boats?");
  await aDraftOn(page, boats, "Too many boats.");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await page.reload();
  await expect.poll(painted(page, "comments-given")).toEqual(["boats", "boats"]);
}

test("resting on a mark in a copy shows the comments on its words, each opened in the column from there", async ({
  page,
}) => {
  // given: a copy whose words "boats" were commented on twice, its column closed
  await aCopyWithBoatsCommentedOnTwice(page, "ReadingMarkCard");
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "true") {
    await commentsTab(page).click();
  }

  // when: the pointer rests on the mark
  const at = await overTheMark(page, "comments-given");
  await page.mouse.move(at.x, at.y);

  // then: a card shows both comments on those words, oldest first, each to be opened in the column
  const card = page.getByRole("dialog", { name: "Comments on these words" });
  await expect(card.locator(".mark-piece")).toHaveCount(2);
  await expect(card.locator(".mark-piece .said")).toHaveText(["Which boats?", "Too many boats."]);

  // when: the pointer moves on into the card, and the second is opened
  const second = card.locator(".mark-piece").nth(1);
  await second.hover();
  await second.getByRole("button", { name: "Open in the column" }).click();

  // then: the card is gone, and the column is open with the comment in sight
  await expect(card).toHaveCount(0);
  await expect(commentsTab(page)).toHaveAttribute("aria-expanded", "true");
  await expect(commentsColumn(page).getByText("Too many boats.")).toBeInViewport();

  // when: the pointer rests on the mark again, and Escape is pressed
  await page.mouse.move(at.x, at.y + 200);
  await page.mouse.move(at.x, at.y);
  await expect(card).toBeVisible();
  await page.keyboard.press("Escape");

  // then: the card is gone
  await expect(card).toHaveCount(0);
});

test("a piece opened in the column from its mark is brought into sight there and pointed out, however much is above it", async ({
  page,
}) => {
  // given: a copy whose words "boats" were commented on, under a dozen comments on the whole copy, its column closed
  await aCopyOfAWorkWritten(page, "ReadingMarkFarDown");
  const scene = (await work(page).locator(".scene").first().getAttribute("data-scene"))!;
  await aDraftOn(
    page,
    { kind: "passage", scene, block_path: [0], from: 4, to: 9, quote: "boats" },
    "Which boats?",
  );
  for (let nth = 1; nth <= 12; nth++) {
    await aDraftOn(page, { kind: "whole" }, `A long thought on the whole copy, number ${nth}, running on for a while.`);
  }
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await page.reload();
  await expect.poll(painted(page, "comments-given")).toEqual(["boats"]);
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "true") {
    await commentsTab(page).click();
  }

  // when: the comment on "boats" is opened in the column from its mark
  const at = await overTheMark(page, "comments-given");
  await page.mouse.move(at.x, at.y);
  const card = page.getByRole("dialog", { name: "Comments on these words" });
  await card.locator(".mark-piece").hover();
  await card.getByRole("button", { name: "Open in the column" }).click();

  // then: it is in sight in the column, and pointed out
  const piece = commentsColumn(page).locator(".note", { hasText: "Which boats?" });
  await expect(piece).toBeInViewport();
  await expect(piece).toHaveClass(/pointed-at/);
  // and: the column, though the page above it is in sight, ends within the window, so its foot is in reach
  await page.evaluate(() => window.scrollTo(0, 0));
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          document.querySelector("#reading-comments > .inside")!.getBoundingClientRect().bottom <=
          window.innerHeight,
      ),
    )
    .toBe(true);
});

/// The middle of one letter of a scene's first block, where a pointer rests on it.
async function overTheLetter(page: Page, scene: string, at: number) {
  return page.evaluate(
    ([scene, at]) => {
      const block = document.querySelector(
        `.reading-view .work [data-scene="${scene}"] [data-block="0"]`,
      )!;
      const words = document.createRange();
      words.setStart(block.firstChild!, at);
      words.setEnd(block.firstChild!, at + 1);
      const box = words.getBoundingClientRect();

      return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    },
    [scene, at] as const,
  );
}

test("where marks lie in each other, the card shows the pieces on the very letter under the pointer", async ({
  page,
}) => {
  // given: a copy whose words "boats", "boat" and "oats" were commented on, in that order, its column closed
  await aCopyOfAWorkWritten(page, "ReadingMarksNested");
  const scene = (await work(page).locator(".scene").first().getAttribute("data-scene"))!;
  const on = (from: number, to: number, quote: string) => ({
    kind: "passage",
    scene,
    block_path: [0],
    from,
    to,
    quote,
  });
  await aDraftOn(page, on(4, 9, "boats"), "On boats.");
  await aDraftOn(page, on(4, 8, "boat"), "On boat.");
  await aDraftOn(page, on(5, 9, "oats"), "On oats.");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await page.reload();
  await expect.poll(painted(page, "comments-given")).toEqual(["boats", "boat", "oats"]);
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "true") {
    await commentsTab(page).click();
  }
  const card = page.getByRole("dialog", { name: "Comments on these words" });
  const said = card.locator(".mark-piece .said");

  for (const [letter, at, shown] of [
    ["b", 4, ["On boats.", "On boat."]],
    ["a", 6, ["On boats.", "On boat.", "On oats."]],
    ["s", 8, ["On boats.", "On oats."]],
  ] as const) {
    // when: the pointer rests on the letter
    const over = await overTheLetter(page, scene, at);
    await page.mouse.move(over.x, over.y);

    // then: the card shows the pieces on that letter alone, oldest first
    await expect(said, `on "${letter}"`).toHaveText([...shown]);
  }
});

test.describe("on a touch screen", () => {
  test.use({ hasTouch: true });

  test("a tap on a mark in a copy opens its comments in the column at once, with no card", async ({
    page,
  }) => {
    // given: a copy whose words "boats" were commented on twice, its column closed
    await aCopyWithBoatsCommentedOnTwice(page, "ReadingMarkTapped");
    if ((await commentsTab(page).getAttribute("aria-expanded")) === "true") {
      await commentsTab(page).click();
    }

    // when: the mark is tapped
    const at = await overTheMark(page, "comments-given");
    await page.touchscreen.tap(at.x, at.y);

    // then: the column opens with the first comment in sight, and no card shows
    await expect(commentsTab(page)).toHaveAttribute("aria-expanded", "true");
    await expect(commentsColumn(page).getByText("Which boats?")).toBeInViewport();
    await expect(page.getByRole("dialog", { name: "Comments on these words" })).toHaveCount(0);
  });
});

test("resting on a mark in the writing view shows its comment, in its copy, marked done or shown in the inspector from there", async ({
  page,
}) => {
  // given: a written work whose words "boats" were commented on in a copy, open in the writing view
  const { placed } = await aWorkWritten(page, "WritingMarkCard");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(
    page,
    { kind: "passage", scene: placed.harbour, block_path: [0], from: 4, to: 9, quote: "boats" },
    "Which boats?",
  );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await openView(page, "Write");
  await expect.poll(painted(page, "comments-given")).toEqual(["boats"]);

  // when: the pointer rests on the mark
  const at = await overTheMark(page, "comments-given");
  await page.mouse.move(at.x, at.y);

  // then: a card shows the comment, in the copy it was given in
  const card = page.getByRole("dialog", { name: "Comments on these words" });
  await expect(card.locator(".mark-piece .said")).toHaveText(["Which boats?"]);
  await expect(card).toContainText("In “As written”");

  // when: it is shown in the inspector
  await card.locator(".mark-piece").hover();
  await card.getByRole("button", { name: "Show in the inspector" }).click();

  // then: the scene's comments are there
  await expect(
    page.getByRole("complementary", { name: "This scene" }).getByRole("region", { name: "Comments" }),
  ).toContainText("Which boats?");

  // when: the pointer rests on the mark again, and the comment is marked done
  await page.mouse.move(at.x, at.y + 200);
  await page.mouse.move(at.x, at.y);
  await card.locator(".mark-piece").hover();
  await card.getByRole("button", { name: "Done", exact: true }).click();

  // then: its words are no longer marked
  await expect.poll(painted(page, "comments-given")).toEqual([]);
});

test("comments pending are marked in the writing view's text by its words, which it follows as they move, until switched off", async ({
  page,
}) => {
  // given: a copy of a written work, a passage of its first scene commented on
  const { placed } = await aWorkWritten(page, "WritingMarked");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: placed.harbour,
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);

  // when: the writing view is opened
  const asked: string[] = [];
  page.on("request", (request) => {
    if (request.url().includes("/api/comments/")) asked.push(request.url());
  });
  await openView(page, "Write");

  // then: the passage's words are marked
  await expect.poll(painted(page, "comments-given")).toEqual(["boats"]);
  // and: only the comments pending on the scenes drawn was asked for, never the whole project's
  const listings = asked
    .filter((url) => url.includes("/comments/on?"))
    .map((url) => new URL(url).searchParams);
  const passages = listings.filter((asked) => asked.has("places"));
  expect(passages.length).toBeGreaterThan(0);
  expect(passages[0].get("places")).toContain(`scene:${placed.harbour}`);
  expect(listings.some((asked) => !asked.has("places"))).toBe(false);

  // when: words are written before them
  await scene(page, placed.harbour).focus();
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.type("At dusk ");

  // then: the same words are marked, where they are now
  await expect(scene(page, placed.harbour)).toContainText("At dusk The boats");
  await expect.poll(painted(page, "comments-given")).toEqual(["boats"]);

  // when: the marks are switched off
  const marks = page.getByRole("button", { name: "Comments in the text" });
  await expect(marks).toHaveAttribute("aria-pressed", "true");
  await marks.click();

  // then: they are out of sight, and stay so when the view is opened again
  await expect(page.locator("body")).toHaveClass(/comments-marks-off/);
  await page.reload();
  await expect(
    page.getByRole("button", { name: "Comments in the text" }),
  ).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("body")).toHaveClass(/comments-marks-off/);
});

test("a reader switches comments' marks off in a copy, and they stay off there", async ({
  page,
}) => {
  // given: a copy of a written work, a passage commented on
  await aCopyOfAWorkWritten(page, "ReadingMarksOff");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  await page.reload();
  await expect.poll(painted(page, "comments-draft")).toEqual(["boats"]);

  // when: the marks are switched off
  const switched = page.getByRole("button", { name: "Comments in the text" });
  const status = (await page
    .getByRole("contentinfo", { name: "Status" })
    .boundingBox())!;
  expect(
    (await switched.boundingBox())!.y,
    "it sits in the status bar, as in the writing view",
  ).toBeGreaterThanOrEqual(status.y);
  await switched.click();

  // then: they are out of sight, and stay so when the copy is read again
  await expect(page.locator("body")).toHaveClass(/comments-marks-off/);
  await page.reload();
  await expect(work(page)).toContainText("Everybody bought the fish.");
  await expect(page.locator("body")).toHaveClass(/comments-marks-off/);

  // when: the live work is read
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /The work as it is now/ })
    .click();

  // then: nothing is put out of sight there, as it offers no switch
  await expect(page).toHaveURL(/\/read$/);
  await expect(page.locator("body")).not.toHaveClass(/comments-marks-off/);
});

const commentsView = (page: Page) => page.locator(".comments-view");

test("the comments view of a project nobody gave comments on says how to get some", async ({
  page,
}) => {
  // given: a written work nobody commented on
  await aWorkWritten(page, "CommentsViewEmpty");

  // when: its comments view is opened
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();

  // then: it says there is none yet, and leads to the reading view
  await expect(page).toHaveURL(/\/comments$/);
  await expect(commentsView(page)).toContainText("No comments yet.");
  await expect(
    commentsView(page).getByRole("link", { name: "To the reading view" }),
  ).toHaveAttribute("href", /\/read$/);
  // and: the tab counts nothing
  await expect(views(page).locator(".count")).toHaveCount(0);
});

test("the comments view asks for the work's outline alone, not its whole text, to name places", async ({
  page,
}) => {
  // given: a written work, with what is asked of the readings heard
  await aWorkWritten(page, "CommentsViewOutline");
  let workAsked = 0;
  page.on("request", (asked) => {
    if (asked.url().includes("/api/readings/live?")) {
      workAsked += 1;
    }
  });
  const outlineAsked = page.waitForRequest((asked) =>
    asked.url().includes("/api/readings/live/outline?"),
  );

  // when: its comments view is opened
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();

  // then: it asked for the outline, and read no work
  await outlineAsked;
  await expect(commentsView(page)).toContainText("No comments yet.");
  expect(workAsked, "naming a section or a scene needs the outline, not the text").toBe(0);
});

test("the comments view lists what is pending newest first, each told by its kind, and works it through", async ({
  page,
}) => {
  // given: a copy of a written work, a passage of its first scene and then the whole copy commented on
  await aCopyOfAWorkWritten(page, "CommentsViewListed");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submit = async () => {
    const submitted = await draftsSubmitted(page, copy);
    expect(submitted.ok(), await submitted.text()).toBe(true);
  };
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  await submit();
  await aDraftOn(page, { kind: "whole" }, "Lovely.");
  await submit();

  // when: the comments view is opened
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();

  // then: the tab and the filter count both pending
  await expect(views(page).locator(".count")).toHaveText("2");
  await expect(
    commentsView(page).getByRole("button", { name: "Pending · 2" }),
  ).toHaveAttribute("aria-pressed", "true");
  // and: the newest comes first, each saying what it is about, where and in which copy
  const notes = commentsView(page).locator(".note");
  await expect(notes).toHaveCount(2);
  await expect(
    notes.nth(0).locator(".about-line").getByRole("img", { name: "Text" }),
  ).toBeVisible();
  await expect(notes.nth(0).locator(".about-line")).toContainText(
    "The whole work",
  );
  await expect(notes.nth(0).locator(".about-line")).toContainText(
    "in “As written”",
  );
  await expect(notes.nth(1).locator(".about-line")).toContainText("Morning");
  await expect(notes.nth(1).locator(".quote")).toHaveText("“boats”");
  await expect(
    notes.nth(1).getByRole("link", { name: "Open in the copy" }),
  ).toHaveAttribute("href", new RegExp(`/read/${copy}\\?comment=`));

  // when: oldest first is asked for
  await commentsView(page)
    .getByRole("button", { name: "Newest first" })
    .click();
  // then: the passage leads
  await expect(notes.nth(0).locator(".quote")).toHaveText("“boats”");

  // when: the passage is marked done
  await notes.nth(0).getByRole("button", { name: "Done" }).click();
  // then: it goes, and one is left pending
  await expect(notes).toHaveCount(1);
  await expect(notes.nth(0)).toContainText("Lovely.");
  await expect(
    commentsView(page)
      .getByRole("group", { name: "Show" })
      .getByRole("button", { name: "Pending · 1" }),
  ).toBeVisible();

  // when: what is done is shown
  await commentsView(page)
    .getByRole("group", { name: "Show" })
    .getByRole("button", { name: "Done", exact: true })
    .click();
  // then: the passage is there, marked done
  await expect(notes).toHaveCount(1);
  await expect(notes.nth(0)).toContainText("Which boats?");
  // when: all is shown
  await commentsView(page)
    .getByRole("group", { name: "Show" })
    .getByRole("button", { name: "All", exact: true })
    .click();
  // then: both are there
  await expect(notes).toHaveCount(2);
});

test("the comments view narrows to one copy, and to a section picked on its path", async ({
  page,
}) => {
  // given: a copy of a written work, a passage of its first scene, its last scene and then the whole copy commented on
  await aCopyOfAWorkWritten(page, "CommentsViewNarrowed");
  const scenes = await work(page)
    .locator(".scene")
    .evaluateAll((all) =>
      all.map((scene) => scene.getAttribute("data-scene")!),
    );
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(
    page,
    {
      kind: "passage",
      scene: scenes[0],
      block_path: [0],
      from: 4,
      to: 9,
      quote: "boats",
    },
    "Which boats?",
  );
  await aDraftOn(page, { kind: "scene", scene: scenes[2] }, "Whose fish?");
  await aDraftOn(page, { kind: "whole" }, "Lovely.");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  // and: the comments view open on everything
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  const notes = commentsView(page).locator(".note");
  const about = commentsView(page).getByLabel("About");
  const pending = commentsView(page)
    .getByRole("group", { name: "Show" })
    .getByRole("button", { name: /^Pending/ });
  const path = page.getByRole("navigation", { name: "Path" });
  const sectionShown = path.getByTitle("Section shown");
  const pageAsked = () =>
    page.waitForRequest(
      (request) =>
        new URL(request.url()).pathname === "/api/comments/on" &&
        new URL(request.url()).searchParams.has("limit"),
    );
  await expect(notes).toHaveCount(3);
  await expect(about).toHaveValue("");
  await expect(sectionShown).toHaveText("The whole work");

  // then: about offers anything and the copy, none of the work's sections or scenes
  await expect(about.locator("option")).toHaveText(["Anything", "As written"]);

  // when: the copy is chosen
  await about.selectOption({ label: "As written" });
  // then: everything in it is shown, and counted pending
  await expect(notes).toHaveCount(3);
  await expect(pending).toHaveText("Pending · 3");

  // when: the path's section step is opened
  await sectionShown.click();
  // then: it offers the whole work and each section, nested as in the work
  const sections = path.getByRole("navigation", { name: "Section shown" }).getByRole("link");
  await expect(sections).toHaveText(["The whole work", "Morning", "The market"]);

  // when: the section under the first is picked
  let asked = pageAsked();
  await sections.filter({ hasText: "The market" }).click();
  // then: the address names it, and the server is asked for what lies within it, in the copy still
  await expect(page).toHaveURL(/\/comments\?section=/);
  const market = new URL(page.url()).searchParams.get("section");
  const within = new URL((await asked).url()).searchParams;
  expect(within.get("within")).toBe(market);
  expect(within.get("subjects")).toBe(`reading_copy:${copy}`);
  await expect(sectionShown).toHaveText("The market");
  // and: only what is on the scene in it is shown, and counted pending
  await expect(notes).toHaveCount(1);
  await expect(notes.nth(0)).toContainText("Whose fish?");
  await expect(pending).toHaveText("Pending · 1");

  // when: the section holding it is picked
  await sectionShown.click();
  await sections.filter({ hasText: "Morning" }).click();
  // then: what is on its scenes and on those of the section under it is shown, not what is on the whole copy
  await expect(notes).toHaveCount(2);
  await expect(commentsView(page)).not.toContainText("Lovely.");

  // when: the comments view is opened again, its address naming no section
  await page.goto(page.url().split("?")[0]);
  // then: the section picked is shown again
  await expect(page).toHaveURL(/section=/);
  await expect(sectionShown).toHaveText("Morning");
  await expect(notes).toHaveCount(2);

  // when: the whole work is picked
  asked = pageAsked();
  await sectionShown.click();
  await sections.filter({ hasText: "The whole work" }).click();
  // then: the server is asked for everything again, and everything is shown
  expect(new URL((await asked).url()).searchParams.has("within")).toBe(false);
  await expect(page).toHaveURL(/\/comments$/);
  await expect(notes).toHaveCount(3);

  // when: who gave it is looked at
  const by = commentsView(page).getByRole("combobox", { name: /^By/ });
  // then: everyone, and you as the one who gave all of it
  await expect(by.locator("option")).toHaveText(["Everyone", "You"]);
  // when: what you gave is chosen
  await by.selectOption({ label: "You" });
  // then: all are yours, and counted pending by the same narrowing
  await expect(notes).toHaveCount(3);
  await expect(pending).toHaveText("Pending · 3");
});

test("the comments view asks for what is seen by the readers, by the members or only by you, as chosen", async ({
  page,
}) => {
  // given: a copy of a written work with a comment submitted, and the comments view open on everything
  await aCopyOfAWorkWritten(page, "CommentsViewSeenBy");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(page, { kind: "whole" }, "Lovely.");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  await expect(commentsView(page).locator(".note")).toHaveCount(1);
  const seenBy = commentsView(page).getByLabel("Seen by");
  const pageAsked = () =>
    page.waitForRequest(
      (request) =>
        new URL(request.url()).pathname === "/api/comments/on" &&
        new URL(request.url()).searchParams.has("limit"),
    );

  // then: it offers anyone, the readers, the members and only me, anyone chosen
  await expect(seenBy.locator("option")).toHaveText(["Anyone", "The readers", "The members", "Only me"]);
  await expect(seenBy).toHaveValue("");

  // when: those seen by the readers are chosen
  let asked = pageAsked();
  await seenBy.selectOption("readers");

  // then: the server is asked for those alone
  expect(new URL((await asked).url()).searchParams.get("seen_by")).toBe("readers");

  // when: those seen only by you are chosen
  asked = page.waitForRequest(
    (request) =>
      new URL(request.url()).pathname === "/api/comments/on" &&
      new URL(request.url()).searchParams.get("seen_by") === "private",
  );
  await seenBy.selectOption("only-me");

  // then: the server is asked for those alone, and finds none, the comment being seen by the members
  const answered = await (await asked).response();
  expect(await answered?.json()).toEqual([]);
  await expect(commentsView(page).locator(".note")).toHaveCount(0);

  // when: anyone is chosen again
  asked = pageAsked();
  await seenBy.selectOption("");

  // then: the server is asked for everything again
  expect(new URL((await asked).url()).searchParams.has("seen_by")).toBe(false);
});

/// Tells the comments listed as given by Grace wherever it says so, as if she wrote it,
/// since without accounts all comments are the one person's own.
async function givenByGrace(page: Page) {
  await page.route(
    (url) => url.pathname === "/api/comments/on",
    async (route) => {
      const listed = await route.fetch();
      const pieces = (await listed.json()) as {
        text: { runs: { text: string }[] }[];
        by_you: boolean;
        written_by: string | null;
      }[];
      for (const piece of pieces) {
        if (JSON.stringify(piece.text).includes("Grace")) {
          piece.by_you = false;
          piece.written_by = "Grace";
        }
      }
      await route.fulfill({ response: listed, json: pieces });
    },
  );
}

test("comments given go into the trash at once, an owner's of anyone, in the copy and in the comments view, each told by a toast", async ({
  page,
}) => {
  // given: a copy with comments given by Grace and by you, Grace's told as hers
  await aCopyOfAWorkWritten(page, "ReadingOwnerDeletes");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submit = async () => {
    const submitted = await draftsSubmitted(page, copy);
    expect(submitted.ok(), await submitted.text()).toBe(true);
  };
  await aDraftOn(page, { kind: "whole" }, "Grace says: lovely.");
  await aDraftOn(page, { kind: "whole" }, "Mine.");
  await submit();
  await givenByGrace(page);
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  const given = commentsColumn(page).getByRole("region", { name: "Comments given" });
  const graces = given.locator(".note", { hasText: "Grace says" });
  await expect(graces.locator(".who")).toContainText("Grace");

  // expect: Grace's is not yours to change
  await expect(graces.getByRole("button", { name: "Change" })).toHaveCount(0);

  // when: Grace's is deleted
  await graces.getByRole("button", { name: "Delete this comment" }).click();
  // then: it goes without asking, told by a toast that leads to the trash or undoes it
  const told = page.locator(".toast.info");
  await expect(told).toContainText(
    "The comment went into the trash. You can restore it there for 30 days.",
  );
  await expect(told.locator(".answer")).toHaveText(["Open trash", "Undo"]);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  // and: only yours is left, read again too
  await expect(graces).toHaveCount(0);
  await expect(
    given.getByRole("heading", { name: "Comments · 1" }),
  ).toBeVisible();
  await page.reload();
  await expect(given.locator(".note")).toHaveCount(1);

  // given: Grace gave more
  await aDraftOn(page, { kind: "whole" }, "Grace again.");
  await submit();

  // when: it is deleted from the comments view
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  const notes = commentsView(page).locator(".note");
  await expect(notes).toHaveCount(2);
  await notes
    .filter({ hasText: "Grace again." })
    .getByRole("button", { name: "Delete this comment" })
    .click();

  // then: only yours is left, the toast telling where Grace's went
  await expect(notes).toHaveCount(1);
  await expect(notes.nth(0)).toContainText("Mine.");
  await expect(page.locator(".toast.info")).toContainText(
    "The comment went into the trash.",
  );

  // when: yours is deleted there too
  await notes
    .nth(0)
    .getByRole("button", { name: "Delete this comment" })
    .click();
  // then: none is left
  await expect(notes).toHaveCount(0);
});

test("a comment deleted comes back by the toast's undo, lies in the trash with what else it was, and its replies keep their place while it is there", async ({
  page,
}) => {
  // given: a copy with a comment given and replied to
  await aCopyOfAWorkWritten(page, "CommentTrashed");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(page, { kind: "whole" }, "Which boats?");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const [root] = (await submitted.json()) as { id: string }[];
  const replied = await page.request.post(`${API}/comments`, {
    data: {
      about: { kind: "comment", comment: root.id },
      text: [{ kind: "paragraph", runs: [{ kind: "text", text: "The fishing boats." }] }],
    },
  });
  expect(replied.ok(), await replied.text()).toBe(true);
  const restored: number[] = [];
  page.on("response", (response) => {
    if (new URL(response.url()).pathname === `/api/comments/${root.id}/restore`) {
      restored.push(response.status());
    }
  });
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  const given = commentsColumn(page).getByRole("region", { name: "Comments given" });
  const boats = given.locator(".note", { hasText: "Which boats?" });

  // when: it is deleted
  await boats.getByRole("button", { name: "Delete this comment" }).click();
  // then: it leaves the column, told by a toast
  await expect(boats).toHaveCount(0);
  const told = page.locator(".toast.info");
  await expect(told).toContainText("The comment went into the trash.");

  // when: the toast's undo is chosen
  await told.locator(".answer", { hasText: "Undo" }).click();
  // then: it is taken out of the trash, and shows where it was
  await expect.poll(() => restored).toEqual([204]);
  await expect(boats).toHaveCount(1);

  // when: it is deleted again, and the copy read again
  await boats.getByRole("button", { name: "Delete this comment" }).click();
  await expect(boats).toHaveCount(0);
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  // then: the thread shows the comment deleted, with nothing to do with it, and its reply still there
  const kept = given.locator(".note").first();
  await expect(kept).toContainText("Comment deleted");
  await expect(kept.getByRole("button", { name: "Delete this comment" })).toHaveCount(0);
  await expect(kept.getByRole("button", { name: /1 reply/ })).toBeVisible();

  // when: the trash is opened, once it has heard of the comment
  const trash = page.getByRole("list", { name: "Trash" });
  await expect(async () => {
    await page.goto(`/projects/${projectOf(page)}/trash`);
    await expect(trash.getByText("“Which boats?”")).toBeVisible({ timeout: 2_000 });
  }).toPass();
  // then: it lists the comment by what it said, where it was given and its replies
  await expect(trash.getByText(/^Comment ·/)).toBeVisible();
  await expect(trash.locator(".told-beside")).toContainText("In “As written” · 1 reply");

  // when: it is restored there
  await trash.getByRole("button", { name: "Restore" }).click();
  // then: it is taken out of the trash, and the trash is empty
  await expect.poll(() => restored).toEqual([204, 204]);
  await expect(page.getByText("Nothing is in the trash.")).toBeVisible();
});

test("comments given elsewhere shows without reading again in the copy's column and the views' count, and is offered in the comments view", async ({
  page,
}) => {
  // given: a copy open with its comments, the comments given in its project followed
  const following = followedOn(page, "comments");
  await aCopyOfAWorkWritten(page, "ReadingFollowed");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  await following;
  const given = commentsColumn(page).getByRole("region", { name: "Comments given" });

  // when: comments are given in the copy elsewhere
  await aDraftOn(page, { kind: "whole" }, "Lovely.");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const [lovely] = (await submitted.json()) as { id: string }[];

  // then: it shows in the column, and the views count it pending
  await expect(given.locator(".note", { hasText: "Lovely." })).toBeVisible();
  await expect(views(page).locator(".count")).toHaveText("1");

  // when: the comments view is open, and the piece is marked done elsewhere
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  const notes = commentsView(page).locator(".note");
  await expect(notes).toHaveCount(1);
  const marked = await page.request.put(`${API}/comments/${lovely.id}/done`);
  expect(marked.ok(), await marked.text()).toBe(true);

  // then: it is pending no more there
  await expect(notes).toHaveCount(0);

  // when: more is given elsewhere
  const drafted = await page.request.post(`${API}/comments`, {
    data: {
      about: {
        kind: "reading_copy",
        reading_copy: copy,
        place: { kind: "whole" },
      },
      text: [
        {
          kind: "paragraph",
          runs: [{ kind: "text", text: "Still thinking." }],
        },
      ],
    },
  });
  expect(drafted.ok(), await drafted.text()).toBe(true);
  draftsMade.set(page, [(await drafted.json()).id]);
  const more = await draftsSubmitted(page, copy);
  expect(more.ok(), await more.text()).toBe(true);

  // then: the list stays as it is, and says something new was given
  const given_since = commentsView(page).getByRole("button", {
    name: "One new comment · Show it",
  });
  await expect(given_since).toBeVisible();
  await expect(notes).toHaveCount(0);

  // when: it is shown
  await given_since.click();
  // then: it is in the list, and the offer is gone
  await expect(notes).toHaveCount(1);
  await expect(notes.nth(0)).toContainText("Still thinking.");
  await expect(given_since).toHaveCount(0);
});

test("a comment given is replied to in the copy's column, the reply sent at once, changed and deleted once asked", async ({
  page,
}) => {
  // given: a copy with a comment given, its comments open
  await aCopyOfAWorkWritten(page, "ReadingReplies");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(page, { kind: "whole" }, "Which boats?");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  const note = commentsColumn(page)
    .getByRole("region", { name: "Comments given" })
    .locator(".note", { hasText: "Which boats?" });
  const thread = note.getByRole("region", { name: "Replies" });

  // when: a reply is written and sent
  await thread.getByRole("button", { name: "Reply to this comment" }).click();
  await thread
    .getByRole("textbox", { name: "Your comment" })
    .fill("The fishing boats.");
  await thread.getByRole("button", { name: "Send reply" }).click();

  // then: it is in the thread at once, by you
  const reply = thread.locator(".reply", { hasText: "The fishing boats." });
  await expect(reply.locator(".who")).toContainText("You");
  // when: it is replied to in turn
  await reply.getByRole("button", { name: "Reply to this reply" }).click();
  // then: the answer begins quoting it, by whom, and is written after the quote
  const answer = thread.getByRole("textbox", { name: "Your comment" });
  await expect(answer.locator("blockquote")).toHaveText(
    "You: The fishing boats.",
  );
  await page.keyboard.type("Thanks!");
  await expect(answer.locator("p").last()).toHaveText("Thanks!");
  // and: the quote is taken away by Backspace at its start, ProseMirror following the cursor a moment late headless
  for (const _ of "Thanks!" + " " + "You: The fishing boats.") {
    await page.keyboard.press("ArrowLeft");
  }
  await expect
    .poll(
      async () => {
        await page.keyboard.press("Backspace");
        return answer.locator("blockquote").count();
      },
      { intervals: [300] },
    )
    .toBe(0);
  await thread.getByRole("button", { name: "Cancel" }).click();

  // and: the thread counts it once put away
  await thread.getByRole("button", { name: "Hide replies" }).click();
  await expect(thread.getByRole("button", { name: "1 reply" })).toBeVisible();

  // when: the copy is read again, and the thread opened
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  await thread.getByRole("button", { name: "1 reply" }).click();

  // then: the reply is kept
  await expect(reply).toBeVisible();

  // when: it is changed
  await reply.getByRole("button", { name: "Change this reply" }).click();
  const field = thread.getByRole("textbox", { name: "Your comment" });
  await expect(field).toHaveText("The fishing boats.");
  await field.press("End");
  await page.keyboard.type(" At dawn.");
  await page.keyboard.press("ControlOrMeta+Enter");

  // then: it says so, marked edited
  const changed = thread.locator(".reply", { hasText: "At dawn." });
  await expect(changed.locator(".who")).toContainText("edited");

  // when: it is deleted
  await changed.getByRole("button", { name: "Delete this reply" }).click();

  // then: a toast tells it went into the trash
  await expect(page.locator(".toast.info")).toContainText(
    "The reply went into the trash. You can restore it there for 30 days.",
  );
  // and: the thread is empty, with nothing to open
  await expect(thread.locator(".reply")).toHaveCount(0);
  await expect(
    thread.getByRole("button", { name: /repl(y|ies)$/ }),
  ).toHaveCount(0);
});

test("a comment's thread is read and replied to in the comments view, and read in the scene's inspector", async ({
  page,
}) => {
  // given: a copy of a written work, its first scene commented on and the comment replied to
  const { placed } = await aWorkWritten(page, "ThreadsElsewhere");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(page, { kind: "scene", scene: placed.harbour }, "Slow start.");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const [root] = (await submitted.json()) as { id: string }[];
  const replied = await page.request.post(`${API}/comments`, {
    data: {
      about: { kind: "comment", comment: root.id },
      text: [
        {
          kind: "paragraph",
          runs: [{ kind: "text", text: "It speeds up later." }],
        },
      ],
    },
  });
  expect(replied.ok(), await replied.text()).toBe(true);

  // when: the comments view is opened, and the comment's thread
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  const thread = commentsView(page)
    .locator(".note", { hasText: "Slow start." })
    .getByRole("region", { name: "Replies" });
  await thread.getByRole("button", { name: "1 reply" }).click();

  // then: the reply is there
  await expect(thread.locator(".reply")).toHaveText(/It speeds up later\./);

  // when: it is replied to from there
  await thread.getByRole("button", { name: "Reply to this comment" }).click();
  await thread
    .getByRole("textbox", { name: "Your comment" })
    .fill("I'll tighten it.");
  await thread.getByRole("button", { name: "Send reply" }).click();

  // then: the thread holds both, in the order sent
  await expect(thread.locator(".reply")).toHaveCount(2);
  await expect(thread.locator(".reply").last()).toContainText(
    "I'll tighten it.",
  );

  // when: the scene's comments are opened in the writing view
  await openView(page, "Write");
  await page
    .locator(`.scene-row[data-scene-row="${placed.harbour}"]`)
    .getByRole("button", { name: "1 comment not done on this scene" })
    .click();
  const inInspector = page
    .getByRole("complementary", { name: "This scene" })
    .getByRole("region", { name: "Comments" })
    .getByRole("region", { name: "Replies" });

  // then: the comment counts both replies, and opens them
  await inInspector.getByRole("button", { name: "2 replies" }).click();
  await expect(inInspector.locator(".reply")).toHaveCount(2);
});

test("replies given elsewhere show in a comment's thread as they come, open or not, and it stays open as the comment changes", async ({
  page,
}) => {
  // given: a copy with a comment given, its comments open and followed
  const following = followedOn(page, "comments");
  await aCopyOfAWorkWritten(page, "ThreadsLive");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(page, { kind: "whole" }, "Which boats?");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const [root] = (await submitted.json()) as { id: string }[];
  await page.reload();
  if ((await commentsTab(page).getAttribute("aria-expanded")) === "false") {
    await commentsTab(page).click();
  }
  await following;
  const note = commentsColumn(page)
    .getByRole("region", { name: "Comments given" })
    .locator(".note", { hasText: "Which boats?" });
  const thread = note.getByRole("region", { name: "Replies" });
  const replyElsewhere = async (saying: string) => {
    const replied = await page.request.post(`${API}/comments`, {
      data: {
        about: { kind: "comment", comment: root.id },
        text: [
          { kind: "paragraph", runs: [{ kind: "text", text: saying }] },
        ],
      },
    });
    expect(replied.ok(), await replied.text()).toBe(true);

    return ((await replied.json()) as { id: string }).id;
  };

  // when: a reply is given elsewhere while the thread is closed
  await replyElsewhere("The fishing boats.");
  // then: the thread counts it
  await expect(thread.getByRole("button", { name: "1 reply" })).toBeVisible();

  // when: it is opened, and another reply is given elsewhere
  await thread.getByRole("button", { name: "1 reply" }).click();
  const later = await replyElsewhere("At dawn.");
  // then: both are in the open thread
  await expect(thread.locator(".reply")).toHaveCount(2);
  await expect(thread.locator(".reply").last()).toContainText("At dawn.");

  // when: the comment is marked done elsewhere
  const marked = await page.request.put(`${API}/comments/${root.id}/done`);
  expect(marked.ok(), await marked.text()).toBe(true);
  // then: it is among what is done, its thread still open with both replies
  await commentsColumn(page)
    .getByRole("region", { name: "Comments given" })
    .getByRole("button", { name: "Done · 1", exact: true })
    .click();
  await expect(thread.locator(".reply")).toHaveCount(2);

  // when: a reply is deleted elsewhere
  const deleted = await page.request.delete(`${API}/comments/${later}`);
  expect(deleted.ok(), await deleted.text()).toBe(true);
  // then: it goes from the thread
  await expect(thread.locator(".reply")).toHaveCount(1);
});

test("a comment is on a page of its own, opened from the comments view, its link copied there, its thread open, and shown deleted once deleted there", async ({
  page,
}) => {
  // given: a copy with a comment given and replied to
  await aCopyOfAWorkWritten(page, "CommentPage");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(page, { kind: "whole" }, "Which boats?");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const [root] = (await submitted.json()) as { id: string }[];
  const replied = await page.request.post(`${API}/comments`, {
    data: {
      about: { kind: "comment", comment: root.id },
      text: [
        {
          kind: "paragraph",
          runs: [{ kind: "text", text: "The fishing boats." }],
        },
      ],
    },
  });
  expect(replied.ok(), await replied.text()).toBe(true);

  // when: the comments view is opened, and the comment's time followed
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  const listed = commentsView(page).locator(".note").first();
  await listed.getByRole("link", { name: "Open on a page of its own" }).click();

  // then: the comment is on its own page, its thread open with the reply
  await expect(page).toHaveURL(new RegExp(`/comments/${root.id}$`));
  const piece = page.locator(".comments-piece .note");
  await expect(piece).toHaveCount(1);
  await expect(piece).toContainText("Which boats?");
  await expect(
    piece.getByRole("region", { name: "Replies" }).locator(".reply"),
  ).toContainText("The fishing boats.");
  // when: its link is copied there
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await piece.getByRole("button", { name: "Copy link" }).click();
  // then: the clipboard holds the page's whole address
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe(page.url());
  // and: the way back leads to all the comments
  await expect(
    page.getByRole("link", { name: "All comments" }),
  ).toHaveAttribute("href", /\/comments$/);

  // when: it is deleted there
  await piece.getByRole("button", { name: "Delete this comment" }).click();

  // then: all the comments are shown again, the comment shown deleted, as its reply waits on it in the trash
  await expect(page).toHaveURL(/\/comments$/);
  await expect(commentsView(page).locator(".note")).toHaveCount(1);
  await expect(commentsView(page).locator(".note")).toContainText("Comment deleted");

  // when: the comment's page is opened again
  await page.goto(page.url() + `/${root.id}`);
  // then: it shows the comment deleted, saying nothing
  await expect(page.getByText("Comment deleted")).toBeVisible();
  await expect(page.getByText("Which boats?")).toHaveCount(0);
});

test("a reply's link opens its thread on the page of the comment it answers, the reply pointed out", async ({
  page,
}) => {
  // given: a copy with a comment given and replied to
  await aCopyOfAWorkWritten(page, "CommentReplyPage");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  await aDraftOn(page, { kind: "whole" }, "Which boats?");
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const [root] = (await submitted.json()) as { id: string }[];
  const replied = await page.request.post(`${API}/comments`, {
    data: {
      about: { kind: "comment", comment: root.id },
      text: [
        {
          kind: "paragraph",
          runs: [{ kind: "text", text: "The fishing boats." }],
        },
      ],
    },
  });
  expect(replied.ok(), await replied.text()).toBe(true);
  const reply = (await replied.json()) as { id: string };
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  await expect(commentsView(page).locator(".note")).toHaveCount(1);

  // when: the reply's own link is opened
  await page.goto(page.url() + `/${reply.id}`);

  // then: the comment it answers is shown, its thread open
  const piece = page.locator(".comments-piece .note");
  await expect(piece).toHaveCount(1);
  await expect(piece).toContainText("Which boats?");
  // and: the reply is pointed out in it
  const pointed = piece
    .getByRole("region", { name: "Replies" })
    .locator(`.reply[data-comments="${reply.id}"]`);
  await expect(pointed).toContainText("The fishing boats.");
  await expect(pointed).toHaveClass(/pointed-at/);
});

test("typing @ offers the project's members to mention, chosen by keys or a click, and the mention is kept", async ({
  page,
}) => {
  // given: a project whose comments may mention Grace Hopper and Ada Lovelace, and a copy's comments;
  // with accounts Ada is the owner signed in, the one real member, as the server lets only members be mentioned;
  // without accounts the server tells nobody, and lets anyone be mentioned
  let ada = "account_ada";
  await page.route(
    (url) => url.pathname === "/api/comments/mentionable",
    async (route) => {
      const told = await (await route.fetch()).text();
      const mentionable: { account?: string }[] = told ? JSON.parse(told) : [];
      ada = mentionable[0]?.account ?? ada;
      await route.fulfill({
        json: [
          { account: "account_grace", name: "Grace Hopper" },
          { account: ada, name: "Ada Lovelace" },
        ],
      });
    },
  );
  await aCopysComments(page, "ReadingMentions");
  await commentsColumn(page)
    .getByRole("button", { name: "Comment on the whole copy" })
    .click();
  const offered = commentsColumn(page).getByRole("listbox", {
    name: "Mention someone",
  });

  // when: "@" is typed
  await commentField(page).pressSequentially("Ask @");
  // then: every member is offered, the first marked
  await expect(offered.getByRole("option")).toHaveText([
    "@Grace Hopper",
    "@Ada Lovelace",
  ]);
  await expect(offered.getByRole("option").first()).toHaveAttribute(
    "aria-selected",
    "true",
  );

  // when: a letter narrows them, by a word of the name
  await page.keyboard.type("lo");
  // then: only Ada is offered
  await expect(offered.getByRole("option")).toHaveText(["@Ada Lovelace"]);

  // when: she is chosen by Enter
  await page.keyboard.press("Enter");
  // then: the offer is gone and she is mentioned in the comment, which goes on after her
  await expect(offered).toHaveCount(0);
  await expect(commentField(page).locator(".mention")).toHaveText(
    "@Ada Lovelace",
  );
  await page.keyboard.type("about the boats.");

  // when: another is begun, the choice moved down by a key, and Escape puts the offer away
  await page.keyboard.type(" @");
  await page.keyboard.press("ArrowDown");
  await expect(offered.getByRole("option").nth(1)).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await page.keyboard.press("Escape");
  // then: the offer is gone, and the comment is still being written
  await expect(offered).toHaveCount(0);
  await expect(commentField(page)).toBeVisible();

  // when: the comment is saved
  await page.keyboard.press("Backspace");
  await commentsColumn(page).getByRole("button", { name: "Save the draft" }).click();

  // then: the draft keeps whom it mentions, leading to their page
  const drafts = commentsColumn(page).getByRole("region", { name: "Your drafts" });
  await expect(drafts).toContainText("about the boats.");
  await expect(drafts.locator("a.mention")).toHaveAttribute(
    "href",
    `/people/${ada}`,
  );
});

test("in a reading copy, @ also offers the guests its comments may mention, and a draft names them", async ({
  page,
}) => {
  // given: a copy's comments, whose comments may mention Priya, a guest
  const asked: URLSearchParams[] = [];
  await page.route(
    (url) => url.pathname === "/api/comments/mentionable",
    (route) => {
      asked.push(new URL(route.request().url()).searchParams);
      return route.fulfill({
        json: [{ guest: "guest_priya", name: "Priya Raman" }],
      });
    },
  );
  const posted: string[] = [];
  await page.route(
    (url) => url.pathname === "/api/comments",
    async (route) => {
      if (route.request().method() === "POST") {
        posted.push(route.request().postData() ?? "");
      }
      await route.continue();
    },
  );
  await aCopysComments(page, "ReadingGuestMentions");
  await commentsColumn(page)
    .getByRole("button", { name: "Comment on the whole copy" })
    .click();
  const offered = commentsColumn(page).getByRole("listbox", {
    name: "Mention someone",
  });

  // when: "@" and the start of her name are typed
  await commentField(page).pressSequentially("Ask @pri");
  // then: she is offered
  await expect(offered.getByRole("option")).toHaveText(["@Priya Raman"]);
  // and: the comments were asked whom it may mention in the project, and in this copy besides
  const copy = new URL(page.url()).pathname.split("/").pop();
  expect(asked.at(-1)?.get("project")).toMatch(/^project_/);
  expect(asked.at(-1)?.get("subject")).toBe(`reading_copy:${copy}`);

  // when: she is chosen and the draft saved
  await page.keyboard.press("Enter");
  await expect(commentField(page).locator(".mention")).toHaveText("@Priya Raman");
  await page.keyboard.type("about the boats.");
  await commentsColumn(page).getByRole("button", { name: "Save the draft" }).click();

  // then: the draft sent names her as a guest
  await expect.poll(() => posted.length).toBe(1);
  expect(JSON.parse(posted[0]).text).toEqual([
    {
      kind: "paragraph",
      runs: [
        { kind: "text", text: "Ask " },
        { kind: "mention", guest: "guest_priya", name: "Priya Raman" },
        { kind: "text", text: " about the boats." },
      ],
    },
  ]);
});

test("in the comments view, @ in a reply offers the guests the copy's comments may mention too", async ({
  page,
}) => {
  // given: a comment given on a copy, whose comments may mention Priya, a guest, when asked in its thread
  const { placed } = await aWorkWritten(page, "ThreadGuestMentions");
  await aCopyMade(page, {
    name: "As written",
    shared: { kind: "work" },
    open_until: null,
    deleted_on: null,
  });
  await copiesListed(page, ["As written"]);
  await openTheReadingView(page);
  await switcher(page).click();
  await whatToRead(page)
    .getByRole("link", { name: /As written/ })
    .click();
  await expect(switcher(page)).toContainText("As written");
  await aDraftOn(page, { kind: "scene", scene: placed.harbour }, "Slow start.");
  const copy = new URL(page.url()).pathname.split("/").pop()!;
  const submitted = await draftsSubmitted(page, copy);
  expect(submitted.ok(), await submitted.text()).toBe(true);
  const [root] = (await submitted.json()) as { id: string }[];
  const asked: (string | null)[] = [];
  await page.route(
    (url) => url.pathname === "/api/comments/mentionable",
    (route) => {
      const subject = new URL(route.request().url()).searchParams.get("subject");
      asked.push(subject);
      return route.fulfill({
        json: subject?.startsWith("comment:")
          ? [{ guest: "guest_priya", name: "Priya Raman" }]
          : [],
      });
    },
  );

  // when: the comments view is opened, a reply begun on the comment, and "@" typed with the start of her name
  await views(page)
    .getByRole("link", { name: /^Comments/ })
    .click();
  const thread = commentsView(page)
    .locator(".note", { hasText: "Slow start." })
    .getByRole("region", { name: "Replies" });
  await thread.getByRole("button", { name: "Reply to this comment" }).click();
  await thread
    .getByRole("textbox", { name: "Your comment" })
    .pressSequentially("Ask @pri");

  // then: she is offered
  await expect(
    thread
      .getByRole("listbox", { name: "Mention someone" })
      .getByRole("option"),
  ).toHaveText(["@Priya Raman"]);
  // and: the comments were asked whom it may mention in the comment's thread
  expect(asked.at(-1)).toBe(`comment:${root.id}`);
});

test("someone's own page shows who they are, and says so where they are not there", async ({
  page,
}) => {
  // given: Ada Lovelace's profile, as someone sharing a project with her sees it
  await page.route(
    (url) => url.pathname === "/api/accounts/account_ada/profile",
    (route) =>
      route.fulfill({
        json: { account: "account_ada", name: "Ada Lovelace" },
      }),
  );

  // when: her page is opened
  await page.goto("/people/account_ada");

  // then: it is headed by her name, with her initial, and says more is to come
  await expect(
    page.getByRole("heading", { level: 1, name: "Ada Lovelace" }),
  ).toBeVisible();
  await expect(page.locator(".person-picture .avatar")).toHaveText("A");
  await expect(page.locator(".person-more-later")).toBeVisible();

  // when: the page of someone the server knows nothing of is opened
  await page.goto("/people/account_nobody");

  // then: it says there is nobody to see
  await expect(
    page.getByRole("heading", { level: 1, name: "Nobody to see here" }),
  ).toBeVisible();
});
