import { defineConfig, devices } from "@playwright/test";

const built = process.env.DEMO_SITE;

process.env.LEPTOS_SITE_ROOT = built ?? "target/site-demo-tests";
process.env.LEPTOS_SITE_ADDR = "127.0.0.1:3310";

export default defineConfig({
  testDir: "./e2e-demo",
  outputDir: "../../target/web/e2e-demo",
  fullyParallel: true,
  workers: process.env.CI ? 2 : 4,
  retries: 1,
  reporter: process.env.CI ? [["list"], ["github"]] : [["list"]],
  use: {
    baseURL: "http://127.0.0.1:3310",
    locale: "en-US",
    trace: "retain-on-failure",
  },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"] } },
    { name: "phone", use: { ...devices["Pixel 5"] } },
  ],
  webServer: {
    command: built
      ? "cargo run -q -p weaveling-demo-preview"
      : "cargo leptos serve --split --project demo",
    cwd: "../..",
    url: "http://127.0.0.1:3310/",
    reuseExistingServer: !process.env.CI,
    timeout: 600_000,
  },
});
