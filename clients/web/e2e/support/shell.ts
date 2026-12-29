import { expect, type Page } from "@playwright/test";

import { followingLive } from "./live";

/** Where the tests open the service, as their config says. */
export const ORIGIN = process.env.WEAVELING_E2E_ORIGIN ?? "http://127.0.0.1:3100";

export const API = `${ORIGIN}/api`;

const aName = (of: string) =>
  `Project ${of} ${crypto.randomUUID().slice(0, 8)}`;

export const views = (page: Page) =>
  page.getByRole("navigation", { name: "Views" });

/** The switch to a project's other views, on the view's step of the path. */
export const viewsSwitch = (page: Page) =>
  page.getByRole("navigation", { name: "Path" }).locator(".views-button");

/** Opens a project's view by its tab, or on a phone, where there are no tabs, through the path's switch. */
export const openView = async (page: Page, name: string) => {
  if ((page.viewportSize()?.width ?? Infinity) <= 480) {
    await viewsSwitch(page).click();
  }
  await views(page).getByRole("link", { name, exact: true }).click();
};

const slugOf = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");

export async function aNewProject(
  page: Page,
  named: string,
  { boardNamed = "Board" } = {},
): Promise<string> {
  followingLive(page);
  const title = aName(named);
  const made = await page.request.post(`${API}/projects`, {
    data: { name: title, language: "en" },
  });
  expect(made.ok()).toBe(true);
  const { id } = await made.json();
  await expect
    .poll(async () => {
      const listed = await (await page.request.get(`${API}/projects`)).json();
      return listed.some((project: { id: string }) => project.id === id);
    }, { timeout: 15_000 })
    .toBe(true);

  await page.goto(`/projects/${slugOf(title)}-${id}/board`);
  await onTheBoard(page, boardNamed);

  return title;
}

export async function anOpenProject(
  page: Page,
  named: string,
): Promise<string> {
  const title = await aNewProject(page, named);

  await openThePool(page);

  return title;
}

export async function captureIdea(page: Page, idea: string) {
  await page.getByRole("textbox", { name: "What is the idea?" }).fill(idea);
  await page.getByRole("button", { name: "Capture", exact: true }).click();
  await expect(
    page.getByRole("list", { name: "Ideas" }).getByText(idea),
  ).toBeVisible();
  await catalogued(page, [idea]);
}

export async function onTheBoard(page: Page, named = "Board") {
  await expect(page.getByRole("region", { name: named })).toBeVisible();
}

export async function openTheBoard(page: Page) {
  await openView(page, "Board");
  await onTheBoard(page);
}

export async function openTheOutline(page: Page) {
  await openView(page, "Outline");
  await expect(
    page.getByRole("button", { name: "Add a section" }),
  ).toBeVisible();
}

export async function openThePool(page: Page) {
  await openView(page, "Ideas");
  await expect(
    page.getByRole("heading", { name: "Ideas", exact: true }),
  ).toBeVisible();
}

export async function aSceneMade(page: Page): Promise<string> {
  const project = new URL(page.url()).pathname.split("/")[2];
  const made = await page.request.post(`${API}/scenes`, {
    data: { project: project.split("-").pop() },
  });
  expect(made.status()).toBe(201);

  return (await made.json()).id;
}

export async function aLooseScene(page: Page): Promise<string> {
  const id = await aSceneMade(page);
  await sceneCatalogued(page, id);

  return id;
}

async function cataloguedScenes(
  page: Page,
): Promise<{ id: string; title: string }[]> {
  const project = new URL(page.url()).pathname.split("/")[2].split("-").pop();
  const listed = await page.request.get(`${API}/scenes?project=${project}`);

  return (await listed.json()).scenes;
}

async function cataloguedScene(page: Page, scene: string) {
  return (await cataloguedScenes(page)).find((held) => held.id === scene);
}

const CATALOGUED_PER_SCENE = 250;

export async function scenesCatalogued(page: Page, scenes: string[]) {
  await expect
    .poll(
      async () => {
        const listed = new Set(
          (await cataloguedScenes(page)).map((held) => held.id),
        );

        return scenes.filter((scene) => !listed.has(scene));
      },
      {
        message:
          "the scenes listing is a projection, so a fresh page can only show what it has caught up with",
        timeout: Math.max(5_000, scenes.length * CATALOGUED_PER_SCENE),
      },
    )
    .toEqual([]);
}

export async function sceneCatalogued(
  page: Page,
  scene: string,
  title?: string,
) {
  await expect
    .poll(async () => (await cataloguedScene(page, scene))?.title, {
      message:
        "the scenes listing is a projection, so a fresh page can only show what it has caught up with",
    })
    .toBe(title ?? "");
}

async function cataloguedTitles(page: Page): Promise<string[]> {
  const project = new URL(page.url()).pathname.split("/")[2].split("-").pop();
  const listed = await page.request.get(`${API}/ideas?project=${project}`);

  return (await listed.json()).ideas.map((idea: { title: string }) => idea.title);
}

export async function catalogued(page: Page, titles: string[]) {
  await expect
    .poll(() => cataloguedTitles(page), {
      message:
        "the ideas catalog is a projection, so a fresh page can only show what it has caught up with",
    })
    .toEqual(expect.arrayContaining(titles));
}

export async function uncatalogued(page: Page, titles: string[]) {
  await expect
    .poll(
      async () =>
        (await cataloguedTitles(page)).filter((title) =>
          titles.includes(title),
        ),
      {
        message:
          "the ideas catalog is a projection, so a deletion leaves a fresh page only once it has caught up",
      },
    )
    .toEqual([]);
}
