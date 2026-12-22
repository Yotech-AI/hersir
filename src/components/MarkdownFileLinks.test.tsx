// T3 Code's file links, QA: in a chat answer, inline code that names a file Hersir found (FileLinks, which the answer's
// FileLinksIn provides) is a link with a file icon that opens it; a click asks the link to open. Other code stays as it was,
// a code block too, and without links (any other page's Markdown) nothing changes. Rendered to HTML on the server.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { FileLinks, MarkdownView, type FileLink } from "./MarkdownView";

const link: FileLink = { title: "~/Herd/kade/src/api.ts, line 12", open: () => {} };
const render = (md: string, links?: Map<string, FileLink>) => renderToStaticMarkup(
  links ? <FileLinks.Provider value={links}><MarkdownView md={md} /></FileLinks.Provider> : <MarkdownView md={md} />,
);

describe("a file named in an answer", () => {
  it("is a link with a file icon and the code as written, whose title is where it is", () => {
    const html = render("See `src/api.ts:12` now.", new Map([["src/api.ts:12", link]]));
    expect(html).toMatch(/<p>See <button type="button" class="file-link" title="~\/Herd\/kade\/src\/api.ts, line 12"><svg[^>]*lucide-file-code[^>]*>.*?<\/svg><code>src\/api.ts:12<\/code><\/button> now.<\/p>/);
  });

  it("leaves other code, and a code block with the same text, as they were", () => {
    const html = render("`npm test` and\n\n```\nsrc/api.ts:12\n```", new Map([["src/api.ts:12", link]]));
    expect(html).not.toContain("file-link");
    expect(html).toContain("<code>npm test</code>");
    expect(html).toContain("<pre><code>src/api.ts:12\n</code></pre>");
  });

  it("is plain code where no links are given, as on any other page", () => {
    expect(render("See `src/api.ts:12` now.")).toContain("<p>See <code>src/api.ts:12</code> now.</p>");
  });
});
