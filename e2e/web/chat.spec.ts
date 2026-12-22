// The PWA end to end (GA-396), in Chromium and WebKit: the web app built with web_host's fixture (its strict CSP too)
// against PC, a local Hersir through the fake Hersir Cloud whose Chief answers through the fake Claude Code
// (playwright.config.ts starts both). Each test is a new browser context, so an empty IndexedDB: the PWA stores the
// fixture's device on its first start and opens the Chief's chat on PC.
//
// What PC and the fake got is read from web_host's control port: PC's chats (/chat), the fake Claude Code's prompts
// (/prompts), every client-m the fake relay passed on (/relayed), every byte the fake and its R2 got over HTTP
// (/received) and the relay's sealed blobs (/blobs).
import { createHash, randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { crc32, deflateSync, inflateRawSync, inflateSync } from "node:zlib";
import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { CONTROL } from "../../playwright.config";
import { noQuestions } from "./computer";

const ANSWER = "Here is the overview.";
const ON_A_COMPUTER = "Open this on a computer.";
/** A Noise transport message on the relay: at most 49,152 bytes (5.8). */
const FRAME = 49_152;
/** A blob is sealed in chunks of 4 MiB: a photo over that is sealed in two. */
const CHUNK = 4 * 1024 * 1024;

type ChatFile = { name: string; mime: string; bytes: number; sha256: string; copyBytes: number | null; copySha256: string | null };
type ChatMessage = { role: string; text: string | null; files: ChatFile[] };
type Thread = { id: string; title: string | null; messages: ChatMessage[] };
type Relayed = { channel: string; from: string; data: { s?: unknown; n?: unknown; p?: number; of?: number; d?: string } };
type Ready = { cloud: string; hostId: string; deviceId: string; fixture: string };

async function control<T>(request: APIRequestContext, path: string): Promise<T> {
  const r = await request.get(`${CONTROL}${path}`);
  expect(r.ok(), `${path}: ${r.status()}`).toBe(true);
  return (await r.json()) as T;
}

const unique = (what: string) => `${what} ${randomBytes(6).toString("hex")}`;

/** PC's message with exactly this text, and the Chief's answer to it (its message that says ANSWER, else its last). */
async function onPc(request: APIRequestContext, text: string) {
  const chats = await control<Thread[]>(request, "/chat");
  for (const t of chats) {
    const i = t.messages.findIndex((m) => m.text === text);
    if (i < 0) continue;
    // the Chief's messages up to your next one: "Sure, on it.", then its answer
    const next = t.messages.slice(i + 1).findIndex((m) => m.role === t.messages[i].role);
    const said = t.messages.slice(i + 1, next < 0 ? undefined : i + 1 + next);
    return { thread: t, message: t.messages[i], answer: said.find((m) => m.text === ANSWER) ?? said.at(-1) ?? null };
  }
  return null;
}

/** Every CSP violation and uncaught error of the page, for the checks after each test. */
const problems = new WeakMap<Page, string[]>();

test.beforeEach(async ({ page }) => {
  const seen: string[] = [];
  problems.set(page, seen);
  page.on("pageerror", (e) => seen.push(`uncaught: ${e.message}`));
  await page.exposeFunction("__cspViolation", (v: string) => { seen.push(`CSP: ${v}`); });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => {
      (window as unknown as { __cspViolation(v: string): void }).__cspViolation(`${e.violatedDirective} ${e.blockedURI}`);
    });
  });
});

test.afterEach(async ({ page }) => {
  expect(problems.get(page) ?? [], "no CSP violation and no uncaught error").toEqual([]);
});

/** Opens the web app (on #/chat) and waits for the Chief's chat on PC. */
async function openChat(page: Page, at = "/") {
  await noQuestions(page.request);
  await page.goto(at);
  await expect(page).toHaveURL(/#\/chat/);
  await expect(page.getByText("Ask the Chief on PC. @ names a project")).toBeVisible({ timeout: 30_000 });
}

/** Types `text` in the composer and sends it with Enter. */
async function send(page: Page, text: string, { paste = false } = {}) {
  await page.locator(".composer-editor .cm-content").click();
  if (paste) await page.keyboard.insertText(text);
  else await page.keyboard.type(text);
  await page.keyboard.press("Enter");
}

/** The Chief's answer, in the page, under the user's message with that text. */
async function seeAnswer(page: Page, text: string) {
  const mine = page.locator(".chat-group.user").filter({ hasText: text.slice(0, 60) });
  await expect(mine).toHaveCount(1, { timeout: 30_000 });
  // the first agent group after it in the page (Thinking first, then the answer)
  const next = mine.locator("xpath=following::div[contains(concat(' ', normalize-space(@class), ' '), ' chat-group ') and contains(concat(' ', normalize-space(@class), ' '), ' agent ')][1]");
  await expect(next).toContainText(ANSWER, { timeout: 30_000 });
  // the answer is done: Send again, no Stop
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0, { timeout: 30_000 });
}

/** A PNG photo of about 5 MB (over one 4 MiB chunk) of noise, with a text chunk that says `marker`. */
function photo(marker: string): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const head = Buffer.alloc(4);
    head.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([head, body, crc]);
  };
  const side = 1300;
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(side, 0);
  ihdr.writeUInt32BE(side, 4);
  ihdr.set([8, 2, 0, 0, 0], 8); // 8 bits, RGB
  const row = 1 + side * 3;
  const raw = randomBytes(row * side);
  for (let y = 0; y < side; y++) raw[y * row] = 0; // filter: none
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("tEXt", Buffer.from(`Comment\0${marker}`, "latin1")),
    chunk("IDAT", deflateSync(raw, { level: 1 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** Drops `file` on the Chat page (HTML5 drop: the web app has no Tauri). */
async function drop(page: Page, name: string, type: string, bytes: Buffer) {
  const dt = await page.evaluateHandle(({ name, type, b64 }) => {
    const bin = atob(b64);
    const b = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) b[i] = bin.charCodeAt(i);
    const dt = new DataTransfer();
    dt.items.add(new File([b], name, { type }));
    return dt;
  }, { name, type, b64: bytes.toString("base64") });
  const zone = page.locator("section.chat-main");
  await zone.dispatchEvent("dragenter", { dataTransfer: dt });
  await zone.dispatchEvent("dragover", { dataTransfer: dt });
  await zone.dispatchEvent("drop", { dataTransfer: dt });
}

/** Everything the fake Hersir Cloud got that a secret could be in: each relayed Noise message, every byte it and its R2
 *  got over HTTP, and the relay's sealed blobs. */
async function whatTheCloudGot(request: APIRequestContext) {
  const relayed = await control<Relayed[]>(request, "/relayed");
  const received = Buffer.from((await control<{ bytes: string }>(request, "/received")).bytes, "base64");
  const blobs = await control<{ id: string; from: string; to: string; bytes: number; sent: boolean; sealed: string | null }[]>(request, "/blobs");
  return { relayed, received, blobs, frames: relayed.map((r) => Buffer.from(r.data.d ?? "", "base64")),
    sealed: blobs.map((b) => (b.sealed ? Buffer.from(b.sealed, "base64") : Buffer.alloc(0))) };
}

/** None of `secrets` is in what the cloud got: as it is, and inflated (a frame that is only deflated would still read).
 *  What it finds is collected and checked once: an expect per frame gets slow once the fake has a run's worth. */
function nothingReadable(got: Awaited<ReturnType<typeof whatTheCloudGot>>, secrets: Buffer[]) {
  for (const s of secrets) expect(s.length, "a secret long enough not to match by chance").toBeGreaterThanOrEqual(8);
  const all = [got.received, ...got.frames, ...got.sealed];
  const tryInflate = (b: Buffer) => {
    const out: Buffer[] = [];
    for (const at of [0, 1]) {
      for (const f of [inflateRawSync, inflateSync]) {
        try { out.push(f(b.subarray(at))); } catch { /* not deflated: as expected */ }
      }
    }
    return out;
  };
  const inflated = all.flatMap(tryInflate);
  const relayed = got.relayed.map((r) => JSON.stringify(r.data));
  const received = got.received.toString("latin1");
  const found: string[] = [];
  for (const s of secrets) {
    const name = `"${s.subarray(0, 40).toString("latin1")}"`;
    if (all.some((b) => b.indexOf(s) !== -1)) found.push(`${name} reached the cloud readable`);
    if (inflated.some((x) => x.indexOf(s) !== -1)) found.push(`${name} reached the cloud deflated`);
    // nor as base64 in the relay's JSON (any of its three alignments)
    for (let k = 0; k < 3; k++) {
      const b64 = s.subarray(k).toString("base64").slice(4, -4);
      if (b64.length < 16) continue;
      if (relayed.some((j) => j.includes(b64))) found.push(`${name} reached the relay as base64`);
      if (received.includes(b64)) found.push(`${name} reached the cloud as base64`);
    }
  }
  expect(found, "nothing readable reached the cloud").toEqual([]);
}

test("the Chief's chat opens on the computer and a message gets the Chief's answer", async ({ page, request }) => {
  await openChat(page);
  // only the chat: no sidebar, nothing that says it belongs on a computer
  await expect(page.locator("#sidebar")).toHaveCount(0);
  await expect(page.getByText(ON_A_COMPUTER)).toHaveCount(0);

  const text = unique("Hello from the web app");
  await send(page, text);
  await seeAnswer(page, text);
  // HT-9: the one chat keeps its address: no new chat's
  await expect(page).toHaveURL(/#\/chat$/);

  // PC has the message and the Chief's answer, and the fake Claude Code was asked it
  await expect.poll(async () => (await onPc(request, text))?.answer?.text ?? null, { timeout: 30_000 }).toBe(ANSWER);
  const prompts = await control<string[]>(request, "/prompts");
  expect(prompts.some((p) => typeof p === "string" && p.includes(text))).toBe(true);

  // what went over the relay: the device's channel, both ways, every frame within 49,152 bytes; and nothing readable
  const ready = await control<Ready>(request, "/ready");
  const got = await whatTheCloudGot(request);
  const channel = `private-remote.${ready.hostId}.${ready.deviceId}`;
  const mine = got.relayed.filter((r) => r.channel === channel);
  expect(mine.length).toBeGreaterThan(0);
  expect(new Set(mine.map((r) => r.from))).toEqual(new Set([ready.hostId, ready.deviceId]));
  expect(got.frames.filter((f) => f.length > FRAME).map((f) => f.length), "every frame within 49,152 bytes").toEqual([]);
  // the search sees what the cloud got: the channel's name is in clear in /broadcasting/auth, as it should be
  expect(got.received.indexOf(Buffer.from(channel)), "what the cloud got is searched").toBeGreaterThan(-1);
  nothingReadable(got, [Buffer.from(text), Buffer.from(ANSWER), Buffer.from("send_chat"), Buffer.from("Kade portal")]);
});

test("a photo dropped on the composer reaches the computer with the message, sealed on the way", async ({ page, request }) => {
  await openChat(page);
  const marker = unique("GA-396 photo marker");
  const bytes = photo(marker);
  expect(bytes.length).toBeGreaterThan(CHUNK);
  const name = `${unique("holiday").replace(" ", "-")}.png`;
  const sha256 = createHash("sha256").update(bytes).digest("hex");

  await drop(page, name, "image/png", bytes);
  // it went up through the session: the composer has it, as a file on PC
  await expect(page.getByRole("list", { name: "Files to add" }).getByText(name)).toBeVisible({ timeout: 60_000 });
  const text = unique("Here is the photo");
  await send(page, text);
  await seeAnswer(page, text);
  await expect(page.locator(".chat-group.user").filter({ hasText: text }).getByRole("list", { name: "Files" }).getByText(name)).toBeVisible();

  // PC stored it with the message, byte for byte, and the Chief's copy is the same photo
  await expect.poll(async () => (await onPc(request, text))?.message.files.length ?? 0, { timeout: 30_000 }).toBe(1);
  const { message } = (await onPc(request, text))!;
  expect(message.files[0]).toMatchObject({ name, bytes: bytes.length, sha256, copyBytes: bytes.length, copySha256: sha256 });
  const prompts = await control<string[]>(request, "/prompts");
  expect(prompts.some((p) => typeof p === "string" && p.includes(text) && p.includes(name))).toBe(true);

  // the relay's blob from this device is sealed (bigger than the photo, two chunks), and nothing of the photo, its name
  // or the message reached the cloud readable
  const ready = await control<Ready>(request, "/ready");
  const got = await whatTheCloudGot(request);
  const blob = got.blobs.filter((b) => b.from === ready.deviceId && b.to === ready.hostId && b.bytes > bytes.length).at(-1);
  expect(blob, "the photo's blob on the relay").toBeTruthy();
  expect(blob!.sent).toBe(true);
  expect(blob!.bytes - bytes.length, "two chunks' tags and the blob's head, no more").toBeLessThan(1024);
  const pieces = [0, 4096, CHUNK - 16, CHUNK + 4096, bytes.length - 64].map((at) => bytes.subarray(at, at + 32));
  nothingReadable(got, [Buffer.from(marker), Buffer.from(name), Buffer.from(text), Buffer.from("remote_take_upload"), ...pieces]);
});

test("a long message goes over the relay in parts of at most 49,152 bytes, and none of it reads", async ({ page, request }) => {
  test.setTimeout(120_000);
  await openChat(page);
  // about 90 KB that deflate can't shrink below one part
  const text = `Long ${randomBytes(68_000).toString("base64")}`;
  await send(page, text, { paste: true });
  await expect.poll(async () => (await onPc(request, text))?.answer?.text ?? null, { timeout: 60_000 }).toBe(ANSWER);
  await expect(page.locator(".chat-group.agent").filter({ hasText: ANSWER }).last()).toBeVisible();

  const ready = await control<Ready>(request, "/ready");
  const got = await whatTheCloudGot(request);
  const fromDevice = got.relayed.filter((r) => r.from === ready.deviceId);
  const parted = fromDevice.filter((r) => (r.data.of ?? 1) > 1);
  expect(parted.length, "the message went in parts").toBeGreaterThanOrEqual(2);
  for (const r of parted) {
    expect(r.data.p).toBeGreaterThanOrEqual(0);
    expect(r.data.p).toBeLessThan(r.data.of!);
  }
  expect(got.frames.filter((f) => f.length > FRAME).map((f) => f.length), "every frame within 49,152 bytes").toEqual([]);
  nothingReadable(got, [Buffer.from(text.slice(0, 64)), Buffer.from(text.slice(40_000, 40_064)), Buffer.from(text.slice(-64))]);
});

test("the device's key is a non-extractable CryptoKey, and its secret is nowhere in the browser's storage", async ({ page, request, browserName }) => {
  await openChat(page);
  const ready = await control<Ready>(request, "/ready");
  const fixture = JSON.parse(readFileSync(ready.fixture, "utf8")) as { boxSecret: string; token: string };
  const seen = await page.evaluate(async (secretB64) => {
    const secret = Uint8Array.from(atob(secretB64), (c) => c.charCodeAt(0));
    const same = (b: ArrayBuffer | ArrayBufferView) => {
      const u = b instanceof ArrayBuffer ? new Uint8Array(b) : new Uint8Array(b.buffer, b.byteOffset, b.byteLength);
      if (u.length < secret.length) return false;
      outer: for (let i = 0; i + secret.length <= u.length; i++) {
        for (let j = 0; j < secret.length; j++) if (u[i + j] !== secret[j]) continue outer;
        return true;
      }
      return false;
    };
    const leaks: string[] = [];
    const scan = (v: unknown, at: string): void => {
      if (v instanceof CryptoKey) return;
      if (v instanceof ArrayBuffer || ArrayBuffer.isView(v)) { if (same(v as ArrayBuffer)) leaks.push(at); return; }
      if (typeof v === "string") { if (v.includes(secretB64)) leaks.push(at); return; }
      if (v && typeof v === "object") for (const [k, x] of Object.entries(v)) scan(x, `${at}.${k}`);
    };
    for (let i = 0; i < localStorage.length; i++) scan(localStorage.getItem(localStorage.key(i)!), `localStorage.${localStorage.key(i)}`);
    for (let i = 0; i < sessionStorage.length; i++) scan(sessionStorage.getItem(sessionStorage.key(i)!), `sessionStorage.${sessionStorage.key(i)}`);
    const db = await new Promise<IDBDatabase>((ok, no) => { const r = indexedDB.open("hersir"); r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
    let key: { type: string; extractable: boolean; algorithm: string; usages: string[]; exported: string } | null = null;
    let unreadable: string | null = null;
    try {
      for (const store of Array.from(db.objectStoreNames)) {
        const t = db.transaction(store, "readonly").objectStore(store);
        const keys = await new Promise<IDBValidKey[]>((ok, no) => { const r = t.getAllKeys(); r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
        for (const k of keys) {
          let v: unknown;
          try {
            v = await new Promise((ok, no) => {
              const r = db.transaction(store, "readonly").objectStore(store).get(k);
              r.onsuccess = () => { try { ok(r.result); } catch (e) { no(e); } };
              r.onerror = () => no(r.error);
            });
          } catch (e) {
            unreadable = `${store}/${String(k)}: ${(e as Error).name}`;
            continue;
          }
          scan(v, `${store}/${String(k)}`);
          const s = (v as { secret?: unknown })?.secret;
          if (store === "keys" && s instanceof CryptoKey) {
            let exported = "exported";
            try { await crypto.subtle.exportKey("pkcs8", s); } catch (e) { exported = (e as Error).name; }
            try { await crypto.subtle.exportKey("raw", s); exported = "exported raw"; } catch { /* as expected */ }
            key = { type: s.type, extractable: s.extractable, algorithm: s.algorithm.name, usages: [...s.usages], exported };
          }
        }
      }
    } finally {
      db.close();
    }
    return { leaks, key, unreadable, stores: Array.from(db.objectStoreNames) };
  }, fixture.boxSecret);

  expect(seen.stores.sort()).toEqual(["hosts", "keys", "token"]);
  expect(seen.leaks, "the secret's bytes in the browser's storage").toEqual([]);
  if (browserName === "webkit" && !seen.key && seen.unreadable?.startsWith("keys/")) {
    // Playwright's WebKit on Linux stores a CryptoKey in IndexedDB but can't read it back (DataCloneError), so the
    // stored key can't be looked at here: what WebKit stored is still not the secret's bytes (checked above)
    test.info().annotations.push({ type: "webkit", description: `the stored key can't be read back: ${seen.unreadable}` });
    return;
  }
  expect(seen.unreadable).toBeNull();
  expect(seen.key).toEqual({ type: "private", extractable: false, algorithm: "X25519", usages: expect.arrayContaining(["deriveBits"]), exported: "InvalidAccessError" });
});

test("every address but the chat's says Open this on a computer, a card link in a chat too", async ({ page }) => {
  await openChat(page);
  // HT-46: the Chief doesn't make cards. The harness's fake hands this to KADE's Coordinator, which makes the card,
  // and that answer is copied into this chat with the card's link. The host still refuses the Chief's own create_task.
  const title = unique("Web card");
  await send(page, `create task ${title} in KADE`);
  // the tool card copied from the Coordinator's create_task: "KADE-<n> <title>", a link to the card, in the answer's
  // steps: open while it is written, folded into "1 step" once it is (then its Copy shows)
  const made = page.locator(".chat-group.agent.coordinator").last();
  await expect(made).toContainText("Done: KADE-", { timeout: 30_000 });
  await expect(made.locator(".answer-foot")).toHaveCount(1, { timeout: 30_000 });
  const steps = made.getByRole("button", { name: "1 step", exact: true });
  await expect(steps).toHaveAttribute("aria-expanded", "false");
  await steps.click();
  const link = page.locator(".chat-group.agent").getByRole("link", { name: new RegExp(`^KADE-\\d+ ${title}$`) });
  await expect(link).toBeVisible({ timeout: 30_000 });
  await link.click();
  await expect(page.getByText(ON_A_COMPUTER)).toBeVisible();
  await expect(page).not.toHaveURL(/#\/chat/);
  await expect(page.locator(".composer-editor")).toHaveCount(0);

  // HT-13: the Inbox is gone; #/inbox, an old link, is the chat. HT-35: so is an address that isn't a page (#/docs is
  // none: a doc is #/doc/<id>, a project's docs #/devdocs/<project>), as src/web/WebApp.test.tsx pins
  for (const at of ["#/inbox", "#/docs", "#/no-such-page"]) {
    await page.goto(`/${at}`);
    await expect(page.locator(".composer-editor"), at).toHaveCount(1);
    await expect(page.getByText(ON_A_COMPUTER), at).toHaveCount(0);
  }
  for (const at of ["#/board", "#/task/KADE-1", "#/project/KADE", "#/memory", "#/team", "#/doc/d1", "#/devdocs/KADE"]) {
    await page.goto(`/${at}`);
    await expect(page.getByText(ON_A_COMPUTER), at).toBeVisible();
    await expect(page.locator(".composer-editor"), at).toHaveCount(0);
    await expect(page.locator("#sidebar"), at).toHaveCount(0);
  }
  // GA-400: #/settings is the PWA's own Settings (notifications and this phone), not the computer's
  await page.goto("/#/settings");
  // HT-146: its headings in sentence case
  await expect(page.getByRole("heading", { name: "Notifications", exact: true })).toBeVisible();
  await expect(page.getByRole("heading", { name: "This phone", exact: true })).toBeVisible();
  await expect(page.getByText(ON_A_COMPUTER)).toHaveCount(0);
  await expect(page.locator(".composer-editor")).toHaveCount(0);
  await expect(page.locator("#sidebar")).toHaveCount(0);
  // back on the chat, the chat again; and Earlier chats (HT-9), with no New chat
  await page.goto("/#/chats");
  await expect(page.getByRole("searchbox", { name: "Search earlier chats" })).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText(ON_A_COMPUTER)).toHaveCount(0);
  await expect(page.getByRole("link", { name: "New chat", exact: true })).toHaveCount(0);
  await page.goto("/#/chat");
  await expect(page.getByText("Ask the Chief on PC. @ names a project")).toBeVisible({ timeout: 30_000 });
});

test("after a reload the chat opens again, with what was said", async ({ page }) => {
  await openChat(page);
  const text = unique("Before the reload");
  await send(page, text);
  await seeAnswer(page, text);
  const at = page.url();
  await page.reload();
  await expect(page).toHaveURL(at);
  await expect(page.getByText(/storage can't be used/)).toHaveCount(0);
  await expect(page.locator(".chat-group.user").filter({ hasText: text })).toHaveCount(1, { timeout: 30_000 });
  await expect(page.locator(".chat-group.agent").filter({ hasText: ANSWER }).first()).toBeVisible();
});

test("the page's CSP: scripts only from its origin, no eval, and it connects only to the fake Hersir Cloud", async ({ page, request }) => {
  await openChat(page);
  const ready = await control<Ready>(request, "/ready");
  const csp = await page.locator("meta[http-equiv='Content-Security-Policy']").getAttribute("content");
  expect(csp).toBeTruthy();
  const rules = Object.fromEntries(csp!.split(";").map((r) => r.trim()).filter(Boolean).map((r) => { const [k, ...v] = r.split(/\s+/); return [k, v]; }));
  expect(rules["script-src"]).toEqual(["'self'"]);
  expect(csp).not.toContain("unsafe-eval");
  const cloud = new URL(ready.cloud);
  for (const src of rules["connect-src"]) {
    expect([cloud.origin, `ws://${cloud.host}`, `wss://${cloud.host}`].includes(src) || /r2\.cloudflarestorage\.com$/.test(src), src).toBe(true);
  }
  // the page runs no inline script, no script from elsewhere and no string as code. (Not eval inside Playwright's own
  // evaluate: the browsers let their inspector eval. So each is started the way a page would, then read back.)
  await page.evaluate(() => {
    const w = window as unknown as Record<string, unknown>;
    const inline = document.createElement("script");
    inline.textContent = "window.__inline = 1";
    document.head.append(inline);
    const away = document.createElement("script");
    away.src = "https://example.com/away.js";
    away.onload = () => { w.__away = 1; };
    document.head.append(away);
    try { setTimeout("window.__timer = 1" as unknown as () => void, 0); } catch { /* refused at once */ }
  });
  await page.waitForTimeout(1000);
  const ran = await page.evaluate(() => {
    const w = window as unknown as Record<string, unknown>;
    return { inline: w.__inline ?? null, away: w.__away ?? null, timer: w.__timer ?? null };
  });
  expect(ran).toEqual({ inline: null, away: null, timer: null });
  // the CSP refused them and said so: those violations are the ones expected here
  const seen = problems.get(page) ?? [];
  expect(seen.filter((p) => p.startsWith("CSP: script-src")).length, seen.join("; ")).toBeGreaterThanOrEqual(2);
  problems.set(page, seen.filter((p) => !p.startsWith("CSP: script-src")));
});
