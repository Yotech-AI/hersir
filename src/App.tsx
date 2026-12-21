import { lazy, startTransition, Suspense, useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { TriangleAlert, X } from "lucide-react";
import { appInfo, exitApp, getDoc, getTask, getTeam, listRuns, saveDoc, updateTask, listClients, listProjects, listTasks, selftestReport, tourStill, tourSteps, youId } from "./api";
import { go, href, inWindow, useRoute, type Route } from "./router";
import type { AppInfo } from "./types";
import { Sidebar } from "./components/Sidebar";
import { SidebarToolbar } from "./components/SidebarToolbar";
import { CommandPalette } from "./components/CommandPalette";
import { SEARCH_EVENT } from "./lib/palette";
import { CloseGuard } from "./components/CloseGuard";
import { UnexpectedEnd } from "./components/UnexpectedEnd";
import { ChatPage } from "./pages/ChatPage";
import { DrawerHost, type DrawerReq } from "./lib/drawers";
import { appearanceOf, setAppearance, toggleDensity, toggleTheme } from "./lib/appearance";
import { startTerminals } from "./lib/terminals";
import { isSidebarKey, useSidebarClosed } from "./lib/sidebar";
import { watchAway } from "./lib/windowFocus";
import { dismissHostError, leaveBand, startHosts, useWorkspace } from "./lib/hosts";
import { editorElsewhere, isReachable, terminalElsewhere } from "./lib/remote";
import { HostBand, HostOffline, HostOnly } from "./components/HostOffline";
import { isSettingsKey } from "./lib/settingsWindow";
import { PairRequests } from "./components/PairRequest";
import { teamsHere, useTeams } from "./lib/useTeams";
// GA-328: Add a computer opens from the offline page of a removed device (HT-43: Settings → Hersir Cloud → Computers has
// its own)
const AddComputer = lazy(() => import("./components/AddComputer").then((m) => ({ default: m.AddComputer })));

// GA-178, HT-35: Hersir opens on the chat (ChatPage, imported above, so it draws at once); every other page, the board
// (TasksPage) too, loads when it is first opened.
const TasksPage = lazy(() => import("./pages/TasksPage").then((m) => ({ default: m.TasksPage })));
const Placeholder = lazy(() => import("./pages/Placeholder").then((m) => ({ default: m.Placeholder })));
const ClientsPage = lazy(() => import("./pages/ClientsPage").then((m) => ({ default: m.ClientsPage })));
const ClientPage = lazy(() => import("./pages/ClientPage").then((m) => ({ default: m.ClientPage })));
const ProjectsPage = lazy(() => import("./pages/ProjectsPage").then((m) => ({ default: m.ProjectsPage })));
const ProjectPage = lazy(() => import("./pages/ProjectPage").then((m) => ({ default: m.ProjectPage })));
const DocsPage = lazy(() => import("./pages/DocsPage").then((m) => ({ default: m.DocsPage })));
const TaskPage = lazy(() => import("./pages/TaskPage").then((m) => ({ default: m.TaskPage })));
const DocPage = lazy(() => import("./pages/DocPage").then((m) => ({ default: m.DocPage })));
const TeamPage = lazy(() => import("./pages/TeamPage").then((m) => ({ default: m.TeamPage })));
const AgentPage = lazy(() => import("./pages/AgentPage").then((m) => ({ default: m.AgentPage })));
const MemoryPage = lazy(() => import("./pages/MemoryPage").then((m) => ({ default: m.MemoryPage })));
const EditorPage = lazy(() => import("./pages/EditorPage").then((m) => ({ default: m.EditorPage })));
const TerminalPage = lazy(() => import("./pages/TerminalPage").then((m) => ({ default: m.TerminalPage })));
// GA-389: Settings, Usage and Users open in the Settings window, over the page you were on
const SettingsWindow = lazy(() => import("./components/SettingsWindow").then((m) => ({ default: m.SettingsWindow })));
// HT-171: Teams' notices (you were removed, you're a viewer now), loaded only while one waits
const TeamsNotices = lazy(() => import("./components/teams/TeamsNotices").then((m) => ({ default: m.TeamsNotices })));
/** HT-171: where Teams' notices show, above the page; nothing with TEAMS_ON off or while none waits. Its own part, so a change
 *  of the Teams store draws only it. */
function TeamsNoticesSlot() {
  const t = useTeams();
  return teamsHere() && t.notices.length > 0 ? <Suspense fallback={null}><TeamsNotices /></Suspense> : null;
}
// GA-164: only a new install's first start shows it
const OnboardingPage = lazy(() => import("./pages/OnboardingPage").then((m) => ({ default: m.OnboardingPage })));

/** `onboarding`: the first start's onboarding waits (main.tsx asks before anything is drawn). It shows instead of the app
 *  until it is finished or skipped; without it Gizai opens as it always did. */
export default function App({ onboarding = false }: { onboarding?: boolean }) {
  const route = useRoute();
  // GA-389: the Settings window's addresses (#/settings, #/usage, #/users) open it over the page you were on, which stays as
  // it was behind it, with its own address kept for when the window closes. Hersir started at one of them shows it over the
  // chat (HT-35), and closing it shows the chat.
  const behind = useRef<{ route: Route; hash: string }>(inWindow(route) ? { route: { page: "chat" }, hash: href({ page: "chat" }) } : { route, hash: window.location.hash || href(route) });
  if (!inWindow(route) && behind.current.route !== route) behind.current = { route, hash: window.location.hash || href(route) };
  const page = inWindow(route) ? behind.current.route : route;
  /** Close, Escape or a click on the dimmed app: back to the page under the window, with its address. */
  const closeWindow = useCallback(() => { window.location.hash = behind.current.hash; }, []);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [palette, setPalette] = useState(false);
  const [drawer, setDrawer] = useState<DrawerReq | null>(null);
  const [setup, setSetup] = useState(onboarding);
  /** Why finishing the onboarding opened no Team Lead chat, above the page until it is closed. */
  const [note, setNote] = useState<string | null>(null);
  // GA-291: the sidebar closes to a small toolbar at the top left (kept on this computer); the toolbar's width, so the
  // page's top bar starts after it. HT-24: it starts closed, the toolbar one menu button; open is what is kept.
  const [sideClosed, setSideClosed] = useSidebarClosed();
  const [toolsWidth, setToolsWidth] = useState(0);
  const sideFocus = useRef(false);
  /** Closes or opens the sidebar. When the focus was in what goes (the sidebar or the toolbar), it moves to the button
   *  that brings it back (Show sidebar or Close sidebar), so it isn't lost; else it stays where it was. */
  const sideTo = useCallback((next: boolean | ((was: boolean) => boolean)) => {
    sideFocus.current = !!(document.activeElement as Element | null)?.closest?.(".side, .side-tools");
    setSideClosed(next);
  }, [setSideClosed]);
  useEffect(() => {
    if (!sideFocus.current) return;
    sideFocus.current = false;
    document.querySelector<HTMLElement>("[data-side-toggle]")?.focus();
  }, [sideClosed]);

  // the open terminals and their views live as long as the window, not a page (GA-135)
  useEffect(() => { startTerminals(); }, []);
  useEffect(() => watchAway(), []);

  // GA-328: the window's workspace, this computer's or another computer's (lib/hosts.ts); a page left open on a host
  // that went offline keeps its band until you go on
  const ws = useWorkspace();
  const [addComputer, setAddComputer] = useState(false);
  useEffect(() => { startHosts(); }, []);
  useEffect(() => { leaveBand(); }, [route]);
  // a drawer of the last host's (an agent, a card) closes when the window moves to another host
  const lastHost = useRef(ws.selected);
  useEffect(() => {
    if (lastHost.current !== null && lastHost.current !== ws.selected) setDrawer(null);
    lastHost.current = ws.selected;
  }, [ws.selected]);
  // GA-374: you on the computer the window shows. app_info stays this computer's (forward.rs), so on another computer's
  // workspace its you_id is this computer's person, and what waits for you would miss its cards in Review and
  // Deploy that wait for you there. you_id goes to the computer the window shows: it is read again each time the workspace
  // changes (once host_select has answered, and when that computer is back), for that computer only.
  const [shownYou, setShownYou] = useState<{ host: string | null; id: string } | null>(null);
  useEffect(() => {
    if (ws.switching) return;
    const host = ws.selected;
    let live = true;
    youId().then((id) => { if (live) setShownYou({ host, id: typeof id === "string" ? id : "" }); })
      .catch(() => { if (live) setShownYou({ host, id: "" }); });
    return () => { live = false; };
  }, [ws.selected, ws.switching, ws.epoch]);
  // this computer's own until the shown computer has answered, never another computer's
  const you = shownYou && shownYou.host === ws.selected && shownYou.id ? shownYou.id : ws.remote ? "" : info?.you_id ?? "";

  useEffect(() => {
    // The theme and density are on <html> already (main.tsx); t and d switch them, like Settings → Appearance.
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return; // handled by an editor (Ctrl+K makes a link there)
      if (document.querySelector(".onb")) return; // the first start's onboarding, without the app's keys (GA-164)
      // Ctrl+\ (Cmd+\ on macOS) closes and opens the sidebar from any page (GA-291); in a terminal it is the shell's (its
      // quit signal), as Ctrl+B is there: xterm.js takes it first, and Cmd+\ there stays the terminal's too
      if (isSidebarKey(e)) {
        if ((e.target as Element | null)?.closest?.(".xterm")) return;
        e.preventDefault();
        sideTo((was) => !was);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); setPalette((p) => !p); return; }
      // Ctrl+, (Cmd+, on macOS): the Settings window at Settings → General (GA-389)
      if (isSettingsKey(e)) { e.preventDefault(); go({ page: "settings", id: "general" }); return; }
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, select, [contenteditable], .cm-editor") || e.ctrlKey || e.metaKey || e.altKey) return;
      // HT-14: N makes nothing any more; the Chief makes cards (Ask the Chief for a card on a project's tasks)
      if (e.key === "t") toggleTheme(); // dark is the default
      if (e.key === "d") toggleDensity();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [sideTo]);

  // HT-28: the search icon in the chat's top bar opens the search, as Ctrl+K does
  useEffect(() => {
    const on = () => setPalette(true);
    window.addEventListener(SEARCH_EVENT, on);
    return () => window.removeEventListener(SEARCH_EVENT, on);
  }, []);

  useEffect(() => {
    appInfo()
      .then(async (i) => {
        setInfo(i);
        if (i.start_route) window.location.hash = `#/${i.start_route}`;
        // Dev hook for headless screenshots: GIZAI_SELFTEST_MODE=open:<drawer kind> opens that drawer.
        const kind = i.selftest_mode?.startsWith("open:") ? i.selftest_mode.slice(5) : null;
        if (kind === "project" || kind === "client" || kind === "person") setDrawer({ kind });
        if (kind === "agent-lead") setDrawer({ kind: "agent", preset: { name: "Chief", role: "lead", chat: true } });
        if (i.selftest_mode === "theme:light") document.documentElement.dataset.theme = "light";
        // GIZAI_SELFTEST_MODE=appearance:chat=20,ui=16.5,docs=20,font=inter,theme=light[;<step>…]: Settings → Appearance for
        // this start only (not kept), then the steps, as below.
        let steps: string[] = [];
        if (i.selftest_mode?.startsWith("appearance:")) {
          const [spec = "", ...then] = i.selftest_mode.slice(11).split(";");
          setAppearance(appearanceOf(spec), false);
          steps = then;
        }
        // GIZAI_SELFTEST_MODE=steps:<step>;<step>…: a step "#/route" goes there, any other step clicks that CSS selector;
        // runSteps has the rest (the product tour's named clicks and stills, GA-148).
        if (i.selftest_mode?.startsWith("steps:")) steps = i.selftest_mode.slice(6).split(";");
        // GA-178: the self-test's code loads only in a test run, before its first step or probe; a normal start never loads it.
        if (steps.length) {
          const { runSteps } = await import("./selftest");
          await runSteps(steps, { still: tourStill, report: tourSteps });
        }
        document.body.dataset.ready = "1";
        if (i.selftest) {
          // HT-24: the sidebar starts closed, but the self-test's probes read its rows: a self-test start opens it
          setSideClosed(false);
          // GA-188: GIZAI_SELFTEST_MODE=perf:<scenario> [ids] (scripts/perf.sh): the benchmark harness's probe and nothing
          // else, so the counter (lib/perf.ts) sees only what the app itself asks.
          if (i.selftest_mode?.startsWith("perf:")) {
            const { perfProbe } = await import("./selftest");
            const perf = await perfProbe(i.selftest_mode.slice(5));
            await selftestReport({ ready: true, errors: perf.errors.map((e) => `perf ${perf.scenario}: ${e}`), version: i.version, perf });
            await exitApp(0);
            return;
          }
          const { appearanceProbe, boardSummaryProbe, changesProbe, chatArchiveProbe, chatDraftProbe, chatProbe, closeSaveProbe, coordinatorsProbe, docProbe, dragProbe, editorProbe, memoryEmptyProbe, memoryProbe, pasteProbe, reviewBlockProbe, runProbe, screenshotsProbe, teamProbe, terminalProbe, usageProbe, waitingHideProbe } = await import("./selftest");
          // GA-122: GIZAI_SELFTEST_MODE=close-save:<step> on route doc/<id> or memory/<id> (scripts/close-save-test.sh): the
          // probe types in the editor and reports; the script quits Gizai from outside, so the page doesn't.
          if (i.selftest_mode?.startsWith("close-save:")) {
            const docId = decodeURIComponent((i.start_route ?? "").replace(/^(doc|memory)\//, ""));
            await closeSaveProbe(i.selftest_mode.slice(11), docId, { getDoc, report: selftestReport });
            return;
          }
          const errors: string[] = [];
          const probe = async <X,>(name: string, f: () => Promise<X>) => { try { return await f(); } catch (err) { errors.push(`${name}: ${err}`); return null; } };
          const team = await probe("getTeam", () => getTeam());
          const clients = await probe("listClients", () => listClients());
          const projects = await probe("listProjects", () => listProjects());
          const tasks = await probe("listTasks", () => listTasks());
          await new Promise((r) => setTimeout(r, 300));
          // the sidebar, or with it closed (GA-291, kept on this computer) the closed sidebar's toolbar in its place (GA-300)
          if (!document.querySelector(".side .nav-item, .side-tools .tool")) errors.push("sidebar did not render");
          let drag: Awaited<ReturnType<typeof dragProbe>> | undefined;
          if (i.start_route === "board") {
            drag = await dragProbe();
            if (!drag.moved) errors.push(`drag probe: ${JSON.stringify(drag)}`);
          }
          let editor: Awaited<ReturnType<typeof editorProbe>> | undefined;
          let run: Awaited<ReturnType<typeof runProbe>> | undefined;
          // GA-112: GIZAI_SELFTEST_MODE=changes-a:<ids> or changes-b:<ids> (prep_changes' cards) on a task route
          let changes: Awaited<ReturnType<typeof changesProbe>> | undefined;
          // GA-185: GIZAI_SELFTEST_MODE=screenshots:<ids> (prep_screenshots' card and runs) on route task/<card>/screenshots
          let screenshots: Awaited<ReturnType<typeof screenshotsProbe>> | undefined;
          if (i.start_route?.startsWith("task/") && /^changes-[ab]:/.test(i.selftest_mode ?? "")) {
            const [kind, list = ""] = i.selftest_mode!.split(":");
            changes = await changesProbe(kind === "changes-a" ? "a" : "b", list.trim().split(/\s+/));
            if (!changes.ok) errors.push(`changes probe: ${JSON.stringify(changes)}`);
          } else if (i.start_route?.startsWith("task/") && i.selftest_mode?.startsWith("screenshots:")) {
            screenshots = await screenshotsProbe(i.selftest_mode.slice(12).trim().split(/\s+/));
            if (!screenshots.ok) errors.push(`screenshots probe: ${JSON.stringify(screenshots)}`);
          } else if (i.start_route?.startsWith("task/") && i.selftest_mode === "run") {
            run = await runProbe(i.start_route.slice(5), {
              getTask,
              clearHang: async (id) => { const t = await getTask(id); await updateTask(id, { descriptionMd: t.descriptionMd.replace("FAKE_HANG", "").trim() }); },
              lastRunStatus: async (id) => (await listRuns(id))[0]?.status,
            });
            if (!run.ok) errors.push(`run probe: ${JSON.stringify(run)}`);
          } else if (i.start_route?.startsWith("task/")) {
            editor = await editorProbe(i.start_route.slice(5), async (id) => (await getTask(id)).descriptionMd);
            if (!editor.saved || !editor.editor_closed) errors.push(`editor probe: ${JSON.stringify(editor)}`);
          }
          let doc: Awaited<ReturnType<typeof docProbe>> | undefined;
          if (i.start_route?.startsWith("doc/")) {
            doc = await docProbe(i.start_route.slice(4), { getDoc, saveDoc });
            if (!doc.ok) errors.push(`doc probe: ${JSON.stringify(doc)}`);
          }
          let chat: Awaited<ReturnType<typeof chatProbe>> | undefined;
          if (i.start_route === "chat" && i.selftest_mode === "chat") {
            chat = await chatProbe(async () => (await listTasks()).map((t) => t.title));
            if (!chat.ok) errors.push(`chat probe: ${JSON.stringify(chat)}`);
          }
          let teamUi: Awaited<ReturnType<typeof teamProbe>> | undefined;
          if (i.start_route === "team") {
            teamUi = await teamProbe(() => getTeam());
            if (!teamUi.ok) errors.push(`team probe: ${JSON.stringify(teamUi)}`);
          }
          let usage: Awaited<ReturnType<typeof usageProbe>> | undefined;
          if (i.start_route === "usage") {
            usage = await usageProbe();
            if (!usage.ok) errors.push(`usage probe: ${JSON.stringify(usage)}`);
          }
          let chats: Awaited<ReturnType<typeof chatArchiveProbe>> | undefined;
          if (i.start_route === "chat" && i.selftest_mode === "archive") {
            chats = await chatArchiveProbe();
            if (!chats.ok) errors.push(`chat archive probe: ${JSON.stringify(chats)}`);
          }
          // HT-48: GIZAI_SELFTEST_MODE=coordinators on route chat (prep_coordinators' data): the Coordinators on screen
          let coordinators: Awaited<ReturnType<typeof coordinatorsProbe>> | undefined;
          if (i.start_route === "chat" && i.selftest_mode === "coordinators") {
            coordinators = await coordinatorsProbe();
            if (!coordinators.ok) errors.push(`coordinators probe: ${JSON.stringify(coordinators)}`);
          }
          // HT-73: GIZAI_SELFTEST_MODE=board-summary on route chat (prep_board_summary's data): the summary of the boards in the
          // quiet main chat, with a still of it in dark and in light (GZ_SHOTS in scripts/smoke-cage.sh)
          let boardSummary: Awaited<ReturnType<typeof boardSummaryProbe>> | undefined;
          if (i.start_route === "chat" && i.selftest_mode === "board-summary") {
            boardSummary = await boardSummaryProbe();
            if (!boardSummary.ok) errors.push(`board summary probe: ${JSON.stringify(boardSummary)}`);
          }
          // HT-84: GIZAI_SELFTEST_MODE=review-block on route chat (prep_review_block's data): the cards to review
          // as one block, with a still of it in dark and in light (GZ_SHOTS in scripts/smoke-cage.sh)
          let reviewBlock: Awaited<ReturnType<typeof reviewBlockProbe>> | undefined;
          if (i.start_route === "chat" && i.selftest_mode === "review-block") {
            reviewBlock = await reviewBlockProbe();
            if (!reviewBlock.ok) errors.push(`review block: ${JSON.stringify(reviewBlock)}`);
          }
          // HT-112: GIZAI_SELFTEST_MODE=batch on route board/project/<Shop> (prep_batch's data): a batch's cards together under
          // its name and state, which follows two merges into the feature branch, with stills (GZ_SHOTS in scripts/smoke-cage.sh).
          // Its probe is read only on this start, so a self-test without it (AppStart.test's) still runs the others.
          let batch: Awaited<ReturnType<typeof import("./selftest").batchProbe>> | undefined;
          if (i.start_route?.startsWith("board/") && i.selftest_mode === "batch") {
            const { batchProbe } = await import("./selftest");
            batch = await batchProbe();
            if (!batch.ok) errors.push(`batch probe: ${JSON.stringify(batch)}`);
          }
          // HT-106: GIZAI_SELFTEST_MODE=acp-chat on route chat (prep_acp_chat's data): the Chief answers on an Other that speaks
          // ACP (the fake), its pill greys a plain-text Other with its reason, and Settings shows both forms. Read only on this start.
          let acpChat: Awaited<ReturnType<typeof import("./selftest").acpChatProbe>> | undefined;
          if (i.start_route === "chat" && i.selftest_mode === "acp-chat") {
            const { acpChatProbe } = await import("./selftest");
            acpChat = await acpChatProbe();
            if (!acpChat.ok) errors.push(`acp chat probe: ${JSON.stringify(acpChat)}`);
          }
          // HT-62: GIZAI_SELFTEST_MODE=waiting-hide-a, then waiting-hide-b after a restart, on route chat (prep_chats' data)
          let waitingHide: Awaited<ReturnType<typeof waitingHideProbe>> | undefined;
          if (i.start_route === "chat" && (i.selftest_mode === "waiting-hide-a" || i.selftest_mode === "waiting-hide-b")) {
            waitingHide = await waitingHideProbe(i.selftest_mode === "waiting-hide-b" ? "b" : "a");
            if (!waitingHide.ok) errors.push(`waiting hide probe: ${JSON.stringify(waitingHide)}`);
          }
          // HT-85: GIZAI_SELFTEST_MODE=draft-a, then draft-b after a restart, on route chat (prep_chats' data)
          let chatDraft: Awaited<ReturnType<typeof chatDraftProbe>> | undefined;
          if (i.start_route === "chat" && (i.selftest_mode === "draft-a" || i.selftest_mode === "draft-b")) {
            chatDraft = await chatDraftProbe(i.selftest_mode === "draft-b" ? "b" : "a");
            if (!chatDraft.ok) errors.push(`chat draft probe: ${JSON.stringify(chatDraft)}`);
          }
          let appearance: Awaited<ReturnType<typeof appearanceProbe>> | undefined;
          if (i.start_route === "settings/appearance" && (i.selftest_mode === "appearance-set" || i.selftest_mode === "appearance-kept")) {
            appearance = await appearanceProbe(i.selftest_mode === "appearance-kept" ? "kept" : "set");
            if (!appearance.ok) errors.push(`appearance probe: ${JSON.stringify(appearance)}`);
          }
          // GA-68: GIZAI_SELFTEST_MODE=memory:<agent id> on route memory/<note id> (prep_memory's notes); memory-empty on
          // route memory/shared (the demo data: no agents, no notes).
          let memory: Awaited<ReturnType<typeof memoryProbe>> | Awaited<ReturnType<typeof memoryEmptyProbe>> | undefined;
          if (i.start_route?.startsWith("memory/") && i.selftest_mode?.startsWith("memory:")) {
            memory = await memoryProbe(decodeURIComponent(i.start_route.slice(7)), i.selftest_mode.slice(7));
            if (!memory.ok) errors.push(`memory probe: ${JSON.stringify(memory)}`);
          }
          if (i.start_route === "memory/shared" && i.selftest_mode === "memory-empty") {
            memory = await memoryEmptyProbe();
            if (!memory.ok) errors.push(`memory empty probe: ${JSON.stringify(memory)}`);
          }
          // GA-135: GIZAI_SELFTEST_MODE=terminal:<folder> on route terminal: a terminal in that folder (see terminalProbe)
          let terminal: Awaited<ReturnType<typeof terminalProbe>> | undefined;
          if (i.start_route === "terminal" && i.selftest_mode?.startsWith("terminal:")) {
            terminal = await terminalProbe(i.selftest_mode.slice(9));
            if (!terminal.ok) errors.push(`terminal probe: ${JSON.stringify(terminal)}`);
          }
          // GA-222 (Linux): GIZAI_SELFTEST_MODE=paste on route projects: the paste guard's step (see pasteProbe)
          let paste: Awaited<ReturnType<typeof pasteProbe>> | undefined;
          if (i.selftest_mode === "paste") {
            paste = await pasteProbe();
            if (!paste.ok) errors.push(`paste probe: ${JSON.stringify(paste)}`);
          }
          await selftestReport({ ready: true, errors, version: i.version, columns: team?.states.length, clients: clients?.length, projects: projects?.length, tasks: tasks?.length, drag, editor, doc, team: teamUi, run, chat, usage, chats, coordinators, board_summary: boardSummary, review_block: reviewBlock, batch, acp_chat: acpChat, waiting_hide: waitingHide, chat_draft: chatDraft, appearance, memory, changes, screenshots, terminal, paste });
          await exitApp(0);
        }
      })
      .catch((e) => setError(String(e)));
  }, []);

  // The onboarding is finished or skipped: the app opens on `to` (the chat it started, or the board), or on the page it
  // would open anyway. useRoute applies the new hash in a transition; the onboarding goes in that same one, so the page you
  // had before (the chat) doesn't show for a moment first.
  const leave = (to: Route | null, why?: string) => {
    setNote(why ?? null);
    const done = () => startTransition(() => setSetup(false));
    const hash = to ? href(to) : null;
    if (hash && window.location.hash !== hash) {
      window.addEventListener("hashchange", done, { once: true });
      window.location.hash = hash;
    } else done();
  };
  if (setup) {
    return (
      <Suspense fallback={null}>
        <OnboardingPage onDone={leave} />
      </Suspense>
    );
  }

  // Another computer that can't be used now shows its offline page in the page island, never its data; one that went
  // offline while its page was open keeps the page, grayed and taking no clicks, under the band (3.11)
  const shown = ws.shown;
  const cut = ws.remote && !!shown && !isReachable(shown.state);
  const band = cut && shown && ws.went?.hostId === shown.id ? ws.went : null;
  return (
    // a new workspace (another host, or the host back) draws every screen again, so none shows the last host's data
    <DrawerHost key={`${ws.selected ?? ""}:${ws.epoch}`} request={drawer} setRequest={setDrawer}>
      {/* the window (design/islands): the sidebar and the page as islands on the background's gradient */}
      {/* closed (GA-291), the sidebar island goes and the toolbar sits at the top left, in the top bar's row (app.css) */}
      <div className={`app${sideClosed ? " side-closed" : ""}`} style={sideClosed ? { "--side-tools": `${toolsWidth}px` } as CSSProperties : undefined}>
        {sideClosed
          ? <SidebarToolbar onShow={() => sideTo(false)} onWidth={setToolsWidth} />
          : <Sidebar youId={you} dataLabel={info?.data_label} dataDir={info?.data_dir} route={page} onClose={() => sideTo(true)} />}
        {/* the page's top bar sits on the background over the island (app.css: .page-island .topbar) */}
        <main className="main">{band && shown && <HostBand host={shown} at={band.at} />}<div className={`page-island${band ? " host-gone" : ""}`} inert={band ? true : undefined}>
          {error && <div className="error-banner">{error}</div>}
          {ws.error && (
            <div className="error-banner" role="alert"><span>{ws.error}</span>
              <button type="button" className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={dismissHostError}><X className="icon" /></button></div>
          )}
          {note && (
            <div className="warn-banner" role="status"><TriangleAlert className="icon" /><span>{note}</span>
              <button type="button" className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={() => setNote(null)}><X className="icon" /></button></div>
          )}
          {/* after a Hersir that ended without quitting, its log, until it is dismissed (GA-282) */}
          <UnexpectedEnd />
          <TeamsNoticesSlot />
          {/* while a page's code loads the first time, the page area stays empty (no spinner); useRoute's transition keeps
              the page you came from until the next one is ready (GA-178) */}
          {ws.switching ? null : cut && shown && !band ? (
            <HostOffline host={shown} marked={page.page === "project" ? page.id : page.project} onAddComputer={() => setAddComputer(true)} />
          ) : (
          <Suspense fallback={null}>
            {/* #/waiting is the web app's place on a phone (HT-146): here Waiting for you is at the chat's end */}
            {page.page === "chat" || page.page === "chats" || page.page === "waiting" ? <ChatPage id={page.id} item={page.item} at={page.at} archive={page.page === "chats"} youId={you} />
              : page.page === "tasks" || page.page === "board" ? <TasksPage key={page.page} initialView={page.page === "board" ? "board" : undefined} project={page.project} />
              : page.page === "task" && page.id ? <TaskPage key={page.id} id={page.id} view={page.view === "changes" || page.view === "screenshots" ? page.view : "card"} run={page.run} youId={you} />
              : page.page === "doc" && page.id ? <DocPage key={page.id} id={page.id} />
              : page.page === "agent" && page.id ? <AgentPage key={page.id} id={page.id} />
              : page.page === "team" ? <TeamPage />
              : page.page === "clients" ? <ClientsPage />
              : page.page === "client" && page.id ? <ClientPage key={page.id} id={page.id} />
              : page.page === "memory" ? <MemoryPage route={page} youId={you} />
              // the editor and the terminal work on the host itself (3.12, C7)
              : page.page === "editor" ? (ws.remote && shown ? <HostOnly title="Editor" text={editorElsewhere(shown.name)} /> : <EditorPage id={page.id} youId={you} />)
              : page.page === "terminal" ? (ws.remote && shown ? <HostOnly title="Terminal" text={terminalElsewhere(shown.name)} /> : <TerminalPage id={page.id} youId={you} />)
              : page.page === "projects" ? <ProjectsPage />
              : page.page === "project" && page.id ? <ProjectPage key={page.id} id={page.id} view={page.view === "time" || page.view === "overview" ? page.view : undefined} />
              : page.page === "devdocs" && page.id ? <DocsPage key={page.id} id={page.id} docs={page.docs} />
              : <Placeholder route={page} info={info} />}
          </Suspense>
          )}
        </div></main>
        {/* GA-389: the Settings window, over the page; HT-43: also over another computer's offline page, where it shows
            Computers (the chip opens it there) and each other tab says that computer can't be reached */}
        {inWindow(route) && !ws.switching && <Suspense fallback={null}><SettingsWindow route={route} onClose={closeWindow} /></Suspense>}
        <CommandPalette open={palette} onClose={() => setPalette(false)} />
        <CloseGuard />
        {/* HT-148: a signed-in phone asks this computer to add it: the window asks by itself, over any page */}
        <PairRequests host={ws.own?.name ?? "this computer"} />
        {addComputer && <Suspense fallback={null}><AddComputer onClose={() => setAddComputer(false)} /></Suspense>}
      </div>
    </DrawerHost>
  );
}
