// The first start's onboarding. While onboarding_pending() is true, App shows this instead of the app: the whole window,
// without the sidebar. Five steps, each with a default: you, your projects (a folder scanned for git repositories), the
// team, what the agents may do, and a summary. Start makes the clients and projects, imports the team template and the
// MCP servers you switched on, and opens the Chief's chat (finish_onboarding); App then opens that chat, or the board
// with why there is none. Skip setup opens the app as the seed made it.
// The same setup can be done in a terminal (hersir-tui, crates/hersir-tui/src/setup.rs; its Start does what `finish` does
// here, in the same order): finished or skipped there, this one closes as Skip setup does.
// Restore from Hersir Cloud (GA-360): a strip at the island's foot on the first step opens its three steps (sign in,
// the recovery code, pick a backup) in place of the step, then GA-218's restore and Restart now; after the restart the
// restored data is there, so the rest of the onboarding is skipped. Back returns to the first step.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArchiveRestore, ArrowLeft, Check, ChevronDown, ExternalLink, FolderOpen, RefreshCw, Sparkles, TriangleAlert } from "lucide-react";
import { appInfo, checkAgentFolders, findClis, finishOnboarding, getTeam, githubStatus, importMcpServers, importTeamTemplate, listClients, listClis,
  listMcpServers, listProjects, listUsers, onboardingPending, onRowsChanged, previewTeamTemplate, projectsFolderGuess, saveClient, saveClis, saveProject, scanClaudeCodeMcp,
  scanProjectsFolder, skipOnboarding, teamTemplates } from "../api";
import { CloudRestore } from "../components/CloudRestore";
import { importPicks, importProblem, tickedServers, type ImportPicks } from "../components/McpImport";
import { FIRST_SCREEN_LINE, RESTORE_TEXT, RESTORE_TITLE } from "../lib/cloud";
import { serverWhere } from "../lib/mcp";
import { ACCESS, accessLine, accessThatHolds, agentsCli, CLAUDE_CODE_DOCS, claudeCodeFound, cliRows, clisToSave, defaultPicks, firstMessage, groupRepos,
  noChatNote, picksLine, projectsToMake, repoLine, SEED_TEMPLATE, STEPS, WELCOME, type Access, type ChiefFolder, type CliRow, type NewProject,
  type RepoGroup } from "../lib/onboarding";
import { useCloud } from "../lib/useCloud";
import { onWindowFocus } from "../lib/windowFocus";
import type { Route } from "../router";
import type { Cli, CliStatus, McpScan, Project, ProjectScan, TemplatePlan } from "../types";
import logo from "../assets/gizai-logo.svg?raw";
import "../styles/onboarding.css";

const TITLES = ["Welcome to Hersir", "Your projects", "Choose a team", "Agent access", "Ready to start"];
const LEADS = [
  "Set up your workspace in a minute.",
  "Pick the repositories Hersir should manage.",
  "You can change it later on the Team page.",
  "What your agents may do without asking.",
  "Hersir adds your projects. The Chief helps with the rest.",
];
const LAST = STEPS.length - 1;

/** The tables finishing (`actors`, `teams`) and skipping (`settings`) write: after a write to one, the setup may no longer wait. */
const SETUP_TABLES = ["actors", "teams", "settings"];

type Template = { key: string; name: string; description: string; plan: TemplatePlan | null };

export function OnboardingPage({ onDone }: { onDone: (to: Route | null, note?: string) => void }) {
  const [step, setStep] = useState(0);
  const [busy, setBusy] = useState<"next" | "skip" | "finish" | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [you, setYou] = useState("");
  const [firstTeam, setFirstTeam] = useState("");
  const [clis, setClis] = useState<{ listed: CliStatus[]; found: Cli[] } | null>(null);
  const [looked, setLooked] = useState(false);
  const [gh, setGh] = useState<string | null>(null);
  const [existing, setExisting] = useState<Project[]>([]);
  // The projects a Start that failed halfway has made already: they aren't made twice, and the message still names them.
  const [added, setAdded] = useState<NewProject[]>([]);
  const [folder, setFolder] = useState("");
  const [scan, setScan] = useState<ProjectScan | null>(null);
  const [scanning, setScanning] = useState(false);
  const [picked, setPicked] = useState<string[]>([]);
  const [names, setNames] = useState<Record<string, string>>({});
  const [templates, setTemplates] = useState<Template[] | null>(null);
  const [template, setTemplate] = useState(SEED_TEMPLATE);
  const [access, setAccess] = useState<Access>("careful");
  // The scanned folder as the Chief would get it with Balanced, once the agent form's rules have looked at it.
  const [checked, setChecked] = useState<ChiefFolder | null>(null);
  const [mcp, setMcp] = useState<{ scan: McpScan; existing: string[] } | null>(null);
  const [mcpPicks, setMcpPicks] = useState<ImportPicks>({});
  // Restore from Hersir Cloud, open in place of the first step
  const [cloud, setCloud] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const body = useRef<HTMLDivElement>(null);
  // The newest scan asked for, and the one that shows: an answer that comes after a newer one was asked for is dropped.
  const asked = useRef(0);
  const shown = useRef<{ typed: string; scan: ProjectScan } | null>(null);
  // The team a Start that failed halfway imported, so the next one doesn't import it again.
  const team = useRef<{ template: string; id: string } | null>(null);

  const runScan = async (text: string) => {
    const typed = text.trim();
    if (!typed) return;
    const mine = ++asked.current;
    setScanning(true);
    try {
      const found = await scanProjectsFolder(typed);
      if (mine !== asked.current) return;
      const before = shown.current?.typed === typed ? shown.current.scan : null;
      // Look again keeps your ticks and ticks what is new; another folder starts from its active repositories.
      setPicked((old) => (before
        ? [...old.filter((p) => found.repos.some((r) => r.path === p && !r.project)),
          ...defaultPicks(found.repos.filter((r) => !before.repos.some((b) => b.path === r.path)))]
        : defaultPicks(found.repos)));
      shown.current = { typed, scan: found };
      setScan(found);
    } catch (e) {
      if (mine === asked.current) setErr(String(e));
    } finally {
      if (mine === asked.current) setScanning(false);
    }
  };

  /** find_clis reads your login shell's PATH again, so a CLI installed a moment ago is found. */
  const lookForClis = async () => {
    setLooked(false);
    try {
      const found = await findClis();
      setClis({ listed: await listClis(), found });
    } catch (e) {
      setErr(String(e));
    } finally {
      setLooked(true);
    }
  };

  useEffect(() => {
    appInfo().then(async (info) => {
      const me = (await listUsers()).find((p) => p.id === info.you_id);
      if (me) setYou((y) => y || me.name);
    }).catch((e) => setErr(String(e)));
    getTeam().then((t) => setFirstTeam(t.name)).catch(() => {});
    void lookForClis();
    githubStatus().then((s) => setGh(s.account ?? null)).catch(() => {});
    listProjects().then(setExisting).catch(() => {});
    projectsFolderGuess().then((guess) => {
      if (!guess || asked.current > 0) return;
      setFolder((typed) => typed || guess);
      void runScan(guess);
    }).catch(() => {});
    teamTemplates()
      .then((list) => Promise.all(list.map(async (t) => ({ ...t, plan: await previewTeamTemplate({ builtin: t.key }).catch(() => null) }))))
      .then(setTemplates).catch(() => setTemplates([]));
    Promise.all([scanClaudeCodeMcp(), listMcpServers()])
      .then(([found, list]) => { setMcp({ scan: found, existing: list.map((s) => s.name) }); setMcpPicks(importPicks(found)); })
      .catch(() => {});
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Finished or skipped in a terminal, this setup no longer waits: it closes as Skip setup does. Not while this window
  // finishes or skips itself (`own`): then it opens what that gives.
  const own = useRef(false);
  const done = useRef(onDone);
  done.current = onDone;
  const look = useRef(async () => {
    if (own.current) return;
    const waits = await onboardingPending().catch(() => true);
    if (!waits && !own.current) { own.current = true; done.current(null); }
  });
  useEffect(() => {
    const again = () => void look.current();
    let on = true;
    let un: (() => void) | undefined;
    onRowsChanged((table) => { if (on && SETUP_TABLES.includes(table)) again(); }).then((f) => { if (on) un = f; else f(); }).catch(() => {});
    const unfocus = onWindowFocus(again);
    return () => { on = false; un?.(); unfocus(); };
  }, []);

  useEffect(() => { heading.current?.focus(); }, [step, cloud]);

  // the folder the projects come from: one where repositories were found
  const scanned = scan?.repos.length ? scan.folder : null;
  useEffect(() => {
    if (!scanned) return;
    checkAgentFolders([{ path: scanned, access: "read" }])
      .then(([c]) => setChecked({ path: scanned, problem: c?.error ?? null }))
      .catch((e) => setChecked({ path: scanned, problem: String(e) }));
  }, [scanned]);

  const rows = clis ? cliRows(clis.listed, clis.found) : [];
  const claude = clis ? claudeCodeFound(clis.listed) : true;
  const chiefFolder = checked?.path === scanned ? checked : null;
  const level = accessThatHolds(access, claude, chiefFolder);
  const readable = level !== "careful" && !!chiefFolder && !chiefFolder.problem;
  const groups = useMemo(() => (scan ? groupRepos(scan.repos, gh) : []), [scan, gh]);
  const plan = useMemo(() => projectsToMake(groups, picked, names, existing), [groups, picked, names, existing]);
  const projects = useMemo(() => [...added, ...plan.filter((p) => !added.some((a) => a.repoPath === p.repoPath))], [added, plan]);
  const chosen = templates?.find((t) => t.key === template) ?? null;
  const teamName = chosen?.plan?.teamName ?? chosen?.name ?? "Software team";
  const servers = mcp ? tickedServers(mcp.scan, mcpPicks) : [];
  const message = projects.length ? firstMessage(scanned, projects, readable) : WELCOME;

  const go = (to: number) => { setErr(null); setStep(to); };
  const scanNow = (text: string) => { setErr(null); void runScan(text); };
  const browse = async () => {
    const dir = await openDialog({ directory: true, multiple: false, title: "Choose the folder your projects are in" }).catch(() => null);
    if (typeof dir === "string") { setFolder(dir); scanNow(dir); }
  };

  const next = async () => {
    if (busy) return;
    setErr(null);
    if (step === 0) {
      if (!looked) return;
      if (!you.trim()) { setErr("Type your name to continue."); return; }
      // the coding CLIs found are added without asking, as a tick in Settings → Coding CLIs would
      const save = clis && clisToSave(clis.listed, clis.found);
      if (save) {
        setBusy("next");
        try { setClis({ listed: await saveClis(save), found: [] }); } catch (e) { setErr(String(e)); return; } finally { setBusy(null); }
      }
    } else if (step === 1) {
      if (scanning) return;
      const typed = folder.trim();
      if (!typed) {
        asked.current++;
        shown.current = null;
        setScan(null);
        setPicked([]);
      } else if (typed !== shown.current?.typed) {
        // the folder typed isn't the one scanned: its repositories show first, and the step stays
        await runScan(typed);
        return;
      }
    } else if (step === 3 && mcp) {
      const clash = servers.find((c) => importProblem(mcp.scan, mcpPicks, mcp.existing, c.key));
      if (clash) {
        [...(body.current?.querySelectorAll("input") ?? [])].find((i) => i.getAttribute("aria-label") === `New name for ${clash.name}`)?.focus();
        return;
      }
    } else if (step === LAST) {
      await finish();
      return;
    }
    setStep(step + 1);
  };

  // Start can fail halfway, and then be pressed again: each part first looks at what is there by now.
  const finish = async () => {
    setBusy("finish");
    own.current = true;
    const now: NewProject[] = [];
    try {
      // The Software team is the first team already; another template becomes a team of its own, which gets the projects.
      const seed = template === SEED_TEMPLATE;
      if (!seed && team.current?.template !== template) team.current = { template, id: await importTeamTemplate({ builtin: template }, teamName) };
      const teamId = seed ? null : team.current!.id;
      const clients = new Map((await listClients()).map((c) => [c.name.toLowerCase(), c.id]));
      const have = (await listProjects()).map((p) => p.repoPath);
      for (const p of plan.filter((x) => !have.includes(x.repoPath))) {
        try {
          let clientId = p.client ? clients.get(p.client.toLowerCase()) ?? null : null;
          if (p.client && !clientId) {
            clientId = await saveClient(null, { name: p.client });
            clients.set(p.client.toLowerCase(), clientId);
          }
          await saveProject(null, { clientId, name: p.name, key: p.key, repoPath: p.repoPath, repoUrl: p.repoUrl, defaultBranch: p.defaultBranch, teamId });
          now.push(p);
        } catch (e) {
          throw new Error(`${p.name} couldn't be added: ${e}`);
        }
      }
      // a server an earlier Start imported is in the list by now, under the name it was given
      const imported = mcp ? (await listMcpServers()).map((s) => s.name).filter((name) => !mcp.existing.includes(name)) : [];
      const toImport = servers.map((s) => ({ key: s.key, name: mcpPicks[s.key].name.trim() })).filter((s) => !imported.includes(s.name));
      if (toImport.length) await importMcpServers(toImport);
      const chat = await finishOnboarding({ youName: you.trim(), teamName: seed ? teamName : firstTeam || teamName, agentsCli: agentsCli(rows),
        chiefFolder: readable ? scanned : null, autoMode: level === "auto", firstMessage: projects.length ? message : null });
      onDone(chat ? { page: "chat", id: chat } : { page: "board" }, chat ? undefined : noChatNote(claude));
    } catch (e) {
      // what was made stays: the next Start, its keys and the message count it in
      setAdded((a) => [...a, ...now]);
      await listProjects().then(setExisting).catch(() => {});
      setErr(e instanceof Error ? e.message : String(e));
      setBusy(null);
      own.current = false;
      // it may have failed because a terminal finished it first
      void look.current();
    }
  };

  const skip = async () => {
    setBusy("skip");
    setErr(null);
    own.current = true;
    try { await skipOnboarding(); onDone(null); } catch (e) { setErr(String(e)); setBusy(null); own.current = false; }
  };

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    // the folder's field has taken Enter by then: it scans
    if (cloud || e.defaultPrevented || e.key !== "Enter" || e.repeat || e.shiftKey || e.metaKey || e.ctrlKey || e.altKey || e.nativeEvent.isComposing) return;
    if ((e.target as HTMLElement).closest("button, a, select, textarea, summary")) return;
    e.preventDefault();
    void next();
  };

  const waiting = !!busy || (step === 0 && !looked) || (step === 1 && scanning);
  return (
    <div className="onb" onKeyDown={onKey}>
      <header className="onb-top">
        <span className="onb-logo" dangerouslySetInnerHTML={{ __html: logo }} />
        <nav aria-label="Setup steps">
          <ol className="onb-progress">
            {STEPS.map((name, i) => (
              <li key={name}>
                <button type="button" className={`onb-seg${i < step ? " done" : i === step ? " on" : ""}`} disabled={i >= step || !!busy}
                  aria-current={i === step ? "step" : undefined} aria-label={i < step ? `Back to ${name}` : `${name}, step ${i + 1} of ${STEPS.length}`}
                  title={name} onClick={() => go(i)} />
              </li>
            ))}
          </ol>
        </nav>
        <button type="button" className="btn ghost sm onb-skip" title="Open the board. You can set things up later in Settings." disabled={!!busy} onClick={() => void skip()}>
          {busy === "skip" ? "Skipping…" : "Skip setup"}
        </button>
      </header>
      <div className="onb-island">
        <div className="onb-scroll">
          {cloud ? (
          <main className="onb-col" aria-labelledby="onb-title">
            <h1 id="onb-title" ref={heading} tabIndex={-1}>{RESTORE_TITLE}</h1>
            <p className="onb-lead">{RESTORE_TEXT}</p>
            <div className="onb-body"><OnboardingCloudRestore /></div>
          </main>
          ) : (
          <main className="onb-col" key={step} aria-labelledby="onb-title">
            <p className="sr-only" id="onb-step">Step {step + 1} of {STEPS.length}</p>
            <h1 id="onb-title" ref={heading} tabIndex={-1} aria-describedby="onb-step">{TITLES[step]}</h1>
            <p className="onb-lead">{LEADS[step]}</p>
            <div className="onb-body" ref={body}>
              {step === 0 && (
                <Welcome you={you} onYou={setYou} rows={rows} loaded={!!clis} looking={!looked} claude={claude} gh={gh} onLook={() => { setErr(null); void lookForClis(); }} />
              )}
              {step === 1 && (
                <Projects folder={folder} onFolder={setFolder} onScan={() => scanNow(folder)} onBrowse={() => void browse()} scanning={scanning}
                  scan={scan} groups={groups} picked={picked} onPicked={setPicked} names={names} onNames={setNames} />
              )}
              {step === 2 && <Templates templates={templates} picked={template} onPick={setTemplate} />}
              {step === 3 && (
                <>
                  <AccessLevels picked={level} claude={claude} folder={chiefFolder} onPick={setAccess} />
                  {mcp && mcp.scan.servers.length > 0 && <Tools scan={mcp.scan} existing={mcp.existing} picks={mcpPicks} onPicks={setMcpPicks} />}
                </>
              )}
              {step === LAST && (
                <Ready you={you.trim()} projects={projects.length} clients={new Set(projects.map((p) => p.client).filter(Boolean)).size} team={teamName}
                  access={level} servers={servers.map((s) => mcpPicks[s.key].name.trim() || s.name)}
                  message={claude ? message : null} onEdit={go} disabled={!!busy} />
              )}
            </div>
          </main>
          )}
          {cloud ? (
          <footer className="onb-foot">
            <div className="onb-actions">
              <button type="button" className="btn ghost" onClick={() => setCloud(false)}><ArrowLeft className="icon" />Back</button>
            </div>
          </footer>
          ) : (
          <footer className="onb-foot">
            {err && <p className="onb-err" role="alert"><TriangleAlert className="icon" />{err}</p>}
            <div className="onb-actions">
              {step > 0 ? (
                <button type="button" className="btn ghost" disabled={!!busy} onClick={() => go(step - 1)}><ArrowLeft className="icon" />Back</button>
              ) : <span />}
              <button type="button" className="btn primary onb-next" disabled={waiting} onClick={() => void next()}>
                {step < LAST ? (busy === "next" ? "Saving…" : "Continue") : (
                  <><Sparkles className="icon" />{busy === "finish" ? "Starting…" : claude ? "Start with the Chief" : "Add my projects"}</>
                )}
              </button>
            </div>
            {step === 0 && (
              <div className="onb-cloud">
                <span>{FIRST_SCREEN_LINE}</span>
                <button type="button" className="btn sm" disabled={!!busy} onClick={() => { setErr(null); setCloud(true); }}>
                  <ArchiveRestore className="icon" />Restore from Hersir Cloud</button>
              </div>
            )}
          </footer>
          )}
        </div>
      </div>
    </div>
  );
}

/** A tick in a list: onboarding.css draws the box, and the checkbox itself stays for the keyboard and screen readers. */
function Tick({ checked, disabled, label, onChange }: { checked: boolean; disabled?: boolean; label: string; onChange: (on: boolean) => void }) {
  return (
    <>
      <input type="checkbox" className="sr-only" aria-label={label} checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span className="onb-box" aria-hidden="true"><Check className="icon" /></span>
    </>
  );
}

/** Restore from Hersir Cloud's steps, with Hersir Cloud's status read here: only once they are open. */
function OnboardingCloudRestore() {
  const { status, error, answer } = useCloud();
  if (!status) return error ? <p className="onb-err" role="alert"><TriangleAlert className="icon" />{error}</p> : <p className="onb-muted" role="status">Reaching Hersir Cloud…</p>;
  return <CloudRestore status={status} answer={answer} idPrefix="onb-cloud" />;
}

function Welcome({ you, onYou, rows, loaded, looking, claude, gh, onLook }: {
  you: string; onYou: (v: string) => void; rows: CliRow[]; loaded: boolean; looking: boolean; claude: boolean; gh: string | null; onLook: () => void;
}) {
  return (
    <>
      <div className="onb-field">
        <label htmlFor="onb-you">Your name</label>
        <input id="onb-you" className="input" value={you} spellCheck={false} autoComplete="off" onChange={(e) => onYou(e.target.value)} />
      </div>
      <section className="onb-section" aria-labelledby="onb-found">
        <h2 id="onb-found">On this computer</h2>
        {!loaded ? <p className="onb-muted" role="status">Looking…</p> : (
          <ul className="onb-list">
            {rows.map((r) => (
              <li key={r.key}><span className="nm">{r.cli.name}</span>{r.problem ? <span className="meta">{r.problem}</span> : <Found />}</li>
            ))}
            <li><span className="nm">GitHub</span>{gh ? <><span className="meta">{gh}</span><Found /></> : <span className="meta">Not connected</span>}</li>
          </ul>
        )}
        {loaded && !claude && (
          <div className="onb-missing">
            <p className="onb-note">Claude Code isn't installed yet. The Chief's chat needs it.</p>
            <a className="link-btn" href={CLAUDE_CODE_DOCS} onClick={(e) => { e.preventDefault(); openUrl(CLAUDE_CODE_DOCS).catch(() => {}); }}>
              How to install Claude Code<ExternalLink className="icon" /></a>
            <button type="button" className="btn ghost sm" disabled={looking} onClick={onLook}><RefreshCw className="icon" />{looking ? "Looking…" : "Look again"}</button>
          </div>
        )}
      </section>
    </>
  );
}
const Found = () => <span className="onb-found"><Check className="icon" /><span className="sr-only">Found</span></span>;

function Projects({ folder, onFolder, onScan, onBrowse, scanning, scan, groups, picked, onPicked, names, onNames }: {
  folder: string; onFolder: (v: string) => void; onScan: () => void; onBrowse: () => void; scanning: boolean; scan: ProjectScan | null;
  groups: RepoGroup[]; picked: string[]; onPicked: (p: string[]) => void; names: Record<string, string>; onNames: (n: Record<string, string>) => void;
}) {
  const tick = (path: string, on: boolean) => onPicked(on ? [...picked, path] : picked.filter((p) => p !== path));
  const count = scan?.repos.length ?? 0;
  return (
    <>
      <div className="onb-folder">
        <FolderOpen className="icon" />
        <input className="mono" aria-label="Projects folder" value={folder} placeholder="~/projects" spellCheck={false}
          onChange={(e) => onFolder(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); onScan(); } }} />
        <button type="button" className="btn ghost sm icon-only" aria-label="Look again" title="Look again" onClick={onScan} disabled={scanning}>
          <RefreshCw className={`icon${scanning ? " spin" : ""}`} />
        </button>
        <button type="button" className="btn sm" onClick={onBrowse}>{folder.trim() ? "Change" : "Choose"}</button>
      </div>
      {!scan && scanning && <p className="onb-muted" role="status">Looking…</p>}
      {scan && (
        <section className="onb-section" aria-labelledby="onb-repos">
          <h2 id="onb-repos">{count === 1 ? "1 repository" : `${count} repositories`}{count > 0 && <span className="right">{picksLine(groups, picked)}</span>}</h2>
          {count > 0 && (
            <div className="onb-list onb-repos">
              {groups.map((g) => (
                <div key={g.client === null ? "own" : `client ${g.key}`} className="onb-group">
                  <div className="onb-group-head">
                    {g.client === null ? <span className="nm">Your own work</span> : (
                      <input className="onb-client" value={names[g.key] ?? g.client} aria-label={`Client name for ${g.client}`} spellCheck={false}
                        onChange={(e) => onNames({ ...names, [g.key]: e.target.value })} />
                    )}
                    <span className="meta">{g.repos.filter((r) => r.project || picked.includes(r.path)).length}/{g.repos.length}</span>
                  </div>
                  <ul>
                    {g.repos.map((r) => (
                      <li key={r.path} className={r.project ? "done" : undefined}>
                        <label>
                          <Tick checked={!!r.project || picked.includes(r.path)} disabled={!!r.project} label={r.name} onChange={(on) => tick(r.path, on)} />
                          <span className="nm">{r.name}</span>
                          <span className="meta">{repoLine(r)}</span>
                        </label>
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
            </div>
          )}
          {scan.problems.map((p) => <p key={p} className="onb-note">{p}</p>)}
        </section>
      )}
    </>
  );
}

/** The template's columns as lanes, with a card or two in the ones its agents work. */
function MiniBoard({ plan }: { plan: TemplatePlan }) {
  const lanes = plan.columns.filter((c) => c.kind !== "cancelled");
  return (
    <span className="onb-board" aria-hidden="true">
      {lanes.map((c, i) => (
        <span key={c.name} className={`onb-lane k-${c.kind}`}>
          {Array.from({ length: c.agents.length ? 2 : i % 2 }).map((_, j) => <span key={j} className="onb-mini" />)}
        </span>
      ))}
    </span>
  );
}

function Option({ group, on, name, line, badge, disabled, onPick, children }: {
  group: string; on: boolean; name: string; line: string; badge?: string; disabled?: boolean; onPick: () => void; children?: ReactNode;
}) {
  return (
    <label className={`onb-option${on ? " on" : ""}${disabled ? " off" : ""}`}>
      <input type="radio" className="sr-only" name={group} checked={on} disabled={disabled} onChange={onPick} />
      <span className="onb-radio" aria-hidden="true" />
      <span className="txt">
        <span className="nm">{name}{badge && <span className="badge info">{badge}</span>}</span>
        <span className="line">{line}</span>
      </span>
      {children}
    </label>
  );
}

function Templates({ templates, picked, onPick }: { templates: Template[] | null; picked: string; onPick: (k: string) => void }) {
  if (!templates) return <p className="onb-muted" role="status">Loading…</p>;
  if (!templates.length) return <p className="onb-note">The templates couldn't be read. Your team starts as the Software team.</p>;
  return (
    <div className="onb-options" role="radiogroup" aria-label="Team templates">
      {templates.map((t) => (
        <Option key={t.key} group="onb-template" on={picked === t.key} name={t.name} line={t.description} badge={t.key === SEED_TEMPLATE ? "Recommended" : undefined}
          onPick={() => onPick(t.key)}>
          {t.plan && <MiniBoard plan={t.plan} />}
        </Option>
      ))}
    </div>
  );
}

function AccessLevels({ picked, claude, folder, onPick }: { picked: Access; claude: boolean; folder: ChiefFolder | null; onPick: (a: Access) => void }) {
  return (
    <div className="onb-options" role="radiogroup" aria-label="Agent access">
      {ACCESS.map((a) => {
        const { line, off } = accessLine(a.key, claude, folder);
        return (
          <Option key={a.key} group="onb-access" on={picked === a.key} name={a.title} line={line} badge={a.key === "careful" ? "Recommended" : undefined}
            disabled={off} onPick={() => onPick(a.key)} />
        );
      })}
    </div>
  );
}

/** Claude Code's MCP servers, each off until you switch it on. One whose name is taken asks for another, and one that
 *  Hersir has already stays as it is. */
function Tools({ scan, existing, picks, onPicks }: { scan: McpScan; existing: string[]; picks: ImportPicks; onPicks: (p: ImportPicks) => void }) {
  return (
    <section className="onb-section" aria-labelledby="onb-tools">
      <h2 id="onb-tools">Tools from Claude Code<span className="right">Optional</span></h2>
      <ul className="onb-list onb-tools">
        {scan.servers.map((c) => {
          const p = picks[c.key];
          const why = importProblem(scan, picks, existing, c.key);
          return (
            <li key={c.key} className={c.already ? "done" : undefined}>
              <label>
                <span className="nm">{c.name}</span>
                <span className="meta mono" title={serverWhere(c)}>{c.already ? "Already added" : serverWhere(c)}</span>
                <input type="checkbox" role="switch" className="sr-only" aria-label={`Use ${c.name}`} checked={p.on} disabled={c.already}
                  onChange={(e) => onPicks({ ...picks, [c.key]: { ...p, on: e.target.checked } })} />
                <span className="onb-switch" aria-hidden="true" />
              </label>
              {p.on && (c.clash || why) && (
                <div className="onb-rename">
                  <input className="input mono" aria-label={`New name for ${c.name}`} value={p.name} onChange={(e) => onPicks({ ...picks, [c.key]: { ...p, name: e.target.value } })} />
                  {why && <span className="onb-note">{why}</span>}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function Ready({ you, projects, clients, team, access, servers, message, onEdit, disabled }: {
  you: string; projects: number; clients: number; team: string; access: Access; servers: string[]; message: string | null;
  onEdit: (step: number) => void; disabled: boolean;
}) {
  const row = (key: string, value: string, step: number) => (
    <div><dt>{key}</dt><dd>{value}</dd><dd><button type="button" className="btn ghost sm" disabled={disabled} aria-label={`Edit ${key.toLowerCase()}`} onClick={() => onEdit(step)}>Edit</button></dd></div>
  );
  const count = projects === 0 ? "None yet" : `${projects} ${projects === 1 ? "project" : "projects"}${clients ? `, ${clients} ${clients === 1 ? "client" : "clients"}` : ""}`;
  return (
    <>
      <dl className="onb-list onb-summary">
        {row("Name", you, 0)}
        {row("Projects", count, 1)}
        {row("Team", team, 2)}
        {row("Access", ACCESS.find((a) => a.key === access)!.title, 3)}
        {row("Tools", servers.length ? servers.join(", ") : "None", 3)}
      </dl>
      {message && (
        <details className="onb-msg">
          <summary>Message to the Chief<ChevronDown className="icon" /></summary>
          <p>{message}</p>
        </details>
      )}
    </>
  );
}
