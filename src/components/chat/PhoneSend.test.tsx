// HT-149 QA: the text box and sending on a phone (design/pwa-2/README.md, the part Composer, C1 to C3). Rendered to HTML on
// the server, with usePhoneLayout's answer as `layout.phone`; what needs a browser (Sending… within a frame of Send and gone
// once PC has it, + opening its sheet, Stop, the steps line opening) is e2e/web/phone-send.spec.ts.
// - The Composer on a phone: one rounded box; under the text + on the left and one round button on the right: Send, dim
//   (off, no `ready`) while empty and `ready` (the accent) with text; while the Chief works and the box is empty a square
//   Stop in its place, not teal; with text while it works, Send again. No row of three under the box, no model picker. Its
//   hint is "Message the Chief", on every computer.
// - Sending: the message on its way in its bubble with one line under it (role status), "Sending…"; without a state, none.
// - The answer: tool steps in a row fold into one line ("<newest step> and N more") with a chevron, closed; blocks stay. The
//   status line has the live dot. The desktop keeps its tool cards and its mark.
// - The empty chat (C1): "Ask the Chief", "It works on PC and answers here." and the three phone questions; the desktop's
//   empty chat and its SUGGESTIONS are as they were.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatButtons } from "./Composer";
import type { ChatMessage, ChatThread as Thread, Member } from "../../types";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const layout = vi.hoisted(() => ({ phone: true }));
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));
// the computer the chat is on: PC
vi.mock("../../lib/hosts", async (orig) => {
  const real = await orig<typeof import("../../lib/hosts")>();
  return { ...real, useWorkspace: () => { const w = real.useWorkspace(); return { ...w, shown: { ...(w.shown ?? {}), id: "pc", name: "PC" } } as typeof w; } };
});
const chat = vi.hoisted(() => ({ now: {} as Record<string, unknown> }));
vi.mock("./useChat", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useChat: () => chat.now }));
vi.mock("../../lib/useDropZone", () => ({ useDropZone: () => false }));

const { Composer, chiefWords, coordinatorWords } = await import("./Composer");
const { MessageGroup, OutgoingMessage, MessageState, stepsWords } = await import("./ChatMessage");
const { ChatThread, SENDING } = await import("./ChatThread");
const { PHONE_SUGGESTIONS, SUGGESTIONS, toolCard } = await import("../../lib/chat");
const { saveDraft, clearDraft } = await import("../../lib/drafts");

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../../${path}`, import.meta.url), "utf8");

const strip = (html: string) => html.replace(/<!-- -->/g, "");
const pending: ChatButtons = { busy: null, act: () => {} };

/** The Chief chat's box on the phone: `text` in it (its saved draft), while it answers or not. */
function phoneBox({ text = "", working = false, key }: { text?: string; working?: boolean; key: string }) {
  clearDraft(key);
  if (text) saveDraft(key, { text, files: [], pasted: [] });
  return strip(renderToStaticMarkup(
    <Composer box={{ current: null }} draftKey={key} words={chiefWords(" on PC")} onCheck={async () => []} onNote={() => {}} onSend={() => {}}
      onStop={() => {}} working={working} disabled={false} busy={false} pending={pending} editor={{ current: null }} />,
  ));
}
/** The foot row's buttons, in order, by their name. */
const footButtons = (html: string) => {
  const foot = html.slice(html.indexOf('class="phone-composer-foot"'));
  return [...foot.matchAll(/<button\b([^>]*)>/g)].map((m) => /aria-label="([^"]*)"/.exec(m[1]!)?.[1] ?? "?");
};
const button = (html: string, name: string) => [...html.matchAll(/<button\b([^>]*)>/g)].map((m) => m[1]!).find((a) => a.includes(`aria-label="${name}"`)) ?? null;

beforeEach(() => { layout.phone = true; });

describe("the Composer on a phone (HT-149, the part Composer)", () => {
  it("is one box with the text, and under it + on the left and Send on the right; no row of three, no model picker", () => {
    const html = phoneBox({ key: "qa-ht149-empty" });
    expect(html).toMatch(/^<div class="composer-box phone-box"/);
    // the foot row is inside the box
    expect(html.indexOf('class="phone-composer-foot"')).toBeGreaterThan(0);
    expect(footButtons(html)).toEqual(["Add photos or files", "Send"]);
    for (const gone of ["Take a photo", "Add photos", "Add files"]) expect(button(html, gone), gone).toBeNull();
    expect(html).not.toMatch(/runs-on|RunsOn|model/i);
  });

  it("Send is off and dim while the box is empty, and ready (the accent) once there is text", () => {
    const empty = button(phoneBox({ key: "qa-ht149-empty" }), "Send")!;
    expect(empty).toMatch(/class="btn phone-send"/);
    expect(empty).toContain('disabled=""');
    const typed = button(phoneBox({ key: "qa-ht149-typed", text: "What needs me?" }), "Send")!;
    expect(typed).toMatch(/class="btn phone-send ready"/);
    expect(typed).not.toContain("disabled");
    // the look: dim is raised-2 with text-3; ready is the accent (blue)
    const css = read("src/web/web.css");
    expect(css).toMatch(/\.phone-disc \{[^}]*background: var\(--raised-2\); color: var\(--text-3\);/);
    expect(css).toMatch(/\.phone-send\.ready \.phone-disc \{ background: var\(--accent\); color: var\(--on-accent\); \}/);
  });

  it("while the Chief works and the box is empty: a square Stop in Send's round button, not teal; with text, Send again", () => {
    const working = phoneBox({ key: "qa-ht149-working", working: true });
    expect(footButtons(working)).toEqual(["Add photos or files", "Stop"]);
    const stop = working.slice(working.indexOf('aria-label="Stop"'));
    expect(stop).toMatch(/^aria-label="Stop" title="Stop the answer"><span class="phone-disc"><span class="phone-square"><\/span><\/span><\/button>/);
    expect(working).not.toMatch(/class="[^"]*phone-send/);
    // not teal: the Stop's disc is text-coloured, and nothing of Stop uses --live
    const css = read("src/web/web.css");
    expect(css).toMatch(/\.stop-btn \.phone-disc \{ background: var\(--text\); color: var\(--page\); \}/);
    expect(css.split("\n").filter((l) => /stop-btn|phone-square/.test(l)).join("\n")).not.toContain("--live");
    // text while it answers: Send (it goes into that answer), ready, no Stop
    const typed = phoneBox({ key: "qa-ht149-working-typed", working: true, text: "And the website too" });
    expect(footButtons(typed)).toEqual(["Add photos or files", "Send"]);
    expect(button(typed, "Send")).toMatch(/class="btn phone-send ready"/);
    expect(button(typed, "Send")).toContain('title="Send: the Chief reads it at its next step"');
  });

  it("the hint is Message the Chief, on every computer and while it answers; a Coordinator's says its name", () => {
    expect(chiefWords("").phone).toBe("Message the Chief");
    expect(chiefWords(" on PC").phone).toBe("Message the Chief");
    expect(coordinatorWords("HT Coordinator").phone).toBe("Message HT Coordinator");
    const src = read("src/components/chat/Composer.tsx");
    expect(src).toContain("placeholder={phone ? words.phone : working ? words.working : words.placeholder}");
  });

  it("on the desktop the box is as it was: no phone box, no + sheet, its Stop with the word Stop", () => {
    layout.phone = false;
    const html = phoneBox({ key: "qa-ht149-desktop", working: true });
    expect(html).not.toContain("phone-box");
    expect(html).not.toContain("phone-composer-foot");
    expect(html).not.toContain("Add photos or files");
    expect(html).toContain("composer-tall");
    expect(html).toMatch(/<button class="btn stop-btn" title="Stop the answer"><svg[^>]*lucide-square[^]*?<\/svg>Stop<\/button>/);
  });
});

describe("sending: the message on its way (HT-149)", () => {
  it("shows in its bubble with Sending… under it, as a status line, and the files by name", () => {
    expect(SENDING).toBe("Sending…");
    const html = strip(renderToStaticMarkup(<OutgoingMessage text="What changed today?" files={["/home/me/Shots/IMG_1.png"]} state={SENDING} />));
    expect(html).toMatch(/^<div class="chat-group user outgoing"><div class="chat-msg user"><div class="bubble">/);
    expect(html).toContain("What changed today?");
    expect(html).toContain('<b>IMG_1.png</b>');
    expect(html).toMatch(/<\/ul><div class="msg-state" role="status">Sending…<\/div><\/div><\/div>$/);
  });

  it("without a state (the computer has it) the line goes; the one slot takes card 6's words too", () => {
    const html = renderToStaticMarkup(<OutgoingMessage text="What needs me?" files={[]} state={null} />);
    expect(html).not.toContain("msg-state");
    expect(html).not.toContain("Sending");
    expect(renderToStaticMarkup(<MessageState text="Waits for PC" />)).toBe('<div class="msg-state" role="status">Waits for PC</div>');
  });
});

// ---- the conversation ----
const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
const thread = (o: Partial<Thread> = {}): Thread => ({ id: "c1", agentId: "lead", title: "The chat", createdAt: 0, updatedAt: 0, costUsdMicros: 0,
  inputTokens: 0, outputTokens: 0, ...o });
const base: ChatMessage = { id: "m", threadId: "c1", role: "tool", authorId: "lead", authorName: "Chief", bodyMd: null, runId: "r", toolName: null, tool: null, createdAt: 1_000_000 };
const step = (id: string, name: string, input: Record<string, unknown>): ChatMessage => ({ ...base, id, toolName: `mcp__hersir__${name}`, tool: { input, result: "ok" } });
const said = (id: string, body: string): ChatMessage => ({ ...base, id, role: "agent", bodyMd: body });
const chatNow = (o: Record<string, unknown> = {}) => ({ messages: [], draft: "", tool: null, working: false, queue: [], pending: [], error: null, setWorking: () => {},
  hasEarlier: false, showEarlier: () => {}, loadingEarlier: false, linkedCards: null, held: null, loaded: true, ...o });
const drawThread = () => strip(renderToStaticMarkup(<ChatThread threadId="c1" thread={thread()} agent={lead} />));

describe("the answer on a phone (HT-149, C3)", () => {
  const steps = [step("s1", "get_overview", {}), step("s2", "get_task", { task: "HT-129" }), step("s3", "get_task", { task: "HT-130" })];
  const group = { side: "agent" as const, key: "g1", at: 1_000_000, author: "Chief", items: [...steps, said("t1", "Two cards wait for you.")] };

  it("the steps in a row fold into one closed line: the newest step and how many came before it", () => {
    expect(stepsWords(steps.slice(0, 1))).toBe(`${toolCard(steps[0]!).verb}${toolCard(steps[0]!).label ? ` ${toolCard(steps[0]!).label}` : ""}`);
    const last = toolCard(steps[2]!);
    expect(stepsWords(steps)).toBe(`${last.verb} ${last.label} and 2 more`);
    const html = strip(renderToStaticMarkup(<MessageGroup g={group} agentRole="lead" />));
    expect(html.match(/class="steps-line"/g)).toHaveLength(1);
    expect(html).toContain('aria-expanded="false"');
    expect(html).toContain(`<span class="steps-words">${stepsWords(steps).replace(/'/g, "&#x27;")}</span>`);
    expect(html).toContain("lucide-chevron-right");
    // closed: no tool card shows; the answer's words do
    expect(html).not.toContain("tool-card");
    expect(html).toContain("Two cards wait for you.");
  });

  it("on the desktop the same answer's steps are T3 Code's one line instead (StepsFold), closed once it is answered", () => {
    layout.phone = false;
    const html = strip(renderToStaticMarkup(<MessageGroup g={group} agentRole="lead" />));
    expect(html).not.toContain("steps-line");
    expect(html).toContain('<div class="steps-fold"><button type="button" class="steps-head" aria-expanded="false">3 steps');
    expect(html).not.toMatch(/class="tool-card[ "]/);
  });

  it("while it works the status line has the live dot and the step with its time; the desktop keeps Hersir's mark", () => {
    chat.now = chatNow({ messages: [{ ...said("u1", "What's running now?"), role: "user", authorId: "you", authorName: "You", runId: null }], working: true });
    const html = drawThread();
    const line = html.slice(html.indexOf('class="chat-working phone-working"'));
    expect(line).toMatch(/^class="chat-working phone-working" role="status"><span class="status-dot" data-status="live" aria-hidden="true"><\/span><span class="chat-working-words">[A-Z][a-z]+[^<]* · \d+ s</);
    expect(html).not.toContain("chat-working-mark");
    layout.phone = false;
    const desk = drawThread();
    expect(desk).toContain("chat-working-mark");
    expect(desk).not.toContain("phone-working");
    expect(desk).not.toContain('data-status="live"');
  });
});

describe("the empty chat (HT-149, C1)", () => {
  it("says Ask the Chief, where it works, and asks the three phone questions", () => {
    chat.now = chatNow();
    const html = drawThread();
    const start = html.slice(html.indexOf('<div class="chat-start phone-start">'));
    expect(start).toMatch(/^<div class="chat-start phone-start"><div class="phone-start-words"><h2>Ask the Chief<\/h2><p>It works on PC and answers here\.<\/p><\/div><div class="suggestions">/);
    const asked = [...start.matchAll(/<button type="button" class="btn suggestion">([^<]*)<\/button>/g)].map((m) => m[1]!.replace(/&#x27;/g, "'"));
    expect(asked).toEqual(["What needs me?", "What's running now?", "What changed today?"]);
    // no avatar on the phone, and none of the desktop's first-day tasks
    expect(start).not.toContain("avatar");
    for (const s of SUGGESTIONS) expect(start).not.toContain(s.label);
  });

  it("the three live beside the desktop's SUGGESTIONS in lib/chat.ts; a tap puts the question itself in the box", () => {
    expect(PHONE_SUGGESTIONS).toEqual([
      { label: "What needs me?", text: "What needs me?" },
      { label: "What's running now?", text: "What's running now?" },
      { label: "What changed today?", text: "What changed today?" },
    ]);
  });

  it("the desktop's empty chat is as it was: its avatar, Ask Chief and its own suggestions", () => {
    layout.phone = false;
    chat.now = chatNow();
    const html = drawThread();
    expect(html).not.toContain("phone-start");
    expect(html).toContain("<h2>Ask Chief</h2>");
    for (const s of SUGGESTIONS) expect(html).toContain(s.label.replace(/'/g, "&#x27;"));
    for (const s of PHONE_SUGGESTIONS) expect(html).not.toContain(s.label.replace(/'/g, "&#x27;"));
  });
});
