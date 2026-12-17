import { useCallback, useEffect, useState } from "react";
import { detectClaude, getSettings, getTeam, listTeams, saveSettings } from "../api";
import type { NotificationSwitches, Settings } from "../types";
import type { SettingsTab } from "../router";
import { Field, FormSection } from "../components/Form";
import { WindowPane } from "../components/WindowPane";
import { itemLabel, settingsTab, SETTINGS_ITEMS } from "../lib/settingsWindow";
import { AppearanceSettings } from "../components/AppearanceSettings";
import { AskLeadSetting } from "../components/AskLeadSetting";
import { BackupSettings } from "../components/BackupSettings";
import { BitbucketSettings } from "../components/BitbucketSettings";
import { BoardWatchSetting } from "../components/BoardWatchSetting";
import { ClaudeDesktopSettings } from "../components/ClaudeDesktopSettings";
import { CliSettings } from "../components/CliSettings";
import { DefaultsSettings } from "../components/DefaultsSettings";
import { CloudSettings } from "../components/CloudSettings";
import { EditorFoldersSetting } from "../components/EditorFoldersSetting";
import { GithubSettings } from "../components/GithubSettings";
import { LogsSetting } from "../components/LogsSetting";
import { MemorySetting } from "../components/MemorySetting";
import { TeamRulesSettings } from "../components/TeamRulesSettings";
import { OldWorktrees } from "../components/OldWorktrees";
import { CAP_HINT, IDLE_HINT, WORKTREES_HINT } from "../lib/worktrees";
import { QuitSettings } from "../components/QuitSettings";
import { focusLimit, ScreenshotSettings } from "../components/ScreenshotSettings";
import { UpdateSettings } from "../components/UpdateSettings";
import { limitsProblem, shownNumber, typedNumber, type LimitsProblem } from "../lib/screenshotSettings";
import { CD_TEXT, CD_TITLE } from "../lib/claudeDesktop";
import { CLIS_TEXT } from "../lib/clis";
import { cardAgents, CONTROLLERS_AFTER, controllersNote, RUNS_MEMORY_PER_RUN_HINT, runsAtOnceWarning, runsCpuError, runsCpuHint, runsMemoryError, runsMemoryHint,
  runsMemoryPerRunError, type CardAgent } from "../lib/settings";
import { RunForMe } from "../components/RunForMe";
import { RemoteSettings } from "../components/RemoteSettings";
import { ChangeOnHost } from "../components/HostOffline";
import { useWorkspace } from "../lib/hosts";
import { isReachable } from "../lib/remote";
import { ComputersSettings } from "../components/ComputersSettings";

/** GA-328: on another computer's workspace these tabs are read-only (research 3.12: what runs programs on that computer,
 *  widens what its agents may run, or is its own account), with "Change this on PC" at their top. Appearance is this
 *  window's own, and Notifications are that computer's and may be changed from here. HT-32: Coding CLIs, Defaults and Runs
 *  are what Agents and runs was. HT-113: Team's rules go to every Coordinator, so they are changed on that computer too. */
const HOST_ONLY_TABS: readonly SettingsTab[] = ["general", "clis", "defaults", "runs", "team", "github", "cloud"];

/** The Runs fields whose refused value shows under its row too (GA-393). */
type RunsLimit = "memory" | "perRun" | "cpu";
/** Which of them a refusal is about, by its words: Settings' own (lib/settings.ts) or the backend's ("memory for agent runs
 *  may be between 2 and 32 GB: …", run_memory.rs and run_cpu.rs); null for another one. */
function runsLimitOf(text: string): RunsLimit | null {
  const t = text.toLowerCase();
  const about = (what: string) => t.includes(`${what} is a whole number`) || t.includes(`${what} may be between`);
  // per run first: its refusal ends with what Memory for agent runs is
  if (about("memory per run")) return "perRun";
  if (about("memory for agent runs")) return "memory";
  if (about("cpu for agents")) return "cpu";
  return null;
}

/** Settings → Notifications: a switch per kind, in this order. */
const NOTIFY: [keyof NotificationSwitches, string][] = [
  ["hold", "A card goes on hold"],
  ["waiting", "A card waits for your review"],
  ["leadAsks", "The Chief asks you something in the chat"],
  ["leadAnswered", "The Chief answers in a chat while the Hersir window is hidden or in the background"],
];

/** Settings in the Settings window (GA-389): its tabs (GA-42) are the window's items under Settings, in the address as
 *  #/settings/<tab>, General first. Every tab stays mounted and only the open one shows, so a change not saved yet is still
 *  there after opening another; Save settings, in the content's header on every tab, saves the fields that need it on any tab. */
export function SettingsPage({ tab, onClose }: { tab?: string; onClose?: () => void } = {}) {
  const open: SettingsTab = settingsTab(tab);
  const ws = useWorkspace();
  const host = ws.remote ? ws.shown?.name ?? null : null;
  // HT-43: another computer that can't be reached reads no settings; its Hersir Cloud tab still shows Computers
  const cut = !!host && !!ws.shown && !isReachable(ws.shown.state);
  const locked = (t: SettingsTab) => !!host && HOST_ONLY_TABS.includes(t);
  const [s, setS] = useState<Settings | null>(null);
  const [budget, setBudget] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [savedAt, setSavedAt] = useState(0);
  // The screenshot value Save settings refused last, shown under its field too (the message above is out of view there)
  const [shotsErr, setShotsErr] = useState<LimitsProblem | null>(null);
  // GA-393: the Memory or CPU value Save settings refused last (here or by the backend), shown under its row as well
  const [runsErr, setRunsErr] = useState<{ key: RunsLimit; text: string } | null>(null);
  // The active agents on the columns, for the warning under Runs at once.
  const [agents, setAgents] = useState<CardAgent[]>([]);
  const say = useCallback((ok: boolean, text: string) => setMsg({ ok, text }), []);
  useEffect(() => { getSettings().then((x) => { setS(x); setBudget(x.maxRunUsd != null ? String(x.maxRunUsd) : ""); }).catch((e) => setMsg({ ok: false, text: String(e) })); }, []);
  useEffect(() => { listTeams().then((ts) => Promise.all(ts.map((t) => getTeam(t.id)))).then((teams) => setAgents(cardAgents(teams))).catch(() => {}); }, []);
  const title = itemLabel("settings", open);
  const panel = (t: SettingsTab) => ({ role: "tabpanel", className: "form settings-panel", hidden: open !== t, "aria-label": SETTINGS_ITEMS.find(([k]) => k === t)?.[2] });
  if (!s) return (
    <WindowPane title={title}>
      {msg && !(cut && open === "cloud") && <div className="error-banner">{msg.text}</div>}
      {open === "cloud" && <div className="page settings-page" style={{ maxWidth: 1100 }}><div {...panel("cloud")}><ComputersSettings onShown={onClose} /></div></div>}
    </WindowPane>
  );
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
    setRunsErr(memory ? { key: runsLimitOf(memory) ?? "memory", text: memory } : null);
    if (memory) { setMsg({ ok: false, text: memory }); return; }
    // Settings → Runs → Screenshots (GA-185): a value outside its range is refused with why, before the backend would
    const shots = limitsProblem(next);
    setShotsErr(shots);
    if (shots) { setMsg({ ok: false, text: shots.message }); focusLimit(shots.key); return; }
    try { await saveSettings({ ...next, maxRunUsd: usd }); setMsg({ ok: true, text: "Settings saved." }); setSavedAt(Date.now()); } catch (e) {
      const text = String(e);
      const key = runsLimitOf(text);
      setMsg({ ok: false, text });
      if (key) setRunsErr({ key, text });
      return;
    }
    // What the backend has now: a Memory per run that isn't set follows a new Memory for agent runs (GA-277), and the
    // next save sends it as it is now.
    getSettings().then((x) => { if (x) setS(x); }).catch(() => {});
  };
  const runsError = (key: RunsLimit) => (runsErr?.key === key ? runsErr.text : null);
  /** A tab's fields, disabled on another computer's workspace when that tab is host-only. */
  const fields = (t: SettingsTab, children: React.ReactNode) => locked(t)
    ? <><ChangeOnHost host={host ?? ""} /><fieldset className="host-locked" disabled>{children}</fieldset></>
    : children;
  return (
    <WindowPane title={title} actions={<button className="btn primary" disabled={locked(open)} onClick={() => save()}>Save settings</button>}>
      <div className="page settings-page" style={{ maxWidth: 1100 }}>
        {msg && <div className={msg.ok ? "ok-banner" : "error-banner"} role="status" style={{ margin: 0 }}>{msg.text}</div>}
        <div {...panel("general")}>{fields("general", <>
          <QuitSettings />
          <UpdateSettings />
          <EditorFoldersSetting s={s} setS={setS} />
          {/* HT-20: Claude Desktop came here with the MCP servers tab gone */}
          {!host && <FormSection title={CD_TITLE} text={CD_TEXT}><ClaudeDesktopSettings /></FormSection>}
          <FormSection title="Data" text="Everything Hersir stores lives in this folder on this computer.">
            <Field label="Data folder"><span className="mono">{s.dataDir}</span></Field>
            <Field label="Worktrees"><span className="mono">{s.dataDir}/worktrees</span></Field>
            <Field label="Run logs"><span className="mono">{s.dataDir}/runs</span></Field>
            <LogsSetting dataDir={s.dataDir} />
            {/* HT-116: Hersir removes worktrees by itself; these two decide when, and the list shows every card's */}
            <Field label="Remove an idle card's worktree after (days)" htmlFor="s-wt-idle" hint={IDLE_HINT}>
              <input id="s-wt-idle" className="input" type="number" min={0} max={365} step={1} value={shownNumber(s.worktreeIdleDays)}
                onChange={(e) => setS({ ...s, worktreeIdleDays: typedNumber(e.target.value) })} /></Field>
            <Field label="Worktrees per project" htmlFor="s-wt-cap" hint={CAP_HINT}>
              <input id="s-wt-cap" className="input" type="number" min={1} max={100} step={1} value={shownNumber(s.worktreeCap)}
                onChange={(e) => setS({ ...s, worktreeCap: typedNumber(e.target.value) })} /></Field>
            <Field label="Card worktrees" wide hint={WORKTREES_HINT}>
              {host ? <span className="faint">On {host}.</span> : <OldWorktrees cap={s.worktreeCap} />}</Field>
          </FormSection>
          <BackupSettings />
        </>)}</div>
        <div {...panel("appearance")}>
          <AppearanceSettings />
        </div>
        <div {...panel("notifications")}>
          <FormSection title="Notifications" text="A desktop notification when something needs you, also while Hersir is hidden.">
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
        {/* HT-32: Agents and runs is split into Coding CLIs, Defaults and Runs */}
        <div {...panel("clis")}>{fields("clis", <>
          <FormSection title="Coding CLIs" text={CLIS_TEXT}>
            <Field label="Claude Code" htmlFor="s-bin" hint="Its program. Detect looks in your shell and the usual install folders.">
              <div className="input-group"><input id="s-bin" className="input mono" value={s.claudeBin ?? ""} onChange={(e) => setS({ ...s, claudeBin: e.target.value })} placeholder="/home/you/.local/bin/claude" />
                <button className="btn" onClick={detect} disabled={detecting}>{detecting ? "Looking…" : "Detect"}</button></div></Field>
            <Field label="Accounts" wide hint="Add an account to run work on a second sign-in of the same CLI."><CliSettings /></Field>
          </FormSection>
        </>)}</div>
        {/* HT-22: what the Chief, the Coordinators and the agents start on, and a project's own line */}
        <div {...panel("defaults")}>{fields("defaults", <DefaultsSettings say={say} />)}</div>
        <div {...panel("runs")}>{fields("runs", <>
          <FormSection title="Runs" text="A run stops at the first of these limits; its agent knows them in advance.">
            <Field label="Runs at once" htmlFor="s-max" hint="All agents together, 1 to 20; each agent also has its own cards at once"
              warn={runsAtOnceWarning(s.maxConcurrentRuns, agents)}><input id="s-max" className="input" type="number" min={1} max={20} value={s.maxConcurrentRuns} onChange={(e) => setS({ ...s, maxConcurrentRuns: Number(e.target.value) })} /></Field>
            <Field label="Memory for agent runs" htmlFor="s-memory" hint={runsMemoryHint(s)} error={runsError("memory")} keepHint>
              <div className="input-group"><input id="s-memory" className="input" type="number" min={2} max={s.computerMemoryGb || undefined} step={1} value={s.runsMemoryGb ?? ""}
                onChange={(e) => setS({ ...s, runsMemoryGb: Number(e.target.value) })} /><span className="faint">GB</span></div></Field>
            <Field label="Memory per run" htmlFor="s-memory-run" hint={RUNS_MEMORY_PER_RUN_HINT} error={runsError("perRun")} keepHint>
              <div className="input-group"><input id="s-memory-run" className="input" type="number" min={2} max={s.runsMemoryGb || undefined} step={1} value={s.runsMemoryPerRunGb ?? ""}
                onChange={(e) => setS({ ...s, runsMemoryPerRunGb: Number(e.target.value) })} /><span className="faint">GB</span></div></Field>
            {/* GA-369: all agents' work together; the cap holds on Linux and Windows, macOS has none */}
            <Field label="CPU for agents" htmlFor="s-cpu" hint={runsCpuHint(s)} error={runsError("cpu")} keepHint>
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
            <Field label="Pause all agents" hint={s.agentsPaused ? "Paused: no automatic starts from Auto columns. Run still works by hand." : "The agents on Auto columns take their cards by themselves."}>
              <label className="check"><input type="checkbox" checked={s.agentsPaused} onChange={(e) => { const next = { ...s, agentsPaused: e.target.checked }; setS(next); save(next); }} />Pause all agents</label></Field>
            {/* HT-49: the board watch and the Chief's heartbeat, which left the Chief's agent form */}
            <BoardWatchSetting s={s} setS={setS} save={save} say={say} />
            <MemorySetting say={say} />
            <AskLeadSetting say={say} />
          </FormSection>
          <ScreenshotSettings s={s} setS={setS} problem={shotsErr} />
        </>)}</div>
        {/* HT-113: the team rules, saved with their own button */}
        <div {...panel("team")}>{fields("team", <TeamRulesSettings say={say} />)}</div>
        <div {...panel("github")}>{fields("github", <>
          <GithubSettings s={s} setS={setS} save={save} say={say} savedAt={savedAt} />
          <BitbucketSettings say={say} />
        </>)}</div>
        {/* Hersir Cloud (GA-360): its controls save at once; Save settings is for the other tabs */}
        <div {...panel("cloud")}>
          {/* HT-43: first the computers this window can show (moved here from the rail) */}
          <ComputersSettings onShown={onClose} />
          {/* GA-328: on another computer's workspace its Hersir Cloud is its own, changed on it */}
          {host ? <ChangeOnHost host={host} /> : <>
            <CloudSettings shown={open === "cloud"} />
            <RemoteSettings shown={open === "cloud"} />
          </>}
        </div>
      </div>
    </WindowPane>
  );
}
