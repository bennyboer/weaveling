import { test, expect, type Page } from "./support/test";

import { aNewProject } from "./support/shell";

const projectDetailsButton = (page: Page) =>
  page.getByRole("button", { name: "Project details" });

const projectDetails = (page: Page) =>
  page.getByRole("dialog", { name: "Project details" });

/// Whether the element holding the focus lies inside the open dialog.
const focusInsideTheDialog = (page: Page) =>
  page.evaluate(() => document.activeElement?.closest("[role=dialog]") !== null);

test("a dialog takes the focus as it opens, keeps Tab inside it and gives the focus back as it closes", async ({
  page,
}) => {
  // given: a project, and the keyboard on its details button
  await aNewProject(page, "Keyed");
  await projectDetailsButton(page).focus();

  // when: the details are opened with the keyboard
  await page.keyboard.press("Enter");

  // then: the focus is on the dialog's first field
  await expect(projectDetails(page)).toBeVisible();
  await expect(projectDetails(page).getByLabel("Title")).toBeFocused();

  // when: Tab is pressed again and again, forwards and back
  for (let nth = 0; nth < 20; nth++) {
    await page.keyboard.press("Tab");

    // then: the focus never leaves the dialog
    expect(await focusInsideTheDialog(page)).toBe(true);
  }
  for (let nth = 0; nth < 20; nth++) {
    await page.keyboard.press("Shift+Tab");

    // and: nor going back
    expect(await focusInsideTheDialog(page)).toBe(true);
  }

  // when: the dialog is closed with Escape
  await page.keyboard.press("Escape");

  // then: the focus is back on the button that opened it
  await expect(projectDetails(page)).toBeHidden();
  await expect(projectDetailsButton(page)).toBeFocused();
});
