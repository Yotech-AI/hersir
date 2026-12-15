// HT-91 QA: Memory is the Chief's (HT-90), so agent_notes answers its Notes only for the Chief and null for any other agent.
// The agent page shows Notes only when it gets a note, and that link opens the note at #/memory/<note>, with no folder in
// the address (the old #/memory/agent/<id>/<note> is gone). The page is rendered to HTML on the server with its data
// handed in (useData).
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";

const state = vi.hoisted(() => ({ data: {} as Record<string, unknown>, asked: [] as string[] }));
vi.mock("../api", async (orig) => {
  // Each read the page makes names itself, so the replaced useData hands back its fixture at once.
  const as = (key: string) => (id?: string) => {
    if (key === "notes") state.asked.push(String(id));
    const p: Record<string, unknown> = { key }; p.then = () => p; p.catch = () => p; return p;
  };
  return { ...(await orig<object>()), getAgent: as("agent"), agentStats: as("days"), agentRuns: as("runs"), listTasks: as("tasks"), getTeam: as("team"), agentNotes: as("notes") };
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => { key: string }) => ({ data: state.data[fetch().key] ?? null, error: null, reload: () => {}, setData: () => {} }),
}));
vi.mock("../lib/team", async (orig) => ({ ...(await orig<object>()), useCurrentTeam: () => ["t1", () => {}] }));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../lib/useClis", () => ({ useClis: () => [] }));
vi.mock("../lib/drawers", async (orig) => ({ ...(await orig<object>()), useDrawer: () => () => {} }));
vi.mock("../components/RunHistory", () => ({ RunHistory: () => null }));

const { AgentPage } = await import("./AgentPage");

const agent = (id: string, name: string, roleKey: string, more: Record<string, unknown> = {}) => ({
  id, name, roleKey, status: "active", adapter: "claude_code", model: null, runsOnDefault: true, chatEnabled: false, boardCheckMinutes: 0,
  boardCheckPaused: false, budgetUsdMicros: null, instructionsMd: "", ...more,
});
function setup(a: ReturnType<typeof agent>, notes: unknown) {
  state.data = { agent: a, days: [], runs: [], tasks: [], team: { id: "t1", name: "Software", members: [], states: [], labels: [] }, notes };
  state.asked = [];
}
/** The head's actions (Open chat, Notes, Run, …) as HTML. */
const actions = (id: string) => {
  const html = renderToStaticMarkup(<AgentPage id={id} />);
  const at = html.indexOf('<div class="actions">');
  expect(at).toBeGreaterThan(-1);
  return html.slice(at, html.indexOf("</div>", at));
};

beforeEach(() => { state.data = {}; state.asked = []; });

describe("an agent's page links to its notes only for the Chief (HT-91)", () => {
  it("has Notes for the Chief, opening its note at #/memory/<note>", () => {
    setup(agent("lead", "Chief", "lead", { chatEnabled: true }), { id: "n-1", path: "Chief/Notes" });
    const html = actions("lead");
    expect(state.asked).toContain("lead");
    expect(html).toMatch(/<a class="btn" href="#\/memory\/n-1" title="Memory: Chief\/Notes"><svg[^>]*>.*?<\/svg>Notes<\/a>/);
    expect(html).not.toContain("#/memory/agent/");
    expect(html).toContain("Open chat");
  });
  it.each([["a board agent", agent("be", "Backend Agent", "backend")], ["a Coordinator", agent("ht-c", "HT Coordinator", "coordinator")]])(
    "has no Notes for %s, as agent_notes answers null", (_, a) => {
      setup(a, null);
      const html = actions(a.id);
      expect(state.asked).toContain(a.id);
      expect(html).not.toContain("Notes");
      expect(html).not.toContain("#/memory");
      expect(html).toContain("Run");
    });
});
