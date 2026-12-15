// Tests for the product tour's capture (GA-149, round 3). This repository keeps only the capture, which needs the app:
// scripts/tour-capture.sh writes its stills and scenes.json to --out <folder>, or to .devdata/tour/capture, which git
// ignores; the website's repository makes hersir.dev's pictures from those stills. The screen is
// 1600 × 1040 CSS pixels at scale 2, so every still is 3200 × 2080; the eleven scenes are the website's eight in its
// order, then the Team page and Usage per project (GA-245), then the chat's status bar (HT-33); and
// the capture uses made-up data only, in a fake home, so no real project, client, folder or user name and no real home
// folder can show. The capture itself runs in a headless cage (cage, grim, wlr-randr), so it is run by hand, not here:
// these tests read the script, and run its argument handling on Linux. The last two parts (from tour-renders.test.mjs,
// GA-149, and GA-241) check that the tour's video and GIFs left this repository and its README.
import { spawnSync } from "node:child_process";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readlinkSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const SCRIPT = join(ROOT, "scripts", "tour-capture.sh");
/** The website's feature rows 01 to 08 (design/website/README.md, GA-144), as the card lists them. */
const WEBSITE_ORDER = ["01-board", "02-chat", "03-clis", "04-review", "05-editor", "06-memory", "07-tools", "08-waiting"];

const read = (...parts) => readFileSync(join(ROOT, ...parts), "utf8");
const sh = read("scripts", "tour-capture.sh");
const git = (...args) => spawnSync("git", args, { cwd: ROOT, encoding: "utf8", maxBuffer: 64 * 1000 * 1000 });
const tracked = (...paths) => {
  const r = git("ls-files", "--", ...paths);
  if (r.status !== 0) throw new Error(`git ls-files: ${r.stderr}`);
  return r.stdout.split("\n").filter(Boolean);
};
/** The script's opening comment, from its second line to the usage, as one line of text. */
const header = sh.slice(sh.indexOf("\n") + 1, sh.indexOf("# usage:")).split("\n").map((l) => l.replace(/^# ?/, "")).join(" ");
/** The README's old tour folder, built from its parts so the card's search for its name (GA-241) finds nothing here. */
const TOUR_DIR = ["docs", "tour"].join("/");

/** The script's `scene <n> <name> "<title>" <route> <steps…>` lines, with their steps, joined over line ends. */
function scenes() {
  const body = sh.slice(sh.indexOf("# The website's eight features")).replace(/\\\n\s*/g, " ");
  return [...body.matchAll(/^scene (\d+) (\S+) "([^"]+)" (\S+)((?: +(?:"[^"]*"|'[^']*'))*)/gm)].map((m) => ({
    n: Number(m[1]), name: m[2], folder: `${m[1].padStart(2, "0")}-${m[2]}`, title: m[3], route: m[4],
    steps: [...m[5].matchAll(/"([^"]*)"|'([^']*)'/g)].map((s) => s[1] ?? s[2]),
  }));
}

/** Runs the script's argument handling (everything up to where OUT gets its default) from `cwd`, and prints OUT, the
 *  folder it went to and the arguments left. The rest needs the cage, so it doesn't run. */
function args(cwd, ...argv) {
  const head = sh.slice(0, sh.indexOf("\n", sh.indexOf("OUT=${OUT:-")) + 1);
  const r = spawnSync("bash", ["-c", `${head}printf '%s\\n' "$OUT" "$PWD" "$*"`, SCRIPT, ...argv], { cwd, encoding: "utf8" });
  const [out, pwd, rest] = r.stdout.split("\n");
  return { status: r.status, stdout: r.stdout, out, pwd, rest };
}

describe("the screen: 1600 × 1040 CSS pixels at scale 2, so 3200 × 2080 stills", () => {
  it("PAGE_W, PAGE_H and SCALE say so, and nothing in the script still names the old 1280 × 832 or 2560 × 1664", () => {
    expect(sh).toMatch(/^SCALE=2; PAGE_W=1600; PAGE_H=1040; TITLE=37$/m);
    expect(sh).not.toMatch(/\b(1280|832|2560|1664)\b/);
    expect(header).toMatch(/1600x1040 CSS pixels at scale 2, so 3200x2080 pixels/);
  });

  it("the screen's mode, the crop, the size checks and scenes.json's screen all follow from them", () => {
    // the cage's screen: the page and the window's title bar, at scale 2
    expect(sh).toContain('MODE_SIZE="$((PAGE_W * SCALE))x$(((PAGE_H + TITLE) * SCALE))"');
    expect(sh).toContain("--custom-mode $MODE_SIZE --scale $SCALE");
    // each still: the screen's lowest PAGE_W × PAGE_H at scale 2, without the title bar
    expect(sh).toContain('crop=$((PAGE_W * SCALE)):$((PAGE_H * SCALE)):0:ih-$((PAGE_H * SCALE))');
    // the page's size as the app reports it, and every still's, are checked against the same numbers
    expect(sh).toContain('python3 - "$dir/steps.json" "$((PAGE_W * SCALE))" "$((PAGE_H * SCALE))"');
    expect(sh).toContain('grep -vc "^$((PAGE_W * SCALE)),$((PAGE_H * SCALE))\\$"');
    // scenes.json's screen: the stills' size in pixels and the scale
    expect(sh).toContain('scenes_json() {  # <theme>\n  python3 - "$OUT/$1" "$1" "$T/titles" "$((PAGE_W * SCALE))" "$((PAGE_H * SCALE))" "$SCALE"');
    expect(sh).toMatch(/"screen": \{"width": width, "height": height, "scale": scale\}/);
  });
});

describe("where the stills go: --out <folder>, or .devdata/tour/capture", () => {
  it("the usage names --out, and the stills, steps.json and scenes.json all go under OUT", () => {
    expect(sh).toContain("# usage: scripts/tour-capture.sh [--out <folder>] [dark|light|both] [scene number…]");
    expect(sh).toContain('local dir=$OUT/$theme/$name steps');
    expect(sh).toContain('GIZAI_TOUR_DIR="$dir"');
    expect(sh).toContain('python3 - "$OUT/$1"');
    expect(sh).not.toMatch(/video\//);
  });

  it("a new capture keeps the stills of earlier ones: only the scene it captures again is emptied", () => {
    const prepare = sh.slice(sh.indexOf("prepare() {"), sh.indexOf("\n}\n", sh.indexOf("prepare() {")));
    const wipe = prepare.match(/rm -rf [^&\n]+/g);
    expect(wipe).toEqual(['rm -rf "$BASE" "$LIVE" "$T/run" "$T/logs" "$T/ids.sh" "$T/titles" "$T/runner.sh" ']);
    const removals = [...sh.matchAll(/rm -rf ([^&\n]+)/g)].map((m) => m[1].trim());
    expect(removals.filter((r) => /OUT|dir/.test(r))).toEqual(['"$dir"']);
  });

  it(".devdata/ is ignored by git, so the default folder's stills never get committed", () => {
    for (const f of [".devdata/tour/capture/dark/scenes.json", ".devdata/tour/capture/light/01-board/open-card-before.png"]) {
      expect(git("check-ignore", "-q", f).status).toBe(0);
    }
    expect(git("ls-files", ".devdata").stdout).toBe("");
  });

  describe.runIf(process.platform === "linux")("its arguments (run by bash, as on Linux, where the capture runs)", () => {
    it("without --out the stills go to .devdata/tour/capture in the repository, wherever it is run from", () => {
      const r = args(join(ROOT, "src"), "dark", "3", "4");
      expect(r.status).toBe(0);
      expect(r.out).toBe(join(realpathSync(ROOT), ".devdata", "tour", "capture"));
      expect(r.pwd).toBe(realpathSync(ROOT));
      expect(r.rest).toBe("dark 3 4");
      expect(args(ROOT).out).toBe(join(realpathSync(ROOT), ".devdata", "tour", "capture"));
    });

    it("--out <folder> is read from where it is run, before the script goes to the repository's root", () => {
      const from = realpathSync(mkdtempSync(join(tmpdir(), "tour-out-")));
      try {
        const relative = args(from, "--out", "site/capture", "light", "5");
        expect(relative.status).toBe(0);
        expect(relative.out).toBe(join(from, "site", "capture"));
        expect(relative.pwd).toBe(realpathSync(ROOT));
        expect(relative.rest).toBe("light 5");
        // an absolute folder stays itself, and the folder needn't exist yet: the capture makes it
        const absolute = args(from, "--out", join(from, "elsewhere", "stills"));
        expect(absolute.out).toBe(join(from, "elsewhere", "stills"));
        expect(absolute.rest).toBe("");
        expect(existsSync(join(from, "site"))).toBe(false);
      } finally {
        rmSync(from, { recursive: true, force: true });
      }
    });

    it("--out without a folder prints the usage and stops", () => {
      const r = args(ROOT, "--out");
      expect(r.status).toBe(1);
      expect(r.stdout).toBe("usage: scripts/tour-capture.sh [--out <folder>] [dark|light|both] [scene number…]\n");
    });
  });
});

describe("the scenes: the website's eight in their order, as in round 2, then the Team page and Usage per project (GA-245)", () => {
  const list = scenes();

  it("numbered 1 to 11: the website's eight in its order, then 09-team, 10-usage and 11-status (HT-33), each with at least one named click", () => {
    expect(list.map((s) => s.folder)).toEqual([...WEBSITE_ORDER, "09-team", "10-usage", "11-status"]);
    expect(list.map((s) => s.n)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    for (const s of list) {
      expect(s.steps.some((step) => /^[a-z0-9][a-z0-9-]*(@\d+)?=/.test(step))).toBe(true);
    }
  });

  it("the named clicks are round 2's, with scene 5's open-file and build in place of terminal (GA-250), then GA-245's three and HT-33's status bar", () => {
    const named = list.map((s) => [s.folder, s.steps.filter((st) => /^[a-z-]+(@\d+)?=/.test(st)).map((st) => st.split(/[@=]/)[0])]);
    expect(named).toEqual([
      ["01-board", ["open-card"]],
      ["02-chat", ["approve"]],
      ["03-clis", ["agents-tab", "usage"]],
      ["04-review", ["open-card", "runs"]],
      ["05-editor", ["open-folder", "open-project", "open-file", "build"]],
      ["06-memory", ["open-link", "graph"]],
      // HT-20: the agent form has no Tools section; HT-49 took its Permissions away too, so scene 7 only opens the form,
      // whose basics fit on the screen (HT-33)
      ["07-tools", ["settings"]],
      // HT-13: scene 8 shows Waiting for you in the chat instead of the Inbox
      ["08-waiting", ["waiting", "done-continue"]],
      ["09-team", ["organisation", "workflow"]],
      ["10-usage", ["projects"]],
      // HT-33: the chat's status bar, and a project's chip opened beside the chat
      ["11-status", ["project"]],
    ]);
  });

  it("scenes 1 to 4 and 6 to 8 keep their titles, routes and every step as before GA-245 (scene 2 names the Chief since GA-255; scene 5 changed in GA-250, below; scene 3 clicks the Settings window's items since GA-389; scene 8 shows Waiting for you in the chat since HT-13; scene 7 shows the agent form's basics since HT-33, as HT-49 took its Permissions away; scene 3 clicks Coding CLIs since HT-32)", () => {
    expect(list.slice(0, 8).filter((s) => s.n !== 5).map(({ n, name, title, route, steps }) => ({ n, name, title, route, steps }))).toEqual([
      { n: 1, name: "board", title: "The board, and a quick look at a card's live run", route: "board",
        steps: ["wait:7000", 'open-card@3000=[data-card="NWS-1"]'] },
      { n: 2, name: "chat", title: "The Chief's chat: a request, the cards it made, Approve", route: '"chat/$THREAD"',
        steps: ["wait:1500", "approve@2500=.pending-actions .pa-card .pa-actions .btn.primary"] },
      { n: 3, name: "clis", title: "Bring your own CLI: Claude Code and Codex in Settings → Coding CLIs, then Usage → Subscription",
        route: "settings/appearance", steps: ["wait:1000", "agents-tab=.sw-side .sw-item:text(Coding CLIs)", "usage=.sw-side .sw-group-row:text(Usage)"] },
      { n: 4, name: "review", title: "Tested before you see it: a card in Review with its pull request and QA's result", route: "board",
        steps: ["wait:2000", 'open-card=[data-card="NWS-2"]', "scroll:.tabs button.tab:text(Runs)", "runs=.tabs button.tab:text(Runs)"] },
      { n: 6, name: "memory", title: "Memory: a note with its links, then the graph", route: '"memory/$NOTE"',
        steps: ["wait:1000", "open-link=.mem-note .note-view a.wikilink:text(Deploy steps)", "graph@4000=.seg.mem-views button:text(Graph)"] },
      { n: 7, name: "tools", title: "Your own CLI setup: an agent's form keeps only the basics", route: '"agent/$BACKEND"',
        steps: ["wait:1000", "settings=.entity-head .actions .btn.ghost:text(Settings)"] },
      { n: 8, name: "waiting", title: "Waiting for you in the chat: a question, and Run this for me", route: "chat",
        steps: ["wait:1500", "waiting=.wf-count", "scroll:.waiting-block:has(.wf-commands)",
          "done-continue@2500=.waiting-block:has(.wf-commands) .wf-buttons .btn.sm.primary"] },
    ]);
  });

  it("the Review scene scrolls the card's Runs tab into view (and 150px under it) before it clicks it", () => {
    const review = list.find((s) => s.folder === "04-review");
    expect(review.steps).toEqual(["wait:2000", 'open-card=[data-card="NWS-2"]', "scroll:.tabs button.tab:text(Runs)", "runs=.tabs button.tab:text(Runs)"]);
  });

  it("the Editor and Terminal is one scene (GA-250): ~/Projects/hersir, RunForMe.tsx open, then npx vite build on the Terminal page", () => {
    const editor = list.find((s) => s.folder === "05-editor");
    expect(editor).toMatchObject({ n: 5, name: "editor", route: "board",
      title: "The Editor and Terminal: Hersir's own RunForMe.tsx in the Editor, then npx vite build on the Terminal page" });
    expect(editor.steps).toEqual([
      "wait:1500",
      // HT-24: the sidebar starts closed, so the menu button at the top left opens it first (a bare click, HT-33)
      ".side-tools [data-side-toggle]",
      'open-folder=.side [aria-label="Editor"] button.nav-item:text(Open a folder)',
      'open-project@2000=.ed-picker .opt[title="~/Projects/hersir"]',
      '.ed-row[data-path="src"]',
      '.ed-row[data-path="src/components"]',
      'open-file@2500=.ed-row[data-path="src/components/RunForMe.tsx"]',
      ".btn.term-btn",
      "wait:1500",
      '.term-panel .acts .btn[title$="on its own page"]',
      "wait:2000",
      "term:npx vite build",
      "wait:8000",
      "build=.term-page .term-where .path",
    ]);
    expect(list.some((s) => /terminal/.test(s.name))).toBe(false);
  });

  it("the CLI scene shows Claude Code and Codex: Settings → Coding CLIs (HT-32), then Usage", () => {
    const clis = list.find((s) => s.folder === "03-clis");
    expect(clis.title).toMatch(/Claude Code and Codex/);
    expect(clis.steps.slice(1).map((s) => s.split("=")[0])).toEqual(["agents-tab", "usage"]);
  });

  it("each scene is captured in dark and in light, the theme set by its first step", () => {
    expect(sh).toContain('case "$THEMES" in both) THEMES="dark light" ;; dark|light) ;; *) echo "$USAGE"; exit 1 ;; esac');
    expect(sh).toContain('steps="theme:$theme;$(IFS=\';\'; echo "$*")"');
  });
});

describe("GA-245: stills of the Team page and of Usage per project, for the website's pictures", () => {
  const list = scenes();
  const team = list.find((s) => s.folder === "09-team");
  const usage = list.find((s) => s.folder === "10-usage");
  const teamPage = read("src", "pages", "TeamPage.tsx");
  const usagePage = read("src", "pages", "UsagePage.tsx");
  const selftest = read("src", "selftest.ts");
  /** runSteps' named step, as src/selftest.ts has it: only such a step gives stills. */
  const STEP_NAME = new RegExp(selftest.match(/^const STEP_NAME = \/(.+)\/;$/m)[1]);

  it("the header says the stills are for the website's pictures of each feature, eleven scenes, and names no video or GIF", () => {
    expect(header).toMatch(/^The stills for the website's pictures of each feature \(GA-148, GA-149, GA-245, HT-33\): eleven scenes of Hersir's main features/);
    expect(header).toMatch(/one per feature in the homepage's slider and above each docs feature page/);
    expect(header).not.toMatch(/video|\bGIFs?\b|Remotion|product tour/i);
  });

  it("scene 9 opens the Team page, clicks the Organisation heading from its top, then scrolls Workflow up and clicks its heading", () => {
    expect(team.title).toBe("The Team page: the organisation chart and the workflow");
    expect(team.route).toBe("team");
    expect(team.steps).toEqual(["wait:1500", "organisation=.section-head h3:text(Organisation)", ".page > section:has(> .wf)",
      "workflow=.section-head h3:text(Workflow)"]);
    // only the two headings give stills; the section's click between them only scrolls Workflow to the top
    expect(team.steps.filter((s) => STEP_NAME.test(s)).map((s) => s.match(STEP_NAME)[1])).toEqual(["organisation", "workflow"]);
    expect(team.steps[2]).not.toMatch(/^(#\/|wait:|term:|scroll:|theme:)/);
    expect(selftest).toContain('else { const el = document.querySelector(step) as HTMLElement | null; el?.scrollIntoView({ block: "start" }); el?.click(); }');
  });

  it("scene 9's selectors are the Team page's: Organisation's chart first, then Workflow's columns (.wf)", () => {
    const org = teamPage.indexOf('<div className="section-head"><h3>Organisation</h3>');
    const wf = teamPage.indexOf('<div className="section-head"><h3>Workflow</h3>');
    expect(org).toBeGreaterThan(-1);
    expect(wf).toBeGreaterThan(org);
    expect(teamPage.indexOf("<OrgChart ", org)).toBeLessThan(wf);
    expect(teamPage.indexOf("<ColumnEditor ", wf)).toBeGreaterThan(wf);
    expect(read("src", "components", "ColumnEditor.tsx")).toContain('<div className="wf" role="list" aria-label="Columns">');
  });
  // HT-13: scene 8's selectors are the ones Waiting for you draws (components/chat/WaitingForYou.tsx): the pill above the
  // text box, a block with commands (Run this for me) and its Done, continue in the block's buttons; no Inbox left in it
  it("scene 8's selectors are Waiting for you's, and it names no Inbox (HT-13)", () => {
    const waiting = read("src", "components", "chat", "WaitingForYou.tsx");
    for (const name of ['className="wf-count"', 'className="wf-commands"', 'className="wf-buttons"', "waiting-block", 'className="btn sm primary"']) {
      expect(waiting, name).toContain(name);
    }
    expect(waiting).toMatch(/className="btn sm primary"[^>]*name="continue"[\s\S]*?Done, continue<\/BusyButton>/);
    const eight = sh.slice(sh.indexOf("scene 8 waiting"), sh.indexOf("scene 9 team"));
    expect(eight).not.toMatch(/Inbox|inbox|run-for-me-card|nav-item/);
  });

  // HT-33 QA: the tour describes the trimmed Hersir. It has no Inbox scene, the sidebar that starts closed (HT-24) is
  // opened before a scene clicks one of its rows, scene 7 shows the agent form's basics (HT-49) and scene 11 the chat's
  // status bar (HT-25, HT-66).
  it("no scene, step or comment names the Inbox, New task or New chat (HT-33)", () => {
    expect(sh).not.toMatch(/inbox|new task|new chat/i);
    expect(list.map((s) => s.name)).not.toContain("inbox");
  });

  it("every step that clicks a sidebar row comes after the closed sidebar's menu button, which only the Editor scene needs (HT-24, HT-33)", () => {
    const toggle = ".side-tools [data-side-toggle]";
    for (const s of list) {
      const row = s.steps.findIndex((st) => /(^|=)\.side(?![\w-])/.test(st));
      if (row === -1) continue;
      expect(s.steps.indexOf(toggle), s.folder).toBeGreaterThan(-1);
      expect(s.steps.indexOf(toggle), s.folder).toBeLessThan(row);
    }
    expect(list.filter((s) => s.steps.includes(toggle)).map((s) => s.folder)).toEqual(["05-editor"]);
    // a bare click without stills: only a named step (name=selector) gives stills
    expect(toggle).not.toMatch(STEP_NAME);
    // the selector is the closed sidebar's menu button; the open sidebar (.side) isn't on the page until it is clicked,
    // so the Editor's Open a folder, a named step, fails with "nothing to click" when the sidebar stayed closed
    const tools = read("src", "components", "SidebarToolbar.tsx");
    expect(tools).toContain('<div ref={ref} className="side-tools" role="group" aria-label="Sidebar actions">');
    expect(tools).toMatch(/<button type="button" className="tool" data-side-toggle aria-label=\{tip\.label\} aria-expanded="false"[\s\S]*?onClick=\{onShow\}>/);
    expect(read("src", "App.tsx")).toMatch(/\? <SidebarToolbar [^\n]*\n\s*: <Sidebar /);
    expect(selftest).toMatch(/if \(!el\) \{ errors\.push\(`\$\{name\}: nothing to click at \$\{selector\}`\); continue; \}/);
    expect(selftest).toMatch(/return r\.width > 0 && r\.height > 0 &&/);
  });

  it("scene 7 opens the agent form, whose sections are Agent, Work and Instructions, with no Permissions (HT-49, HT-33)", () => {
    const seven = list.find((s) => s.folder === "07-tools");
    expect(seven.steps).toEqual(["wait:1000", "settings=.entity-head .actions .btn.ghost:text(Settings)"]);
    const form = read("src", "components", "AgentForm.tsx");
    expect([...form.matchAll(/<FormSection title="([^"]+)"/g)].map((m) => m[1])).toEqual(["Agent", "Work", "Instructions"]);
    expect(form).not.toMatch(/title="Permissions"|>Permissions</);
    const comment = sh.slice(sh.indexOf("scene 6 memory"), sh.indexOf("scene 7 tools")).split("\n").filter((l) => l.startsWith("#"))
      .map((l) => l.replace(/^# ?/, "")).join(" ");
    expect(comment).toMatch(/its form keeps only the basics \(HT-49\)/);
    expect(comment).toMatch(/The folder keeps its name, 07-tools, which the website's repository reads\./);
  });

  it("scene 11 opens the chat and clicks a project's chip on the status bar, which the chat makes a button (HT-25, HT-66, HT-33)", () => {
    const status = list.find((s) => s.folder === "11-status");
    expect(status).toEqual({ n: 11, name: "status", folder: "11-status", route: "chat",
      title: "The status bar: what runs in each project, and a project opened beside the chat",
      steps: ["wait:2000", "project@2500=.status-bar button.sb-chip[data-project]"] });
    const bar = read("src", "components", "chat", "StatusBar.tsx");
    expect(bar).toContain('const Tag = onOpen ? "button" : "span";');
    expect(bar).toContain("<Tag type={onOpen ? \"button\" : undefined} className={`sb-chip ${s.state}`} title={chipTitle(s, now)} data-project={s.project.id}");
    expect(bar).toContain('<div className="status-bar" aria-label="Projects">');
    // the chat gives the status bar its onOpen, so the chips are buttons there, and a click opens the Projects tab
    expect(read("src", "pages", "ChatPage.tsx")).toMatch(/<StatusBar compact=\{sideOpen\} onOpen=\{lead && !web \? openProjectsTab : undefined\}/);
  });


  it("a comment says which of scene 9's clicks change nothing", () => {
    const before = sh.slice(sh.indexOf("scene 8 waiting"), sh.indexOf("scene 9 team")).split("\n").filter((l) => l.startsWith("#")).join(" ");
    expect(before).toMatch(/Organisation heading, which changes nothing/);
    expect(before).toMatch(/a click on the section itself, which does nothing/);
    expect(before).toMatch(/its heading, which changes nothing either/);
  });

  it("scene 10 opens Usage, on Subscription, and clicks the Projects tab: the table Usage per project", () => {
    expect(usage.title).toBe("Usage per project");
    expect(usage.route).toBe("usage");
    // GA-389: Usage's tabs are the Settings window's items under Usage
    expect(usage.steps).toEqual(["wait:1000", "projects=.sw-side .sw-item:text(Projects)"]);
    // Usage opens on Subscription, so the click changes the tab; its Projects item is the window's only one with that word,
    // and Usage's group comes first
    const items = read("src", "lib", "settingsWindow.ts");
    expect(items).toMatch(/export const USAGE_ITEMS: readonly TabDef<UsageTab>\[\] = \[\n\s+\["subscription", Gauge, "Subscription"\],.*\["projects", FolderKanban, "Projects"\],\n\];/);
    expect(items.match(/"Projects"/g)).toHaveLength(1);
    expect(items.indexOf('{ page: "usage"')).toBeLessThan(items.indexOf('{ page: "settings"'));
    expect(usagePage).toContain("const tab = usageTab(asked);");
    expect(usagePage).toContain('return <UsageTable rows={rows} total={u.total} nameHeader="Project" label="Usage per project" />;');
    // the step's selector, .sw-side .sw-item: the window's sidebar and its items' links
    const win = read("src", "components", "SettingsWindow.tsx");
    expect(win).toContain('<nav className="sw-side" aria-label="Settings">');
    expect(win).toContain('className={`nav-item sw-item${on ? " on" : ""}`}');
    expect(win).toContain('className={`nav-item sw-group-row${here ? " on" : open ? " open" : ""}`}');
  });

  describe("prep_tour gives every project tokens and a cost, and nothing scenes 1 to 8 show", () => {
    const prep = read("crates/gizai-core/examples/prep_tour.rs");
    /** `let <var> = add(&<project>, "<title>", "<column>", …)`: the cards a run can point to. */
    const cards = Object.fromEntries([...prep.matchAll(/let (\w+) = add\(&(\w+), "([^"]+)", "([^"]+)"/g)].map((m) => [m[1], { project: m[2], title: m[3], column: m[4] }]));
    const runs = [...prep.matchAll(/finished\(&(\w+), "(\w+)", &(\w+), "([a-z-]+)", "(\w+)",\s*"[^"]+", ([\d_]+), ([\d_]+), ([\d_]+)\);/g)]
      .map((m) => ({ agent: m[1], role: m[2], card: m[3], outcome: m[5], numbers: m.slice(6).map((n) => Number(n.replace(/_/g, ""))) }));
    const closure = prep.slice(prep.indexOf("let finished = |"), prep.indexOf("};", prep.indexOf("let finished = |")));

    it("four finished runs, two on Lumen Health's cards and two on Orbit CRM's, each with a cost and input and output tokens", () => {
      expect(runs).toHaveLength(4);
      const projects = runs.map((r) => cards[r.card]?.project);
      expect(projects.filter((p) => p === "health")).toHaveLength(2);
      expect(projects.filter((p) => p === "crm")).toHaveLength(2);
      for (const r of runs) for (const n of r.numbers) expect(n).toBeGreaterThan(0);
      expect(prep).toMatch(/let health = project\("Lumen Health", "LUM"/);
      expect(prep).toMatch(/let crm = project\("Orbit CRM", "ORB"/);
    });

    it("they are the Design and QA Agents' runs, never the Backend Agent's (scene 7 shows its page), in their own roles", () => {
      expect(new Set(runs.map((r) => r.agent))).toEqual(new Set(["design", "qa"]));
      for (const r of runs) expect(r.role).toBe(r.agent);
      expect(prep).toMatch(/let design = agent\("Design Agent", "design"/);
      expect(prep).toMatch(/let qa = agent\("QA Agent", "qa"/);
    });

    it("on cards in Done, Deploy or Review, which no agent at work takes, and they move no card", () => {
      for (const r of runs) expect(["Done", "Deploy", "Review"]).toContain(cards[r.card].column);
      expect(closure).toContain('runs::finish(&db, &r, "succeeded"');
      expect(closure).not.toMatch(/move_to|tasks::|comments::|inbox/);
    });
  });
});

describe("GA-250: the Editor shows Hersir's own RunForMe.tsx, and the Terminal builds Hersir's front end", () => {
  const editor = scenes().find((s) => s.folder === "05-editor");
  const selftest = read("src", "selftest.ts");
  const STEP_NAME = new RegExp(selftest.match(/^const STEP_NAME = \/(.+)\/;$/m)[1]);
  const prepare = sh.slice(sh.indexOf("prepare() {"), sh.indexOf("\n}\n", sh.indexOf("prepare() {")));
  /** prepare()'s lines that make ~/Projects/hersir, from `local fe=` to their `|| return 1`. */
  const hersir = prepare.slice(prepare.indexOf("  local fe=$FAKE_HOME/Projects/hersir"),
    prepare.indexOf("|| return 1", prepare.indexOf("local fe=")) + "|| return 1".length);
  /** The files of Hersir's front end that the copy takes, as prepare() names them for git archive. */
  const FRONT_END = ["index.html", "package.json", "tsconfig.json", "vite.config.ts", "src", ".gitignore"];

  it("only open-file and build give stills: the tree's two folders, the Terminal button and Own page are bare clicks", () => {
    expect(editor.steps.filter((s) => STEP_NAME.test(s)).map((s) => s.match(STEP_NAME)[1])).toEqual(["open-folder", "open-project", "open-file", "build"]);
    const at = (step) => editor.steps.indexOf(step);
    // the tree opens src, then src/components, before the click on the file
    expect(at('.ed-row[data-path="src"]')).toBeLessThan(at('.ed-row[data-path="src/components"]'));
    expect(at('.ed-row[data-path="src/components"]')).toBeLessThan(at('open-file@2500=.ed-row[data-path="src/components/RunForMe.tsx"]'));
    // the terminal opens after open-file's still, so nothing is over the code; the build is typed on the Terminal page
    expect(at('open-file@2500=.ed-row[data-path="src/components/RunForMe.tsx"]')).toBeLessThan(at(".btn.term-btn"));
    expect(at(".btn.term-btn")).toBeLessThan(at('.term-panel .acts .btn[title$="on its own page"]'));
    expect(at('.term-panel .acts .btn[title$="on its own page"]')).toBeLessThan(at("term:npx vite build"));
    // build is the last step, after a wait for the build to end
    expect(editor.steps.at(-1)).toBe("build=.term-page .term-where .path");
    expect(editor.steps.at(-2)).toMatch(/^wait:\d+$/);
    // npx vite build, never npm run build (its first line shows the package's old name, and tsc -b waits without output)
    expect(editor.steps.filter((s) => s.startsWith("term:"))).toEqual(["term:npx vite build"]);
    expect(sh).not.toMatch(/term:npm /);
  });

  it("its selectors are the app's: the tree's rows, the Terminal button, the panel's Own page and the Terminal page's folder", () => {
    expect(read("src", "components", "editor", "FileTree.tsx")).toMatch(/<div className=\{`ed-row\$\{[^}]*\}`\} role="treeitem" data-path=\{entry\.path\}/);
    const panel = read("src", "components", "editor", "TerminalPanel.tsx");
    expect(panel).toContain('<button className="btn ghost sm term-btn"');
    expect(panel).toContain('className="term-panel"');
    // GA-293: the panel's island header; Own page is an icon button in its .acts, after New terminal, with the same title
    expect(panel).toMatch(/<span className="acts">\s*<button className=\{`btn ghost sm icon-only[^`]*`\} aria-label=\{`New terminal in \$\{name\}`\}[\s\S]*?<\/button>\s*<button className="btn ghost sm icon-only" aria-label="Own page" title=\{`Open \$\{s\?\.name \?\? name\} on its own page`\}/);
    const page = read("src", "pages", "TerminalPage.tsx");
    expect(page).toContain('<div className="term-page">');
    expect(page).toMatch(/<div className="term-where">\s*<span className="path" title=\{s\.folderPath\}>\{s\.folderPath\}<\/span>/);
    // term:<command> types it and Enter in the newest terminal
    expect(selftest).toContain('if (step.startsWith("term:")) {');
  });

  it("RunForMe.tsx is tracked, fits on one screen of the Editor, and names no real user, folder or the old name", () => {
    expect(tracked("src/components/RunForMe.tsx")).toEqual(["src/components/RunForMe.tsx"]);
    const file = read("src", "components", "RunForMe.tsx");
    // the still shows 45 lines under the tab at 1600 × 1040; the whole file is on screen
    expect(file.split("\n").length).toBeLessThanOrEqual(45);
    expect(file).toMatch(/export function RunForMe\(/);
    expect(file).toContain("useState");
    expect(file).not.toMatch(/gizai|jefsev|jeffrey|sevinga|yotech|kade|groene fiets|\bHerd\b|\/home\/|\/Users\/|~\//i);
  });

  it("the copy takes index.html, package.json, tsconfig.json, vite.config.ts, src and .gitignore, as git has them at HEAD", () => {
    expect(hersir).toContain(`git archive HEAD ${FRONT_END.join(" ")} | tar -x -C "$fe"`);
    // git archive stops on a path git doesn't have: every one is tracked
    for (const path of FRONT_END) expect(tracked(path).length).toBeGreaterThan(0);
    // its build writes to the copy's own dist/, which its .gitignore leaves out, as it does its node_modules
    expect(read("vite.config.ts")).toMatch(/outDir: "dist"/);
    expect(read(".gitignore").split("\n")).toEqual(expect.arrayContaining(["node_modules/", "dist/"]));
    expect(JSON.parse(read("package.json")).license).toBe("Apache-2.0");
  });

  it("npm stays offline in the fake home: no update notice under the build", () => {
    expect(prepare).toContain(`printf '%s\\n' 'offline=true' 'update-notifier=false' > "$FAKE_HOME/.npmrc"`);
  });

  it("the headers of tour-capture.sh and prep_tour.rs say ~/Projects/hersir is Hersir's own front end, the only real code", () => {
    expect(header).toMatch(/~\/Projects\/hersir is a copy of Hersir's own front end \(public, Apache-2\.0\)/);
    expect(header).toMatch(/the only real code in the fake home/);
    const prep = read("crates/gizai-core/examples/prep_tour.rs").split("\n").filter((l) => l.startsWith("//!")).map((l) => l.replace(/^\/\/! ?/, "")).join(" ");
    expect(prep).toMatch(/<home>\/Projects\/hersir, which scripts\/tour-capture\.sh adds after this \(GA-250\): a copy of Hersir's own front end \(public, Apache-2\.0\), the only real code in the fake home/);
    expect(prep).toMatch(/It is a folder only, not a project/);
  });

  // prepare()'s own lines, run by bash in a throwaway repository with a home whose git config has someone else's identity
  describe.runIf(process.platform === "linux")("~/Projects/hersir as prepare() makes it", () => {
    const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith("GIT_")));
    const MACHINE = { GIT_AUTHOR_NAME: "Machine Owner", GIT_AUTHOR_EMAIL: "owner@machine.example",
      GIT_COMMITTER_NAME: "Machine Owner", GIT_COMMITTER_EMAIL: "owner@machine.example" };
    const run = (cmd, args, cwd, env = {}) => {
      const r = spawnSync(cmd, args, { cwd, encoding: "utf8", env: { ...clean, ...env } });
      if (r.status !== 0) throw new Error(`${cmd} ${args.join(" ")}: ${r.stderr}`);
      return r.stdout;
    };
    const write = (root, path, text) => {
      mkdirSync(dirname(join(root, path)), { recursive: true });
      writeFileSync(join(root, path), text);
    };

    it("one commit on main by the tour's made-up owner, no remote, HEAD's files only, and node_modules linked", () => {
      const tmp = realpathSync(mkdtempSync(join(tmpdir(), "tour-hersir-")));
      try {
        // the checkout: Hersir's front end committed, then a change not committed and a file git doesn't know
        const gz = join(tmp, "checkout");
        const committed = "export function RunForMe() { return null; }\n";
        for (const [path, text] of [["index.html", "<div id=root></div>\n"], ["package.json", '{"name":"x"}\n'], ["tsconfig.json", "{}\n"],
          ["vite.config.ts", "export default {};\n"], ["src/main.tsx", "import './components/RunForMe';\n"],
          ["src/components/RunForMe.tsx", committed], [".gitignore", "node_modules/\ndist/\n"], ["README.md", "not part of the copy\n"],
          ["node_modules/.bin/vite", "#!/bin/sh\n"], ["node_modules/vite/package.json", '{"name":"vite"}\n']]) write(gz, path, text);
        run("git", ["init", "-q", "-b", "trunk"], gz, { GIT_CONFIG_GLOBAL: "/dev/null" });
        run("git", ["add", "-A"], gz, { GIT_CONFIG_GLOBAL: "/dev/null" });
        run("git", ["commit", "-q", "-m", "the checkout"], gz, { GIT_CONFIG_GLOBAL: "/dev/null", ...MACHINE });
        write(gz, "src/components/RunForMe.tsx", committed + "// not committed\n");
        write(gz, "src/untracked.ts", "export {};\n");
        // the machine's own git: an identity, another first branch, and signing that fails, all of which the copy ignores
        const home = join(tmp, "machine-home");
        write(home, ".gitconfig", "[user]\n\tname = Machine Owner\n\temail = owner@machine.example\n[init]\n\tdefaultBranch = trunk\n" +
          "[commit]\n\tgpgsign = true\n[gpg]\n\tprogram = false\n");
        const fake = join(tmp, "fake-home");
        mkdirSync(join(fake, "Projects"), { recursive: true });
        const r = spawnSync("bash", ["-c", `set -uo pipefail\nmake() {\n${hersir}\n}\nmake`], { cwd: gz, encoding: "utf8",
          env: { ...clean, ...MACHINE, HOME: home, GZ: gz, FAKE_HOME: fake } });
        expect(r.stderr).toBe("");
        expect(r.status).toBe(0);

        const fe = join(fake, "Projects", "hersir");
        expect(run("git", ["rev-list", "--count", "--all"], fe).trim()).toBe("1");
        expect(run("git", ["branch", "--format=%(refname:short)"], fe).trim()).toBe("main");
        expect(run("git", ["remote"], fe)).toBe("");
        expect(run("git", ["log", "-1", "--format=%an <%ae>|%cn <%ce>|%G?"], fe).trim()).toBe("Alex Morgan <alex@studio.example>|Alex Morgan <alex@studio.example>|N");
        // HEAD's front-end files: no README, no file git doesn't know, and RunForMe.tsx as committed
        expect(run("git", ["ls-files"], fe).split("\n").filter(Boolean).sort()).toEqual(
          [".gitignore", "index.html", "package.json", "src/components/RunForMe.tsx", "src/main.tsx", "tsconfig.json", "vite.config.ts"]);
        expect(readFileSync(join(fe, "src", "components", "RunForMe.tsx"), "utf8")).toBe(committed);
        expect(existsSync(join(fe, "src", "untracked.ts"))).toBe(false);
        // node_modules: a folder of its own, with links to the checkout's packages and .bin
        expect(lstatSync(join(fe, "node_modules")).isDirectory()).toBe(true);
        expect(readlinkSync(join(fe, "node_modules", "vite"))).toBe(join(gz, "node_modules", "vite"));
        expect(readlinkSync(join(fe, "node_modules", ".bin"))).toBe(join(gz, "node_modules", ".bin"));
        // nothing for git to commit afterwards: node_modules is ignored
        expect(run("git", ["status", "--porcelain"], fe)).toBe("");
        // the checkout stays as it was
        expect(run("git", ["status", "--porcelain"], gz)).toBe(" M src/components/RunForMe.tsx\n?? src/untracked.ts\n");
      } finally {
        rmSync(tmp, { recursive: true, force: true });
      }
    });
  });
});

describe("the capture uses made-up data only", () => {
  // the names that must never show: the real user, the real home and projects folder, the round 1 tour's second account
  const REAL = /jefsev|jeffrey|sevinga|yotech|\/home\/|\/Users\/|~\/Herd|\bHerd\b|Claude Code 2/i;
  const sources = [
    "scripts/tour-capture.sh",
    "scripts/tour/fake-claude.sh",
    "scripts/tour/fake-codex.sh",
    "crates/gizai-core/examples/prep_tour.rs",
  ];

  it.each(sources)("%s names no real user, home folder or projects folder", (file) => {
    expect(read(file)).not.toMatch(REAL);
  });

  it("prep_tour makes three made-up projects for three made-up clients, and an owner who isn't a real person here", () => {
    const prep = read("crates/gizai-core/examples/prep_tour.rs");
    const projects = [...prep.matchAll(/project\("([^"]+)", "([A-Z]+)"/g)].map((m) => [m[1], m[2]]);
    expect(projects).toEqual([["Northwind Shop", "NWS"], ["Lumen Health", "LUM"], ["Orbit CRM", "ORB"]]);
    expect(prep).toMatch(/client\("Northwind Traders"/);
    expect(prep).toMatch(/client\("Lumen Health"/);
    expect(prep).toMatch(/client\("Orbit Labs"/);
    expect(prep).toMatch(/ensure_seed\(&db, "Alex Morgan"\)/);
    // no demo data from elsewhere: the old README GIF's data maker is gone
    expect(existsSync(join(ROOT, "crates/gizai-core/examples/prep_readme.rs"))).toBe(false);
  });

  // GA-255: the website's stills show the lead agent as the Chief.
  it("prep_tour names the lead agent Chief, with Chat on, and no agent Team Lead", () => {
    const prep = read("crates/gizai-core/examples/prep_tour.rs");
    expect(prep).toContain('let lead = agent("Chief", "lead", "", true);');
    expect(prep).not.toContain("Team Lead");
  });

  it("Gizai runs in the cage with a fake home, its data, cache and config in it, and only the fakes' bin on its PATH", () => {
    expect(sh).toMatch(/FAKE_HOME=\$LIVE\/home; DATA=\$FAKE_HOME\/\.local\/share\/gizai/);
    expect(sh).toMatch(/PATH_IN_CAGE=\$FAKE_HOME\/\.local\/bin:\/usr\/local\/bin:\/usr\/bin:\/bin\n/);
    const run = sh.slice(sh.indexOf("env -i "), sh.indexOf("timeout -k"));
    for (const v of ['HOME="$FAKE_HOME"', 'PATH="$PATH_IN_CAGE"', 'GIZAI_DATA_DIR="$DATA"', 'XDG_DATA_HOME="$FAKE_HOME/.local/share"',
      'XDG_CACHE_HOME="$FAKE_HOME/.cache"', 'XDG_CONFIG_HOME="$FAKE_HOME/.config"', "WLR_BACKENDS=headless"]) {
      expect(run).toContain(v);
    }
    // the fake data lives in .devdata/tour, apart from the stills' folder
    expect(sh).toMatch(/^T=\$GZ\/\.devdata\/tour; BASE=\$T\/base; LIVE=\$T\/live$/m);
    // the fakes are Claude Code and Codex, at ~/.local/bin/claude and ~/.local/bin/codex in the fake home
    expect(sh).toContain('cp scripts/tour/fake-claude.sh "$FAKE_HOME/.local/bin/claude"');
    expect(sh).toContain('cp scripts/tour/fake-codex.sh "$FAKE_HOME/.local/bin/codex"');
    const prep = read("crates/gizai-core/examples/prep_tour.rs");
    expect(prep).toContain("~/.local/bin/claude");
    expect(prep).toContain("~/.local/bin/codex");
  });
});

describe("the tour's video and GIFs left this repository (GA-149, GA-241)", () => {
  it("the README's old tour folder is gone, on disk and in git, and git has no GIF of the tour anywhere", () => {
    expect(existsSync(join(ROOT, "docs", "tour"))).toBe(false);
    expect(tracked(TOUR_DIR)).toEqual([]);
    expect(tracked().filter((p) => /(^|\/)tour-[a-z]+\.gif$/i.test(p))).toEqual([]);
  });

  it("nothing in git outside docs/research and docs/superpowers names that folder or its two GIFs", () => {
    const r = git("grep", "-nE", `${TOUR_DIR}|tour-(dark|light)\\.gif`, "--", ".", ":(exclude)docs/research", ":(exclude)docs/superpowers");
    expect(r.stdout).toBe("");
    // 1 is git grep's "nothing found", not an error
    expect(r.status).toBe(1);
  });

  it("git has no video/ folder, and no MP4, WebM or poster of the tour anywhere", () => {
    expect(tracked("video")).toEqual([]);
    expect(tracked().filter((p) => /\.(mp4|webm|mov)$/i.test(p) || /(^|\/)tour-[a-z]+-poster\.png$/.test(p))).toEqual([]);
  });

  it("nothing in git points to the video project, its stills or the renders that left", () => {
    const r = git("grep", "-nE", "(^|[^a-z/])video/(capture|src|out|render\\.mjs|package\\.json|README)|tour-(dark|light)(\\.mp4|\\.webm|-poster\\.png)",
      "--", ".", ":(exclude)scripts/tour-*.test.mjs");
    expect(r.stdout).toBe("");
  });

  it("package.json has no workspaces and no Remotion, and the lock file has nothing from video/", () => {
    const pkg = JSON.parse(read("package.json"));
    expect(pkg.workspaces).toBeUndefined();
    const deps = Object.keys({ ...pkg.dependencies, ...pkg.devDependencies });
    expect(deps.filter((d) => /remotion/.test(d))).toEqual([]);
    expect(JSON.stringify(pkg.scripts)).not.toMatch(/video/);
    const lock = JSON.parse(read("package-lock.json"));
    expect(Object.keys(lock.packages).filter((p) => p.startsWith("video") || /remotion/.test(p))).toEqual([]);
  });

  it("tsc and vitest only look in src/ (and vitest in scripts/)", () => {
    expect(JSON.parse(read("tsconfig.json")).include).toEqual(["src"]);
    const vitest = read("vitest.config.ts");
    const include = [...vitest.match(/include:\s*\[([^\]]*)\]/)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    expect(include.length).toBeGreaterThan(0);
    for (const pattern of include) expect(pattern).toMatch(/^(src|scripts)\//);
  });
});

describe("the README (GA-241): no tour under the logo, and the capture makes the stills of each feature", () => {
  const readme = read("README.md");
  const lines = readme.split("\n");
  const development = (readme.split(/\n## /).find((s) => s.startsWith("Development\n")) ?? "").split("\n");
  const CAPTURE = "scripts/tour-capture.sh --out <folder>   # the stills of each feature, in dark and light (default .devdata/tour/capture)";
  const STILLS = "The capture makes the stills of each feature: Hersir with made-up data in a headless compositor, scene by scene, " +
    "in dark and light, with a `scenes.json` of what each step clicked. The website's repository makes hersir.dev's pictures from them.";

  it("its only <picture> is the logo's: no GIF, no tour and no link into the old tour folder", () => {
    const pictures = readme.match(/<picture>[\s\S]*?<\/picture>/g) ?? [];
    expect(pictures).toHaveLength(1);
    expect(pictures[0]).toContain('<img alt="Hersir" src="design/brand/logo-horizontal-on-light.svg" width="320">');
    expect(readme).not.toMatch(/\.gif\b/i);
    expect(readme).not.toContain(TOUR_DIR);
    expect(readme).not.toMatch(/product tour|tour video|Remotion/i);
  });

  it("the centered block under the logo closes one blank line after the links, and What it is comes next", () => {
    expect(lines[8]).toBe('<div align="center">');
    expect(lines[15]).toMatch(/^\[Website\]\(https:\/\/hersir\.dev\) · \[Install\]/);
    expect(lines.slice(16, 20)).toEqual(["", "</div>", "", "## What it is"]);
    expect(readme.match(/<\/?div\b[^>]*>/g)).toEqual(['<div align="center">', "</div>"]);
  });

  it("its Development section runs the capture for the stills of each feature, after the UI tests", () => {
    expect(development.filter((l) => l.startsWith("scripts/tour-capture.sh"))).toEqual([CAPTURE]);
    expect(development[development.indexOf(CAPTURE) - 1]).toMatch(/^scripts\/ui-test\.sh /);
  });

  it("and says, after the performance paragraph, that the website's repository makes hersir.dev's pictures from the stills", () => {
    expect(development.filter((l) => l.startsWith("The capture makes"))).toEqual([STILLS]);
    expect(development[development.indexOf(STILLS) - 2]).toMatch(/^A performance card runs `scripts\/perf\.sh`/);
  });

  it("names no video/ folder, MP4, WebM or poster, and the old GIF and its script are gone", () => {
    expect(readme).not.toMatch(/video\/|\.mp4|\.webm|poster/);
    for (const old of ["docs/gizai.gif", "docs/gizai.mp4", "scripts/readme-gif.sh"]) expect(existsSync(join(ROOT, old))).toBe(false);
    expect(readme).not.toMatch(/docs\/gizai\.gif|readme-gif/);
  });
});
