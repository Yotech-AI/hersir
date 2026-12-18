// HT-155 QA: a project's website, the contract the frontend card builds on (word for word on both cards). src/types.ts
// holds `ProjectSite` and the three `Project` fields word for word, and `ProjectInput` takes `websiteUrl`; src/api.ts sends
// refresh_project_site with `id`; the command is registered with Tauri and is on HOST_ONLY (not ALLOWED) in
// src-tauri/src/remote/dispatch.rs; the Rust side sends the same fields camelCased, and its error lines are the card's.
import { describe, expect, it, vi } from "vitest";
import typesTs from "./types.ts?raw";
import libRs from "../src-tauri/src/lib.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import siteRs from "../crates/gizai-core/src/site/mod.rs?raw";
import modelRs from "../crates/gizai-core/src/model.rs?raw";

const invoked: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve({}); } }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

// The card's contract, as it is written there
const PROJECT_FIELDS = `
websiteUrl?: string | null;          // http(s) only
site?: ProjectSite | null;           // null: never read
siteIcon?: string | null;            // "data:image/png;base64,…", 64 × 64, or null: show the colour dot`;
const PROJECT_SITE = `
type ProjectSite = {
  title: string | null; description: string | null; siteName: string | null; imageUrl: string | null;
  fetchedAt: number;                 // ms
  error: string | null;              // one short line for the project page, or null
};`;
const LINES = [
  "Use a website address that starts with http:// or https://.",
  "The site didn't answer.",
  "The site sent no web page.",
  "The site has no icon.",
  "The page is too big to read.",
  "That address isn't allowed.",
];

/** A type as words, without comments, `export` and the spacing. */
const squash = (s: string) => s.replace(/\/\*\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "").replace(/^export /gm, "").replace(/\s+/g, " ")
  .replace(/\s*([{};:|,()?])\s*/g, "$1").trim();
const typeText = (src: string, name: string) => {
  const at = src.search(new RegExp(`^(export )?type ${name} =`, "m"));
  if (at < 0) throw new Error(`no type ${name}`);
  let depth = 0;
  for (let i = at; i < src.length; i++) {
    const c = src[i];
    if (c === "{") depth++;
    else if (c === "}") depth--;
    else if (c === ";" && depth === 0) return squash(src.slice(at, i + 1));
  }
  throw new Error(`type ${name} doesn't end`);
};

const allowed = dispatchRs.slice(dispatchRs.indexOf("remote_commands! {"), dispatchRs.indexOf("pub const HOST_ONLY"));
const hostOnly = /pub const HOST_ONLY: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";

describe("the types (src/types.ts) are the card's contract, word for word", () => {
  it("ProjectSite", () => { expect(typeText(typesTs, "ProjectSite")).toBe(typeText(PROJECT_SITE, "ProjectSite")); });

  it("Project gains websiteUrl, site and siteIcon", () => {
    expect(typeText(typesTs, "Project")).toContain(squash(PROJECT_FIELDS));
  });

  it("ProjectInput takes websiteUrl", () => {
    expect(typeText(typesTs, "ProjectInput")).toContain("websiteUrl?:string|null;");
  });

  it("the Rust side sends the same fields, camelCased", () => {
    expect(siteRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\s*pub struct ProjectSite \{[\s\S]*?pub title: Option<String>,[\s\S]*?pub description: Option<String>,[\s\S]*?pub site_name: Option<String>,[\s\S]*?pub image_url: Option<String>,[\s\S]*?pub fetched_at: i64,[\s\S]*?pub error: Option<String>,\s*\}/);
    expect(modelRs).toMatch(/pub website_url: Option<String>,[\s\S]*?pub site: Option<crate::site::ProjectSite>,[\s\S]*?pub site_icon: Option<String>,/);
  });

  it("the error lines are the card's, word for word", () => {
    for (const line of LINES) expect(siteRs).toContain(`"${line}"`);
  });
});

describe("refreshProjectSite (src/api.ts)", () => {
  it("sends refresh_project_site with id, registered with Tauri, on HOST_ONLY and not on ALLOWED", async () => {
    invoked.length = 0;
    await api.refreshProjectSite("p1");
    expect(invoked).toEqual([["refresh_project_site", { id: "p1" }]]);
    expect(libRs).toContain("commands::refresh_project_site");
    expect(hostOnly).toContain('"refresh_project_site"');
    expect(allowed).not.toMatch(/\brefresh_project_site\b/);
  });

  it("saveProject passes websiteUrl on in its input", async () => {
    invoked.length = 0;
    await api.saveProject("p1", { name: "Kade", key: "KADE", websiteUrl: "https://kade.example" } as Parameters<typeof api.saveProject>[1]);
    expect(invoked).toEqual([["save_project", { id: "p1", input: { name: "Kade", key: "KADE", websiteUrl: "https://kade.example" } }]]);
  });
});
