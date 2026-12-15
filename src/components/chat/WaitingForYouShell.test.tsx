// HT-57 QA: Run this for me under Waiting for you, with your shell. With fish each command shows and copies as
// `bash -c '…'`, with "Wrapped in bash -c, because your shell is fish." under the list; with bash, zsh or sh, on Windows
// and while the shell is unknown, as before. A permission question's command is the agent's, never wrapped. The shell
// comes from useUserShell, a stand-in here (src/lib/shell.test.ts tests the hook itself).
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Waiting } from "../../types";

const h = vi.hoisted(() => ({ shell: "fish", direct: false, copied: [] as string[] }));
vi.mock("../../lib/shell", async (orig) => ({ ...(await orig<typeof import("../../lib/shell")>()), useUserShell: () => h.shell }));
// a block and its Commands called as functions: useState gives its initial value
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) =>
    (h.direct ? [typeof init === "function" ? (init as () => unknown)() : init, () => {}] : R.useState(init))) as typeof R.useState;
  return { ...R, useState, default: { ...R, useState } };
});
vi.mock("../../api", async (orig) => {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(await orig<Record<string, unknown>>())) out[k] = typeof v === "function" ? () => Promise.resolve(null) : v;
  return out;
});
vi.mock("../../lib/usePending", () => ({ usePending: () => ({ busy: null, act: () => {} }) }));
vi.mock("../../lib/besideChat", async (orig) => ({ ...(await orig<object>()), useBesideChat: () => null }));
vi.mock("./OpenInTerminal", async (orig) => ({ ...(await orig<object>()), useEditorFolders: () => null }));

const { WaitingForYou } = await import("./WaitingForYou");
const { bashWrap } = await import("../../lib/shell");

const CMDS = ["sudo apt install libpq-dev", "cd /srv/api && export PGHOST=$(hostname) && echo 'ok'",
  "sudo tee /etc/x.conf <<'EOF'\nkey=$HOME\nEOF"];
const RUN_FOR_ME: Waiting = { id: "run_for_me:t5", kind: "run_for_me", project: { id: "p2", name: "shop-api" }, card: { id: "API-38", title: "Postgres driver" },
  title: "shop-api asks you to run a command", text: "libpq is missing.", commands: CMDS, since: 5,
  links: [{ card: { id: "API-38", title: "Postgres driver" }, pullRequest: null }] };
const PERMISSION: Waiting = { id: "permission:run-1:q1", kind: "permission", project: { id: "p1", name: "website" }, card: { id: "WEB-41", title: "Hero image" },
  title: "The Frontend Agent wants to run a command for WEB-41", text: "npm install sharp && echo 'x'", commands: ["npm install sharp && echo 'x'"], since: 4,
  links: [{ card: { id: "WEB-41", title: "Hero image" }, pullRequest: null }] };
const NOTE = "Wrapped in bash -c, because your shell is fish.";

const unescape = (s: string) => s.replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
const html = (w: Waiting) => renderToStaticMarkup(<WaitingForYou list={[w]} step={0} onAnswer={async () => {}} />).replace(/<!-- -->/g, "");
const codes = (s: string) => [...s.matchAll(/<code class="mono">([^<]*)<\/code>/g)].map((m) => unescape(m[1] ?? ""));

type El = { type: unknown; props: Record<string, unknown> };
const isEl = (x: unknown): x is El => !!x && typeof x === "object" && "type" in x && "props" in x;
function elements(node: unknown, out: El[] = []): El[] {
  if (Array.isArray(node)) node.forEach((n) => elements(n, out));
  else if (isEl(node)) { out.push(node); Object.values(node.props).forEach((v) => elements(v, out)); }
  return out;
}
/** A component element of `tree` called as a function. */
function call(tree: unknown, pick: (e: El) => boolean): ReactNode {
  const el = elements(tree).find((e) => typeof e.type === "function" && pick(e));
  if (!el) throw new Error("no such component");
  h.direct = true;
  try { return (el.type as (p: object) => ReactNode)(el.props); } finally { h.direct = false; }
}
/** The Copy buttons of `w`'s commands, as Commands draws them. */
function copies(w: Waiting): El[] {
  const block = call(WaitingForYou({ list: [w], step: 0, onAnswer: async () => {} }), (e) => "w" in e.props);
  const list = call(block, (e) => (e.type as { name: string }).name === "Commands");
  return elements(list).filter((e) => e.type === "button");
}

beforeEach(() => {
  h.shell = "fish"; h.copied = [];
  vi.stubGlobal("navigator", { clipboard: { writeText: (t: string) => { h.copied.push(t); return Promise.resolve(); } } });
});

describe("Run this for me under Waiting for you, with fish as your shell", () => {
  it("shows each command in bash -c, with the line under the list", () => {
    const b = html(RUN_FOR_ME);
    expect(codes(b)).toEqual(CMDS.map(bashWrap));
    expect(codes(b)[0]).toBe("bash -c 'sudo apt install libpq-dev'");
    expect(b).toContain(`</ul><p class="wf-quiet wf-wrapped">${NOTE}</p>`);
    expect(b.match(/aria-label="Copy bash -c [^"]*"/g)).toHaveLength(3);
    // the sudo line still reads the agent's own commands
    expect(b).toContain("Agents can&#x27;t run sudo. Hersir never runs it for you.");
  });

  it("Copy puts the wrapped command on the clipboard", async () => {
    const buttons = copies(RUN_FOR_ME);
    expect(buttons).toHaveLength(3);
    (buttons[1]!.props.onClick as () => void)();
    (buttons[2]!.props.onClick as () => void)();
    await new Promise((r) => setTimeout(r, 0));
    expect(h.copied).toEqual([bashWrap(CMDS[1]!), bashWrap(CMDS[2]!)]);
  });

  it("a permission question's command is the agent's: never wrapped, no line", () => {
    const b = html(PERMISSION);
    expect(codes(b)).toEqual(["npm install sharp && echo 'x'"]);
    expect(b).not.toContain("wf-wrapped");
    expect(b).not.toContain("Wrapped in bash -c");
  });
});

describe("as before with bash, zsh or sh, on Windows, and while the shell isn't known", () => {
  for (const shell of ["bash", "zsh", "sh", "pwsh.exe", "powershell.exe", "cmd.exe", ""]) {
    it(`${shell || "unknown"}: each command exactly as the agent wrote it, copied as it is, and no line`, async () => {
      h.shell = shell;
      const b = html(RUN_FOR_ME);
      expect(codes(b)).toEqual(CMDS);
      expect(b).not.toContain("wf-wrapped");
      expect(b).not.toContain("Wrapped in bash -c");
      (copies(RUN_FOR_ME)[1]!.props.onClick as () => void)();
      await new Promise((r) => setTimeout(r, 0));
      expect(h.copied).toEqual([CMDS[1]]);
    });
  }
});
