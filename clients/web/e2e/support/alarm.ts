import type { Page } from "@playwright/test";

import { routingLive } from "./live";
import { withAccounts } from "./signed-in";
import { sessionToldWithoutItsLanguage } from "./test";

/** Where there are accounts the alarm is an operator's alone, and the account the tests sign in with is none: the page is told it is one, and the refusals' topic is answered in the server's stead, as the server follows only an operator on it. */
export async function seeingTheAlarm(page: Page) {
  if (!withAccounts) {
    return;
  }
  await page.route("**/api/sessions/current", async (route) => {
    const response = await route.fetch();
    await route.fulfill({
      response,
      json: { ...(await sessionToldWithoutItsLanguage(response)), operator: true },
    });
  });
  await routingLive(page, { withheld: ["refusals"] });
}

export const REFUSALS = "**/api/refusals";

const FOUND = /\/api\/refusals(\?.*)?$/;

const SUMMARY = "**/api/refusals/summary";

export type Refused = ReturnType<typeof refused>;

/** The id of the nth refusal; refusal ids sort as text in the order the refusals came. */
export function refusalNumbered(nth: number) {
  return `refusal_${String(nth).padStart(22, "0")}`;
}

/** A change refused by a listener, as the server lists it. The page words it by its listener's name. */
export function refused(
  nth: number,
  {
    acknowledged = false,
    listener = "catalogue-idea",
    mayBeTriedAgain = true,
    rebuiltSince = false,
  } = {},
) {
  return {
    id: refusalNumbered(nth),
    listener,
    routing: "idea.captured",
    attempts: 5,
    why: "the projection had not landed",
    occurred_at: "2026-10-10T09:00:00Z",
    given_up_at: "2026-10-10T09:01:00Z",
    acknowledged_at: acknowledged ? "2026-10-10T09:02:00Z" : null,
    may_be_tried_again: mayBeTriedAgain,
    rebuilt_since: rebuiltSince,
  };
}

/** What the server says of the refusals it holds: summed up for the alarm, and found by a filter for the dialog, the newest first. */
export async function answeringRefusals(page: Page, held: () => Refused[]) {
  await page.route(SUMMARY, (route) => {
    const all = held();
    const open = all.filter((refusal) => refusal.acknowledged_at === null);
    return route.fulfill({
      json: {
        any: all.length > 0,
        newest_not_acknowledged: open.map((refusal) => refusal.id).sort().at(-1) ?? null,
      },
    });
  });
  await page.route(FOUND, (route) => {
    const asked = new URL(route.request().url()).searchParams;
    const shown = held()
      .filter(
        (refusal) =>
          asked.get("acknowledged_too") === "true" || refusal.acknowledged_at === null,
      )
      .sort((one, other) => (one.id < other.id ? 1 : -1));
    const listener = asked.get("listener");
    const matching = shown.filter((refusal) => !listener || refusal.listener === listener);
    const counted = new Map<string, number>();
    shown.forEach((refusal) =>
      counted.set(refusal.listener, (counted.get(refusal.listener) ?? 0) + 1),
    );
    return route.fulfill({
      json: {
        refusals: matching.slice(0, Number(asked.get("at_most") ?? 20)),
        matching: matching.length,
        too_old: matching.filter(
          (refusal) => !refusal.rebuilt_since && !refusal.may_be_tried_again,
        ).length,
        settled: matching.filter((refusal) => refusal.rebuilt_since).length,
        listeners: [...counted]
          .sort(([one, many], [other, more]) => more - many || one.localeCompare(other))
          .map(([listener, refused]) => ({ listener, refused })),
      },
    });
  });
}
