// The PWA (GA-396; research 3.13, 3.14 and 5.8): the Chief's chat at app.hersir.dev, worked by your computer over an end to
// end encrypted session. `npm run build:web` builds it from web.html, which starts here, into static files (dist-web).
//
// Tauri's mockIPC (as src/browser/main.ts uses it) sends every `invoke` of the app's screens to `call` for the selected
// computer (client.ts), and answers the plugins' commands in the browser (shims.ts) and the window's own commands (the
// hosts) here. The computer's events come through the session and are emitted to the screens under their own names.
import { createElement, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { applyAppearance, getAppearance } from "../lib/appearance";
import { markWebApp, setFileUploader } from "../lib/webApp";
import type { Host } from "../types";
import { Client, WATCH, type BlobAnswer } from "./client";
import { installFixture, loadDevice, type DeviceFixture } from "./device";
import { plugin } from "./shims";
import { WebApp } from "./WebApp";
import "../styles/fonts.css";
import "../styles/tokens.css";
import "../styles/components.css";
import "../styles/app.css";
import "../styles/appearance.css";
import "./web.css";

markWebApp();
applyAppearance(document.documentElement, getAppearance());
// a file dropped beside a drop zone doesn't open in the tab instead of the app
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", (e) => e.preventDefault());
// the web app opens on the chat
if (!location.hash || location.hash === "#" || location.hash === "#/") history.replaceState(null, "", "#/chat");

const FIXTURE: DeviceFixture | null = typeof __HERSIR_WEB_FIXTURE__ !== "undefined" ? __HERSIR_WEB_FIXTURE__ : null;
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const root = createRoot(document.getElementById("root") as HTMLElement);

/** Before pairing (card 2): there is nothing to show yet. */
function notPaired(why?: string) {
  root.render(createElement("div", { className: "web-empty" },
    createElement("h1", null, "Hersir"),
    createElement("p", null, why ?? "Pair this browser with Hersir on your computer to chat with your Chief here.")));
}

let device: Awaited<ReturnType<typeof loadDevice>> = null;
let problem: string | undefined;
try {
  device = await loadDevice();
} catch (e) {
  problem = `This browser's storage can't be used: ${message(e)}`;
}
// a test build's device, on its first start; and again where the stored one can't be read back (Playwright's WebKit on
// Linux stores a CryptoKey in IndexedDB but can't read it)
if (!device && FIXTURE) {
  try {
    device = await installFixture(FIXTURE);
    problem = undefined;
  } catch (e) {
    problem = `This browser's storage can't be used: ${message(e)}`;
  }
}

if (device && device.hosts.length > 0) {
  const client = new Client(device);
  const hostId = device.hosts[0].hostId;
  // the hosts as the screens know them: one that is connecting counts as there, since a call waits for its session
  const hostList = (): Host[] => client.hosts().map((h) => ({
    id: h.id, name: h.name, state: h.state === "connecting" ? "connected" : h.state, offlineSince: null, inbox: 0, projects: [], message: h.message,
  }));
  let showNote: ((s: string | null) => void) | null = null;
  const uploadAll = async (files: File[]): Promise<string[]> => {
    const paths: string[] = [];
    const failed: string[] = [];
    for (const f of files) {
      try { paths.push(await client.upload(hostId, f)); } catch (e) { failed.push(`${f.name}: ${message(e)}`); }
    }
    if (failed.length) showNote?.(`Not added: ${failed.join("; ")}`);
    return paths;
  };
  setFileUploader(uploadAll);
  const fileOf = async (answer: unknown): Promise<Blob> => client.blob(hostId, answer as BlobAnswer);

  mockWindows("main");
  mockIPC(async (cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    if (cmd.startsWith("plugin:")) return plugin(cmd, a, uploadAll);
    switch (cmd) {
      // the window's own commands: the web app has one computer
      case "hosts": return hostList();
      case "host_select":
      case "host_notify_when_back": return null;
      case "host_check_again": await client.connect(hostId).catch(() => {}); return hostList()[0];
      // a computer's file: downloaded in the browser
      case "open_file": {
        const answer = await client.call(hostId, cmd, a) as BlobAnswer;
        const url = URL.createObjectURL(await fileOf(answer));
        const link = Object.assign(document.createElement("a"), { href: url, download: answer.name ?? "file" });
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 60_000);
        return null;
      }
      case "screenshot_bytes": return (await fileOf(await client.call(hostId, cmd, a))).arrayBuffer();
      default: return client.call(hostId, cmd, a);
    }
  }, { shouldMockEvents: true });
  for (const event of WATCH) client.on(hostId, event, (payload) => { void emit(event, payload); });
  client.onChange(() => { void emit("hosts-changed", hostList()); });
  // a session from the start, so the chat's first reads find one
  client.connect(hostId).catch(() => {});
  window.addEventListener("pagehide", () => client.close());

  const retry = () => client.connect(hostId);
  const Root = () => {
    const [note, setNote] = useState<string | null>(null);
    useEffect(() => { showNote = setNote; return () => { showNote = null; }; }, []);
    return createElement(WebApp, { retry, note, closeNote: () => setNote(null) });
  };
  root.render(createElement(Root));
} else {
  notPaired(problem);
}
