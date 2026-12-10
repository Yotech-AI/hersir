// GA-384 QA: every event the window listens to in src/api.ts is one the backend sends. Add a device listened to
// `remote-pairing`, which nothing in the backend sent, and its tests mocked onRemotePairing, so nobody saw that it never fired.
// The backend sends a window event in two ways: AppState's notify turns a `Note` into its event (runs.rs, `Note::event`,
// sent by lib.rs's `app.emit(&name, payload)`), or code calls `app.emit("name", …)` itself (unsaved.rs's quit-requested).
// Both are read here from the Rust source as text, as the other contract tests read it; a `listen` name that neither sends
// fails, naming it. `Note::Forwarded` hands on another computer's own events by their names (GA-373), so it adds none.
import { describe, expect, it } from "vitest";
import apiTs from "./api.ts?raw";

// node:fs comes in through a computed specifier: the build type-checks tests without Node's types.
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const ROOT = new URL("../", import.meta.url);
/** The backend: Hersir's app, and its engine (GA-440). */
const APP = "src-tauri/src/", ENGINE = "crates/hersir-engine/src/";
const rust = (path: string): string => fs.readFileSync(new URL(path, ROOT), "utf8");
/** Every .rs file of the two, as a path from the repository. */
const rustFiles = (): string[] => [APP, ENGINE].flatMap((dir) => (fs.readdirSync(new URL(dir, ROOT), { recursive: true }) as string[])
  .map((f) => dir + f.replace(/\\/g, "/"))).filter((f) => f.endsWith(".rs")).sort();

/** Source without its whole-line comments (`//`, `///`, `/** … *\/` lines): a name in a comment neither listens nor sends. */
const code = (src: string) => src.split("\n").filter((l) => !/^\s*(\/\/|\/\*|\*)/.test(l)).join("\n");

/** Each listen call of a window source with its event name: `listen("name", …)` and `listen<…>("name", …)`. */
const listens = (src: string): string[] => [...code(src).matchAll(/\blisten\s*(?:<[\s\S]*?>)?\s*\(\s*["'`]([^"'`]+)["'`]/g)].map((m) => m[1]);
/** The event names a window source listens to. */
const listened = (src: string): string[] => [...new Set(listens(src))].sort();

/** The names `Note::event` gives its notes, in runs.rs: the body of `fn event` and each `("name".into()` in it. */
const noteNames = (runsRs: string): string[] => {
  const at = runsRs.search(/pub fn event\(&self\)/);
  if (at < 0) throw new Error("runs.rs has no Note::event");
  const open = runsRs.indexOf("{", at);
  let depth = 0, end = -1;
  for (let i = open; i < runsRs.length && end < 0; i++) {
    if (runsRs[i] === "{") depth++;
    else if (runsRs[i] === "}" && --depth === 0) end = i;
  }
  const body = code(runsRs.slice(open, end + 1));
  return [...new Set([...body.matchAll(/\(\s*"([^"]+)"\s*\.into\(\)/g)].map((m) => m[1]))].sort();
};

/** The names a Rust source sends itself: `.emit("name", …)`, or `.emit_to(target, "name", …)`. */
const emitted = (rs: string): string[] =>
  [...code(rs).matchAll(/\.emit(?:_to)?\(\s*(?:[^,()"]+,\s*)?"([^"]+)"/g)].map((m) => m[1]);

/** Every event the backend sends: Note::event's names and each `app.emit("name"` in the backend. */
const sent = (): string[] => [...new Set([...noteNames(rust(`${ENGINE}runs.rs`)), ...rustFiles().flatMap((f) => emitted(rust(f)))])].sort();

/** The names `api` listens to that the backend doesn't send. */
const unsent = (api: string) => { const s = new Set(sent()); return listened(api).filter((n) => !s.has(n)); };
/** The contract: each listen has a sender. Fails naming the ones without. */
const eachListenIsSent = (api: string) => {
  const missing = unsent(api);
  expect(missing, `src/api.ts listens to ${missing.join(", ")}, which no backend code sends (runs.rs Note::event, or app.emit in the backend)`).toEqual([]);
};

describe("every event the window listens to (src/api.ts) is one the backend sends (GA-384)", () => {
  it("reads the listens of src/api.ts, with a type argument and without", () => {
    expect(listened(apiTs)).toEqual(expect.arrayContaining([
      "remote-changed", "hosts-changed", "rows-changed", "run-events", "chat-events", "terminals-changed", "cloud-changed",
      "quit-requested", "runs-changed", "chat-changed", "update-changed",
    ]));
    // each listen in src/api.ts is read, none missed (a name the parser skipped would pass unseen)
    expect(listens(apiTs)).toHaveLength(code(apiTs).match(/\blisten\s*(?:<[\s\S]*?>)?\s*\(/g)!.length);
  });

  it("reads what the backend sends: Note::event's names, and app.emit's own (quit-requested)", () => {
    expect(noteNames(rust(`${ENGINE}runs.rs`))).toEqual(expect.arrayContaining(["remote-changed", "hosts-changed", "rows-changed", "run-events", "chat-events"]));
    expect(rustFiles()).toEqual(expect.arrayContaining([`${APP}lib.rs`, `${APP}unsaved.rs`, `${ENGINE}runs.rs`, `${ENGINE}remote/mod.rs`, `${ENGINE}remote/pairing.rs`]));
    expect(emitted(rust(`${APP}unsaved.rs`))).toEqual(["quit-requested"]);
    // lib.rs sends each note by the name Note::event gives it
    expect(code(rust(`${APP}lib.rs`))).toMatch(/let \(name, payload\) = note\.event\(\);\s*let _ = app\.emit\(&name, payload\);/);
  });

  it("each listen in src/api.ts has a sender", () => {
    eachListenIsSent(apiTs);
  });

  it("a listen no backend code sends fails, naming it: remote-pairing, as main had it before GA-384, or any other", () => {
    const before = `${apiTs}
export const onRemotePairing = (cb: (p: T.Pairing) => void): Promise<UnlistenFn> =>
  listen<T.Pairing>("remote-pairing", (m) => cb(m.payload));
export const onNobody = (cb: () => void): Promise<UnlistenFn> => listen("nobody-sends-this", () => cb());`;
    expect(unsent(before)).toEqual(["nobody-sends-this", "remote-pairing"]);
    expect(() => eachListenIsSent(before)).toThrow(/remote-pairing/);
    expect(() => eachListenIsSent(before)).toThrow(/nobody-sends-this/);
  });

  it("a name in a comment neither listens nor sends", () => {
    expect(listened(`// listen("in-a-comment", f)\n/** listen<X>("in-a-doc", f) */\nlisten("real", f);`)).toEqual(["real"]);
    expect(emitted(`/// app.emit("in-a-doc", ())\n    // app.emit("in-a-comment", ())\n    app.emit("real", ());`)).toEqual(["real"]);
  });

  it("nothing listens to remote-pairing any more: Add a device hears a joined device from remote-changed", () => {
    expect(listened(apiTs)).not.toContain("remote-pairing");
    expect(apiTs).not.toMatch(/onRemotePairing|remote-pairing/);
    expect(sent()).not.toContain("remote-pairing");
    expect(sent()).toContain("remote-changed");
  });
});
