// Made-up answers for the first start's onboarding in the browser mode (?onboarding), so its steps show what a new
// install sees: Codex beside Claude Code, four MCP servers in Claude Code, a projects folder with eleven repositories,
// and five team templates. Nothing here is real, and only the Software team is a template Hersir has: the other four
// show what the step looks like with more. Writes answer as the backend would and keep nothing.
import type { Cli, CliStatus, FoundRepo, McpCandidate, ProjectScan, TemplatePlan } from "../types";

const DAY = 86_400_000;
const FOLDER = "/home/you/projects";

const repo = (name: string, owner: string | null, stack: string[], daysAgo: number, project: string | null = null): FoundRepo => ({
  path: `${FOLDER}/${name}`, name, remoteUrl: owner ? `https://github.com/${owner}/${name}` : null, branch: "main", stack,
  lastActivityAt: Date.now() - daysAgo * DAY, project,
});
const REPOS: FoundRepo[] = [
  repo("webshop", "groene-fiets", ["Laravel", "Vue"], 2),
  repo("api", "groene-fiets", ["Laravel"], 6),
  repo("bezorg-app", "groene-fiets", ["Expo"], 25),
  repo("groene-fiets-webshop", "groene-fiets", ["Laravel"], 1, "Groene Fiets webshop"),
  repo("portal", "kade-logistics", ["Next.js"], 1),
  repo("planning", "kade-logistics", ["Next.js", "Laravel"], 12),
  repo("old-site", "kade-logistics", ["WordPress"], 410),
  repo("website", "studio-noord", ["Astro"], 4),
  repo("portfolio", "jefsev", ["Next.js"], 33),
  repo("dotfiles", "jefsev", ["Shell"], 220),
  repo("sandbox", null, ["Vite"], 9),
];

const CODEX: Cli = { id: "", name: "Codex", kind: "codex", command: "/home/you/.local/bin/codex", env: [], args: "" };

const server = (key: string, name: string, transport: string, command: string, url = ""): McpCandidate => ({
  key, name, account: "you", scope: "user", folder: null, transport, command, args: command ? ["-y", `@acme/${name}-mcp`] : [], url,
  envNames: [], headerNames: [], already: false, clash: null,
});
const MCP = {
  servers: [
    server("figma", "figma", "http", "", "https://mcp.figma.com/mcp"),
    server("github", "github", "stdio", "npx"),
    server("linear", "linear", "http", "", "https://mcp.linear.app/mcp"),
    server("sentry", "sentry", "http", "", "https://mcp.sentry.dev/mcp"),
  ],
  problems: [],
};

type Col = TemplatePlan["columns"][number];
const col = (name: string, kind: string, agents: string[] = [], next: string | null = null): Col => ({ name, kind, auto: agents.length > 0, next, agents });
const agent = (name: string, role: string) => ({ name, fileName: name, role, cliName: "Claude Code", model: null, effort: null, permissionMode: "acceptEdits",
  extraTools: [], missingServers: [], active: true });
const plan = (teamName: string, columns: Col[], agents: [string, string][]): TemplatePlan => ({
  teamName, columns, agents: agents.map(([n, r]) => agent(n, r)), labelsAdded: [], notes: [],
});
const CHIEF: [string, string] = ["Chief", "lead"];
const TEMPLATES: { key: string; name: string; description: string; plan: TemplatePlan }[] = [
  { key: "software", name: "Software team", description: "Builders, a QA agent that tests every card and opens its pull request, and DevOps for releases.",
    plan: plan("Software team", [col("Backlog", "backlog"), col("To do", "ready", ["Backend Agent", "Frontend Agent"], "In progress"),
      col("In progress", "in_progress", ["Backend Agent", "Frontend Agent"], "Testing"), col("Testing", "testing", ["QA Agent"], "Review"),
      col("Review", "review"), col("Deploy", "deploy", ["DevOps Agent"], "Done"), col("Done", "done")],
    [CHIEF, ["Backend Agent", "backend"], ["Frontend Agent", "frontend"], ["QA Agent", "qa"], ["DevOps Agent", "devops"]]) },
  { key: "software-security", name: "Software + security", description: "The software team, plus a Security agent that checks each card before you review it.",
    plan: plan("Software + security", [col("Backlog", "backlog"), col("To do", "ready", ["Backend Agent", "Frontend Agent"], "In progress"),
      col("In progress", "in_progress", ["Backend Agent", "Frontend Agent"], "Testing"), col("Testing", "testing", ["QA Agent"], "Security"),
      col("Security", "testing", ["Security Agent"], "Review"), col("Review", "review"), col("Deploy", "deploy", ["DevOps Agent"], "Done"), col("Done", "done")],
    [CHIEF, ["Backend Agent", "backend"], ["Frontend Agent", "frontend"], ["QA Agent", "qa"], ["Security Agent", "security"], ["DevOps Agent", "devops"]]) },
  { key: "frontend", name: "Frontend studio", description: "For sites and apps without a backend of your own: design first, then build and test.",
    plan: plan("Frontend studio", [col("Backlog", "backlog"), col("Design", "in_progress", ["Design Agent"], "To do"), col("To do", "ready", ["Frontend Agent"], "In progress"),
      col("In progress", "in_progress", ["Frontend Agent"], "Testing"), col("Testing", "testing", ["QA Agent"], "Review"), col("Review", "review"), col("Done", "done")],
    [CHIEF, ["Design Agent", "design"], ["Frontend Agent", "frontend"], ["QA Agent", "qa"]]) },
  { key: "agency", name: "Agency", description: "Client work: a design step your client approves, then the full build, test and release.",
    plan: plan("Agency", [col("Backlog", "backlog"), col("Design", "in_progress", ["Design Agent"], "Client OK"), col("Client OK", "review"),
      col("To do", "ready", ["Backend Agent", "Frontend Agent"], "In progress"), col("In progress", "in_progress", ["Backend Agent", "Frontend Agent"], "Testing"),
      col("Testing", "testing", ["QA Agent"], "Review"), col("Review", "review"), col("Deploy", "deploy", ["DevOps Agent"], "Done"), col("Done", "done")],
    [CHIEF, ["Design Agent", "design"], ["Backend Agent", "backend"], ["Frontend Agent", "frontend"], ["QA Agent", "qa"], ["DevOps Agent", "devops"]]) },
  { key: "simple", name: "Just build it", description: "One builder and you. No test step: you review every card yourself.",
    plan: plan("Just build it", [col("To do", "ready", ["Builder"], "In progress"), col("In progress", "in_progress", ["Builder"], "Review"),
      col("Review", "review"), col("Done", "done")], [CHIEF, ["Builder", "fullstack"]]) },
];

let saved = 0;
let over = false;
/** The answer for a command of the first start, or `undefined` for one this file doesn't answer: any other command,
 *  and every command once the first start is finished or skipped. */
export function firstStartAnswer(cmd: string, args: Record<string, unknown>, listed: () => CliStatus[]): unknown {
  if (over) return undefined;
  if (cmd === "finish_onboarding" || cmd === "skip_onboarding") {
    over = true;
    return null;
  }
  switch (cmd) {
    case "find_clis": return [CODEX];
    case "save_clis": return [...listed(), ...(args.clis as Cli[]).map((c, i) => ({ ...c, id: c.id || `cli-${i + 1}`, path: c.command, problem: null }))];
    case "scan_claude_code_mcp": return structuredClone(MCP);
    case "import_mcp_servers": return (args.picks as { name: string }[]).map((p, i) => ({ id: `mcp-${i}`, name: p.name }));
    case "projects_folder_guess": return FOLDER;
    case "scan_projects_folder": {
      const folder = String(args.folder);
      const problems = folder === FOLDER ? [] : [`There is no folder at ${folder}.`];
      return { folder, repos: folder === FOLDER ? structuredClone(REPOS) : [], problems } satisfies ProjectScan;
    }
    case "team_templates": return TEMPLATES.map(({ key, name, description }) => ({ key, name, description }));
    case "preview_team_template": {
      const key = (args.source as { builtin?: string }).builtin;
      const t = TEMPLATES.find((x) => x.key === key);
      return t ? structuredClone(t.plan) : Promise.reject("This template can't be read.");
    }
    case "check_agent_folders": return (args.folders as { path: string }[]).map((f) => ({ path: f.path, error: null, warning: null }));
    case "import_team_template": case "save_client": case "save_project": return `made-${++saved}`;
    default: return undefined;
  }
}
