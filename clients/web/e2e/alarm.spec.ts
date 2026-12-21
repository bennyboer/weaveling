import { test, expect, type Page } from "./support/test";

import {
  answeringRefusals,
  REFUSALS,
  refusalNumbered,
  refused,
  type Refused,
  seeingTheAlarm,
} from "./support/alarm";
import { routingLive } from "./support/live";

test.beforeEach(async ({ page }) => {
  await seeingTheAlarm(page);
});

const A_BEAT = 500;

const alarm = (page: Page) =>
  page
    .getByRole("contentinfo", { name: "Status" })
    .getByRole("button", { name: "Changes that could not be applied" });

const dialog = (page: Page) =>
  page.getByRole("dialog", { name: "Changes that could not be applied" });

const entries = (page: Page) =>
  dialog(page)
    .getByRole("list", { name: "Refused changes" })
    .getByRole("listitem");

async function aServerAnswering(page: Page, answer: () => Refused[]) {
  await answeringRefusals(page, answer);
}

async function aServerHolding(page: Page, start: Refused[]) {
  let held = start;
  const actedOn = (url: string) => url.split("/").at(-2);

  await aServerAnswering(page, () => held);
  await page.route(`${REFUSALS}/retry`, (route) => {
    const { listener, acknowledged_too } = route.request().postDataJSON();
    held = held.filter(
      (refusal) =>
        !refusal.may_be_tried_again ||
        (listener && refusal.listener !== listener) ||
        (!acknowledged_too && refusal.acknowledged_at !== null),
    );
    return route.fulfill({ status: 204 });
  });
  await page.route(`${REFUSALS}/*/retry`, (route) => {
    const id = actedOn(route.request().url());
    held = held.filter((refusal) => refusal.id !== id);
    return route.fulfill({ status: 204 });
  });
  await page.route(`${REFUSALS}/*/acknowledge`, (route) => {
    const id = actedOn(route.request().url());
    held = held.map((refusal) =>
      refusal.id === id
        ? { ...refusal, acknowledged_at: refused(1, { acknowledged: true }).acknowledged_at }
        : refusal,
    );
    return route.fulfill({ status: 204 });
  });
}

const asked = (page: Page) => page.waitForResponse(`${REFUSALS}/summary`);

async function told(page: Page) {
  const live = await routingLive(page, { withheld: ["refusals"] });
  let changes = 0;

  return () => {
    changes += 1;
    live.tell("refusals", { version: changes, event: { name: "REFUSALS_CHANGED" } });
  };
}

async function lookingAtTheRefusals(page: Page) {
  await page.goto("/");
  await alarm(page).click();
  await expect(dialog(page)).toBeVisible();
}

test("with nothing refused there is no alarm", async ({ page }) => {
  // given: nothing refused
  const first = asked(page);

  // when: the app is opened
  await page.goto("/");
  await first;
  await page.waitForTimeout(A_BEAT);

  // then: there is no alarm
  await expect(alarm(page)).toHaveCount(0);
});

test("a refusal raises the alarm", async ({ page }) => {
  // given: a refused change
  await aServerAnswering(page, () => [refused(1)]);

  // when: the app is opened
  await page.goto("/");

  // then: the alarm is raised
  await expect(alarm(page)).toHaveClass(/raised/);
});

test("the alarm sits at the very right of the status bar", async ({ page }) => {
  // given: a refused change
  await aServerAnswering(page, () => [refused(1)]);

  // when: the app is opened
  await page.goto("/");

  // then: the alarm sits at the right edge of the status bar
  const seen = (await alarm(page).boundingBox())!;
  const wide = page.viewportSize()!.width;
  expect(wide - (seen.x + seen.width)).toBeLessThanOrEqual(12);
});

test("refusals already acknowledged keep the alarm quiet but within reach", async ({
  page,
}) => {
  // given: a refused change already acknowledged
  await aServerAnswering(page, () => [refused(1, { acknowledged: true })]);
  const first = asked(page);

  // when: the app is opened
  await page.goto("/");
  await first;

  // then: the alarm is there but not raised
  await expect(alarm(page)).toBeVisible();
  await page.waitForTimeout(A_BEAT);
  expect(await alarm(page).getAttribute("class")).not.toContain("raised");
});

test("a refusal arriving later raises the alarm within a few seconds", async ({
  page,
}) => {
  // given: the app open with nothing refused
  let answer: Refused[] = [];
  await aServerAnswering(page, () => answer);
  const tell = await told(page);
  const first = asked(page);
  await page.goto("/");
  await first;
  await page.waitForTimeout(A_BEAT);
  await expect(alarm(page)).toHaveCount(0);

  // when: a change is refused and the client is told
  answer = [refused(1)];
  tell();

  // then: the alarm is raised
  await expect(alarm(page), "told of it, the client asks at once").toHaveClass(
    /raised/,
  );
});

test("a new refusal pulses, then settles, and is not pulsed for again", async ({
  page,
}) => {
  // given: a refused change
  await aServerAnswering(page, () => [refused(1)]);
  const tell = await told(page);

  // when: the app is opened
  await page.goto("/");

  // then: the alarm pulses, then settles
  await expect(alarm(page)).toHaveClass(/pulsing/);
  await expect(alarm(page)).not.toHaveClass(/pulsing/, { timeout: 3_000 });
  // when: the client is told the refusals changed
  const again = asked(page);
  tell();
  await again;
  await page.waitForTimeout(A_BEAT);
  // then: the alarm does not pulse again for the same refusal
  expect(
    await alarm(page).getAttribute("class"),
    "a refusal already heard must not keep drawing the eye",
  ).not.toContain("pulsing");
});

test("the alarm does not flash for someone who asked for less motion", async ({
  page,
}) => {
  // given: someone who asked for less motion
  await page.emulateMedia({ reducedMotion: "reduce" });
  // and: a refused change
  await aServerAnswering(page, () => [refused(1)]);

  // when: the app is opened
  await page.goto("/");

  // then: the alarm shows without animating
  await expect(alarm(page)).toBeVisible();
  expect(
    await alarm(page).evaluate((seen) => getComputedStyle(seen).animationName),
  ).toBe("none");
});

test("the alarm opens what was refused, in plain words", async ({ page }) => {
  // given: a refused change
  await aServerHolding(page, [refused(1)]);

  // when: the alarm is opened
  await lookingAtTheRefusals(page);

  // then: the change is listed in plain words, its technical reason folded away
  await expect(entries(page)).toHaveCount(1);
  await expect(entries(page)).toContainText(
    "A change to an idea did not reach the list of ideas.",
  );
  await expect(
    entries(page).getByText("the projection had not landed"),
    "the technical reason stays folded away until asked for",
  ).toBeHidden();

  // when: its details are opened
  await entries(page).getByText("Details").click();

  // then: the technical reason shows
  await expect(
    entries(page).getByText("the projection had not landed"),
  ).toBeVisible();
  await expect(entries(page).getByText("catalogue-idea")).toBeVisible();
});

test("a refusal nobody has words for still says something", async ({
  page,
}) => {
  // given: a change refused by a listener taken out since, which the catalogue has no words for
  await aServerHolding(page, [refused(1, { listener: "a-listener-taken-out-since" })]);

  // when: the alarm is opened
  await lookingAtTheRefusals(page);

  // then: a general sentence stands in for them
  await expect(entries(page)).toContainText(
    "A change did not reach every part of Weaveling.",
  );
});

test("trying again sends the change on and takes it off the list", async ({
  page,
}) => {
  // given: two refused changes listed
  await aServerHolding(page, [refused(1), refused(2)]);
  await lookingAtTheRefusals(page);
  const retried = page.waitForRequest(`${REFUSALS}/${refusalNumbered(2)}/retry`);

  // when: the first listed, the newest, is tried again
  await entries(page)
    .first()
    .getByRole("button", { name: "Try again" })
    .click();

  // then: it is sent on and leaves the list
  expect((await retried).method()).toBe("POST");
  await expect(entries(page)).toHaveCount(1);
});

test("trying the last one again leaves nothing to look at, and no alarm", async ({
  page,
}) => {
  // given: a single refused change listed
  await aServerHolding(page, [refused(1)]);
  await lookingAtTheRefusals(page);

  // when: it is tried again
  await entries(page).getByRole("button", { name: "Try again" }).click();

  // then: nothing is left to look at
  await expect(dialog(page)).toContainText("Nothing is left to look at.");
  // and: there is no alarm
  await expect(alarm(page)).toHaveCount(0);
});

test("acknowledging takes the change off the list until all are shown, and quiets the alarm", async ({
  page,
}) => {
  // given: a refused change listed
  await aServerHolding(page, [refused(1)]);
  await lookingAtTheRefusals(page);

  // when: it is acknowledged
  await entries(page).getByRole("button", { name: "Acknowledge" }).click();

  // then: it leaves the list of those not acknowledged
  await expect(dialog(page)).toContainText("Nothing is left to look at.");
  // and: the alarm is quiet
  await expect(alarm(page)).not.toHaveClass(/raised/);

  // when: all are shown
  await dialog(page).getByRole("button", { name: "All", exact: true }).click();

  // then: it is listed, greyed, and can still be tried again
  await expect(entries(page)).toHaveClass(/acknowledged/);
  await expect(
    entries(page).getByRole("button", { name: "Acknowledge" }),
  ).toHaveCount(0);
  await expect(
    entries(page).getByRole("button", { name: "Try again" }),
    "acknowledged is not given up on, so it can still be tried again",
  ).toBeVisible();
});

test("a change too old to try again says so and offers only acknowledging", async ({
  page,
}) => {
  // given: a refused change and one too old to try again
  await aServerHolding(page, [
    refused(1, { mayBeTriedAgain: false }),
    refused(2),
  ]);
  // when: the alarm is opened
  await lookingAtTheRefusals(page);
  await expect(entries(page)).toHaveCount(2);

  // then: the old one, listed last, says so and offers only acknowledging
  await expect(
    entries(page).nth(1).getByRole("button", { name: "Try again" }),
  ).toHaveCount(0);
  await expect(entries(page).nth(1)).toContainText(
    "This change is more than 30 days old and is not tried again",
  );
  await expect(
    entries(page).nth(1).getByRole("button", { name: "Acknowledge" }),
  ).toBeVisible();
  // and: the other can still be tried again
  await expect(
    entries(page).first().getByRole("button", { name: "Try again" }),
  ).toBeVisible();
  await expect(entries(page).first()).not.toContainText("30 days");
});

test("the dialog closes by its button, by Escape and by clicking outside", async ({
  page,
}) => {
  // given: a refused change
  await aServerHolding(page, [refused(1)]);

  // when: the dialog is opened and closed by its button
  await lookingAtTheRefusals(page);
  await dialog(page).getByRole("button", { name: "Close", exact: true }).click();
  // then: it closes
  await expect(dialog(page)).toHaveCount(0);

  // when: it is opened and escape pressed
  await alarm(page).click();
  await page.keyboard.press("Escape");
  // then: it closes
  await expect(dialog(page)).toHaveCount(0);

  // when: it is opened and somewhere outside clicked
  await alarm(page).click();
  await page.mouse.click(5, 5);
  // then: it closes
  await expect(dialog(page)).toHaveCount(0);
});

const note = (page: Page) =>
  page
    .getByRole("status")
    .filter({ hasText: "Some changes could not be applied." });

test("a new refusal brings a note pointing at the alarm", async ({ page }) => {
  // given: a new refused change
  await aServerAnswering(page, () => [refused(1)]);

  // when: the app is opened
  await page.goto("/");

  // then: a note points at the alarm
  await expect(note(page)).toBeVisible();
});

test("refusals arriving together bring a single note", async ({ page }) => {
  // given: three refused changes
  await aServerAnswering(page, () => [refused(1), refused(2), refused(3)]);

  // when: the app is opened
  await page.goto("/");

  // then: a single note shows
  await expect(note(page)).toHaveCount(1);
});

test("refusals already acknowledged bring no note", async ({ page }) => {
  // given: a refused change already acknowledged
  await aServerAnswering(page, () => [refused(1, { acknowledged: true })]);
  const first = asked(page);

  // when: the app is opened
  await page.goto("/");
  await first;
  await page.waitForTimeout(A_BEAT);

  // then: no note shows
  await expect(note(page)).toHaveCount(0);
});

test("the note opens the refusals and goes away", async ({ page }) => {
  // given: the app open with a refused change
  await aServerHolding(page, [refused(1)]);
  await page.goto("/");

  // when: the note is followed
  await note(page).getByRole("button", { name: "Show" }).click();

  // then: the refusals open
  await expect(dialog(page)).toBeVisible();
  // and: the note goes away
  await expect(note(page)).toHaveCount(0);
});

test("a dismissed note stays away for refusals already heard of", async ({
  page,
}) => {
  // given: the app open with a refused change
  await aServerAnswering(page, () => [refused(1)]);
  const tell = await told(page);
  await page.goto("/");

  // when: its note is dismissed
  await note(page).getByRole("button", { name: "Dismiss" }).click();
  await expect(note(page)).toHaveCount(0);
  // and: the client is told the refusals changed
  const again = asked(page);
  tell();
  await again;
  await page.waitForTimeout(A_BEAT);

  // then: the note stays away
  await expect(note(page)).toHaveCount(0);
  // and: the alarm stays raised
  await expect(
    alarm(page),
    "dismissing the note is not acknowledging what was refused",
  ).toHaveClass(/raised/);
});

test("a refusal arriving after a dismissal brings the note back", async ({
  page,
}) => {
  // given: the app open with a refused change whose note was dismissed
  let answer = [refused(1)];
  await aServerAnswering(page, () => answer);
  const tell = await told(page);
  await page.goto("/");
  await note(page).getByRole("button", { name: "Dismiss" }).click();

  // when: another change is refused and the client is told
  answer = [refused(1), refused(2)];
  tell();

  // then: the note is back
  await expect(note(page)).toBeVisible();
});

test("the alarm asks again when it is told the refusals changed, and not otherwise", async ({
  page,
}) => {
  // given: nothing refused yet
  let asking = 0;
  await aServerAnswering(page, () => (asking > 1 ? [refused(7)] : []));
  await page.route(`${REFUSALS}/summary`, (route) => {
    asking += 1;
    return route.fallback();
  });
  const tell = await told(page);

  // when: the app is opened and nothing is told
  await page.goto("/");
  await expect.poll(() => asking).toBe(1);
  await page.waitForTimeout(6000);
  // then: it asks once only
  expect(asking, "nothing is asked for while nothing is told").toBe(1);

  // when: it is told the refusals changed
  tell();

  // then: it asks again and raises the alarm
  await expect(alarm(page)).toBeVisible();
  expect(asking).toBe(2);
});

const refusedBy = (page: Page) =>
  dialog(page).getByRole("combobox", { name: "Refused by" });

const band = (page: Page) => dialog(page).locator(".refusal-band");

const asking = (page: Page) =>
  page.getByRole("dialog", { name: /^Try .* again\?$/ });

test("the refusals are newest first and picked by the listener that refused them", async ({
  page,
}) => {
  // given: two changes refused by one listener and one by another
  await aServerHolding(page, [
    refused(1),
    refused(2, { listener: "catalogue-feedback" }),
    refused(3),
  ]);

  // when: the refusals are looked at
  await lookingAtTheRefusals(page);

  // then: all three are listed, the newest first
  await expect(entries(page)).toHaveCount(3);
  await expect(entries(page).nth(1)).toContainText("A piece of feedback was written, changed, deleted or erased");
  // and: each listener is offered with how many it refused
  await expect(refusedBy(page).locator("option")).toHaveText([
    "All listeners · 3",
    "catalogue-idea · 2",
    "catalogue-feedback · 1",
  ]);

  // when: one listener is picked
  await refusedBy(page).selectOption("catalogue-feedback");

  // then: only what it refused is listed
  await expect(entries(page)).toHaveCount(1);
  await expect(entries(page)).toContainText("A piece of feedback was written, changed, deleted or erased");
  await expect(band(page)).toContainText("1 refused by catalogue-feedback.");
});

test("twenty refusals show at first and twenty more on asking", async ({ page }) => {
  // given: twenty-five refused changes
  await aServerHolding(
    page,
    Array.from({ length: 25 }, (_, nth) => refused(nth + 1)),
  );

  // when: the refusals are looked at
  await lookingAtTheRefusals(page);

  // then: twenty show, and it says so
  await expect(entries(page)).toHaveCount(20);
  await expect(dialog(page)).toContainText("Showing 20 of 25");

  // when: more are asked for
  await dialog(page).getByRole("button", { name: "Show 20 more" }).click();

  // then: all show, and nothing more is offered
  await expect(entries(page)).toHaveCount(25);
  await expect(
    dialog(page).getByRole("button", { name: "Show 20 more" }),
  ).toHaveCount(0);
});

test("trying all again asks first, then sends on everything the filter matches", async ({
  page,
}) => {
  // given: twenty-five changes refused by one listener and one by another
  await aServerHolding(page, [
    ...Array.from({ length: 25 }, (_, nth) => refused(nth + 1)),
    refused(26, { listener: "catalogue-feedback" }),
  ]);
  await lookingAtTheRefusals(page);
  await refusedBy(page).selectOption("catalogue-idea");

  // when: all are tried again
  await band(page).getByRole("button", { name: "Try all 25 again" }).click();

  // then: it asks first, saying where they go
  await expect(asking(page)).toHaveAccessibleName("Try 25 changes again?");
  await expect(asking(page)).toContainText(
    "They go back to catalogue-idea, oldest first.",
  );

  // when: it is called off
  await asking(page).getByRole("button", { name: "Cancel" }).click();

  // then: nothing is sent and everything stays
  await expect(asking(page)).toHaveCount(0);
  await expect(dialog(page)).toContainText("Showing 20 of 25");

  // when: all are tried again, and that confirmed
  await band(page).getByRole("button", { name: "Try all 25 again" }).click();
  const sent = page.waitForRequest(`${REFUSALS}/retry`);
  await asking(page).getByRole("button", { name: "Try all 25 again" }).click();

  // then: the filter is sent, not the twenty shown
  expect((await sent).postDataJSON()).toEqual({
    listener: "catalogue-idea",
    acknowledged_too: false,
  });
  // and: the listener's are gone, the other's stay
  await expect(asking(page)).toHaveCount(0);
  await expect(dialog(page)).toContainText("Nothing is left to look at.");
  await refusedBy(page).selectOption("");
  await expect(entries(page)).toHaveCount(1);
});

test("what is too old is counted, and stays when all are tried again", async ({
  page,
}) => {
  // given: three refused changes, one of them too old to try again
  await aServerHolding(page, [
    refused(1, { mayBeTriedAgain: false }),
    refused(2),
    refused(3),
  ]);
  await lookingAtTheRefusals(page);

  // then: the band says how many are too old and offers to try the rest
  await expect(band(page)).toContainText("3 refused in all.");
  await expect(band(page)).toContainText("One of them is too old to try again.");

  // when: all are tried again
  await band(page).getByRole("button", { name: "Try all 2 again" }).click();

  // then: it says the old one stays
  await expect(asking(page)).toContainText(
    "One is too old to try again. It stays in the list until you acknowledge it.",
  );

  // when: it is confirmed
  await asking(page).getByRole("button", { name: "Try all 2 again" }).click();

  // then: only the old one is left
  await expect(entries(page)).toHaveCount(1);
  await expect(band(page)).not.toContainText("Try all");
});

test("escape calls off trying all again and leaves the refusals open", async ({
  page,
}) => {
  // given: asked whether to try all again
  await aServerHolding(page, [refused(1), refused(2)]);
  await lookingAtTheRefusals(page);
  await band(page).getByRole("button", { name: "Try all 2 again" }).click();
  await expect(asking(page)).toBeVisible();

  // when: escape is pressed
  await page.keyboard.press("Escape");

  // then: only the question closes
  await expect(asking(page)).toHaveCount(0);
  await expect(dialog(page)).toBeVisible();
});
