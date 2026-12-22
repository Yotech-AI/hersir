// GA-102: the Team Lead's calls that wait for your approval, as the chat shows them: "Waiting for your OK", why (the outside
// tool in words), each call's plain line and tool, its preview (what it is about and what changes, a warning, the text or what
// changes against the current version), Approve and Discard, and Approve all when several wait. In the chat they sit under
// the answer that tried them. Rendered to HTML on the server with the conversation handed in.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, Member, PendingAction, PendingPreview } from "../../types";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const chat = vi.hoisted(() => ({ messages: [] as ChatMessage[], pending: [] as PendingAction[] }));
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: chat.messages, draft: "", tool: null, working: false, queue: [], pending: chat.pending, error: null, setWorking: () => {} }),
}));

const { PendingActions } = await import("./PendingActions");
const { NEW_COMMANDS } = await import("../../lib/pending");
const { ChatThread } = await import("./ChatThread");

const preview = (o: Partial<PendingPreview>): PendingPreview => ({ line: "Do it", fields: [], ...o });
const action = (id: string, o: Partial<PendingAction> = {}): PendingAction => ({
  id, threadId: "c1", runId: "r1", actorId: "lead", tool: "memory_write", args: {}, outsideTool: "mcp__otus__search", status: "pending", createdAt: 0, ...o,
});
const render = (actions: PendingAction[]) => renderToStaticMarkup(<PendingActions actions={actions} onError={() => {}} />);
const count = (html: string, s: string) => html.split(s).length - 1;

describe("a call that waits for your OK", () => {
  const write = action("a1", { preview: preview({
    line: "Save a new version of the note Lessons/Otus",
    fields: [{ label: "Note", value: "Lessons/Otus" }, { label: "Version", value: "4", from: "3" }],
    text: "Fridays.\n- Since October.",
    diff: [{ kind: "same", text: "# Otus" }, { kind: "del", text: "Thursdays." }, { kind: "add", text: "Fridays." }, { kind: "add", text: "- Since October." }],
  }) });
  const html = render([write]);

  it("says it waits and why, in words", () => {
    expect(html).toContain('aria-label="Waiting for your OK"');
    expect(html).toContain("Waiting for your OK</span>");
    expect(html).toContain("This answer used search on the otus server, a tool from outside Hersir, so Hersir didn&#x27;t run this.");
    expect(html).toContain('title="mcp__otus__search"');
  });

  it("shows its plain line, the tool, and what changes from what to what", () => {
    expect(html).toContain("<b>Save a new version of the note Lessons/Otus</b>");
    expect(html).toContain('<span class="pa-tool">memory_write</span>');
    expect(html).toMatch(/<dt>Note<\/dt><dd>Lessons\/Otus<\/dd>/);
    expect(html).toMatch(/<dt>Version<\/dt><dd><span class="pa-from">3<\/span><svg[^]*?aria-label="becomes"[^]*?<\/svg>4<\/dd>/);
  });

  it("shows what changes against the current version line by line, instead of the whole text", () => {
    expect(html).toContain('aria-label="What changes"');
    expect(html).toMatch(/<div class="pa-dl del"><span class="pa-sign" aria-label="removed">−<\/span>Thursdays.<\/div>/);
    expect(html).toMatch(/<div class="pa-dl add"><span class="pa-sign" aria-label="added">\+<\/span>Fridays.<\/div>/);
    expect(html).toMatch(/<div class="pa-dl same"><span class="pa-sign">.*?<\/span># Otus<\/div>/);
    expect(html).not.toContain('class="pa-text"');
  });

  it("has Approve and Discard, and no Approve all for one call", () => {
    expect(count(html, ">Approve</button>")).toBe(1);
    expect(count(html, ">Discard</button>")).toBe(1);
    expect(html).toContain('title="Runs exactly this call, once"');
    expect(html).toContain('title="Runs nothing"');
    expect(html).not.toContain("Approve all");
  });

  it("shows the text exactly when there is nothing to compare with, and a warning when approving would fail", () => {
    const h = render([action("a2", { tool: "memory_append", preview: preview({ line: "Add to the note Team Lead/Notes",
      fields: [{ label: "Where", value: "At the end of the section Working agreements" }], text: "- Fridays.\n- <b>not bold</b>",
      warning: "Team Lead/Notes changed since the Team Lead read it (version 1; it is at version 2 now), so approving fails and nothing is saved." }) })]);
    expect(h).toContain('<pre class="pa-text" aria-label="Text">- Fridays.\n- &lt;b&gt;not bold&lt;/b&gt;</pre>');
    expect(h).toMatch(/<div class="pa-warn"><svg[^]*?<\/svg><span>Team Lead\/Notes changed since the Team Lead read it/);
    expect(h).not.toContain('aria-label="What changes"');
  });

  it("folds long unchanged runs of a diff", () => {
    const same = Array.from({ length: 12 }, (_, i) => ({ kind: "same" as const, text: `line ${i}` }));
    const h = render([action("a3", { preview: preview({ diff: [...same, { kind: "add", text: "new" }] }) })]);
    expect(h).toContain('<button type="button" class="pa-fold">10 unchanged lines</button>');
    expect(h).toContain("line 10") ;
    expect(h).not.toContain("line 9<");
  });

  it("shows the tool when it has no preview, and a fallback line never breaks the list", () => {
    const h = render([action("a4", { tool: "set_column", preview: undefined })]);
    expect(h).toContain("<b>set_column</b>");
    expect(h).toContain(">Approve</button>");
  });
});

describe("several calls under one answer", () => {
  it("adds Approve all, which runs the ones still waiting", () => {
    const h = render([action("a1", { preview: preview({ line: "Pause Backend Agent" }) }), action("a2", { preview: preview({ line: "Add the column Otus after Review" }) })]);
    expect(count(h, ">Approve all</button>")).toBe(1);
    expect(h).toContain('title="Runs each of these, in this order"');
    expect(count(h, ">Approve</button>")).toBe(2);
    expect(count(h, ">Discard</button>")).toBe(2);
    expect(h).toContain("so Hersir didn&#x27;t run these.");
    expect(h.indexOf("Pause Backend Agent")).toBeLessThan(h.indexOf("Add the column Otus after Review"));
  });

  it("shows one you approved as running, without buttons, and no Approve all for a single one left", () => {
    const h = render([action("a1", { status: "running", preview: preview({ line: "Pause Backend Agent" }) }),
      action("a2", { preview: preview({ line: "Add the column Otus after Review" }) })]);
    expect(h).toContain("Approved: running…");
    expect(count(h, ">Approve</button>")).toBe(1);
    expect(h).not.toContain("Approve all");
  });

  it("names a web tool in words", () => {
    expect(render([action("a1", { outsideTool: "WebFetch" })])).toContain("This answer used fetching a web page, a tool from outside Hersir");
  });
});

// GA-323: a create_agent or update_agent the Chief made in any chat waits when it gives an agent commands chat doesn't
// give at once; Hersir marks it `new commands` instead of a tool from outside Hersir, and its preview names them.
describe("a call that gives an agent new commands", () => {
  const commands = (id: string, o: Partial<PendingAction> = {}) => action(id, { tool: "update_agent", outsideTool: NEW_COMMANDS, preview: preview({
    line: "Change Backend Agent's settings",
    fields: [{ label: "Allowed commands", value: "Bash(ls:*), Bash(awk:*)", from: "Bash(ls:*)" }, { label: "Needs your OK", value: "Bash(awk:*)" }],
  }), ...o });

  it("says why it waits, without a tool from outside Hersir, and shows the commands it needs your OK for", () => {
    const h = render([commands("a1")]);
    expect(h).toContain("Waiting for your OK</span>");
    expect(h).toContain('<span class="pa-why">Hersir didn&#x27;t run this: it gives an agent commands the Chief may only add with your OK.</span>');
    expect(h).not.toContain("outside Hersir");
    expect(h).not.toContain("new commands");
    expect(h).toMatch(/<dt>Needs your OK<\/dt><dd>Bash\(awk:\*\)<\/dd>/);
    expect(count(h, ">Approve</button>")).toBe(1);
    expect(count(h, ">Discard</button>")).toBe(1);
  });

  it("says each of several waits for that, with Approve all", () => {
    const h = render([commands("a1"), commands("a2", { tool: "create_agent", preview: preview({ line: "Add the agent Ops Agent (devops)" }) })]);
    expect(h).toContain("Hersir didn&#x27;t run these: each gives an agent commands the Chief may only add with your OK.");
    expect(count(h, ">Approve all</button>")).toBe(1);
  });

  it("names the tool from outside Hersir when another call under the answer waits for that", () => {
    const h = render([commands("a1"), action("a2", { outsideTool: "WebFetch" })]);
    expect(h).toContain("This answer used fetching a web page, a tool from outside Hersir, so Hersir didn&#x27;t run these.");
    expect(h).toContain('title="WebFetch"');
    expect(h).not.toContain("new commands");
  });

  it("uses gizai-core's text for the mark", () => {
    expect(NEW_COMMANDS).toBe("new commands");
  });
});

// ---- in the chat ----

const lead = { actorId: "lead", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
const at = Date.now() - 3_600_000;
const msg = (id: string, role: string, body: string, runId: string | null, minute: number): ChatMessage => ({
  id, threadId: "c1", role, authorId: role === "user" ? "you" : "lead", authorName: role === "user" ? "You" : "Team Lead", bodyMd: body, runId,
  toolName: null, tool: null, createdAt: at + minute * 60_000,
});

describe("in the chat", () => {
  chat.messages = [
    msg("u1", "user", "QUESTION-ONE", null, 0), msg("a1", "agent", "ANSWER-ONE", "r1", 1),
    msg("u2", "user", "QUESTION-TWO", null, 10), msg("a2", "agent", "ANSWER-TWO", "r2", 11),
    msg("n1", "system", "Approved: save the note Lessons/Otus. Saved as version 1.", null, 12),
  ];
  chat.pending = [
    action("p1", { runId: "r1", preview: preview({ line: "CALL-OF-ONE" }) }),
    action("p2", { runId: "r2", preview: preview({ line: "CALL-OF-TWO" }) }),
    action("p3", { runId: "r-gone", preview: preview({ line: "CALL-WITHOUT-ANSWER" }) }),
    action("p4", { threadId: "other", runId: "r1", preview: preview({ line: "CALL-OF-ANOTHER-CHAT" }) }),
  ];
  const html = renderToStaticMarkup(<ChatThread threadId="c1" agent={lead} />);
  const i = (s: string) => { const n = html.indexOf(s); expect(n, s).toBeGreaterThan(-1); return n; };

  it("shows each call under the answer that tried it, before your next message", () => {
    expect(i("ANSWER-ONE")).toBeLessThan(i("CALL-OF-ONE"));
    expect(i("CALL-OF-ONE")).toBeLessThan(i("QUESTION-TWO"));
    expect(i("ANSWER-TWO")).toBeLessThan(i("CALL-OF-TWO"));
  });

  it("shows a call whose answer isn't in the chat at the end, and never another chat's", () => {
    expect(i("Approved: save the note Lessons/Otus")).toBeLessThan(i("CALL-WITHOUT-ANSWER"));
    expect(html).not.toContain("CALL-OF-ANOTHER-CHAT");
    expect(count(html, 'aria-label="Waiting for your OK"')).toBe(3);
  });
});

// T3 Code's approval card: a quiet card like the question's (faint outline, --raised), a shield in gold (it needs you) by
// "Waiting for your OK" and why, each call on a flat row under a hairline, and its buttons on the right: Discard (outline),
// then Approve (filled), as T3 Code's Decline and Accept and as Waiting for you has them.
// node:fs comes in through a computed specifier: the build type-checks tests without Node's types.
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
describe("the look (T3 Code's approval card)", () => {
  const css = (fs.readFileSync(new URL("../../styles/components.css", import.meta.url), "utf8") as string).replace(/\/\*[\s\S]*?\*\//g, "");
  const rule = (sel: string) => {
    const m = new RegExp(`\\n${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{([^}]*)\\}`).exec(css);
    expect(m, sel).not.toBeNull();
    return m![1]!;
  };
  const html = render([action("a1", { preview: preview({ line: "Save the note" }) })]);

  it("heads it with a gold shield, the words and why, not a badge", () => {
    expect(html).toMatch(/<div class="pa-head"><span class="pa-icon" aria-hidden="true"><svg[^>]*lucide-shield-alert[^]*?<\/svg><\/span><div class="pa-what"><span class="pa-title">Waiting for your OK<\/span><span class="pa-why"[ >]/);
    expect(html).not.toContain("badge");
    expect(rule(".pending-actions .pa-icon")).toContain("color: var(--needs);");
  });

  it("is a quiet card like the question's: a faint outline, its corners and --raised, no gold box", () => {
    const box = rule(".pending-actions");
    expect(box).toContain("border: 1px solid color-mix(in srgb, var(--text) 9%, transparent);");
    expect(box).toContain("border-radius: var(--radius-xl);");
    expect(box).toContain("background: var(--raised);");
    expect(box).not.toContain("--needs");
  });

  it("puts each call on a flat row under a hairline, not a box of its own", () => {
    const card = rule(".pending-actions .pa-card");
    expect(card).toContain("border-top: 1px solid var(--line);");
    expect(card).toContain("background: none;");
    expect(card).not.toMatch(/border-radius: var/);
  });

  it("has Discard then Approve, on the right", () => {
    expect(html.indexOf(">Discard</button>")).toBeLessThan(html.indexOf(">Approve</button>"));
    expect(html).toMatch(/<button[^>]*class="btn sm"[^>]*>.*?Discard<\/button><button[^>]*class="btn sm primary"/);
    expect(rule(".pending-actions .pa-actions")).toContain("justify-content: flex-end;");
  });
});
