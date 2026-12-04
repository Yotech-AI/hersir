// The PWA's end-to-end tests (GA-396): `npm run test:web`, the specs in e2e/web, in Chromium and in WebKit (Playwright's
// own builds, headless; never your browser). Linux and macOS: the harness's fake Claude Code is Python.
//
// Before the tests, Playwright starts, in this order (each waits for the one before):
// 1. web_host (src-tauri/examples/web_host.rs): the fake Hersir Cloud and "PC", a local Hersir with its Chief on the fake
//    Claude Code, and "Browser", a web device paired with PC, written as the PWA's fixture. Its control port answers what
//    the fake relay, its R2 and PC's chats got (`GET /relayed`, `/received`, `/blobs`, `/calls`, `/chat`, `/prompts`):
//    a spec reads them with `request.get(\`${CONTROL}/relayed\`)`. Its first build takes a few minutes.
// 2. The PWA, built as `npm run build:web` builds it (its strict CSP too) but with that fixture, and served by
//    `vite preview`: each test's page (a new browser context, so an empty IndexedDB) stores the fixture's device on its
//    first start and opens the Chief's chat on PC.
//
// One worker: every test is the same web device, and PC keeps one session per device. PC's chats stay from one test to
// the next within a run. HERSIR_WEB_E2E_CONTROL and HERSIR_WEB_E2E_PORT change the two ports (14396 and 14397).
import { tmpdir } from "node:os";
import { join } from "node:path";
import { defineConfig, devices } from "@playwright/test";

const CONTROL_PORT = Number(process.env.HERSIR_WEB_E2E_CONTROL) || 14396;
const PORT = Number(process.env.HERSIR_WEB_E2E_PORT) || 14397;
/** The harness's data folder (emptied at its start), the fixture and the PWA's build: outside the repository. */
const DIR = join(tmpdir(), "hersir-web-e2e");
const FIXTURE = join(DIR, "fixture.json");
const q = (s: string) => JSON.stringify(s);

/** What a spec reads from the harness: `${CONTROL}/relayed` and the others above. */
export const CONTROL = `http://127.0.0.1:${CONTROL_PORT}`;

export default defineConfig({
  testDir: "e2e/web",
  outputDir: join(DIR, "results"),
  workers: 1,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  reporter: [["list"]],
  use: {
    baseURL: `http://127.0.0.1:${PORT}/`,
    headless: true,
    trace: "retain-on-failure",
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: [
    {
      command: `bash -c ${q(`source scripts/env.sh >/dev/null && exec cargo run -q -p gizai --example web_host -- --fixture ${q(FIXTURE)} --data ${q(join(DIR, "host"))} --control ${CONTROL_PORT}`)}`,
      url: `${CONTROL}/ready`,
      timeout: 15 * 60_000,
      reuseExistingServer: false,
      stdout: "pipe",
      stderr: "pipe",
      gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
    },
    {
      command: `npx vite build --mode web --outDir ${q(join(DIR, "dist"))} && exec npx vite preview --mode web --outDir ${q(join(DIR, "dist"))} --port ${PORT} --strictPort`,
      env: { HERSIR_WEB_FIXTURE: FIXTURE },
      url: `http://127.0.0.1:${PORT}/`,
      timeout: 2 * 60_000,
      reuseExistingServer: false,
      gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
    },
  ],
});
