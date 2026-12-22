// T3 Code's "Run interrupted · Stopped by user", QA: the note the backend writes when you stop an answer ("Stopped.",
// src-tauri/src/chat.rs) shows as a row with a stop sign that says "Stopped by you"; the one after Hersir quit mid-answer
// keeps its words and gets the same sign. While such a note is the chat's last word and the box is empty, Send says Resume
// (T3 Code's Resume thread). Rendered to HTML on the server.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage } from "../../types";
import type { ChatButtons } from "./Composer";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const layout = vi.hoisted(() => ({ phone: false }));
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));

const { MessageGroup, endsStopped, RESUME } = await import("./ChatMessage");
const { Composer, chiefWords } = await import("./Composer");

const note = (bodyMd: string, id = "m1"): ChatMessage => ({ id, threadId: "c1", role: "system", bodyMd, createdAt: 0 });
const render = (bodyMd: string) => renderToStaticMarkup(<MessageGroup g={{ side: "system", key: "m1", at: 0, items: [note(bodyMd)] }} />);
const QUIT = "Stopped because Hersir quit.";

describe("the row after Stop", () => {
  it("says Stopped by you, with a stop sign, for the note Stop leaves", () => {
    const html = render("Stopped.");
    expect(html.startsWith('<div class="chat-note stopped">')).toBe(true);
    expect(html).toContain("lucide-circle-stop");
    expect(html).not.toContain("lucide-info");
    expect(html).toContain('<span>Stopped <span class="note-by">by you</span></span>');
  });

  it("keeps the words of the note after Hersir quit, with the same sign", () => {
    const html = render(QUIT);
    expect(html.startsWith('<div class="chat-note stopped">')).toBe(true);
    expect(html).toContain("lucide-circle-stop");
    expect(html).toContain(`<span>${QUIT}</span>`);
  });

  it("leaves other notes as they were", () => {
    for (const text of ["Stopped", "Stopped. Then more.", "Hersir moved this chat to Claude Code 2."]) {
      const html = render(text);
      expect(html.startsWith('<div class="chat-note">'), text).toBe(true);
      expect(html, text).toContain("lucide-info");
    }
  });
});

describe("Resume after Stop", () => {
  const you: ChatMessage = { id: "u1", threadId: "c1", role: "user", bodyMd: "Go on", createdAt: 0 };
  it("is there while a stop note is the chat's last word", () => {
    expect(endsStopped([you, note("Stopped.")])).toBe(true);
    expect(endsStopped([you, note(QUIT)])).toBe(true);
    expect(endsStopped([note("Stopped."), you])).toBe(false);
    expect(endsStopped([you, note("Hersir moved this chat to Claude Code 2.")])).toBe(false);
    expect(endsStopped([])).toBe(false);
  });

  it("sends a plain message that asks to go on", () => {
    expect(RESUME).toBe("Continue where you stopped.");
  });

  const pending: ChatButtons = { busy: null, act: () => {} };
  const box = (working: boolean, phone = false) => {
    layout.phone = phone;
    try {
      return renderToStaticMarkup(
        <Composer box={{ current: null }} draftKey={`qa-resume-${working}-${phone}`} words={chiefWords("")} onCheck={async () => []}
          onNote={() => {}} onSend={() => {}} onStop={() => {}} onResume={() => {}} working={working} disabled={false} busy={false}
          pending={pending} editor={{ current: null }} />,
      );
    } finally {
      layout.phone = false;
    }
  };

  it("takes Send's place, with its word on it, while the box is empty", () => {
    expect(box(false)).toContain('<button class="btn primary says composer-send" aria-label="Resume" title="Continue where it stopped">Resume</button>');
  });

  it("on the phone too", () => {
    // HT-149's round Send, lit (ready) while it resumes
    expect(box(false, true)).toMatch(/<button type="button" class="btn phone-send ready" aria-label="Resume" title="Continue where it stopped">/);
  });

  it("isn't there while it answers: Stop is", () => {
    const html = box(true);
    expect(html).not.toContain("Resume");
    expect(html).toContain("stop-btn");
  });
});
