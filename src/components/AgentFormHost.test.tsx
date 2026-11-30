// GA-328 QA: the agent form on another computer's workspace (research 3.12; GA-317's C7). An agent is changed on its own
// computer: on PC's workspace the form is read-only, with the lock and "Change this on PC" at its top, every field in a
// disabled fieldset, and Save changes / Add agent disabled, so neither the button nor Ctrl+Enter saves. On this computer
// it is the form it was. Rendered to HTML on the server with the commands mocked (none answer), as ProjectFormRepo.test.tsx.
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Host } from "../types";

const calls: string[] = [];
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : k === "hostSelect" || k === "setHostRefusal"
      ? () => Promise.resolve()
      : () => { calls.push(k); return new Promise(() => {}); };
  }
  return out;
});

const { AgentDrawer } = await import("./AgentForm");
const hosts = await import("../lib/hosts");

const mac: Host = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
const pc: Host = { id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
const form = () => renderToStaticMarkup(<AgentDrawer teamId="t1" onClose={() => {}} />);
const buttonAttrs = (html: string, label: string) => new RegExp(`<button class="btn primary"([^>]*)>${label}</button>`).exec(html)?.[1];

afterEach(() => { hosts.resetHosts(); });

describe("the agent form on PC's workspace (GA-328)", () => {
  it("is read-only: Change this on PC with the lock first, the fields in a disabled fieldset, Add agent disabled", async () => {
    hosts.putHosts([mac, pc]);
    await hosts.select("pc");
    const html = form();
    expect(html).toContain('<div class="host-lock" role="note">');
    expect(html).toContain("lucide-lock");
    expect(html).toContain("<span>Change this on PC</span>");
    expect(html.indexOf('class="host-lock"')).toBeLessThan(html.indexOf("<form"));
    expect(html).toMatch(/<form class="form"><fieldset class="host-locked" disabled="">/);
    // every field of the form is in it
    const inForm = html.slice(html.indexOf("<form"), html.indexOf("</form>"));
    expect(inForm.indexOf("</fieldset>")).toBe(inForm.length - "</fieldset>".length);
    expect(buttonAttrs(html, "Add agent")).toContain('disabled=""');
  });

  it("its Instructions editor is read-only too: a disabled fieldset doesn't reach CodeMirror's text, only its own disabled does", async () => {
    hosts.putHosts([mac, pc]);
    await hosts.select("pc");
    const html = form();
    // MarkdownEditor marks itself "md-editor disabled" (and makes its text read-only) only when it is told it is disabled
    const editors = [...html.matchAll(/<div class="(md-editor[^"]*)"/g)].map((m) => m[1]);
    expect(editors.length).toBeGreaterThan(0);
    for (const c of editors) expect(c.split(" ")).toContain("disabled");
  });

  it("on this computer: no note, no locked fieldset", () => {
    hosts.putHosts([{ ...mac, projects: [{ id: "p", key: "P", name: "P", color: null, repoUrl: null }] }, pc]);
    const html = form();
    expect(html).not.toContain('class="host-lock"');
    expect(html).not.toContain("Change this on");
    expect(html).toMatch(/<fieldset class="host-locked">/);
    expect(html).not.toMatch(/<fieldset class="host-locked" disabled/);
    // and the Instructions editor is editable here
    const editors = [...html.matchAll(/<div class="(md-editor[^"]*)"/g)].map((m) => m[1]);
    expect(editors.length).toBeGreaterThan(0);
    for (const c of editors) expect(c.split(" ")).not.toContain("disabled");
  });
});
