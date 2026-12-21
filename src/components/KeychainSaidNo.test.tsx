// HT-127 QA: once the keychain said no, Settings → Hersir Cloud and Bitbucket show one plain line with Try again in place of
// their status, and Try again asks the keychain once more (keychain_try_again). Until then the status shows as it was.
// Rendered to HTML on the server with the component's state handed in, in the order of its useState calls (status,
// asking); Try again is pressed on the element tree with the hooks replaced, as in BitbucketSettings.test.tsx.
import { describe, expect, it, vi } from "vitest";
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { KeychainStatus } from "../types";

const queue: unknown[] = [];
let sets: unknown[][] | null = null;
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = queue.length ? queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    if (!sets) return R.useState(v);
    const mine: unknown[] = [];
    sets.push(mine);
    return [v, (x: unknown) => mine.push(x)];
  }) as typeof R.useState;
  const useEffect = ((f: () => void, deps?: unknown[]) => (sets ? undefined : R.useEffect(f, deps))) as typeof R.useEffect;
  const useRef = ((init: unknown) => (sets ? { current: init } : R.useRef(init))) as typeof R.useRef;
  return { ...R, default: { ...R, useState, useEffect, useRef }, useState, useEffect, useRef };
});

const calls: string[] = [];
const answers: Record<string, () => unknown> = {};
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : () => { calls.push(k); return Promise.resolve().then(() => answers[k]?.()); };
  }
  return out;
});

const { KeychainSaidNo } = await import("./KeychainSaidNo");

const SAID_NO = "Hersir can't read its secrets: the keychain said no. Allow Hersir in the keychain prompt to use them.";
const no: KeychainStatus = { saidNo: true, message: SAID_NO };
const yes: KeychainStatus = { saidNo: false, message: null };
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ").trim();
const render = (status: KeychainStatus | null, asking = false) => {
  queue.length = 0;
  queue.push(status, asking);
  return renderToStaticMarkup(<KeychainSaidNo seen={1}><span>the account</span></KeychainSaidNo>);
};

/** Every element in the tree, depth first. */
const all = (n: unknown): ReactElement<Record<string, unknown>>[] => {
  if (!n || typeof n !== "object") return [];
  if (Array.isArray(n)) return n.flatMap(all);
  const e = n as ReactElement<Record<string, unknown>>;
  return [e, ...all(e.props?.children)];
};

describe("KeychainSaidNo (HT-127)", () => {
  it("shows the section's own status until the keychain said no", () => {
    expect(text(render(null))).toBe("the account");
    expect(text(render(yes))).toBe("the account");
  });

  it("shows the card's line with Try again, in place of the status, once the keychain said no", () => {
    const html = render(no);
    expect(text(html)).toBe(`${SAID_NO} Try again`);
    expect(html).not.toContain("the account");
    expect(html).toContain('role="alert"');
    expect(html).toContain("gh-line failed keychain-said-no");
    // a status shown by colour also gets its mark: the icon
    expect(html).toContain("<svg");
  });

  it("says Asking… and can't be pressed twice while the keychain asks", () => {
    const html = render(no, true);
    expect(text(html)).toBe(`${SAID_NO} Asking…`);
    expect(html).toMatch(/<button[^>]*disabled=""/);
  });

  it("Try again asks the keychain once more, then shows what it says and lets the section read its status again", async () => {
    calls.length = 0;
    answers.keychainTryAgain = () => yes;
    let again = 0;
    sets = [];
    queue.length = 0;
    queue.push(no, false);
    const tree = KeychainSaidNo({ seen: 1, onAgain: () => { again++; } });
    const button = all(tree).find((e) => e.type === "button")!;
    await (button.props.onClick as () => Promise<void>)();
    const [setStatus, setAsking] = sets;
    sets = null;
    expect(calls).toEqual(["keychainTryAgain"]);
    expect(setAsking).toEqual([true, false]);
    expect(setStatus).toEqual([yes]);
    expect(again).toBe(1);
  });

  it("keeps the line when Try again fails", async () => {
    calls.length = 0;
    answers.keychainTryAgain = () => { throw new Error("no"); };
    let again = 0;
    sets = [];
    queue.length = 0;
    queue.push(no, false);
    const tree = KeychainSaidNo({ seen: 1, onAgain: () => { again++; } });
    const button = all(tree).find((e) => e.type === "button")!;
    await (button.props.onClick as () => Promise<void>)();
    const [setStatus, setAsking] = sets;
    sets = null;
    expect(calls).toEqual(["keychainTryAgain"]);
    expect(setStatus).toEqual([]);
    expect(setAsking).toEqual([true, false]);
    expect(again).toBe(0);
  });
});
