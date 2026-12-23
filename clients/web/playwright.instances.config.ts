import { defineConfig } from "@playwright/test";

import served from "./playwright.config";

process.env.WEAVELING_E2E_ORIGIN = "http://127.0.0.1:3200";

const [server] = [served.webServer].flat();

export default defineConfig({
  ...served,
  outputDir: "../../target/web/e2e-instances",
  use: { ...served.use, baseURL: process.env.WEAVELING_E2E_ORIGIN },
  webServer: {
    ...server,
    command: "node scripts/instances.mjs",
    url: "http://127.0.0.1:3200/api/service/health",
    reuseExistingServer: false,
  },
});
