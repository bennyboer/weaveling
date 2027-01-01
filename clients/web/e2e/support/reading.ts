import { expect, type Page } from "@playwright/test";

import { API, openView } from "./shell";
import { projectOf } from "./writing";

export const work = (page: Page) => page.locator(".reading-view").getByRole("article");

export async function openTheReadingView(page: Page) {
  await openView(page, "Read");
  await expect(work(page)).toBeVisible();
}

/// Waits until the readings have been told every one of these words.
/// A scene first tells its text as it opens, still empty, so counting scenes is not enough.
export async function toldToTheReadings(page: Page, words: string[]) {
  await expect
    .poll(
      async () => {
        const live = await page.request.get(
          `${API}/readings/live?project=${projectOf(page)}`,
        );
        const told = live.ok() ? JSON.stringify(await live.json()) : "";

        return words.filter((said) => !told.includes(said));
      },
      {
        message:
          "a live scene tells its text every couple of seconds, and the readings keep it from the message",
        timeout: 20_000,
      },
    )
    .toEqual([]);
}

/// Waits until the readings have heard of the project, so its work is there to be read.
export async function readable(page: Page) {
  await expect
    .poll(
      async () =>
        (
          await page.request.get(
            `${API}/readings/live?project=${projectOf(page)}`,
          )
        ).status(),
      { message: "the readings learn of a project from its start" },
    )
    .toBe(200);
}

/// Waits until the readings know the work's sections by these titles, as the outline tells them a moment after it changes.
export async function sectionsKnownToTheReadings(page: Page, titles: string[]) {
  await expect
    .poll(
      async () => {
        const live = await page.request.get(
          `${API}/readings/live?project=${projectOf(page)}`,
        );
        const told = live.ok() ? JSON.stringify(await live.json()) : "";

        return titles.filter((title) => !told.includes(`"${title}"`));
      },
      { message: "the readings learn of the sections from the outline's messages" },
    )
    .toEqual([]);
}

export const switcher = (page: Page) => page.locator(".reading-view .switcher");

export const whatToRead = (page: Page) =>
  page.getByRole("dialog", { name: "What to read" });

export const sharing = (page: Page) =>
  page.getByRole("dialog", { name: "Share a reading copy" });

export const next = (page: Page) => sharing(page).getByRole("button", { name: "Next" });

/// Chooses on the last step to only make the copy, inviting nobody yet.
export async function onlyMade(page: Page) {
  await sharing(page)
    .getByRole("radio", { name: /^Only make it, I want to comment first/ })
    .check();
}

/// Goes on from the first step to the last, taking what each step holds.
export async function toTheLastStep(page: Page) {
  await next(page).click();
  await next(page).click();
  await expect(sharing(page)).toContainText("Step 3 of 3");
}

export const commentsColumn = (page: Page) =>
  page.getByRole("complementary", { name: "Comments" });

export const commentsTab = (page: Page) =>
  page.locator('.drawer-tab[aria-controls="reading-comments"]');

export const madeForTheComment = (page: Page) =>
  page.getByRole("dialog", { name: "Your comment goes into a reading copy" });

/// Selects the words given in the copy's text, from where the first begins to where the last ends, as a reader would with the mouse.
export async function selecting(page: Page, from: string, to: string, letGo = true) {
  await work(page).evaluate(
    (text, [from, to, letGo]) => {
      const walker = document.createTreeWalker(text, NodeFilter.SHOW_TEXT);
      const found: { node: Text; at: number }[] = [];
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        for (const words of [from, to]) {
          const at = node.textContent!.indexOf(words);
          if (
            at >= 0 &&
            found.length < 2 &&
            (found.length === 0 ? words === from : words === to)
          ) {
            found.push({
              node: node as Text,
              at: words === to ? at + words.length : at,
            });
          }
        }
      }
      const range = document.createRange();
      range.setStart(found[0].node, found[0].at);
      range.setEnd(found[1].node, found[1].at);
      const selection = window.getSelection()!;
      selection.removeAllRanges();
      selection.addRange(range);
      if (letGo) {
        window.dispatchEvent(new PointerEvent("pointerup"));
      }
    },
    [from, to, letGo] as const,
  );
}
