import { expect, request, type Browser, type BrowserContext, type Page } from "@playwright/test";

import { API } from "./shell";
import { lastCodeDropped } from "./signed-in";

const PASSWORD = "a password only another account knows";

/// Signs up another account, confirms its address and signs it in, in a browser of its own.
export async function anotherAccount(
  browser: Browser,
  named: string,
): Promise<{ email: string; context: BrowserContext }> {
  const email = `${named.toLowerCase()}-${crypto.randomUUID().slice(0, 8)}@example.com`;
  const server = await request.newContext({ baseURL: `${API}/` });
  expect((await server.post("accounts", { data: { email, name: named, password: PASSWORD } })).status()).toBe(202);
  const code = lastCodeDropped(process.env.WEAVELING_E2E_MAIL_DROP!, email);
  expect((await server.post("accounts/verification", { data: { email, code } })).status()).toBe(204);
  expect((await server.post("sessions", { data: { email, password: PASSWORD } })).ok()).toBe(true);
  const state = await server.storageState();
  await server.dispose();
  const cookies = state.cookies.map((cookie) => ({ ...cookie, secure: true }));

  return {
    email,
    context: await browser.newContext({
      storageState: {
        ...state,
        cookies: [...cookies, ...cookies.map((cookie) => ({ ...cookie, domain: "localhost" }))],
      },
    }),
  };
}

/// Has the owner invite the account into the project in the role given, and the account take the invitation up.
export async function letInAs(
  owner: Page,
  member: BrowserContext,
  email: string,
  project: string,
  role: "owner" | "author" | "reader",
) {
  const invited = await owner.request.post(`${API}/invitations`, {
    data: { emails: [email], scope: { kind: "project", project, role } },
  });
  expect(invited.ok(), await invited.text()).toBe(true);
  const mine = await (await member.request.get(`${API}/invitations/mine`)).json();
  const invitation = mine.find((each: { project: string }) => each.project === project);
  const accepted = await member.request.post(
    `${API}/accounts/current/invitations/${invitation.id}/accept`,
  );
  expect(accepted.ok(), await accepted.text()).toBe(true);
}
