// GA-436 QA: docs/features/chief.md, section "In a terminal", told how to stop Claude Code's folder prompt for good: start
// `claude` once in each folder and trust it there. HT-4: the Chief in a terminal is gone, and so is that section with its
// "Its folders" bullet: the doc has neither any more. What the bullet promised still holds for the Chief's chat and the
// agents' runs: no source of Hersir sets Claude Code's hasTrustDialogAccepted.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const DOC = "docs/features/chief.md";
const doc = read(DOC);

// The GA-436 sentence, word for word, as the bullet had it.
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

describe("the helper", () => {
  it("section() stops at the next heading of its level", () => {
    expect(section("# A\n\n## B\ntext\n### C\nmore\n## D\nlast\n", "B")).toBe("text\n### C\nmore\n");
    expect(section("# A\n\n## B\ntext\n", "C")).toBeNull();
  });
});

describe("chief.md has no In a terminal section and no Its folders bullet any more (HT-4)", () => {
  it("neither the section, its anchor, the bullet nor its sentence is in the doc", () => {
    expect(section(doc, "The chat")).not.toBeNull();
    expect(section(doc, "In a terminal")).toBeNull();
    expect(doc).not.toContain("#in-a-terminal");
    expect(doc).not.toContain("**Its folders:**");
    expect(doc).not.toContain(NEW_SENTENCE);
  });

  it("no doc links to the section that went", () => {
    const docs = readdirSync(join(ROOT, "docs/features")).filter((f) => f.endsWith(".md")).map((f) => `docs/features/${f}`)
      .concat(["README.md", "docs/agent-tools.md", "docs/settings.md", "docs/install.md"]);
    expect(docs.filter((d) => read(d).includes("chief.md#in-a-terminal") || read(d).includes("(#in-a-terminal)"))).toEqual([]);
  });
});

describe("Hersir never marks a folder as trusted", () => {
  const DIRS = ["src", "src-tauri/src", ...readdirSync(join(ROOT, "crates")).map((c) => `crates/${c}/src`)];
  const files = DIRS.flatMap((d) => sources(d));

  it("the scan reads Hersir's sources: the Chief's chat and its folders among them", () => {
    expect(files).toContain("src-tauri/src/chat.rs");
    expect(files).toContain("src-tauri/src/code.rs");
    expect(files.length).toBeGreaterThan(100);
  });

  it("no source sets Claude Code's hasTrustDialogAccepted", () => {
    expect(files.filter((f) => /hasTrustDialogAccepted|has_trust_dialog_accepted/.test(read(f)))).toEqual([]);
  });
});
