// HT-156 QA: the project form's Website field. Under Repository, with the placeholder https://example.com; checked as you
// type, with the backend's refusal word for word under the field (quiet while you are still typing http:// or https://);
// Save refuses an address that isn't http(s) with a host and saves nothing; a good address saves at once and the drawer
// closes: nothing waits for the site, which the backend reads afterwards. Rendered to HTML on the server with the form's
// state handed in, in the order of its useState calls (initial, v, clients, repo, keyTouched, urlTouched, copyText, err,
// busy, teams, project, moveAsk, elsewhere), as in ProjectFormRepo.test.tsx; Save is tried by calling the drawer's own
// button on the element tree, with the setters recorded.
import { describe, expect, it, vi } from "vitest";
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ProjectInput } from "../types";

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
  const useSyncExternalStore = ((subscribe: never, snapshot: () => unknown, server?: () => unknown) => (sets ? snapshot() : R.useSyncExternalStore(subscribe, snapshot, server))) as typeof R.useSyncExternalStore;
  return { ...R, default: { ...R, useState, useEffect, useSyncExternalStore }, useState, useEffect, useSyncExternalStore };
});
const calls = vi.hoisted(() => [] as unknown[][]);
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { calls.push([k, ...a]); return new Promise(() => {}); };
  // saving answers at once with the new project's id; the site is read by the backend after it, not here
  out.saveProject = async (...a: unknown[]) => { calls.push(["saveProject", ...a]); return "p-new"; };
  return out;
});
vi.mock("../lib/team", async (orig) => ({ ...(await orig<object>()), useCurrentTeam: () => [null, () => {}] }));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: (...a: unknown[]) => { calls.push(["go", ...a]); } }));

const { ProjectDrawer, toProjectInput } = await import("./ProjectForm");
const { WEBSITE_REFUSED } = await import("../lib/projectSite");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<")
  .replace(/&gt;/g, ">").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();
const form = (more: Partial<ProjectInput> = {}): ProjectInput => ({ ...toProjectInput(null), name: "Shop", key: "SHOP", ...more });
const ERR = 7;
const V = 1;
const states = (v: ProjectInput, err: string | null = null) => [v, v, [], null, false, false, null, err, false, [], null, null, []];

function render(v: ProjectInput, err: string | null = null) {
  queue.push(...states(v, err));
  try { return renderToStaticMarkup(<ProjectDrawer onClose={() => {}} />); } finally { queue.length = 0; }
}
/** The Website field's block: its label, input and the line under it. */
const websiteField = (html: string) => /<div class="field wide"><label for="p-website">[\s\S]*?<\/div>/.exec(html)?.[0] ?? "";
/** The line under the Website field (its error, else its hint). */
const under = (html: string) => text(/<span class="(?:error|hint)">([^<]*)<\/span><\/div>$/.exec(websiteField(html))?.[1] ?? "");
const HINT = "Hersir reads the site after you save, and again with Refresh on the project page.";

/** Presses the drawer's Create project with the form as `v`: what was set (by useState index), saved and closed. */
async function save(v: ProjectInput) {
  calls.length = 0;
  sets = [];
  queue.push(...states(v));
  const closed: number[] = [];
  try {
    const el = ProjectDrawer({ onClose: () => closed.push(1) }) as ReactElement<{ actions: ReactElement<{ children: ReactElement<{ onClick: () => void; children: string }>[] }> }>;
    const buttons = el.props.actions.props.children;
    const create = buttons.find((b) => b.props.children === "Create project")!;
    expect(create, "the Create project button").toBeTruthy();
    const got = sets;
    create.props.onClick();
    for (let i = 0; i < 5; i++) await Promise.resolve();
    return { err: got[ERR] as (string | null)[], v: got[V] as ProjectInput[], saved: calls.filter((c) => c[0] === "saveProject"), closed: closed.length,
      asked: calls.map((c) => c[0]) };
  } finally { sets = null; queue.length = 0; }
}

describe("the Website field (HT-156)", () => {
  it("is in its own Website section right under Repository, with the placeholder https://example.com", () => {
    const html = render(form());
    const repo = html.indexOf("Repository</h3>") > 0 ? html.indexOf("Repository</h3>") : html.indexOf(">Repository<");
    const section = html.indexOf(">Website<");
    const input = html.indexOf('id="p-website"');
    const worktrees = html.indexOf(">New worktrees<");
    expect(repo).toBeGreaterThan(0);
    expect(section).toBeGreaterThan(repo);
    expect(input).toBeGreaterThan(section);
    expect(worktrees).toBeGreaterThan(input);
    expect(html).toContain('<label for="p-website">Website</label>');
    const tag = /<input [^>]*id="p-website"[^>]*>/.exec(html)?.[0] ?? "";
    expect(tag).toContain('placeholder="https://example.com"');
    expect(tag).toContain('value=""');
  });

  it("a new project has no website, saved as empty (which leaves none); an edited one keeps its own", () => {
    expect(toProjectInput(null).websiteUrl).toBe("");
    expect(toProjectInput({ websiteUrl: "https://kade.example" } as never).websiteUrl).toBe("https://kade.example");
    expect(toProjectInput({ websiteUrl: null } as never).websiteUrl).toBe("");
  });

  it("shows the refusal under the field as you type an address that isn't http(s)", () => {
    expect(under(render(form({ websiteUrl: "example.com" })))).toBe(WEBSITE_REFUSED);
    expect(under(render(form({ websiteUrl: "ftp://example.com" })))).toBe(WEBSITE_REFUSED);
    expect(websiteField(render(form({ websiteUrl: "example.com" })))).toContain('<span class="error">');
  });

  it("stays quiet while you are still typing http:// or https://, and for a good address", () => {
    for (const typing of ["", "h", "http", "https:", "https://", "https://e", "https://example.com"]) {
      expect(under(render(form({ websiteUrl: typing }))), typing).toBe(HINT);
    }
  });

  it("after a refused Save, 'https://' alone shows the refusal under the field too", () => {
    expect(under(render(form({ websiteUrl: "https://" }), WEBSITE_REFUSED))).toBe(WEBSITE_REFUSED);
    // a good address afterwards: the line goes
    expect(under(render(form({ websiteUrl: "https://example.com" }), WEBSITE_REFUSED))).toBe(HINT);
  });

  it("Save refuses an address that isn't http(s) with a host, and nothing is saved", async () => {
    for (const bad of ["https://", "ftp://x", "example.com", "javascript:alert(1)"]) {
      const r = await save(form({ websiteUrl: bad }));
      expect(r.err, bad).toEqual([WEBSITE_REFUSED]);
      expect(r.saved, bad).toEqual([]);
      expect(r.closed, bad).toBe(0);
    }
  });

  it("a good address saves at once and the drawer closes: nothing waits for the site", async () => {
    const r = await save(form({ websiteUrl: "https://example.com" }));
    expect(r.err).toEqual([]);
    expect(r.saved).toHaveLength(1);
    expect((r.saved[0][2] as ProjectInput).websiteUrl).toBe("https://example.com");
    expect(r.closed).toBe(1);
    expect(r.asked, "no read of the site from the form").not.toContain("refreshProjectSite");
  });

  it("an empty field saves the website as empty, which clears it", async () => {
    const r = await save(form({ websiteUrl: "" }));
    expect(r.err).toEqual([]);
    expect((r.saved[0][2] as ProjectInput).websiteUrl).toBe("");
    expect(r.closed).toBe(1);
  });
});
