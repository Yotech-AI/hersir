// HT-71 QA: Stop in the shared text box (Composer.tsx) says whose answer it stops, from the box's words (ComposerWords.stop).
// The Chief chat's reads "Stop the answer", as before HT-71; a Coordinator's "Stop HT Coordinator's answer", as HT-48 had it.
// The same on the phone's layout (GA-398), where Stop sits beside the phone's Send. Rendered to HTML on the server; the
// phone's layout is usePhoneLayout's answer, which `layout.phone` stands for.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatButtons, ComposerWords } from "./Composer";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const layout = vi.hoisted(() => ({ phone: false }));
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => layout.phone, useVisualViewport: () => {} }));

const { Composer, chiefWords, coordinatorWords } = await import("./Composer");

const pending: ChatButtons = { busy: null, act: () => {} };
/** The box while it answers, with Stop: on the desktop, or on the phone. */
function box(words: ComposerWords, phone: boolean, draftKey: string) {
  layout.phone = phone;
  try {
    return renderToStaticMarkup(
      <Composer box={{ current: null }} draftKey={draftKey} words={words} onCheck={async () => []} onNote={() => {}} onSend={() => {}}
        onStop={() => {}} working disabled={false} busy={false} pending={pending} editor={{ current: null }} />,
    );
  } finally {
    layout.phone = false;
  }
}
/** The title of the Stop button in `html`, or null when there is none. */
const stopTitle = (html: string) => html.match(/<button class="btn stop-btn"[^>]*title="([^"]*)"/)?.[1]?.replace(/&#x27;/g, "'") ?? null;

describe("Stop in the shared text box says whose answer it stops (HT-71)", () => {
  it("the Chief chat's: 'Stop the answer', on the desktop and on the phone", () => {
    expect(chiefWords("").stop).toBe("Stop the answer");
    expect(chiefWords(" on Studio").stop).toBe("Stop the answer");
    expect(stopTitle(box(chiefWords(""), false, "qa-stop-chief"))).toBe("Stop the answer");
    const phone = box(chiefWords(""), true, "qa-stop-chief-phone");
    expect(phone).toContain("phone-composer-foot");
    expect(stopTitle(phone)).toBe("Stop the answer");
  });

  it("a Coordinator's: 'Stop <name>'s answer', on the desktop and on the phone", () => {
    expect(coordinatorWords("HT Coordinator").stop).toBe("Stop HT Coordinator's answer");
    expect(stopTitle(box(coordinatorWords("HT Coordinator"), false, "qa-stop-ht"))).toBe("Stop HT Coordinator's answer");
    const phone = box(coordinatorWords("DSO Coordinator"), true, "qa-stop-dso-phone");
    expect(phone).toContain("phone-composer-foot");
    expect(stopTitle(phone)).toBe("Stop DSO Coordinator's answer");
  });

  it("no Stop without onStop: a box with no thread on screen (HT-78) has none", () => {
    layout.phone = false;
    const html = renderToStaticMarkup(
      <Composer box={{ current: null }} draftKey="qa-stop-none" words={coordinatorWords("HT Coordinator")} onCheck={async () => []}
        onNote={() => {}} onSend={() => {}} working disabled={false} busy={false} pending={pending} editor={{ current: null }} />,
    );
    expect(stopTitle(html)).toBeNull();
  });
});
