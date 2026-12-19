// HT-156 QA: a Coordinator's tab in the side panel's header shows its project's website icon (16 px, the kept data URL, alt
// "") instead of the project's colour dot, and the dot without an icon; the head over a Coordinator's answer in the main
// chat does the same. The Chief's own answers keep their mark and get no head. The project comes from the chat's project
// list (useChatProject's useProjectByKey, mocked here with the list) and the colour from the Coordinators' states (mocked).
// Rendered to HTML on the server.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, Project } from "../../types";

const h = vi.hoisted(() => ({ projects: undefined as Project[] | undefined, color: "#e3bd3c" as string | null }));
vi.mock("./useChatProject", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  useProjects: () => h.projects,
  useProjectByKey: (key: string) => h.projects?.find((p) => p.key === key),
}));
vi.mock("../../lib/coordinators", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  useCoordinators: () => [{ projectId: "p-ht", key: "HT", color: h.color, name: "HT Coordinator", threadId: "c-ht", state: "idle", working: false, handed: false }],
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });

const { CoordinatorTab } = await import("./CoordinatorChat");
const { MessageGroup } = await import("./ChatMessage");
const { groupMessages } = await import("../../lib/chat");
// Vitest hands .css back empty: read it from disk (as in lib/sidebarClosedCss.test.ts)
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const terminalCss: string = fs.readFileSync(new URL("../../styles/terminal.css", import.meta.url), "utf8");

const PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const ICON = `<img class="site-icon" src="${PNG}" alt="" width="16" height="16" draggable="false" style="width:16px;height:16px;border-radius:4px"/>`;
const ht = (o: Partial<Project> = {}) => ({ id: "p-ht", key: "HT", name: "Hersir trimmed", color: "#e3bd3c", websiteUrl: "https://hersir.example", siteIcon: PNG, ...o }) as Project;

const tab = () => renderToStaticMarkup(<CoordinatorTab projectKey="HT" on keys={["coordinator:HT"]} close={() => {}} />);
/** What the tab shows before its name. */
const beforeName = (s: string) => /<div class="ed-tab coordinator-tab"[^>]*>(.*?)<span class="name">/.exec(s)?.[1] ?? "";

const msg = (id: string, role: string, o: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id, threadId: "main", role, authorName: "Chief", bodyMd: id, createdAt: 1_797_069_600_000, ...o }) as ChatMessage;
const answer = () => {
  const [g] = groupMessages([msg("a1", "agent", { authorName: "HT Coordinator", bodyMd: "Done: HT-1.", meta: { kind: "coordinator", project: "HT", thread: "c-ht" } })]);
  return renderToStaticMarkup(<MessageGroup g={g} />);
};
/** The head over a Coordinator's answer: what comes before its name. */
const head = (s: string) => /<button type="button" class="coord-head"[^>]*>(.*?)HT Coordinator<\/button>/.exec(s)?.[1];

beforeEach(() => { h.projects = [ht()]; h.color = "#e3bd3c"; });

describe("a Coordinator's tab in the side panel (HT-156)", () => {
  it("shows its project's website icon, 16 px, before 'HT Coordinator'", () => {
    const s = tab();
    expect(beforeName(s)).toBe(ICON);
    expect(s).toContain('<span class="name">HT Coordinator</span>');
  });

  it("without an icon: the project's colour dot, in a 16 px spot", () => {
    h.projects = [ht({ siteIcon: null })];
    expect(beforeName(tab())).toBe('<span class="dot" style="background:#e3bd3c"></span>');
    const rule = /\.ed-tab\.coordinator-tab > \.dot \{([^}]*)\}/.exec(terminalCss)?.[1] ?? "";
    expect(rule).toMatch(/width: 8px/);
    expect(rule).toMatch(/margin: 0 4px/);
  });

  it("an icon that isn't the kept PNG data URL is never drawn: the dot", () => {
    h.projects = [ht({ siteIcon: "https://hersir.example/favicon.ico" })];
    const s = tab();
    expect(s).not.toContain("<img");
    expect(s).not.toContain("hersir.example");
    expect(beforeName(s)).toBe('<span class="dot" style="background:#e3bd3c"></span>');
  });

  it("before the projects are known, or for a key no project has: the dot's own grey, never the old chat icon", () => {
    h.projects = undefined;
    expect(beforeName(tab())).toBe('<span class="dot"></span>');
    h.projects = [ht({ key: "GA" })];
    expect(beforeName(tab())).toBe('<span class="dot"></span>');
  });
});

describe("the head over a Coordinator's answer in the main chat (HT-156)", () => {
  it("shows its project's website icon in the dot's place", () => {
    expect(head(answer())).toBe(ICON);
  });

  it("without an icon: the coloured dot, as before", () => {
    h.projects = [ht({ siteIcon: null })];
    expect(head(answer())).toBe('<span class="coord-dot" style="background:#e3bd3c"></span>');
  });

  it("the Chief's own answer has no head and no project icon", () => {
    const [g] = groupMessages([msg("a1", "agent", { authorName: "Chief", bodyMd: "Here is the board." })]);
    const s = renderToStaticMarkup(<MessageGroup g={g} />);
    expect(head(s)).toBeUndefined();
    expect(s).not.toContain("site-icon");
  });
});
