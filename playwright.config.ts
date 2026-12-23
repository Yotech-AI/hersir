// The PWA's end-to-end tests (GA-396): `npm run test:web`, the specs in e2e/web, in Chromium and in WebKit (Playwright's
// own builds, headless; never your browser). Linux and macOS: the harness's fake Claude Code is Python.
//
// Before the tests, Playwright starts, in this order (each waits for the one before):
// 1. web_host (src-tauri/examples/web_host.rs): the fake Hersir Cloud and "PC", a local Hersir with its Chief on the fake
//    Claude Code, and "Browser", a web device of PC's account, written as the PWA's fixture. Its control port answers what
//    the fake relay, its R2 and PC's chats got (`GET /relayed`, `/received`, `/blobs`, `/calls`, `/chat`, `/prompts`):
//    a spec reads them with `request.get(\`${CONTROL}/relayed\`)`. Its first build takes a few minutes.
// 2. The PWA, built as `npm run build:web` builds it (its strict CSP too) but with that fixture, and served by
//    `vite preview`: each test's page (a new browser context, so an empty IndexedDB) stores the fixture's device on its
//    first start and opens the Chief's chat on PC.
// 3. GA-397: the PWA again, built with no fixture, as a phone that signs in to the fake Hersir Cloud (on a fixed port,
//    HERSIR_WEB_CLOUD) as its test client hersir-web-test (VITE_HERSIR_WEB_CLIENT_ID), and is then connected to every
//    computer of the account with no pairing (HT-178; e2e/web/signin.spec.ts and connected.spec.ts, at `SIGN_IN_PWA`).
//
// One worker: every test is the same web device, and PC keeps one session per device. PC's chats stay from one test to
// the next within a run. HERSIR_WEB_E2E_CONTROL and HERSIR_WEB_E2E_PORT change the two ports (14396 and 14397);
// HERSIR_WEB_E2E_CLOUD and HERSIR_WEB_E2E_SIGN_IN the fake Hersir Cloud's and the second PWA's (14398 and 14399).
import { tmpdir } from "node:os";
import { join } from "node:path";
import { defineConfig, devices } from "@playwright/test";

const CONTROL_PORT = Number(process.env.HERSIR_WEB_E2E_CONTROL) || 14396;
const PORT = Number(process.env.HERSIR_WEB_E2E_PORT) || 14397;
const CLOUD_PORT = Number(process.env.HERSIR_WEB_E2E_CLOUD) || 14398;
const SIGN_IN_PORT = Number(process.env.HERSIR_WEB_E2E_SIGN_IN) || 14399;
/** The harness's data folder (emptied at its start), the fixture and the PWA's build: outside the repository. */
const DIR = join(tmpdir(), "hersir-web-e2e");
const FIXTURE = join(DIR, "fixture.json");
const q = (s: string) => JSON.stringify(s);

/** What a spec reads from the harness: `${CONTROL}/relayed` and the others above. */
export const CONTROL = `http://127.0.0.1:${CONTROL_PORT}`;
/** GA-397: the fake Hersir Cloud, and the PWA built without a fixture, which signs in to it and pairs. */
export const CLOUD = `http://127.0.0.1:${CLOUD_PORT}`;
export const SIGN_IN_PWA = `http://127.0.0.1:${SIGN_IN_PORT}`;
/** GA-400: the fixture's PWA is built with this VAPID public key (base64url, a throwaway P-256 key); the second PWA without. */
export const VAPID_PUBLIC_KEY = "BBNpWBuxGUt_bz__ezHNvvRiqhBELITIeLkRoqsUFp2nt6FKj37xfcgxRL5RwU_GEuuBFxaBAxxCudyztcotER0";
/** HT-186: the public key of the fake Hersir Cloud's audit log (fake_workspaces.rs AUDIT_TEST_SEED): the fixture's PWA checks
 *  the log's signatures with it; the second PWA has none. */
export const AUDIT_PUBLIC_KEY = "25lf4lFp0UHKubu6krqgH58uHs599MsqwFGQ83/MH50=";
/** The harness's fixture: the web device of PC's account, with its X25519 secret (GA-400's pushes are sealed with it). */
export const FIXTURE_FILE = FIXTURE;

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
      command: `bash -c ${q(`source scripts/env.sh >/dev/null && exec cargo run -q -p gizai --example web_host -- --fixture ${q(FIXTURE)} --data ${q(join(DIR, "host"))} --control ${CONTROL_PORT} --cloud ${CLOUD_PORT}`)}`,
      url: `${CONTROL}/ready`,
      timeout: 15 * 60_000,
      reuseExistingServer: false,
      stdout: "pipe",
      stderr: "pipe",
      gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
    },
    {
      command: `npx vite build --mode web --outDir ${q(join(DIR, "dist"))} && exec npx vite preview --mode web --outDir ${q(join(DIR, "dist"))} --port ${PORT} --strictPort`,
      // GA-400: a made-up VAPID public key (P-256), so Allow notifications goes on to subscribe (notifications.spec.ts
      // stands in for the browser's push service)
      // HT-137: the Teams pages show (src/lib/teams.ts), as in every test build
      env: { HERSIR_WEB_FIXTURE: FIXTURE, VITE_VAPID_PUBLIC_KEY: VAPID_PUBLIC_KEY, VITE_HERSIR_AUDIT_KEY: AUDIT_PUBLIC_KEY, VITE_HERSIR_TEAMS: "1" },
      url: `http://127.0.0.1:${PORT}/`,
      timeout: 2 * 60_000,
      reuseExistingServer: false,
      gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
    },
    {
      command: `npx vite build --mode web --outDir ${q(join(DIR, "dist-sign-in"))} && exec npx vite preview --mode web --outDir ${q(join(DIR, "dist-sign-in"))} --port ${SIGN_IN_PORT} --strictPort`,
      env: { HERSIR_WEB_CLOUD: CLOUD, VITE_HERSIR_WEB_CLIENT_ID: "hersir-web-test", VITE_HERSIR_TEAMS: "1" },
      url: `${SIGN_IN_PWA}/`,
      timeout: 2 * 60_000,
      reuseExistingServer: false,
      gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
    },
  ],
});
