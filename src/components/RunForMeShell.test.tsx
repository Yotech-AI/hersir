// HT-57 QA: Run this for me on a card's Run panel with your shell. With fish each command shows and copies as
// `bash -c '…'`, with "Wrapped in bash -c, because your shell is fish." between the list and "Run them in a terminal…";
// with bash, zsh or sh, on Windows (pwsh.exe, powershell.exe, cmd.exe) and while the shell is unknown, as before. Settings →
// Runs (its fix is already a `sudo sh -c`) is never wrapped. The shell comes from useUserShell, a stand-in here
// (src/lib/shell.test.ts tests the hook itself).
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Member, Run, Task, Team } from "../types";
import settingsTsx from "../pages/SettingsPage.tsx?raw";
import runPanelTsx from "./RunPanel.tsx?raw";

const { h } = vi.hoisted(() => ({ h: { shell: "fish", direct: false, runs: [] as unknown[] } }));
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<typeof import("@tauri-apps/api/core")>()), invoke: async () => null }));
vi.mock("../lib/shell", async (orig) => ({ ...(await orig<typeof import("../lib/shell")>()), useUserShell: () => h.shell }));
// RunForMe called as a function: useState gives its initial value
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) =>
    (h.direct ? [typeof init === "function" ? (init as () => unknown)() : init, () => {}] : R.useState(init))) as typeof R.useState;
  return { ...R, useState, default: { ...R, useState } };
});
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../lib/useData", () => ({ useData: () => ({ data: h.runs, error: null, reload: () => {}, setData: () => {} }) }));

const { RunPanel } = await import("./RunPanel");
const { RunForMe } = await import("./RunForMe");
const { bashWrap } = await import("../lib/shell");

const CMDS = ["sudo pacman -S libayatana-appindicator",
  "cd /srv/app && export X=$(pwd) && echo 'it'\"'\"'s'",
  "sudo tee /etc/x.conf <<'EOF'\nkey=$HOME\nEOF"];
const NOTE = "Wrapped in bash -c, because your shell is fish.";

const agent: Member = { actorId: "be2", name: "Backend Agent 2", kind: "agent", roleKey: "backend", handle: "be2", status: "active", isLead: false,
  chatEnabled: false };
const team = { id: "team", name: "Software", members: [agent], states: [], labels: [] } as unknown as Team;
const asking: Run = { id: "run-000000001", agentId: "be2", agentName: "Backend Agent 2", taskId: "t1", trigger: "manual", status: "succeeded",
  createdAt: 0, endedAt: 1, costUsdMicros: 0, inputTokens: 0, outputTokens: 0, logPath: "/x.jsonl", sessionId: "S1", worktreePath: "/wt",
  outcome: "needs_decision", summaryMd: "The tray needs libayatana-appindicator, which needs sudo.", runForMe: CMDS } as Run;
const held = { id: "t1", identifier: "GA-31", title: "Tray icon", stateId: "ip", stateCategory: "in_progress", assigneeId: "be2",
  hold: "needs_decision", holdReason: "The tray needs libayatana-appindicator, which needs sudo.", runForMe: CMDS } as unknown as Task;

const unescape = (s: string) => s.replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
const text = (html: string) => unescape(html.replace(/<[^>]+>/g, " ")).replace(/\s+/g, " ").trim();
const codes = (html: string) => [...html.matchAll(/<code class="mono">([^<]*)<\/code>/g)].map((m) => unescape(m[1] ?? ""));
const panel = (shell: string) => { h.shell = shell; h.runs = [asking]; return renderToStaticMarkup(<RunPanel task={held} team={team} />); };

type El = { type: unknown; props: Record<string, unknown> };
const isEl = (x: unknown): x is El => !!x && typeof x === "object" && "type" in x && "props" in x;
function elements(node: unknown, out: El[] = []): El[] {
  if (Array.isArray(node)) node.forEach((n) => elements(n, out));
  else if (isEl(node)) { out.push(node); Object.values(node.props).forEach((v) => elements(v, out)); }
  return out;
}
/** The Copy buttons of RunForMe called as a function (useState gives its initial value). */
function copyButtons(props: Parameters<typeof RunForMe>[0]): El[] {
  h.direct = true;
  try { return elements(RunForMe(props)).filter((e) => e.type === "button"); } finally { h.direct = false; }
}

afterEach(() => { vi.unstubAllGlobals(); h.shell = "fish"; });

describe("Run this for me on a card, with fish as your shell", () => {
  it("shows each command in bash -c, and the line between the list and Run them in a terminal", () => {
    const html = panel("fish");
    expect(codes(html)).toEqual(CMDS.map(bashWrap));
    expect(codes(html)[0]).toBe("bash -c 'sudo pacman -S libayatana-appindicator'");
    expect(html).toContain(`<div class="rfm-wrapped">${NOTE}</div>`);
    const t = text(html);
    expect(t.indexOf(NOTE)).toBeGreaterThan(t.indexOf("bash -c 'sudo tee"));
    expect(t.indexOf(NOTE)).toBeLessThan(t.indexOf("Run them in a terminal, then press Done, continue"));
    expect(t).toContain("Done, continue");
    // each Copy names the command as it copies it
    expect(html.match(/aria-label="Copy bash -c [^"]*"/g)).toHaveLength(3);
  });

  it("Copy puts the wrapped command on the clipboard", async () => {
    const writeText = vi.fn(async (_t: string) => {});
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    const copies = copyButtons({ commands: CMDS, agent: "Backend Agent 2", wrap: true });
    vi.useFakeTimers();
    try {
      await (copies[1]!.props.onClick as () => Promise<void>)();
      await (copies[2]!.props.onClick as () => Promise<void>)();
    } finally { vi.useRealTimers(); }
    expect(writeText.mock.calls.map((c) => c[0])).toEqual([bashWrap(CMDS[1]!), bashWrap(CMDS[2]!)]);
  });

  it("names another shell that isn't bash, zsh or sh in the line", () => {
    expect(text(panel("nu"))).toContain("Wrapped in bash -c, because your shell is nu.");
  });
});

describe("as before with bash, zsh or sh, on Windows, and while the shell isn't known", () => {
  for (const shell of ["bash", "zsh", "sh", "pwsh.exe", "powershell.exe", "cmd.exe", ""]) {
    it(`${shell || "unknown"}: each command exactly as the agent wrote it, and no line`, async () => {
      const html = panel(shell);
      expect(codes(html)).toEqual(CMDS);
      expect(html).not.toContain("rfm-wrapped");
      expect(text(html)).not.toContain("Wrapped in bash -c");
      const writeText = vi.fn(async (_t: string) => {});
      vi.stubGlobal("navigator", { clipboard: { writeText } });
      const copies = copyButtons({ commands: CMDS, wrap: true });
      vi.useFakeTimers();
      try { await (copies[1]!.props.onClick as () => Promise<void>)(); } finally { vi.useRealTimers(); }
      expect(writeText.mock.calls.map((c) => c[0])).toEqual([CMDS[1]]);
    });
  }
});

describe("Settings → Runs", () => {
  it("shows its fix as it is, also with fish: it is already a sudo sh -c", () => {
    h.shell = "fish";
    const fix = "sudo sh -c 'mkdir -p /etc/systemd/system/user@.service.d && systemctl daemon-reload'";
    const html = renderToStaticMarkup(<RunForMe commands={[fix]} head="Hersir can't limit runs yet." foot="Then start Hersir again." />);
    expect(codes(html)).toEqual([fix]);
    expect(html).not.toContain("rfm-wrapped");
    // Settings → Runs passes no wrap; the card's Run panel does
    const settings = settingsTsx.match(/<RunForMe [^>]*>/g) ?? [];
    expect(settings).toHaveLength(1);
    expect(settings[0]).not.toMatch(/\bwrap\b/);
    expect(runPanelTsx).toMatch(/<RunForMe commands=\{asks\} agent=\{run\.agentName\} wrap\b/);
  });
});
