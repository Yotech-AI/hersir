import { useCallback, useEffect, useState } from "react";
import { Bell, Bot, Cloud, GitPullRequest, Palette, Plug, SlidersHorizontal } from "lucide-react";
import { detectClaude, getSettings, getTeam, listTeams, saveSettings } from "../api";
import type { NotificationSwitches, Settings } from "../types";
import { go, SETTINGS_TABS, type SettingsTab } from "../router";
import { Field, FormSection } from "../components/Form";
import { Tabs, type TabDef } from "../components/Tabs";
import { AppearanceSettings } from "../components/AppearanceSettings";
import { AskLeadSetting } from "../components/AskLeadSetting";
import { BackupSettings } from "../components/BackupSettings";
import { BitbucketSettings } from "../components/BitbucketSettings";
import { ClaudeDesktopSettings } from "../components/ClaudeDesktopSettings";
import { CliSettings } from "../components/CliSettings";
import { CloudSettings } from "../components/CloudSettings";
import { EditorFoldersSetting } from "../components/EditorFoldersSetting";
import { GithubSettings } from "../components/GithubSettings";
import { LogsSetting } from "../components/LogsSetting";
import { McpSettings } from "../components/McpSettings";
import { MemorySetting } from "../components/MemorySetting";
import { OldWorktrees } from "../components/OldWorktrees";
import { QuitSettings } from "../components/QuitSettings";
import { focusLimit, ScreenshotSettings } from "../components/ScreenshotSettings";
import { UpdateSettings } from "../components/UpdateSettings";
import { limitsProblem, type LimitsProblem } from "../lib/screenshotSettings";
import { CD_TEXT, CD_TITLE } from "../lib/claudeDesktop";
import { cardAgents, CONTROLLERS_AFTER, controllersNote, RUNS_MEMORY_PER_RUN_HINT, runsAtOnceWarning, runsCpuError, runsCpuHint, runsMemoryError, runsMemoryHint,
  runsMemoryPerRunError, type CardAgent } from "../lib/settings";
import { RunForMe } from "../components/RunForMe";
import { RemoteSettings } from "../components/RemoteSettings";
import { ChangeOnHost } from "../components/HostOffline";
import { useWorkspace } from "../lib/hosts";

/** GA-328: on another computer's workspace these tabs are read-only (research 3.12: what runs programs on that computer,
 *  widens what its agents may run, or is its own account), with "Change this on PC" at their top. Appearance is this
 *  window's own, and Notifications are that computer's and may be changed from here. */
const HOST_ONLY_TABS: readonly SettingsTab[] = ["general", "agents", "mcp", "github", "cloud"];

/** Settings → Notifications: a switch per kind, in this order. */
const NOTIFY: [keyof NotificationSwitches, string][] = [
  ["hold", "A card goes on hold"],
  ["waiting", "A card waits for your review or deploy"],
  ["leadAsks", "The Chief asks you something (a Question or Approval chat)"],
  ["leadAnswered", "The Chief answers in a chat while the Hersir window is hidden or in the background"],
];

/** Settings' tabs (GA-42), in the address as #/settings/<tab>; General opens first. */
const TABS: TabDef<SettingsTab>[] = [
  ["general", SlidersHorizontal, "General"], ["appearance", Palette, "Appearance"], ["notifications", Bell, "Notifications"],
  ["agents", Bot, "Agents and runs"], ["mcp", Plug, "MCP servers"], ["github", GitPullRequest, "GitHub and Bitbucket"],
  ["cloud", Cloud, "Hersir Cloud"],
];

/** Every tab stays mounted and only the open one shows, so a change not saved yet is still there after switching tabs;
 *  Save settings saves the fields that need it on any tab. */
export function SettingsPage({ tab }: { tab?: string } = {}) {
  const open: SettingsTab = SETTINGS_TABS.find((t) => t === tab) ?? "general";
  const ws = useWorkspace();
  const host = ws.remote ? ws.shown?.name ?? null : null;
  const locked = (t: SettingsTab) => !!host && HOST_ONLY_TABS.includes(t);
  const [s, setS] = useState<Settings | null>(null);
  const [budget, setBudget] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [savedAt, setSavedAt] = useState(0);
  // The screenshot value Save settings refused last, shown under its field too (the message above is out of view there)
  const [shotsErr, setShotsErr] = useState<LimitsProblem | null>(null);
  // The active agents on the columns, for the warning under Runs at once.
  const [agents, setAgents] = useState<CardAgent[]>([]);
  const say = useCallback((ok: boolean, text: string) => setMsg({ ok, text }), []);
  useEffect(() => { getSettings().then((x) => { setS(x); setBudget(x.maxRunUsd != null ? String(x.maxRunUsd) : ""); }).catch((e) => setMsg({ ok: false, text: String(e) })); }, []);
  useEffect(() => { listTeams().then((ts) => Promise.all(ts.map((t) => getTeam(t.id)))).then((teams) => setAgents(cardAgents(teams))).catch(() => {}); }, []);
  if (!s) return msg ? <div className="error-banner">{msg.text}</div> : null;
  const detect = async () => {
    setDetecting(true);
    try {
      const p = await detectClaude();
      if (p) { setS({ ...s, claudeBin: p }); setMsg({ ok: true, text: `Found Claude Code at ${p}` }); }
      else setMsg({ ok: false, text: "Claude Code was not found. Install it, or type the path to the claude program." });
    } finally { setDetecting(false); }
  };
  const save = async (next: Settings = s) => {
    const usd = budget.trim() === "" ? null : Number(budget.replace(",", "."));
    if (usd !== null && !(usd > 0)) { setMsg({ ok: false, text: "The spending limit must be a positive amount, or empty for no limit." }); return; }
    const memory = runsMemoryError(next.runsMemoryGb) ?? runsMemoryPerRunError(next.runsMemoryPerRunGb) ?? runsCpuError(next.runsCpuCores);
    if (memory) { setMsg({ ok: false, text: memory }); return; }
    // Settings → Agents and runs → Screenshots (GA-185): a value outside its range is refused with why, before the backend would
    const shots = limitsProblem(next);
    setShotsErr(shots);
    if (shots) { setMsg({ ok: false, text: shots.message }); focusLimit(shots.key); return; }
    try { await saveSettings({ ...next, maxRunUsd: usd }); setMsg({ ok: true, text: "Settings saved." }); setSavedAt(Date.now()); } catch (e) { setMsg({ ok: false, text: String(e) }); return; }
    // What the backend has now: a Memory per run that isn't set follows a new Memory for agent runs (GA-277), and the
    // next save sends it as it is now.
    getSettings().then((x) => { if (x) setS(x); }).catch(() => {});
  };
  const panel = (t: SettingsTab) => ({ role: "tabpanel", className: "form settings-panel", hidden: open !== t, "aria-label": TABS.find(([k]) => k === t)?.[2] });
  /** A tab's fields, disabled on another computer's workspace when that tab is host-only. */
  const fields = (t: SettingsTab, children: React.ReactNode) => locked(t)
    ? <><ChangeOnHost host={host ?? ""} /><fieldset className="host-locked" disabled>{children}</fieldset></>
    : children;
  return (
    <>
      <div className="topbar"><div className="crumbs"><b>Settings</b></div>
        <div className="actions"><button className="btn primary" disabled={locked(open)} onClick={() => save()}>Save settings</button></div></div>
      {/* the island's header holds the seven tabs as Island tabs (design/islands-settings: Settings); the open tab's form scrolls under it */}
      <div className="island-head settings-head">
        <Tabs island tabs={TABS} open={open} onOpen={(t) => go({ page: "settings", id: t })} label="Settings" />
      </div>
      <div className="content"><div className="page settings-page" style={{ maxWidth: 1100 }}>
        {msg && <div className={msg.ok ? "ok-banner" : "error-banner"} role="status" style={{ margin: 0 }}>{msg.text}</div>}
        <div {...panel("general")}>{fields("general", <>
          <QuitSettings />
          <UpdateSettings />
          <EditorFoldersSetting s={s} setS={setS} />
          <FormSection title="Data" text="Everything Hersir stores lives in this folder on this computer.">
            <Field label="Data folder" wide><span className="mono">{s.dataDir}</span></Field>
            <Field label="Worktrees" wide><span className="mono">{s.dataDir}/worktrees</span></Field>
            <Field label="Run logs" wide><span className="mono">{s.dataDir}/runs</span></Field>
            <LogsSetting dataDir={s.dataDir} />
            <Field label="Worktrees of finished cards" wide hint="Done and Cancelled cards keep their worktree, so a new card of the same project can take it over with a warm build. Remove the ones you no longer need.">
              {host ? <span className="faint">On {host}.</span> : <OldWorktrees />}</Field>
          </FormSection>
          <BackupSettings />
        </>)}</div>
        <div {...panel("appearance")}>
          <AppearanceSettings />
        </div>
        <div {...panel("notifications")}>
          <FormSection title="Notifications" text="A desktop notification when something needs you, also while the Hersir window is hidden. Click one to open its card or chat.">
            <Field label="Notify me when" wide hint="Saved as soon as you switch one.">
              <div style={{ display: "flex", flexDirection: "column", alignItems: "flex-start", gap: 8 }}>
                {NOTIFY.map(([key, text]) => (
                  <label key={key} className="check"><input type="checkbox" checked={s.notifications[key]}
                    onChange={(e) => { const next = { ...s, notifications: { ...s.notifications, [key]: e.target.checked } }; setS(next); save(next); }} />{text}</label>
                ))}
              </div>
            </Field>
          </FormSection>
        </div>
        <div {...panel("agents")}>{fields("agents", <>
          <FormSection title="Coding CLIs" text="Agents run one of these programs headless in their worktree, with its own login. Claude Code is the default; add Codex, Gemini, any other coding CLI, or a second account of one. Each agent picks its CLI under Runs on.">
            <Field label="Claude Code" htmlFor="s-bin" wide hint="Its program (claude -p). Detect looks in your login shell and the usual install folders.">
              <div className="input-group"><input id="s-bin" className="input mono" value={s.claudeBin ?? ""} onChange={(e) => setS({ ...s, claudeBin: e.target.value })} placeholder="/home/you/.local/bin/claude" />
                <button className="btn" onClick={detect} disabled={detecting}>{detecting ? "Looking…" : "Detect"}</button></div></Field>
            <Field label="More CLIs" wide hint="Saved as soon as you add, change or remove one."><CliSettings /></Field>
          </FormSection>
          <FormSection title="Runs" text="Each run is a process of the agent's coding CLI in its own git worktree. Hersir stops a run at the first limit it reaches, and tells the agent these limits so it can commit its work in time.">
            <Field label="Runs at once" htmlFor="s-max" hint="All agents together, 1 to 20; each agent also has its own cards at once"
              warn={runsAtOnceWarning(s.maxConcurrentRuns, agents)}><input id="s-max" className="input" type="number" min={1} max={20} value={s.maxConcurrentRuns} onChange={(e) => setS({ ...s, maxConcurrentRuns: Number(e.target.value) })} /></Field>
            <Field label="Memory for agent runs" htmlFor="s-memory" hint={runsMemoryHint(s)}>
              <div className="input-group"><input id="s-memory" className="input" type="number" min={2} max={s.computerMemoryGb || undefined} step={1} value={s.runsMemoryGb ?? ""}
                onChange={(e) => setS({ ...s, runsMemoryGb: Number(e.target.value) })} /><span className="faint">GB</span></div></Field>
            <Field label="Memory per run" htmlFor="s-memory-run" hint={RUNS_MEMORY_PER_RUN_HINT}>
              <div className="input-group"><input id="s-memory-run" className="input" type="number" min={2} max={s.runsMemoryGb || undefined} step={1} value={s.runsMemoryPerRunGb ?? ""}
                onChange={(e) => setS({ ...s, runsMemoryPerRunGb: Number(e.target.value) })} /><span className="faint">GB</span></div></Field>
            {/* GA-369: all agents' work together; the cap holds on Linux and Windows, macOS has none */}
            <Field label="CPU for agents" htmlFor="s-cpu" hint={runsCpuHint(s)}>
              <div className="input-group"><input id="s-cpu" className="input" type="number" min={1} max={s.computerCores || undefined} step={1} value={s.runsCpuCores ?? ""}
                onChange={(e) => setS({ ...s, runsCpuCores: Number(e.target.value) })} /><span className="faint">cores</span></div></Field>
            {controllersNote(s.runsMissingControllers) && s.runsControllersFix && (
              <Field label="CPU and disk priority" wide>
                <RunForMe commands={[s.runsControllersFix]} head={controllersNote(s.runsMissingControllers)} foot={CONTROLLERS_AFTER} /></Field>
            )}
            <Field label="Spend per run ($)" htmlFor="s-usd" hint="Claude Code stops a run that reaches this amount; other CLIs don't report cost"><input id="s-usd" className="input" inputMode="decimal" value={budget} onChange={(e) => setBudget(e.target.value)} placeholder="No limit" /></Field>
            <Field label="Minutes per run" htmlFor="s-min" hint="5 to 480"><input id="s-min" className="input" type="number" min={5} max={480} value={s.maxRunMinutes} onChange={(e) => setS({ ...s, maxRunMinutes: Number(e.target.value) })} /></Field>
            <Field label="Tool calls per run" htmlFor="s-calls" hint="20 to 2000. Every file read, edit and command is one."><input id="s-calls" className="input" type="number" min={20} max={2000} value={s.maxRunToolCalls} onChange={(e) => setS({ ...s, maxRunToolCalls: Number(e.target.value) })} /></Field>
            <Field label="Minutes per chat answer" htmlFor="s-chat-min" hint="5 to 240. The Chief's board check and its look at an agent's question too."><input id="s-chat-min" className="input" type="number" min={5} max={240} value={s.maxChatMinutes} onChange={(e) => setS({ ...s, maxChatMinutes: Number(e.target.value) })} /></Field>
            <Field label="Tool calls per chat answer" htmlFor="s-chat-calls" hint="20 to 500"><input id="s-chat-calls" className="input" type="number" min={20} max={500} value={s.maxChatToolCalls} onChange={(e) => setS({ ...s, maxChatToolCalls: Number(e.target.value) })} /></Field>
            <Field label="Pause all agents" wide hint={s.agentsPaused ? "Paused: no automatic starts from Auto columns. Run still works by hand." : "The agents on Auto columns take their cards by themselves."}>
              <label className="check"><input type="checkbox" checked={s.agentsPaused} onChange={(e) => { const next = { ...s, agentsPaused: e.target.checked }; setS(next); save(next); }} />Pause all agents</label></Field>
            <MemorySetting say={say} />
            <AskLeadSetting say={say} />
          </FormSection>
          <ScreenshotSettings s={s} setS={setS} problem={shotsErr} />
        </>)}</div>
        <div {...panel("mcp")}>{fields("mcp", <>
          <FormSection title="MCP servers" text="Outside services your agents can use, like Otus OS: one list for all agents, switched on per agent in its form → Tools. Values of environment and header lines and sign-ins stay in your keychain.">
            <Field label="Servers" wide hint="Saved as soon as you add, change or remove one. Only you add, import, sign in to and switch on servers: the Chief can't."><McpSettings /></Field>
          </FormSection>
          {!host && <FormSection title={CD_TITLE} text={CD_TEXT}><ClaudeDesktopSettings /></FormSection>}
        </>)}</div>
        <div {...panel("github")}>{fields("github", <>
          <GithubSettings s={s} setS={setS} save={save} say={say} savedAt={savedAt} />
          <BitbucketSettings say={say} />
        </>)}</div>
        {/* Hersir Cloud (GA-360): its controls save at once; Save settings is for the other tabs */}
        <div {...panel("cloud")}>
          {/* GA-328: on another computer's workspace its Hersir Cloud is its own, changed on it */}
          {host ? <ChangeOnHost host={host} /> : <>
            <CloudSettings shown={open === "cloud"} />
            <RemoteSettings shown={open === "cloud"} />
          </>}
        </div>
      </div></div>
    </>
  );
}
