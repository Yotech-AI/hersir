// GA-436 QA: docs/features/chief.md, section "In a terminal", tells how to stop Claude Code's folder prompt for good: start
// `claude` once in each folder and trust it there. The "Its folders" bullet reads word for word as the card says, the new
// sentence sits between "doesn't trust yet." and "Hersir never answers", and the bullet still renders as one list item of
// that section with `<data dir>/code` and `claude` in code (read with what the app renders Markdown with, react-markdown and
// remark-gfm, as scripts/docs-placeholders.test.mjs does). The bullet says Hersir never marks a folder as trusted: no source
// of Hersir sets Claude Code's hasTrustDialogAccepted.
// GA-439 QA: the bullets on Claude Code's own overview of sessions (agent view), off in the Chief's sessions, read word for
// word as the card says, in chief.md's "In a terminal" and at the end of terminal-app.md's "Several sessions, as tabs", and
// chief.md no longer says Hersir's --settings hold nothing but the hook and the status line.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const DOC = "docs/features/chief.md";
const doc = read(DOC);

// The card's bullet, word for word.
const BULLET = "- **Its folders:** Claude Code gets your copies of the code as one folder, `<data dir>/code`, and each of the Chief's "
  + "own folders beside it, so it asks at most once per session about each folder it doesn't trust yet. To stop that for good, "
  + "start `claude` once in each of those folders and trust it there: Claude Code keeps that answer, for everything below the "
  + "folder. Hersir never answers that prompt for you and never marks a folder as trusted.";
const NEW_SENTENCE = "To stop that for good, start `claude` once in each of those folders and trust it there: Claude Code keeps that "
  + "answer, for everything below the folder.";

/** A Markdown file's `## title` section, up to the next heading of that level or higher. */
function section(md, title, level = 2) {
  const head = `${"#".repeat(level)} ${title}\n`;
  const at = md.indexOf(`\n${head}`);
  if (at < 0) return null;
  const rest = md.slice(at + head.length + 1);
  const next = rest.search(new RegExp(`^#{1,${level}} `, "m"));
  return next < 0 ? rest : rest.slice(0, next);
}

/** The Markdown's syntax tree, and its HTML with quotes as written. */
function parse(src) {
  let tree;
  const html = renderToStaticMarkup(createElement(Markdown, { remarkPlugins: [remarkGfm, () => (t) => { tree = t; }] }, src));
  return { tree, html: html.replace(/&#x27;/g, "'").replace(/&quot;/g, '"') };
}
function nodes(node, type, out = []) {
  if (node.type === type) out.push(node);
  for (const c of node.children ?? []) nodes(c, type, out);
  return out;
}
/** A list item's lead: the text of its first strong, like "Its folders:". */
const lead = (item) => nodes(item, "strong")[0]?.children?.map((c) => c.value ?? "").join("") ?? "";

/** Every .rs, .ts, .tsx and .mjs file under `dir`, but tests. */
function sources(dir, out = []) {
  for (const name of readdirSync(join(ROOT, dir))) {
    const path = `${dir}/${name}`;
    if (statSync(join(ROOT, path)).isDirectory()) {
      if (name !== "tests" && name !== "node_modules") sources(path, out);
    } else if (/\.(rs|tsx?|mjs)$/.test(name) && !/\.test\.(tsx?|mjs)$/.test(name) && !/_test\.rs$/.test(name)) out.push(path);
  }
  return out;
}

const terminal = section(doc, "In a terminal");

describe("the helpers", () => {
  it("section() stops at the next heading of its level, and lead() reads a bullet's bold start", () => {
    expect(section("# A\n\n## B\ntext\n### C\nmore\n## D\nlast\n", "B")).toBe("text\n### C\nmore\n");
    const list = nodes(parse("- **Its key** for tools\n- plain\n").tree, "listItem");
    expect(list.map(lead)).toEqual(["Its key", ""]);
  });
});

describe("chief.md, In a terminal: the Its folders bullet (GA-436)", () => {
  it("the section exists and has exactly one Its folders bullet, in it and nowhere else in the doc", () => {
    expect(terminal).not.toBeNull();
    expect(terminal.split("\n").filter((l) => l.startsWith("- **Its folders:**"))).toHaveLength(1);
    expect(doc.split("\n").filter((l) => l.includes("**Its folders:**"))).toHaveLength(1);
  });

  it("reads word for word as the card says", () => {
    expect(terminal.split("\n").find((l) => l.startsWith("- **Its folders:**"))).toBe(BULLET);
  });

  it("puts the new sentence after 'doesn't trust yet.' and before 'Hersir never answers'", () => {
    expect(BULLET).toContain(`doesn't trust yet. ${NEW_SENTENCE} Hersir never answers that prompt for you`);
    expect(doc.split(NEW_SENTENCE)).toHaveLength(2);
  });

  it("stays one list item of the section's list, between One place at a time and Your Approve (GA-439's after Several at once)", () => {
    const { tree } = parse(terminal);
    const list = tree.children.find((n) => n.type === "list");
    expect(list.children.map(lead)).toEqual(["Its chats:", "Several at once:", "It stays in Hersir:", "One place at a time:",
      "Its folders:", "Your Approve:", "Its key", "On Claude Code, its own prompt instead:", "On Codex", "Usage:", "The status line:"]);
    const item = list.children[4];
    expect(lead(item)).toBe("Its folders:");
    expect(nodes(item, "paragraph")).toHaveLength(1);
    expect(nodes(item, "list")).toHaveLength(0);
  });

  it("shows `<data dir>/code` and `claude` in code, and no tag that would vanish", () => {
    const { tree, html } = parse(BULLET);
    expect(nodes(tree, "inlineCode").map((n) => n.value)).toEqual(["<data dir>/code", "claude"]);
    expect(nodes(tree, "html")).toEqual([]);
    expect(html).toBe("<ul>\n<li><strong>Its folders:</strong> Claude Code gets your copies of the code as one folder, "
      + "<code>&lt;data dir&gt;/code</code>, and each of the Chief's own folders beside it, so it asks at most once per session "
      + "about each folder it doesn't trust yet. To stop that for good, start <code>claude</code> once in each of those folders "
      + "and trust it there: Claude Code keeps that answer, for everything below the folder. Hersir never answers that prompt "
      + "for you and never marks a folder as trusted.</li>\n</ul>");
  });
});

describe("Claude Code's own overview of sessions is off in the Chief's sessions (GA-439)", () => {
  // The card's bullets, word for word.
  const STAYS = "- **It stays in Hersir:** Claude Code's own overview of sessions (agent view: `←` on an empty prompt, or `/bg`) is "
    + "off in the Chief's sessions. A session that moves there leaves Hersir's terminal, and loses Hersir's tools and its chat. For "
    + "several sessions at once, use Hersir's tabs. Claude Code in your own terminals keeps its overview.";
  const OFF_HERE = "- **Claude Code's own overview is off here:** in the Chief's sessions `←` on an empty prompt doesn't open it, and "
    + "there is no `/bg`, because a session that moves there loses Hersir's tools. Hersir's tabs are the overview.";

  it("chief.md says so right after Several at once, word for word", () => {
    const lines = terminal.split("\n");
    expect(lines.filter((l) => l === STAYS)).toHaveLength(1);
    expect(lines[lines.indexOf(STAYS) - 1]).toMatch(/^- \*\*Several at once:\*\*/);
  });

  it("terminal-app.md says so as the last bullet of Several sessions, as tabs, word for word", () => {
    const tabs = section(read("docs/features/terminal-app.md"), "Several sessions, as tabs", 3);
    expect(tabs).not.toBeNull();
    const bullets = tabs.split("\n").filter((l) => /^\s*- /.test(l));
    expect(bullets.at(-1)).toBe(OFF_HERE);
    expect(bullets.filter((l) => l === OFF_HERE)).toHaveLength(1);
  });

  it("chief.md no longer says Hersir's settings have nothing else in them", () => {
    expect(doc).not.toContain("with nothing else in it");
    expect(terminal).toContain("a hook and a status line of its own (in `--settings`, beside your own settings and hooks). Before each tool");
  });
});

describe("Hersir never marks a folder as trusted, as the bullet says", () => {
  const DIRS = ["src", "src-tauri/src", ...readdirSync(join(ROOT, "crates")).map((c) => `crates/${c}/src`)];
  const files = DIRS.flatMap((d) => sources(d));

  it("the scan reads Hersir's sources: the terminal Chief's code among them", () => {
    expect(files).toContain("crates/gizai-agents/src/chief_terminal.rs");
    expect(files).toContain("src-tauri/src/code.rs");
    expect(files.length).toBeGreaterThan(100);
  });

  it("no source sets Claude Code's hasTrustDialogAccepted", () => {
    expect(files.filter((f) => /hasTrustDialogAccepted|has_trust_dialog_accepted/.test(read(f)))).toEqual([]);
  });
});
