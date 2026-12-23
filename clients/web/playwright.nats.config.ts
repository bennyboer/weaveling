import { defineConfig } from "@playwright/test";

import served from "./playwright.config";

const [server] = [served.webServer].flat();

const inherited = Object.fromEntries(
  Object.entries(process.env).filter(
    (entry): entry is [string, string] => entry[1] !== undefined,
  ),
);

export default defineConfig({
  ...served,
  outputDir: "../../target/web/e2e-nats",
  webServer: {
    ...server,
    env: {
      ...inherited,
      WEAVELING_TRANSPORT: "nats",
      WEAVELING_NATS_URL: process.env.NATS_URL ?? "nats://127.0.0.1:4222",
      WEAVELING_NATS_ROOT: `fixture_e2e_${Date.now()}`,
    },
    reuseExistingServer: false,
  },
});
