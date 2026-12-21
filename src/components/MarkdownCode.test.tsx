// A code block in rendered Markdown (a chat answer, a question, a card's description): its long lines wrap onto the next
// line instead of scrolling sideways, and Copy at its top right puts its text on the clipboard as written (wrapping is only
// how it shows). Rendered to HTML on the server; Copy's click is called from its props as the page drew them.
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";

const h = vi.hoisted(() => ({ copies: [] as { onClick?: (e: unknown) => void }[] }));
const keep = (props: unknown) => {
  const p = props as { className?: unknown } | null;
  if (p?.className === "code-copy") h.copies.push(p as { onClick?: (e: unknown) => void });
};
vi.mock("react/jsx-dev-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-dev-runtime")>();
  return { ...R, jsxDEV: (type: never, props: unknown, ...rest: never[]) => { keep(props); return (R.jsxDEV as (...a: unknown[]) => unknown)(type, props, ...rest); } };
});
vi.mock("react/jsx-runtime", async (orig) => {
  const R = await orig<typeof import("react/jsx-runtime")>();
  const wrap = (f: (...a: unknown[]) => unknown) => (type: unknown, props: unknown, ...rest: unknown[]) => { keep(props); return f(type, props, ...rest); };
  return { ...R, jsx: wrap(R.jsx as never), jsxs: wrap(R.jsxs as never) };
});

const { MarkdownView } = await import("./MarkdownView");
const LONG = "gh api -X POST repos/Yotech-AI/hersir-cloud/actions/runners/21/labels -f 'labels[]=hersir-cloud'";
const md = `Copy each line:\n\n\`\`\`\n${LONG}\n\`\`\`\n\nThen:\n\n\`\`\`sh\ncd ~/actions-runner\nsudo ./svc.sh start\n\`\`\``;

afterEach(() => { h.copies = []; vi.unstubAllGlobals(); });

describe("a code block", () => {
  it("has its code, then a Copy button", () => {
    const html = renderToStaticMarkup(<MarkdownView md={md} />);
    expect(html.match(/<div class="code-block"><pre><code[^>]*>/g)).toHaveLength(2);
    expect(html).toMatch(/<\/code><\/pre><button type="button" class="code-copy" aria-label="Copy" title="Copy"><svg[^>]*lucide-copy/);
    // inline code stays as it was: no block, no Copy
    expect(renderToStaticMarkup(<MarkdownView md="Run `ls` here." />)).not.toContain("code-copy");
  });

  it("Copy puts the block's text on the clipboard as written: one line stays one line, no newline added at the end", async () => {
    const written: string[] = [];
    vi.stubGlobal("navigator", { clipboard: { writeText: (t: string) => { written.push(t); return Promise.resolve(); } } });
    renderToStaticMarkup(<MarkdownView md={md} />);
    const stop = vi.fn();
    for (const c of h.copies) c.onClick!({ stopPropagation: stop, preventDefault: () => {} });
    await Promise.resolve();
    expect(written).toEqual([LONG, "cd ~/actions-runner\nsudo ./svc.sh start"]);
    // a click on Copy doesn't reach what the text sits in (a card, a row)
    expect(stop).toHaveBeenCalledTimes(2);
  });

  it("has no Copy in Hersir's view in Claude Desktop's chat (it may not reach the clipboard)", () => {
    expect(renderToStaticMarkup(<MarkdownView md={md} openLink={() => {}} />)).not.toContain("code-copy");
  });
});

// The styles are read from disk (vitest hands a .css import back empty); node:fs through a computed specifier.
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const css = (fs.readFileSync(new URL("../styles/components.css", import.meta.url), "utf8") as string).replace(/\/\*[\s\S]*?\*\//g, "");
const rule = (sel: string) => {
  const m = new RegExp(`\\n${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{([^}]*)\\}`).exec(css);
  expect(m, sel).not.toBeNull();
  return m![1]!;
};

describe("its look", () => {
  it("wraps long lines onto the next line, keeping the code's own line breaks and spaces, and never scrolls sideways", () => {
    const pre = rule(".prose pre");
    expect(pre).toContain("white-space: pre-wrap;");
    expect(pre).toContain("overflow-wrap: anywhere;");
    expect(pre).not.toContain("overflow-x");
  });

  it("keeps Copy at the block's top right, with room so the text never runs under it", () => {
    expect(rule(".prose .code-block")).toContain("position: relative;");
    expect(rule(".prose .code-block > pre")).toContain("padding-right: 44px;");
    const copy = rule(".code-copy");
    expect(copy).toContain("position: absolute;");
    expect(copy).toContain("top: 6px;");
    expect(copy).toContain("right: 6px;");
    expect(copy).toContain("color: var(--text-3);");
  });
});
