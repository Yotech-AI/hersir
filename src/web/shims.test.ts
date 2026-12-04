// GA-396 QA: the Tauri plugins' commands in the web app (shims.ts): the opener opens only web and mail addresses in a
// new tab (window.open), a file dialog is a file input whose files go up to the computer first (their remote: paths), the
// clipboard is the browser's, and the window's commands do nothing. window, document and navigator are stand-ins.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { plugin } from "./shims";
import { ON_A_COMPUTER } from "../lib/webApp";

type G = { window?: unknown; document?: unknown; navigator?: unknown };
const g = globalThis as unknown as G;
const saved = { window: g.window, document: g.document, navigator: g.navigator };

let opened: unknown[][];
let clip: string;
let inputs: { type: string; multiple: boolean; accept: string; files: File[] | null; listeners: Record<string, () => void>; removed: boolean }[];
let pickWith: File[] | null;

beforeEach(() => {
  opened = [];
  clip = "before";
  inputs = [];
  pickWith = null;
  g.window = { open: (...a: unknown[]) => { opened.push(a); return null; } };
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: { clipboard: {
    readText: async () => clip, writeText: async (t: string) => { clip = t; },
  } } });
  g.document = {
    createElement: () => {
      const input = { type: "", multiple: false, accept: "", files: null as File[] | null, style: {}, listeners: {} as Record<string, () => void>, removed: false,
        addEventListener(t: string, f: () => void) { this.listeners[t] = f; },
        remove() { this.removed = true; },
        click() { setTimeout(() => { if (pickWith) { this.files = pickWith; this.listeners.change?.(); } else this.listeners.cancel?.(); }, 0); } };
      inputs.push(input);
      return input;
    },
    body: { appendChild: () => {} },
  };
});
afterEach(() => {
  g.window = saved.window;
  g.document = saved.document;
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: saved.navigator });
});

const noUpload = async () => { throw new Error("nothing should go up"); };

describe("the plugins' commands in the web app (GA-396)", () => {
  it("the opener: web and mail addresses open in a new tab without the opener; anything else opens nothing", async () => {
    for (const url of ["https://hersir.dev/docs", "http://example.com", "mailto:jo@example.com"]) {
      expect(await plugin("plugin:opener|open_url", { url }, noUpload)).toBeNull();
    }
    expect(opened.map((a) => a[0])).toEqual(["https://hersir.dev/docs", "http://example.com", "mailto:jo@example.com"]);
    expect(opened.every((a) => a[1] === "_blank" && String(a[2]).includes("noopener"))).toBe(true);
    opened = [];
    for (const url of ["javascript:alert(1)", "file:///etc/passwd", "gizai:task/GA-1", "vscode://file/x"]) await plugin("plugin:opener|open_url", { url }, noUpload);
    expect(opened).toEqual([]);
    // a path on the computer opens there, not here
    await expect(plugin("plugin:opener|open_path", { path: "/home/x" }, noUpload)).rejects.toThrow(ON_A_COMPUTER);
  });

  it("a file dialog is a file input whose files go up first: their remote: paths, one or many", async () => {
    const photo = new File(["x"], "photo.png");
    const doc = new File(["y"], "notes.md");
    const up: string[][] = [];
    const upload = async (files: File[]) => { up.push(files.map((f) => f.name)); return files.map((f) => `remote:b/${f.name}`); };
    pickWith = [photo];
    expect(await plugin("plugin:dialog|open", { options: { multiple: false, filters: [{ name: "Images", extensions: ["png", "jpg"] }] } }, upload)).toBe("remote:b/photo.png");
    expect(inputs[0]).toMatchObject({ type: "file", multiple: false, accept: ".png,.jpg", removed: true });
    pickWith = [photo, doc];
    expect(await plugin("plugin:dialog|open", { options: { multiple: true } }, upload)).toEqual(["remote:b/photo.png", "remote:b/notes.md"]);
    expect(up).toEqual([["photo.png"], ["photo.png", "notes.md"]]);
    // closed without a file: null, and nothing goes up
    pickWith = null;
    expect(await plugin("plugin:dialog|open", { options: {} }, noUpload)).toBeNull();
    // a folder can only be picked on the computer
    await expect(plugin("plugin:dialog|open", { options: { directory: true } }, noUpload)).rejects.toThrow(ON_A_COMPUTER);
  });

  it("the clipboard is the browser's", async () => {
    expect(await plugin("plugin:clipboard-manager|read_text", {}, noUpload)).toBe("before");
    await plugin("plugin:clipboard-manager|write_text", { text: "copied from the chat" }, noUpload);
    expect(clip).toBe("copied from the chat");
  });

  it("the window's, the webview's and the app's own commands do nothing", async () => {
    for (const cmd of ["plugin:window|set_title", "plugin:window|minimize", "plugin:webview|set_zoom", "plugin:app|version", "plugin:menu|new", "plugin:tray|new"]) {
      expect(await plugin(cmd, {}, noUpload)).toBeNull();
    }
    expect(opened).toEqual([]);
  });
});
