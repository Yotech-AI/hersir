// HT-156 QA: the project page's Website block (ProjectWebsite.tsx), as React draws it into a small stand-in DOM (as in
// lib/drawersLazy.test.tsx; the project has no DOM library): the icon, 32 px, or the project's dot in its 32 px spot; the
// site's name, else its title, as a link that opens in the browser; the description; "Reading the site…" while the read
// after a save runs; `site.error`'s line, muted; Refresh, which calls refreshProjectSite, spins and is disabled while it runs,
// and hands the project it returns to the page. Everything the site said is text, never HTML, and its imageUrl never shows.
// The api, the opener and the window's workspace are mocked.
import { act, type ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Project, ProjectSite } from "../types";
import pageSrc from "../pages/ProjectPage.tsx?raw";

// Vitest hands .css back empty: read it from disk (as in lib/sidebarClosedCss.test.ts)
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const appCss: string = fs.readFileSync(new URL("../styles/app.css", import.meta.url), "utf8");

// ---- a stand-in DOM, as much of it as React DOM uses ----
const HTML = "http://www.w3.org/1999/xhtml";
type Listener = { f: (e: unknown) => void; capture: boolean };
class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  nodeValue: string | null = null;
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get tagName() { return this.nodeName; }
  get firstChild(): FakeNode | null { return this.childNodes[0] ?? null; }
  get lastChild(): FakeNode | null { return this.childNodes[this.childNodes.length - 1] ?? null; }
  get nextSibling(): FakeNode | null { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) + 1] ?? null : null; }
  get textContent(): string { return this.nodeType === 3 ? this.nodeValue ?? "" : this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(t: string) {
    for (const c of this.childNodes) c.parentNode = null;
    this.childNodes = [];
    if (t) this.appendChild(doc.createTextNode(t));
  }
  appendChild(c: FakeNode) { return this.insertBefore(c, null); }
  insertBefore(c: FakeNode, ref: FakeNode | null) {
    c.parentNode?.removeChild(c);
    const i = ref ? this.childNodes.indexOf(ref) : -1;
    if (i < 0) this.childNodes.push(c); else this.childNodes.splice(i, 0, c);
    c.parentNode = this;
    return c;
  }
  removeChild(c: FakeNode) { this.childNodes.splice(this.childNodes.indexOf(c), 1); c.parentNode = null; return c; }
  setAttribute(k: string, v: unknown) { this.attrs.set(k, String(v)); }
  setAttributeNS(_ns: string, k: string, v: unknown) { this.attrs.set(k, String(v)); }
  removeAttribute(k: string) { this.attrs.delete(k); }
  removeAttributeNS(_ns: string, k: string) { this.attrs.delete(k); }
  getAttribute(k: string) { return this.attrs.get(k) ?? null; }
  hasAttribute(k: string) { return this.attrs.has(k); }
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), { f, capture }]);
  }
  removeEventListener(type: string, f: (e: unknown) => void) { this.listeners.set(type, (this.listeners.get(type) ?? []).filter((l) => l.f !== f)); }
  contains(n: FakeNode | null) { for (let x = n; x; x = x.parentNode) if (x === this) return true; return false; }
  focus() {}
  blur() {}
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, addEventListener() {}, removeEventListener() {} };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function fire(target: FakeNode, type: string) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
  return e;
}

// ---- the backend, the opener and the workspace ----
const h = vi.hoisted(() => ({
  refreshes: [] as string[],
  /** The answer of the Refresh in flight. */
  answer: null as null | { ok: (p: unknown) => void; fail: (e: unknown) => void },
  opened: [] as string[],
  remote: false,
}));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.refreshProjectSite = (id: string) => {
    h.refreshes.push(id);
    return new Promise((ok, fail) => { h.answer = { ok, fail }; });
  };
  return out;
});
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: async (u: string) => { h.opened.push(u); } }));
vi.mock("../lib/hosts", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useWorkspace: () => ({ remote: h.remote }) }));

const { createRoot } = await import("react-dom/client");
const { ProjectWebsite } = await import("./ProjectWebsite");

// ---- a project with a website ----
const PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const COLOR = "#e3bd3c";
const site = (o: Partial<ProjectSite> = {}): ProjectSite =>
  ({ title: "Kade | Home", description: "Ports and boats.", siteName: "Kade", imageUrl: "https://kade.example/og.png", fetchedAt: 1, error: null, ...o });
const project = (o: Partial<Project> = {}): Project => ({
  id: "kade", name: "Kade portal", color: COLOR, status: "active", number: "1", key: "KADE", defaultBranch: "main", openTasks: 0, doneTasks: 0,
  updatedAt: 1, worktreeCopy: [], worktreeInstall: false, websiteUrl: "https://kade.example/", site: site(), siteIcon: PNG, ...o,
} as Project);

// ---- rendering and reading ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
const settle = async () => { for (let i = 0; i < 6; i++) await act(async () => { await Promise.resolve(); }); };
async function draw(el: ReactElement) { act(() => { root!.render(el); }); await settle(); }
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const has = (c: string) => (n: FakeNode) => cls(n).includes(c);
const text = (n: FakeNode | undefined): string => !n ? "" : n.nodeType === 3 ? n.nodeValue ?? "" : n.namespaceURI !== HTML ? "" : n.childNodes.map(text).join("");
const all = (c: string) => container.all().filter(has(c));
const one = (c: string) => all(c)[0];
const tags = (t: string) => container.all().filter((n) => n.nodeName === t);
const off = (n: FakeNode) => n.hasAttribute("disabled");
const refreshButton = () => container.all().find((n) => n.nodeName === "BUTTON" && text(n).trim() === "Refresh");
const lines = () => container.all().filter((n) => n.nodeName === "P").map((p) => [text(p), p.getAttribute("class")]);

beforeEach(() => {
  Object.assign(h, { refreshes: [], answer: null, opened: [], remote: false });
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
});
afterEach(async () => {
  await act(async () => { root!.unmount(); });
  root = null;
  container.parentNode?.removeChild(container);
});

describe("the project page's Website block (HT-156)", () => {
  it("shows nothing for a project without a website", async () => {
    await draw(<ProjectWebsite project={project({ websiteUrl: null, site: null, siteIcon: null })} onRead={() => {}} />);
    expect(container.childNodes).toEqual([]);
    await draw(<ProjectWebsite project={project({ websiteUrl: "  " })} onRead={() => {}} />);
    expect(container.childNodes).toEqual([]);
  });

  it("with an icon: the 32 px icon (the kept data URL, no alt), the site's name as a link and the description", async () => {
    await draw(<ProjectWebsite project={project()} onRead={() => {}} />);
    expect(container.all().find((n) => n.nodeName === "SECTION")?.getAttribute("aria-label")).toBe("Website");
    expect(text(container.all().find((n) => n.nodeName === "H3"))).toBe("Website");
    const imgs = tags("IMG");
    expect(imgs, "one image: the icon").toHaveLength(1);
    const [img] = imgs;
    expect(img.getAttribute("src")).toBe(PNG);
    expect(img.getAttribute("alt")).toBe("");
    expect([img.getAttribute("width"), img.getAttribute("height"), img.style.width, img.style.height]).toEqual(["32", "32", "32px", "32px"]);
    expect(all("site-dot"), "no dot beside an icon").toEqual([]);
    const link = one("site-name");
    expect(link.nodeName).toBe("A");
    expect(link.getAttribute("href")).toBe("https://kade.example/");
    expect(text(link)).toBe("Kade");
    expect(text(one("site-desc"))).toBe("Ports and boats.");
    expect(text(container)).not.toContain("Reading the site");
    expect(refreshButton()).toBeTruthy();
  });

  it("never shows the site's image (imageUrl), so the webview loads nothing from the site", async () => {
    await draw(<ProjectWebsite project={project()} onRead={() => {}} />);
    // every attribute of the HTML elements (the SVG's own namespace aside)
    const urls = container.all().filter((n) => n.namespaceURI === HTML).flatMap((n) => [...n.attrs.values()]);
    expect(urls.filter((v) => v.includes("og.png"))).toEqual([]);
    // the only image is the data URL; the address is only the link's href and title
    expect(tags("IMG").map((i) => i.getAttribute("src"))).toEqual([PNG]);
    expect(urls.filter((v) => /^https?:/.test(v)).every((v) => v === "https://kade.example/")).toBe(true);
  });

  it("an icon that isn't the kept PNG data URL is never drawn: the dot instead", async () => {
    await draw(<ProjectWebsite project={project({ siteIcon: "https://kade.example/favicon.ico" })} onRead={() => {}} />);
    expect(tags("IMG")).toEqual([]);
    expect(one("site-dot").style.background).toBe(COLOR);
  });

  it("without an icon: the project's colour dot in the icon's 32 px spot", async () => {
    await draw(<ProjectWebsite project={project({ siteIcon: null })} onRead={() => {}} />);
    expect(tags("IMG")).toEqual([]);
    const dot = one("site-dot");
    expect(dot.nodeName).toBe("SPAN");
    expect(dot.style.background).toBe(COLOR);
    // 10 px across with 11 px around it: the 32 px an icon takes
    const rule = /\.site-dot\s*\{([^}]*)\}/.exec(appCss)?.[1] ?? "";
    expect(rule).toMatch(/width: 10px/);
    expect(rule).toMatch(/height: 10px/);
    expect(rule).toMatch(/margin: 11px/);
  });

  it("the title when the site has no name, else the address; the description cut at two lines", async () => {
    await draw(<ProjectWebsite project={project({ site: site({ siteName: null }) })} onRead={() => {}} />);
    expect(text(one("site-name"))).toBe("Kade | Home");
    await draw(<ProjectWebsite project={project({ site: site({ siteName: null, title: null, description: null }) })} onRead={() => {}} />);
    expect(text(one("site-name"))).toBe("kade.example");
    expect(all("site-desc"), "no description line without one").toEqual([]);
    const rule = /\.site-desc\s*\{([^}]*)\}/.exec(appCss)?.[1] ?? "";
    expect(rule).toMatch(/-webkit-line-clamp: 2/);
    expect(rule).toMatch(/overflow: hidden/);
  });

  it("the link opens the site in the browser, not in the window", async () => {
    await draw(<ProjectWebsite project={project()} onRead={() => {}} />);
    let e: { defaultPrevented: boolean } | undefined;
    act(() => { e = fire(one("site-name"), "click"); });
    await settle();
    expect(e?.defaultPrevented, "the window doesn't follow the link").toBe(true);
    expect(h.opened).toEqual(["https://kade.example/"]);
  });

  it("everything the site said is text, never HTML", async () => {
    const evil = '<img src="https://evil.example/x.png" onerror="alert(1)"><b>bold</b>';
    await draw(<ProjectWebsite project={project({ siteIcon: null, site: site({ siteName: evil, description: `<script>alert(1)</script>${evil}`,
      error: "<i>The site didn't answer.</i>" }) })} onRead={() => {}} />);
    expect(tags("IMG")).toEqual([]);
    expect(tags("B")).toEqual([]);
    expect(tags("SCRIPT")).toEqual([]);
    expect(tags("I")).toEqual([]);
    expect(text(one("site-name"))).toBe(evil);
    expect(text(one("site-desc"))).toBe(`<script>alert(1)</script>${evil}`);
    expect(text(container)).toContain("<i>The site didn't answer.</i>");
  });

  it("'Reading the site…' while the read after a save runs (nothing read yet)", async () => {
    await draw(<ProjectWebsite project={project({ site: null, siteIcon: null })} onRead={() => {}} />);
    const status = container.all().find((n) => n.getAttribute("role") === "status");
    expect(text(status)).toBe("Reading the site…");
    expect(text(one("site-name"))).toBe("kade.example");
    expect(one("site-dot")).toBeTruthy();
  });

  it("site.error's line, muted, when the last read went wrong", async () => {
    for (const error of ["The site didn't answer.", "The site sent no web page.", "The site has no icon.", "The page is too big to read.",
      "That address isn't allowed."]) {
      await draw(<ProjectWebsite project={project({ siteIcon: null, site: site({ siteName: null, title: null, description: null, error }) })} onRead={() => {}} />);
      expect(lines(), error).toEqual([[error, "faint"]]);
      expect(text(container)).not.toContain("Reading the site");
    }
    // an error with the page still read: the description, then the error's line
    await draw(<ProjectWebsite project={project({ site: site({ error: "The site has no icon." }) })} onRead={() => {}} />);
    expect(lines()).toEqual([["Ports and boats.", "site-desc muted"], ["The site has no icon.", "faint"]]);
  });

  it("Refresh reads the site again: it spins and is disabled while it runs, then hands the page what it read", async () => {
    const read: Project[] = [];
    await draw(<ProjectWebsite project={project({ site: site({ error: "The site didn't answer." }), siteIcon: null })} onRead={(p) => read.push(p)} />);
    const before = refreshButton()!;
    expect(before.getAttribute("title")).toBe("Read the site again");
    expect(off(before)).toBe(false);
    expect(before.all().find((n) => n.nodeName === "svg")?.getAttribute("class")).not.toMatch(/\bspin\b/);

    act(() => { fire(before, "click"); });
    await settle();
    expect(h.refreshes).toEqual(["kade"]);
    const busy = refreshButton()!;
    expect(off(busy)).toBe(true);
    expect(busy.getAttribute("aria-busy")).toBe("true");
    expect(busy.all().find((n) => n.nodeName === "svg")?.getAttribute("class")).toMatch(/\bspin\b/);
    // a second click while it runs asks nothing more
    act(() => { fire(busy, "click"); });
    await settle();
    expect(h.refreshes).toEqual(["kade"]);

    const fresh = project({ site: site(), siteIcon: PNG });
    await act(async () => { h.answer!.ok(fresh); });
    await settle();
    expect(read).toEqual([fresh]);
    const after = refreshButton()!;
    expect(off(after)).toBe(false);
    expect(after.hasAttribute("aria-busy")).toBe(false);
    expect(after.all().find((n) => n.nodeName === "svg")?.getAttribute("class")).not.toMatch(/\bspin\b/);
  });

  it("a Refresh that fails says why, and can be tried again", async () => {
    const read: Project[] = [];
    await draw(<ProjectWebsite project={project()} onRead={(p) => read.push(p)} />);
    act(() => { fire(refreshButton()!, "click"); });
    await settle();
    await act(async () => { h.answer!.fail(new Error("No project with that id.")); });
    await settle();
    expect(read).toEqual([]);
    const alert = container.all().find((n) => n.getAttribute("role") === "alert");
    expect(text(alert)).toBe("No project with that id.");
    expect(off(refreshButton()!)).toBe(false);
  });

  it("no Refresh on another computer's workspace (it reads on this computer only)", async () => {
    h.remote = true;
    await draw(<ProjectWebsite project={project()} onRead={() => {}} />);
    expect(refreshButton()).toBeUndefined();
    expect(text(one("site-name"))).toBe("Kade");
  });
});

describe("the project page (HT-156)", () => {
  it("has the Website block between Tasks and Repository, and keeps what Refresh read", () => {
    const tasks = pageSrc.indexOf("tasks done");
    const block = pageSrc.indexOf("<ProjectWebsite project={p} onRead={setData} />");
    const repo = pageSrc.indexOf("<h3>Repository</h3>");
    expect(tasks).toBeGreaterThan(0);
    expect(block).toBeGreaterThan(tasks);
    expect(repo).toBeGreaterThan(block);
  });
});
