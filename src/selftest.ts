// Self-test probes, used only when Gizai runs with GIZAI_SELFTEST (headless cage, test data).
import { EditorView } from "@codemirror/view";
import { getChunks, getOriginalDoc } from "@codemirror/merge";
import { emit } from "@tauri-apps/api/event";
import { createElement } from "react";
import { createRoot } from "react-dom/client";
import type { Terminal } from "@xterm/xterm";
import { appInfo, archiveTask, chatClis, chatMessages, checkPullRequest, checkTeamExport, editorFolders, editorRead, getTask, getTeam as teamById, listChatThreads, listComments, listDocs, listLabels, listProjects, listTasks, listTeams, mainChat, memoryNotes, memorySize, previewTeamTemplate, readClipboardText, runsOnDefaults, selftestPanic, selftestPaste, setAgentStatus, terminalClose, terminalInput, terminalList, terminalOpen, tourStill, updateTask } from "./api";
import { isMac } from "./lib/keys";
import { periodDays } from "./lib/usage";
import { getAppearance, resetAppearance, setAppearance } from "./lib/appearance";
import { hardwareWebgl2, probeView, setWebglAllowed, showIn } from "./lib/terminals";
import { OPENED_AT_KEY, OPENED_KEY, TABS_KEY, forgetFolder, openedAtOf, openedOf, rememberFolder } from "./lib/editor";
import { openProjectsTab } from "./lib/chatSide";
import { FOLLOW_NEAR } from "./components/chat/useFollow";
import { shotUrlCount } from "./lib/shotUrls";
import { tellMain } from "./lib/behind";
import { boardDrawn, perfCalls, perfCount, perfFirst, perfFrames, perfHeard, perfOn } from "./lib/perf";
import { graphProbe } from "./components/memory/GraphCanvas";
import { TerminalView } from "./components/terminal/TerminalView";
import { boardOrder } from "./lib/columns";
import { roleLabel } from "./lib/agents";
import { pickTeam } from "./lib/team";
import { PAUSED_LINE, kindWord } from "./components/TeamTemplate";
import type { FolderMain, MemorySize, Team, TemplatePlan } from "./types";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const nextFrame = () => new Promise((r) => requestAnimationFrame(() => r(null)));

function pe(type: string, x: number, y: number) {
  return new PointerEvent(type, {
    bubbles: true, cancelable: true, composed: true, pointerId: 1, pointerType: "mouse", isPrimary: true,
    button: 0, buttons: type === "pointerup" ? 0 : 1, clientX: x, clientY: y,
  });
}

async function waitFor<T>(f: () => T | null | undefined, ms = 5000): Promise<T | null> {
  const t0 = performance.now();
  while (performance.now() - t0 < ms) { const v = f(); if (v) return v; await sleep(50); }
  return null;
}

/** Drags the first "To do" card into "In progress" the way a mouse would, then reads the task back. */
export async function dragProbe(from = "To do", to = "In progress") {
  const card = await waitFor(() => document.querySelector(`[data-col="${from}"] .card`) as HTMLElement | null);
  const target = document.querySelector(`[data-col="${to}"] .col-body`) as HTMLElement | null;
  if (!card || !target) return { moved: false, error: `no card in ${from} or no ${to} column` };
  // HT-42 QA (Figma hersir-slim, frame 23 Board): the board's controls are in the top bar (the project select, Board | List,
  // .board-tools; no island toolbar of GA-293), and the columns are lanes 12px in from the page's left and 4px under the
  // top bar: at least 192 wide at the default size (HT-75: the open columns share the board's width), 8 apart, strip (side)
  // with radius 10 and padding 8, a head 28 high in sentence case. Checked before the drag; a miss makes the probe fail with
  // what it saw in `island`.
  const island = (() => {
    const page = document.querySelector(".main > .page-island"), top = document.querySelector(".page-island .topbar.board-top"), cols = [...document.querySelectorAll(".board > .col:not(.rail)")];
    const col = cols[0], head = col?.querySelector(".col-head");
    if (!page || !top || !col || !head) return { ok: false, error: `no ${!page ? "page island" : !top ? "board top bar" : "column"}` };
    const p = page.getBoundingClientRect(), b = top.getBoundingClientRect(), c = col.getBoundingClientRect(), cs = getComputedStyle(col), hs = getComputedStyle(head.querySelector(".name") ?? head);
    const lane = document.createElement("div");
    lane.style.cssText = "position:fixed;left:-20px;top:0;width:4px;height:4px;background:var(--side)";
    document.body.appendChild(lane);
    const side = getComputedStyle(lane).backgroundColor;
    lane.remove();
    const first = document.querySelector(".board > .col");
    const second = cols[1]?.getBoundingClientRect();
    const seen = { old_toolbar: !!document.querySelector(".island-toolbar"), select: !!top.querySelector(".proj-select"), views: [...top.querySelectorAll(".view-seg button")].map((x) => (x.textContent ?? "").trim()),
      tools: !!top.querySelector(".board-tools"), first_in: Math.round((first!.getBoundingClientRect().left - p.left) * 10) / 10, col_under: Math.round((c.top - b.bottom) * 10) / 10,
      col_w: Math.round(c.width * 10) / 10, gap: second ? Math.round((second.left - c.right) * 10) / 10 : null, col_bg: cs.backgroundColor, side, radius: cs.borderTopLeftRadius, pad: cs.paddingTop,
      head_h: Math.round(head.getBoundingClientRect().height * 10) / 10, caps: hs.textTransform, spacing: hs.letterSpacing };
    const ok = !seen.old_toolbar && seen.select && seen.tools && JSON.stringify(seen.views) === JSON.stringify(["Board", "List"]) && Math.abs(seen.first_in - 12) <= 0.6
      && Math.abs(seen.col_under - 4) <= 0.6 && seen.col_w >= 192 - 0.6 && (seen.gap == null || Math.abs(seen.gap - 8) <= 0.6) && seen.col_bg === seen.side
      && seen.radius === "10px" && seen.pad === "8px" && Math.abs(seen.head_h - 28) <= 0.6 && seen.caps === "none" && (seen.spacing === "normal" || seen.spacing === "0px");
    return { ok, ...seen };
  })();
  if (!island.ok) return { moved: false, error: "the board's lanes and top bar (HT-42)", island };
  // HT-75 QA: the open columns share the board's width, an equal share each and at least 192 at the default size, and a
  // folded column stays 40. Where they fit, the last column ends 12px from the board's right edge (its padding) with no
  // sideways scroll; where they don't, each is 192 and the board scrolls sideways. Measured in the cage's window, then with
  // the app drawn 3396 wide (the big screen of HT-75, the sidebar open: wider than 192 and fitting) and 900 wide (the
  // window's least size: 192 and scrolling), then as it was. A miss makes the probe fail with what it saw in `lanes`.
  const lanes = (() => {
    const app = document.querySelector<HTMLElement>(".app"), board = document.querySelector<HTMLElement>(".board:not(.compact)");
    if (!app || !board) return { ok: false, error: `no ${!app ? "app" : "board"}` };
    const r1 = (n: number) => Math.round(n * 10) / 10;
    const measure = () => {
      const all = [...board.querySelectorAll<HTMLElement>(":scope > .col")], b = board.getBoundingClientRect();
      const open = all.filter((c) => !c.classList.contains("rail")).map((c) => c.getBoundingClientRect().width);
      const last = all[all.length - 1]?.getBoundingClientRect();
      return { board: r1(b.width), open: open.length, min: r1(Math.min(...open)), max: r1(Math.max(...open)),
        rails: all.filter((c) => c.classList.contains("rail")).map((c) => r1(c.getBoundingClientRect().width)),
        fits: board.scrollWidth <= board.clientWidth + 1, right: last ? r1(b.right - last.right) : null };
    };
    type Lanes = ReturnType<typeof measure>;
    const good = (m: Lanes) => m.open > 0 && m.min >= 192 - 0.6 && m.max - m.min <= 1 && m.rails.every((w) => Math.abs(w - 40) <= 0.6)
      && (m.fits ? m.right != null && Math.abs(m.right - 12) <= 0.6 : Math.abs(m.max - 192) <= 0.6);
    const was = app.style.width;
    const here = measure();
    app.style.width = "3396px";
    const big = measure();
    app.style.width = "900px";
    const small = measure();
    app.style.width = was;
    const ok = good(here) && good(big) && big.fits && big.min > 192 + 0.6 && good(small) && !small.fits;
    return { ok, here, big, small };
  })();
  if (!lanes.ok) return { moved: false, error: "the board's open columns share its width (HT-75)", lanes };
  const identifier = card.dataset.card ?? "";
  const r = card.getBoundingClientRect(), cr = target.getBoundingClientRect();
  const x0 = r.left + r.width / 2, y0 = r.top + r.height / 2, x1 = cr.left + cr.width / 2, y1 = cr.top + 40;
  card.dispatchEvent(pe("pointerdown", x0, y0));
  const steps = 40;
  for (let i = 1; i <= steps; i++) { document.dispatchEvent(pe("pointermove", x0 + ((x1 - x0) * i) / steps, y0 + ((y1 - y0) * i) / steps)); await nextFrame(); }
  for (let i = 0; i < 10; i++) { document.dispatchEvent(pe("pointermove", x1, y1 + i)); await nextFrame(); }
  document.dispatchEvent(pe("pointerup", x1, y1 + 10));
  let stateName = "";
  for (let i = 0; i < 20; i++) {
    await sleep(100);
    const t = (await listTasks()).find((x) => x.identifier === identifier);
    stateName = t?.stateName ?? "";
    if (stateName === to) break;
  }
  const onScreen = !!document.querySelector(`[data-col="${to}"] [data-card="${identifier}"]`);
  return { moved: stateName === to && onScreen, identifier, from, to, stored_in: stateName, on_screen_in_target: onScreen, lanes };
}

/** Opens the task's description editor, links two items with the @ picker (GA-41), types like a keyboard would, saves with
 * Ctrl+Enter, reads the task back. `saved` also needs the picker's checks and the saved links shown as chips that open. */
export async function editorProbe(taskId: string, getDescription: (id: string) => Promise<string>, holdMs = 0) {
  const box = await waitFor(() => document.querySelector(".md-click") as HTMLElement | null);
  if (!box) return { saved: false, error: "no description block" };
  box.click();
  const content = await waitFor(() => document.querySelector(".md-edit-box .cm-content") as HTMLElement | null);
  if (!content) return { saved: false, error: "editor did not open" };
  await sleep(200);
  const dimmed = document.querySelectorAll(".md-edit-box .cm-md-mark").length;
  const picker = await taskPickerProbe(content);
  if (!picker.ok) return { saved: false, error: "the @ picker in the description editor", picker };
  const typed = " Typed by the self-test: café ✓";
  document.execCommand("insertText", false, typed);
  await sleep(holdMs);
  content.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, ctrlKey: !isMac(), metaKey: isMac(), bubbles: true, cancelable: true }));
  let stored = "";
  for (let i = 0; i < 20; i++) {
    await sleep(100);
    stored = await getDescription(taskId);
    if (stored.endsWith(typed)) break;
  }
  const closed = !document.querySelector(".md-edit-box");
  const links = /\]\(hersir:task\/[A-Z][A-Z0-9]*-\d+\)/.test(stored) && /\]\(hersir:project\/[A-Z0-9]+\)/.test(stored);
  const shown = await shownChipsProbe();
  return { saved: stored.endsWith(typed) && links && shown.ok, editor_closed: closed, dimmed_marks: dimmed, task: taskId, links_saved: links, picker, shown };
}

const docOf = (content: Element) => EditorView.findFromDOM(content as HTMLElement)?.state.doc.toString() ?? "";
const pickerRows = () => [...document.querySelectorAll(".item-picker .opt")].map((e) => (e.textContent ?? "").trim());
const pickerReady = (test: (rows: string[]) => boolean) => waitFor(() => { const r = pickerRows(); return r.length > 0 && test(r) ? r : null; }, 4000);
const KINDS = ["Task@task.", "Project@project.", "Client@client.", "Agent@agent.", "Person@person.", "Doc@doc."];
const onlyTasks = (rows: string[]) => rows.every((r) => /^[A-Z][A-Z0-9]*-\d+ - /.test(r));
const press = (el: HTMLElement, key: string, keyCode: number, more: KeyboardEventInit = {}) =>
  el.dispatchEvent(new KeyboardEvent("keydown", { key, code: key, keyCode, bubbles: true, cancelable: true, ...more }));
const write = (text: string) => document.execCommand("insertText", false, text);

/** GA-41 in the task page's description editor: @ lists the kinds, @task. only tasks; ↓ moves the selection; Escape closes
 * only the picker; Enter picks (a link, no new line, still editing); a click on a row picks too and leaves the edit box open
 * and focused; links show as chips; `@zzqq`, which finds nothing, stays a mention. */
async function taskPickerProbe(content: HTMLElement) {
  const view = EditorView.findFromDOM(content);
  if (!view) return { ok: false, error: "no CodeMirror view" };
  content.focus();
  view.dispatch({ selection: { anchor: view.state.doc.length } });
  write(" @");
  const kinds = await pickerReady((r) => r.length === 6);
  const listsKinds = JSON.stringify(kinds) === JSON.stringify(KINDS);
  write("task.");
  const tasks = await pickerReady(onlyTasks);
  press(content, "ArrowDown", 40);
  await sleep(150);
  const opts = document.querySelectorAll(".item-picker .opt");
  const moved = opts.length > 1 ? opts[1].classList.contains("active") && !opts[0].classList.contains("active") : opts.length === 1;
  press(content, "Escape", 27);
  await sleep(200);
  const escClosesPicker = !document.querySelector(".item-picker");
  const escKeepsEdit = !!document.querySelector(".md-edit-box") && docOf(content).endsWith(" @task.");

  write(" @task.");
  await pickerReady(onlyTasks);
  const lines = docOf(content).split("\n").length;
  press(content, "Enter", 13);
  await sleep(200);
  const afterEnter = docOf(content);
  const enterLinks = /\[[A-Z][A-Z0-9]*-\d+ - [^\]]+\]\(hersir:task\/[A-Z][A-Z0-9]*-\d+\) $/.test(afterEnter);
  const noNewLine = afterEnter.split("\n").length === lines;
  const stillEditing = !!document.querySelector(".md-edit-box") && !document.querySelector(".item-picker");

  write("@project.");
  const projects = await pickerReady((r) => r.every((x) => / - /.test(x)));
  const row = document.querySelector(".item-picker .opt") as HTMLElement | null;
  row?.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
  row?.click();
  await sleep(250);
  const clickLinks = /\]\(hersir:project\/[A-Z0-9]+\) $/.test(docOf(content));
  const keptOpen = !!document.querySelector(".md-edit-box") && document.activeElement === content;
  const chips = [...document.querySelectorAll(".md-edit-box .cm-item-chip")].map((e) => e.textContent ?? "");

  write("@zzqq");
  await sleep(400);
  const mention = !document.querySelector(".item-picker") && [...document.querySelectorAll(".md-edit-box .cm-chip-mention")].some((e) => e.textContent === "@zzqq");
  const ok = listsKinds && !!tasks && moved && escClosesPicker && escKeepsEdit && enterLinks && noNewLine && stillEditing && !!projects && clickLinks && keptOpen
    && chips.length === 2 && mention;
  return { ok, kinds, tasks: tasks?.slice(0, 3), arrow_moves: moved, escape_closes_picker: escClosesPicker, escape_keeps_edit: escKeepsEdit,
    enter_links: enterLinks, enter_adds_no_line: noNewLine, still_editing: stillEditing, projects: projects?.slice(0, 2), click_links: clickLinks,
    click_keeps_edit_focused: keptOpen, chips, at_name_stays_mention: mention };
}

/** The saved description shows its links as chips with the items' names; a click on the project's opens its page. HT-80: a
 * project opens on its Coordinator's tab (Overview for one without a Coordinator), so the page's name is read from its top
 * bar (Projects / <name>), which every tab has. */
async function shownChipsProbe() {
  const chips = await waitFor(() => { const c = [...document.querySelectorAll(".md-click a.item-chip, .prose a.item-chip")] as HTMLElement[]; return c.length >= 2 ? c : null; }, 3000);
  if (!chips) return { ok: false, error: "no chips in the saved description" };
  const kinds = chips.map((c) => [...c.classList].find((k) => k.startsWith("kind-")));
  const project = chips.find((c) => c.classList.contains("kind-project"));
  project?.click();
  const opened = await waitFor(() => (window.location.hash.startsWith("#/project/") ? window.location.hash : null), 3000);
  const page = await waitFor(() => (document.querySelector(".project-head") ? textOf(document.querySelector(".project-head")?.parentElement?.querySelector(".topbar .crumbs b")) || null : null), 3000);
  const ok = kinds.includes("kind-task") && !!opened && !!page && page === textOf(project);
  return { ok, kinds, chip_texts: chips.map((c) => textOf(c)), opened, page };
}

/** Doc page: type and save with Ctrl+S; then type again while "an agent" saves underneath, expect the
 * conflict banner, and keep our text with "Save mine as a new version". */
export async function docProbe(
  docId: string,
  api: { getDoc: (id: string) => Promise<{ bodyMd: string; currentVersion: number }>; saveDoc: (id: string, md: string, base: number) => Promise<number> },
) {
  const content = await waitFor(() => document.querySelector(".doc-editor .cm-content") as HTMLElement | null);
  if (!content) return { ok: false, error: "doc editor not found" };
  const v0 = (await api.getDoc(docId)).currentVersion;
  const ctrlS = () => content.dispatchEvent(new KeyboardEvent("keydown", { key: "s", code: "KeyS", keyCode: 83, ctrlKey: !isMac(), metaKey: isMac(), bubbles: true, cancelable: true }));
  const until = async (f: (d: { bodyMd: string; currentVersion: number }) => boolean) => {
    for (let i = 0; i < 30; i++) { await sleep(100); const d = await api.getDoc(docId); if (f(d)) return d; }
    return api.getDoc(docId);
  };
  content.focus(); await sleep(100);
  document.execCommand("insertText", false, "Probe one. ");
  ctrlS();
  const d1 = await until((d) => d.currentVersion === v0 + 1);
  const first = d1.bodyMd.includes("Probe one.");

  content.focus(); await sleep(100);
  document.execCommand("insertText", false, "Probe two. ");
  await api.saveDoc(docId, "Text an agent saved meanwhile.", d1.currentVersion);
  await sleep(300);
  ctrlS();
  const banner = await waitFor(() => [...document.querySelectorAll(".error-banner")].find((b) => b.textContent?.includes("saved by someone else")) as HTMLElement | undefined, 3000);
  const islands = docIslands(banner ?? null);
  const keep = banner?.querySelector("button") as HTMLButtonElement | null;
  keep?.click();
  const d3 = await until((d) => d.currentVersion === v0 + 3);
  const kept = d3.bodyMd.includes("Probe two.") && d3.bodyMd.includes("Probe one.");
  return { ok: first && !!banner && kept && islands.ok, first_save: first, conflict_shown: !!banner, kept_mine: kept, versions: [v0, d1.currentVersion, d3.currentVersion], islands };
}

/** GA-295 QA (design/islands-settings: 2. A doc), flat since HT-38: the doc and History (320 wide) on its right, one surface
 *  on bg right of the sidebar, with no gap between them and square corners, History with one 1px line on its left and the
 *  doc with none; the page itself on bg too; History's head is its header (40 high) titled History, with no line under it;
 *  the conflict banner sits at the top of the doc; the top bar keeps the status and Save. */
function docIslands(banner: HTMLElement | null) {
  const errors: string[] = [];
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const doc = document.querySelector<HTMLElement>(".split.doc-split > .doc");
  const props = document.querySelector<HTMLElement>('.split.doc-split > aside.props[aria-label="History"]');
  const main = document.querySelector<HTMLElement>(".main");
  if (!doc || !props || !main) return { ok: false, errors: [`the doc's panes are missing (doc ${!!doc}, History ${!!props}, main ${!!main})`] };
  const look = (el: Element) => { const s = getComputedStyle(el); return { bg: s.backgroundColor, radius: s.borderTopLeftRadius,
    border: [s.borderTopWidth, s.borderRightWidth, s.borderBottomWidth, s.borderLeftWidth].join(" "), left: s.borderLeftColor, shadow: s.boxShadow }; };
  // bg and line as this theme computes them
  const probe = document.createElement("div");
  probe.style.cssText = "position:fixed;left:-60px;top:0;width:10px;height:10px;background:var(--bg);border-left:1px solid var(--line)";
  document.body.appendChild(probe);
  const tok = { bg: getComputedStyle(probe).backgroundColor, line: getComputedStyle(probe).borderLeftColor };
  probe.remove();
  const island = tok.bg;
  const d = doc.getBoundingClientRect(), p = props.getBoundingClientRect();
  const out = { island, line: tok.line, doc: { ...look(doc), w: Math.round(d.width) }, history: { ...look(props), w: Math.round(p.width) }, gap: Math.round(p.left - d.right),
    page_bg: getComputedStyle(doc.closest(".page-island") ?? doc).backgroundColor, main_bg: getComputedStyle(main).backgroundColor };
  check(out.doc.bg === island && out.doc.radius === "0px" && out.doc.border === "0px 0px 0px 0px" && out.doc.shadow === "none", `the doc: bg, square, no line (${JSON.stringify(out.doc)}, bg ${island})`);
  check(out.history.bg === island && out.history.radius === "0px" && out.history.border === "0px 0px 0px 1px" && out.history.left === tok.line && out.history.shadow === "none",
    `History: bg, square, one 1px line on its left (${JSON.stringify(out.history)}, bg ${island}, line ${tok.line})`);
  check(out.history.w === 320, `History is 320 wide (${out.history.w})`);
  check(out.gap === 0 && Math.round(p.top) === Math.round(d.top) && Math.round(p.bottom) === Math.round(d.bottom), `the doc and History side by side, with no gap (${out.gap})`);
  check(out.page_bg === island && out.main_bg === island, `the page and the main column are solid bg (${out.page_bg}, ${out.main_bg})`);
  const head = props.firstElementChild as HTMLElement | null;
  check(head?.classList.contains("island-head") && Math.round(head.getBoundingClientRect().height) === 40 && head.textContent === "History"
    && getComputedStyle(head).borderBottomWidth === "0px", `History's header: 40 high, the title History, no line (${head?.className}, ${head?.getBoundingClientRect().height}, ${head?.textContent})`);
  check(banner && doc.contains(banner) && banner.getBoundingClientRect().top - d.top < 24, `the conflict banner at the top of the doc (${banner ? Math.round(banner.getBoundingClientRect().top - d.top) : "none"})`);
  const bar = document.querySelector(".topbar");
  check(bar && !doc.contains(bar) && [...bar.querySelectorAll("button")].some((b) => b.textContent === "Save") && bar.textContent?.includes("Not saved"), `the top bar keeps the status and Save (${bar?.textContent})`);
  return { ok: errors.length === 0, errors, ...out };
}

/** GA-122: closing Gizai with unsaved text in the doc page's or the Memory page's editor. scripts/close-save-test.sh quits
 * Gizai from outside (SIGTERM, as scripts/quit-test.sh does) and reads the database afterwards; Gizai doesn't quit itself.
 * Each report overwrites the last one. `step`:
 *  - "type": types a line and leaves it unsaved, then leaves the editor and the window (a click on the title, the window's
 *    blur and hidden: switching windows or minimising) and checks that no version was made; reports `typed`.
 *  - "none": types nothing; reports `typed: false`.
 *  - "secret": types an API key into a memory note (Memory refuses to save it), reports `typed`, then waits for the question
 *    the quit brings, checks Stay is focused and answers Stay (phase "stayed": the window, the text and "Unsaved changes"
 *    are still there); on the next quit it reports phase "asked-again" and answers Close. */
export const CLOSE_LINE = "Typed before closing, GA-122.";
export const CLOSE_SECRET = "sk-a1B2c3D4e5F6g7H8i9J0kLmN";
export async function closeSaveProbe(
  step: string,
  docId: string,
  api: { getDoc: (id: string) => Promise<{ bodyMd: string; currentVersion: number }>; report: (r: unknown) => Promise<void> },
) {
  const out: Record<string, unknown> = { ready: true, step, doc: docId };
  const report = (more: Record<string, unknown>) => { Object.assign(out, more); return api.report(out); };
  const status = () => textOf(q(".mem-note-bar [role=status], .topbar .actions [role=status]"));
  let content = await waitFor(() => q(".doc-editor .cm-content"), 4000);
  if (!content) {
    // A memory note opens to read: its Edit switch shows the editor.
    [...document.querySelectorAll<HTMLButtonElement>(".mem-note-bar .seg button")].find((b) => textOf(b) === "Edit")?.click();
    content = await waitFor(() => q(".doc-editor .cm-content"), 4000);
  }
  if (!content) return report({ error: "no editor", typed: false });
  const v0 = (await api.getDoc(docId)).currentVersion;
  out.v0 = v0;
  out.status_before = status();
  if (step === "none") return report({ typed: false });

  const view = EditorView.findFromDOM(content as HTMLElement)!;
  view.dispatch({ selection: { anchor: view.state.doc.length } });
  view.focus();
  await sleep(100);
  const typed = step === "secret" ? ` ${CLOSE_SECRET}` : ` ${CLOSE_LINE}`;
  document.execCommand("insertText", false, typed);
  out.status_typed = await waitFor(() => (status().startsWith("Unsaved changes") ? status() : null), 3000);
  // Leaving the editor and the window: no version (GA-118 and GA-122).
  q<HTMLInputElement>(".title-input")?.focus();
  window.dispatchEvent(new Event("blur"));
  Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
  await sleep(1500);
  Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
  window.dispatchEvent(new Event("focus"));
  out.version_after_blur = (await api.getDoc(docId)).currentVersion;
  out.status_after_blur = status();
  await report({ typed: docOf(content).endsWith(typed) });
  if (step !== "secret") return;

  const button = (name: string) => [...document.querySelectorAll<HTMLButtonElement>(".ask button")].find((b) => textOf(b) === name);
  const asked = await waitFor(() => q(".ask"), 30000);
  if (!asked) return report({ phase: "stayed", error: "no question" });
  const question = textOf(q(".ask h2"));
  const stayFocused = document.activeElement === button("Stay");
  button("Stay")?.click();
  await sleep(500);
  const saved = await api.getDoc(docId);
  await report({
    phase: "stayed", question, stay_focused: stayFocused, asked_gone: !q(".ask"), text_kept: docOf(content).endsWith(typed),
    status_stayed: status(), error_shown: textOf(q(".mem-note .error-banner, .main > .error-banner")), version_stayed: saved.currentVersion,
    visible: document.visibilityState,
  });
  const again = await waitFor(() => q(".ask"), 60000);
  if (!again) return report({ phase: "asked-again", error: "no second question" });
  await report({ phase: "asked-again", question_again: textOf(q(".ask h2")) });
  button("Close")?.click();
}

function typeInto(el: HTMLInputElement | HTMLTextAreaElement, text: string) {
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, text);
  el.dispatchEvent(new Event("input", { bubbles: true }));
}
const buttonByText = (root: ParentNode, text: string) =>
  [...root.querySelectorAll("button")].find((b) => b.textContent?.trim() === text) as HTMLButtonElement | undefined;

function pickOption(el: HTMLSelectElement, value: string) {
  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")!.set!.call(el, value);
  el.dispatchEvent(new Event("change", { bubbles: true }));
}
const q = <E extends Element = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector(sel) as E | null;
const column = (name: string) => q(`[data-column="${name}"]`);
const lineOf = (name: string) => column(name)?.querySelector(".wf-line")?.textContent ?? "";
const alertIn = (name: string) => column(name)?.querySelector("[role=alert]")?.textContent ?? "";
const pressed = (name: string, button: "Auto" | "Manual") =>
  buttonByText(column(name)?.querySelector(`[aria-label="Auto or Manual for ${name}"]`) ?? document, button)?.getAttribute("aria-pressed") === "true";
const keyOn = (el: HTMLElement, key: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key, code: key, bubbles: true, cancelable: true }));
/** Polls `f` (async) until it says yes, up to ~3 s. */
async function until(f: () => Promise<boolean> | boolean, tries = 30) {
  for (let i = 0; i < tries; i++) { if (await f()) return true; await sleep(100); }
  return false;
}
/** Drags `handle` onto the middle of `target` the way a mouse would (dnd-kit's pointer sensor). */
async function pointerDrag(handle: HTMLElement, target: HTMLElement, dy = 0) {
  const r = handle.getBoundingClientRect(), t = target.getBoundingClientRect();
  const x0 = r.left + r.width / 2, y0 = r.top + r.height / 2, x1 = t.left + t.width / 2, y1 = t.top + t.height / 2 + dy;
  handle.dispatchEvent(pe("pointerdown", x0, y0));
  for (let i = 1; i <= 30; i++) { document.dispatchEvent(pe("pointermove", x0 + ((x1 - x0) * i) / 30, y0 + ((y1 - y0) * i) / 30)); await nextFrame(); }
  for (let i = 0; i < 6; i++) { document.dispatchEvent(pe("pointermove", x1, y1 + i)); await nextFrame(); }
  document.dispatchEvent(pe("pointerup", x1, y1 + 5));
  // dnd-kit swallows the click that follows a drop for a moment; a mouse's next click comes later than that.
  await sleep(150);
}

/** Drags `handle` onto `target` the way a person would when the target is further down: towards where it is now, while
 * dnd-kit scrolls the page, and drops once the pointer has rested on it. */
async function dragOnto(handle: HTMLElement, target: () => HTMLElement | null) {
  const r = handle.getBoundingClientRect();
  let x = r.left + r.width / 2, y = r.top + r.height / 2;
  handle.dispatchEvent(pe("pointerdown", x, y));
  for (let i = 1; i <= 5; i++) { document.dispatchEvent(pe("pointermove", x, y + i * 2)); await nextFrame(); }
  y += 10;
  let still = 0;
  for (let i = 0; i < 300 && still < 5; i++) {
    const t = target()?.getBoundingClientRect();
    if (!t) break;
    const tx = t.left + t.width / 2, ty = Math.min(Math.max(t.top + t.height / 2, 10), window.innerHeight - 10);
    x += Math.sign(tx - x) * Math.min(Math.abs(tx - x), 25);
    y += Math.sign(ty - y) * Math.min(Math.abs(ty - y), 25);
    document.dispatchEvent(pe("pointermove", x, y));
    await nextFrame();
    const n = target()!.getBoundingClientRect();
    still = x >= n.left && x <= n.right && y >= n.top && y <= n.bottom && Math.abs(n.top - t.top) < 1 ? still + 1 : 0;
  }
  document.dispatchEvent(pe("pointerup", x, y));
  await sleep(150);
}

type ProbeTeam = { states: { id: string; name: string; category: string; sortKey: string; auto?: boolean; nextStateId?: string | null; agentIds?: string[] }[];
  members: { actorId: string; name: string; kind: string; roleKey: string; wakeup?: string | null; heartbeatMinutes?: number | null; model?: string | null; effort?: string | null;
    allowedTools?: string[]; permissionMode?: string | null }[];
  branches?: { key: string; name: string; roles: string[] }[] };

/** GA-53, Team page against the demo data (no agents yet): the organisation chart's empty spot opens the agent form with the
 * branch's role and no wake-up; "+ Agent" and ×; Auto and Manual; the next column and the backend's refusals (a link to
 * itself, Auto without a next column); Review; Add column; dragging a column to a new place; the bin's confirm and removing a
 * column; a new label (and a name in use); a new branch. Then "New label…" in a task's Properties. */
export async function teamProbe(getTeam: () => Promise<ProbeTeam>) {
  // GA-227 QA: MODE=templates:<folder> runs the team templates' probe instead (see templatesProbe)
  const mode = (await appInfo()).selftest_mode ?? "";
  if (mode.startsWith("templates:")) return templatesProbe(mode.slice(10));
  const out: Record<string, unknown> = {};
  const fail = (step: string, extra: Record<string, unknown> = {}) => ({ ok: false, failed_at: step, ...out, ...extra });
  if (!(await waitFor(() => column("To do"), 6000))) return fail("no Workflow columns");
  const st = async (name: string) => (await getTeam()).states.find((s) => s.name === name);
  const idOf = async (name: string) => (await st(name))?.id ?? "";
  const order = async () => [...(await getTeam()).states].sort((a, b) => (a.sortKey < b.sortKey ? -1 : 1)).map((s) => s.name);

  // The organisation chart: Design first, one empty spot per branch.
  out.branches = [...document.querySelectorAll("[data-branch]")].map((b) => (b as HTMLElement).dataset.branch);
  out.one_spot_each = ["Design", "Development", "Quality", "Operations"].every((b) => document.querySelectorAll(`[aria-label="Add an agent to ${b}"]`).length === 1);

  // 1. The empty spot in Development opens the agent form with its role, without a wake-up.
  q("[aria-label='Add an agent to Development']")?.click();
  const dialog = await waitFor(() => q("[role=dialog]"));
  if (!dialog) return fail("the empty spot opened no agent form");
  out.spot_form = { name: q<HTMLInputElement>("#a-name", dialog)?.value, role: q<HTMLSelectElement>("#a-role", dialog)?.value,
    wake_up: !!q("input[aria-label=Minutes]", dialog) || (dialog.textContent ?? "").includes("Wakes up"),
    // GA-39: the sections after the Work section (HT-20: no Tools section)
    sections: [...dialog.querySelectorAll("h3")].map((h) => h.textContent ?? "") };
  // GA-63: the role fills in its instructions, and another role replaces them. HT-21: the form asks nothing about tools: no
  // permission mode and no allowed commands (Hersir has no tool rules of its own), so a role fills in no commands.
  const roleSel = q<HTMLSelectElement>("#a-role", dialog);
  const instructions = () => q("[aria-label=Instructions]", dialog)?.textContent ?? "";
  const isFrontend = () => instructions().includes("You are the Frontend Agent in Hersir's Software team.");
  const frontendFirst = !!(await waitFor(() => isFrontend() || null, 5000));
  if (roleSel) pickOption(roleSel, "qa");
  const qaNext = !!(await waitFor(() => instructions().includes("You are the QA Agent in Hersir's Software team.") || null, 5000));
  if (roleSel) pickOption(roleSel, "frontend");
  const frontendAgain = !!(await waitFor(() => isFrontend() || null, 5000));
  const fieldNames = [...dialog.querySelectorAll("label")].map((l) => l.textContent ?? "");
  const noTools = !q("#a-tools", dialog) && !q("#a-perm", dialog) && !q(".tool-sugg", dialog)
    && !fieldNames.some((l) => l.includes("Permission mode") || l.includes("Allowed commands"));
  out.role_fills = { frontend_first: frontendFirst, qa_next: qaNext, frontend_again: frontendAgain, no_tools: noTools };
  const modelSel = await waitFor(() => { const el = q<HTMLSelectElement>("#a-model", dialog); return el && !el.disabled && [...el.options].some((o) => o.value === "opus") ? el : null; }, 8000);
  if (modelSel) pickOption(modelSel, "opus");
  await sleep(100);
  const effortSel = q<HTMLSelectElement>("#a-effort", dialog);
  if (effortSel) pickOption(effortSel, "xhigh");
  await sleep(100);
  buttonByText(dialog, "Add agent")?.click();
  let agent: ProbeTeam["members"][number] | undefined;
  await until(async () => !!(agent = (await getTeam()).members.find((m) => m.name === "Frontend Agent" && m.kind === "agent")));
  if (!agent) return fail("the agent form added no agent");
  const id = agent.actorId;
  out.agent = { role: agent.roleKey, wakeup: agent.wakeup, heartbeat: agent.heartbeatMinutes, model: agent.model, effort: agent.effort,
    agent_page: !!(await waitFor(() => (q(".entity-head h1")?.textContent ?? "") === "Frontend Agent" || null, 3000)),
    columns: (await getTeam()).states.filter((s) => s.agentIds?.includes(id)).map((s) => s.name),
    added_once: (await getTeam()).members.filter((m) => m.name === "Frontend Agent" && m.kind === "agent").length === 1,
    // HT-21: saved without a permission mode or allowed commands: the team's agents have neither
    tools: !("allowedTools" in agent) && !("permissionMode" in agent) };
  window.location.hash = "#/team";
  if (!(await waitFor(() => column("Testing"), 4000))) return fail("back on the Team page: no columns");

  // 2. Drag its card from the organisation chart onto Testing; × takes it off. A drop on Review does nothing (it takes no
  //    agents). "+ Agent" puts it on Deploy; × again.
  const agentCard = () => q(`[data-agent="Frontend Agent"]`);
  const box = (el: Element | null) => { const r = el?.getBoundingClientRect(); return r ? [Math.round(r.top), Math.round(r.bottom)] : null; };
  out.layout = { height: window.innerHeight, card: box(agentCard()), testing: box(column("Testing")) };
  if (agentCard() && column("Testing")) await dragOnto(agentCard()!, () => column("Testing"));
  const dropped = await until(async () => !!(await st("Testing"))?.agentIds?.includes(id));
  (out.layout as Record<string, unknown>).landed = (await getTeam()).states.filter((x) => x.agentIds?.includes(id)).map((x) => x.name);
  (out.layout as Record<string, unknown>).alerts = [...document.querySelectorAll(".wf-err")].map((e) => e.textContent);
  const chip = await waitFor(() => q<HTMLElement>("[aria-label='Take Frontend Agent off Testing']"));
  chip?.click();
  const offTesting = await until(async () => !(await st("Testing"))?.agentIds?.includes(id));
  window.scrollTo(0, 0); q(".content")?.scrollTo(0, 0);
  await sleep(100);
  if (agentCard() && column("Review")) await dragOnto(agentCard()!, () => column("Review"));
  await sleep(300);
  const reviewEmpty = !(await st("Review"))?.agentIds?.length && !column("Review")?.querySelector(".agent-chip");
  q(`[aria-label="Add an agent to Deploy"]`, column("Deploy")!)?.click();
  const menu = await waitFor(() => q("[role=menu][aria-label='Agents for Deploy']"));
  (menu && [...menu.querySelectorAll("button.opt")].find((b) => b.textContent?.includes("Frontend Agent")) as HTMLElement | undefined)?.click();
  const added = await until(async () => !!(await st("Deploy"))?.agentIds?.includes(id));
  const chip2 = await waitFor(() => q<HTMLElement>("[aria-label='Take Frontend Agent off Deploy']"));
  const noAddOn = ["Backlog", "Review", "Done"].every((n) => !column(n)?.querySelector("[aria-label^='Add an agent to']") && !column(n)?.querySelector(".seg"));
  chip2?.click();
  const removed = await until(async () => !(await st("Deploy"))?.agentIds?.includes(id));
  out.plus_agent = { dragged_on: dropped, chip: !!chip, off: offTesting, review_takes_none: reviewEmpty, menu: !!menu, added, chip2: !!chip2, removed,
    none_on_backlog_review_done: noAddOn };

  // 3. Manual, then Auto again, with the line under the column.
  buttonByText(column("In progress")!, "Manual")?.click();
  const manual = await until(async () => (await st("In progress"))?.auto === false) && await until(() => pressed("In progress", "Manual"));
  const manualLine = lineOf("In progress");
  buttonByText(column("In progress")!, "Auto")?.click();
  const auto = await until(async () => (await st("In progress"))?.auto === true) && await until(() => pressed("In progress", "Auto"));
  out.auto_manual = { manual, manual_line: manualLine, auto, auto_line: lineOf("In progress") };

  // 4. The next column: a link to itself and Auto without a next column are refused with the backend's reason.
  const deployId = await idOf("Deploy"), doneId = await idOf("Done");
  const next = () => q<HTMLSelectElement>("[aria-label='Next column after Deploy']", column("Deploy")!);
  pickOption(next()!, deployId);
  await until(() => !!alertIn("Deploy"));
  const selfLink = alertIn("Deploy");
  pickOption(next()!, "");
  const cleared = await until(async () => !(await st("Deploy"))?.nextStateId);
  buttonByText(column("Deploy")!, "Auto")?.click();
  await until(() => !!alertIn("Deploy"));
  const autoWithout = alertIn("Deploy");
  const stayedManual = (await st("Deploy"))?.auto === false;
  pickOption(next()!, doneId);
  const linked = await until(async () => (await st("Deploy"))?.nextStateId === doneId);
  out.next_column = { self_link_refused: selfLink, cleared, auto_without_next_refused: autoWithout, stayed_manual: stayedManual, linked_to_done: linked,
    error_gone: !alertIn("Deploy") };

  // 5. Review: you review and merge, and where merged cards go.
  out.review = { you: (column("Review")?.textContent ?? "").includes("You review and merge"),
    merged_to: q<HTMLSelectElement>("[aria-label='Merged cards from Review go to']", column("Review")!)?.selectedOptions[0]?.textContent };

  // 6. Add column: a name, a kind in plain words and its place.
  buttonByText(document, "Add column")?.click();
  const form = await waitFor(() => q("[role=group][aria-label='Add column']"));
  if (!form) return fail("Add column opened nothing");
  typeInto(q<HTMLInputElement>("[aria-label='Column name']", form)!, "Design review");
  pickOption(q<HTMLSelectElement>("[aria-label='Kind of column']", form)!, "testing");
  pickOption(q<HTMLSelectElement>("[aria-label='After column']", form)!, await idOf("In progress"));
  await sleep(50);
  buttonByText(form, "Add column")?.click();
  const made = await until(async () => (await order()).join(",") === "Backlog,To do,In progress,Design review,Testing,Review,Deploy,Done");
  const newCol = await st("Design review");
  out.add_column = { made, category: newCol?.category, auto: newCol?.auto, shown: !!(await waitFor(() => column("Design review"), 2000)), order: await order() };

  // 7. Drag it by its grip below Testing.
  const grip = q("[aria-label='Move Design review']");
  if (grip && column("Testing")) await pointerDrag(grip, column("Testing")!, 4);
  const moved = await until(async () => (await order()).join(",") === "Backlog,To do,In progress,Testing,Design review,Review,Deploy,Done");
  const onScreen = [...document.querySelectorAll("[data-column]")].map((c) => (c as HTMLElement).dataset.column).join(",");
  out.reorder = { moved, order: await order(), on_screen: onScreen };

  // 8. The bin: off on the last Backlog and Done; the new column goes; Review's confirm names its card, the column before
  //    (the default) and the column that gets relinked.
  const bin = (n: string) => q<HTMLButtonElement>(`[aria-label='Remove ${n}']`, column(n)!);
  const binOff = (n: string) => ({ disabled: !!bin(n)?.disabled, why: bin(n)?.parentElement?.getAttribute("title") });
  // In progress is Auto with the Frontend Agent on it: when the agent works on one of its cards, its bin is off too.
  out.bins_off = { backlog: binOff("Backlog"), done: binOff("Done"), in_progress: binOff("In progress") };
  bin("Design review")?.click();
  const ask2 = await waitFor(() => q("[role=alertdialog][aria-label='Remove Design review']"));
  const ask2Text = ask2?.textContent;
  if (ask2) buttonByText(ask2, "Remove column")?.click();
  const gone = await until(async () => !(await st("Design review")));
  out.remove = { confirm: ask2Text, removed: gone, off_screen: !!(await until(() => !column("Design review"))) };
  bin("Review")?.click();
  const ask = await waitFor(() => q("[role=alertdialog][aria-label='Remove Review']"));
  const target = q<HTMLSelectElement>("[aria-label='Cards of Review go to']", ask ?? document);
  out.confirm = { text: ask?.textContent, default_target: target?.selectedOptions[0]?.textContent };
  if (ask) buttonByText(ask, "Keep")?.click();
  (out.confirm as Record<string, unknown>).kept = !!(await until(() => !q("[role=alertdialog][aria-label='Remove Review']"))) && !!(await st("Review"));

  // 8b. A second Done column turns the old Done's bin on; its confirm counts its archived card and offers the column before
  //     (the new one) by default. Then the new one goes again.
  const doneCard = (await listTasks()).find((t) => t.stateName === "Done");
  if (doneCard) await archiveTask(doneCard.id);
  buttonByText(document, "Add column")?.click();
  const form2 = await waitFor(() => q("[role=group][aria-label='Add column']"));
  if (form2) {
    typeInto(q<HTMLInputElement>("[aria-label='Column name']", form2)!, "Shipped");
    pickOption(q<HTMLSelectElement>("[aria-label='Kind of column']", form2)!, "done");
    pickOption(q<HTMLSelectElement>("[aria-label='After column']", form2)!, deployId);
    await sleep(50);
    buttonByText(form2, "Add column")?.click();
  }
  const shipped = await until(async () => (await st("Shipped"))?.category === "done") && !!(await waitFor(() => column("Shipped"), 2000));
  const doneOn = await until(() => !!bin("Done") && !bin("Done")!.disabled);
  bin("Done")?.click();
  const ask3 = await waitFor(() => q("[role=alertdialog][aria-label='Remove Done']"));
  out.done_confirm = { archived_one: !!doneCard, shipped, bin_on: doneOn, text: ask3?.textContent,
    default_target: q<HTMLSelectElement>("[aria-label='Cards of Done go to']", ask3 ?? document)?.selectedOptions[0]?.textContent };
  if (ask3) buttonByText(ask3, "Keep")?.click();
  await until(() => !q("[role=alertdialog][aria-label='Remove Done']"));
  bin("Shipped")?.click();
  const ask4 = await waitFor(() => q("[role=alertdialog][aria-label='Remove Shipped']"));
  if (ask4) buttonByText(ask4, "Remove column")?.click();
  (out.done_confirm as Record<string, unknown>).shipped_gone = await until(async () => !(await st("Shipped")));
  (out.done_confirm as Record<string, unknown>).done_kept = !!(await st("Done"));

  // 9. Labels: a new one, a name in use (any case) refused with the backend's reason, and removing one that a card has.
  const labels = () => q("[aria-label=Labels]");
  const newName = () => q<HTMLInputElement>("[aria-label='New label name']", labels()!);
  typeInto(newName()!, "Must have");
  buttonByText(labels()!, "Create label")?.click();
  const created = await until(async () => (await listLabels()).some((l) => l.name === "Must have" && l.cards === 0));
  const row = await waitFor(() => q("[data-label='Must have']"), 2000);
  typeInto(newName()!, "must HAVE");
  buttonByText(labels()!, "Create label")?.click();
  await until(() => !!labels()?.querySelector(".label-new [role=alert]"));
  const dup = labels()?.querySelector(".label-new [role=alert]")?.textContent;
  const bugCards = (await listLabels()).find((l) => l.name === "bug")?.cards;
  q("[aria-label='Remove bug']")?.click();
  const askLabel = await waitFor(() => q("[role=alertdialog][aria-label='Remove bug']"));
  const askLabelText = askLabel?.textContent;
  if (askLabel) buttonByText(askLabel, "Remove label")?.click();
  const labelGone = await until(async () => !(await listLabels()).some((l) => l.name === "bug"));
  out.labels = { created, row: row?.textContent, duplicate_refused: dup, only_one: (await listLabels()).filter((l) => l.name.toLowerCase() === "must have").length === 1,
    bug_cards: bugCards, remove_confirm: askLabelText, removed: labelGone };

  // 10. A new branch with its own empty spot; removed again while it has no agents. Development has an agent: no ×.
  (q(".org-add-branch") as HTMLElement | null)?.click();
  const branchName = await waitFor(() => q<HTMLInputElement>("[aria-label='Branch name']"));
  if (branchName) { typeInto(branchName, "Docs"); await sleep(50); keyOn(branchName, "Enter"); }
  const branchAdded = await until(async () => !!(await getTeam()).branches?.some((b) => b.name === "Docs"));
  const docs = await waitFor(() => q("[data-branch=Docs]"), 2000);
  const docsSpot = !!docs?.querySelector("[aria-label='Add an agent to Docs']");
  q<HTMLButtonElement>("[aria-label='Remove the Docs branch']")?.click();
  const branchRemoved = await until(async () => !(await getTeam()).branches?.some((b) => b.name === "Docs"));
  out.branch = { added: branchAdded, shown: !!docs, empty_spot: docsSpot, removed: branchRemoved,
    development_locked: !!q<HTMLButtonElement>("[aria-label='Remove the Development branch']")?.disabled,
    order: (await getTeam()).branches?.map((b) => b.name) };

  // 11. "New label…" in a task's Properties: Enter creates the label and puts it on the card.
  const task = (await listTasks()).find((t) => t.identifier === "KADE-1");
  if (!task) return fail("no KADE-1");
  window.location.hash = `#/task/${task.id}`;
  const labelsRow = await waitFor(() => [...document.querySelectorAll(".props .prop-row")].find((r) => r.querySelector(".k")?.textContent === "Labels") as HTMLElement | undefined, 4000);
  (labelsRow?.querySelector("[aria-haspopup]") as HTMLElement | null)?.click();
  const labelMenu = await waitFor(() => labelsRow?.querySelector("[role=menu]") as HTMLElement | null);
  (labelMenu?.querySelector(".new-label") as HTMLElement | null)?.click();
  const propsInput = await waitFor(() => labelsRow?.querySelector("[aria-label='New label name']") as HTMLInputElement | null);
  if (propsInput) { typeInto(propsInput, "Could have"); await sleep(50); keyOn(propsInput, "Enter"); }
  const onCard = await until(async () => (await getTask(task.id)).labels.some((l) => l.name === "Could have"));
  out.props_new_label = { menu: !!labelMenu, on_card: onCard, kept_others: (await getTask(task.id)).labels.map((l) => l.name) };

  // 12. HT-14: no New task drawer, so "New label…" is only in a card's Properties (11)

  const a = out.agent as { role?: string; wakeup?: string | null; model?: string | null; effort?: string | null; agent_page?: boolean; columns?: string[]; added_once?: boolean; tools?: boolean };
  const sf = out.spot_form as { name?: string; role?: string; wake_up?: boolean; sections?: string[] };
  const pa = out.plus_agent as Record<string, boolean>, am = out.auto_manual as { manual: boolean; auto: boolean; manual_line: string; auto_line: string };
  const nc = out.next_column as { self_link_refused: string; cleared: boolean; auto_without_next_refused: string; stayed_manual: boolean; linked_to_done: boolean; error_gone: boolean };
  const ac = out.add_column as { made: boolean; category?: string; auto?: boolean; shown: boolean };
  const bo = out.bins_off as { backlog: { disabled: boolean; why?: string | null }; done: { disabled: boolean; why?: string | null } };
  const cf = out.confirm as { text?: string | null; default_target?: string | null; kept: boolean };
  const rm = out.remove as { confirm?: string | null; removed: boolean; off_screen: boolean };
  const lb = out.labels as { created: boolean; duplicate_refused?: string | null; only_one: boolean; remove_confirm?: string | null; removed: boolean };
  const br = out.branch as { added: boolean; shown: boolean; empty_spot: boolean; removed: boolean; development_locked: boolean };
  const checks: Record<string, boolean> = {
    design_first: (out.branches as string[]).slice(0, 4).join(",") === "Design,Development,Quality,Operations",
    one_spot_each: !!out.one_spot_each,
    // HT-49: the form keeps only the basics: no Chat, Memory or Permissions (folders and budget) section any more
    spot_form: sf.name === "Frontend Agent" && sf.role === "frontend" && !sf.wake_up && sf.sections?.join(",") === "Agent,Work,Instructions",
    agent: a.role === "frontend" && a.wakeup !== "heartbeat" && !!a.agent_page && a.model === "opus" && a.effort === "xhigh" && a.columns?.join(",") === "To do,In progress"
      && !!a.added_once && !!a.tools,
    role_fills: Object.values(out.role_fills as Record<string, boolean>).every(Boolean),
    plus_agent: Object.values(pa).every(Boolean),
    auto_manual: am.manual && am.auto && am.manual_line.startsWith("Manual: press Run on a card to start Frontend Agent") && am.auto_line.startsWith("Auto: Frontend Agent takes cards"),
    next_column: !!nc.self_link_refused && nc.cleared && !!nc.auto_without_next_refused && nc.stayed_manual && nc.linked_to_done && nc.error_gone,
    review: (out.review as { you: boolean; merged_to?: string }).you && (out.review as { merged_to?: string }).merged_to === "Deploy",
    add_column: ac.made && ac.category === "testing" && ac.auto === false && ac.shown,
    reorder: !!(out.reorder as { moved: boolean }).moved,
    bins_off: bo.backlog.disabled && !!bo.backlog.why?.includes("last Backlog") && bo.done.disabled && !!bo.done.why?.includes("last Done"),
    confirm: !!cf.text?.includes("Its card goes to") && cf.default_target === "Testing (the column before)" && !!cf.text?.includes("Testing links to Deploy instead.") && cf.kept,
    remove: !!rm.confirm?.includes("It has no cards.") && rm.removed && rm.off_screen,
    done_confirm: (() => { const d = out.done_confirm as { archived_one: boolean; shipped: boolean; bin_on: boolean; text?: string | null; default_target?: string | null; shipped_gone: boolean; done_kept: boolean };
      return d.archived_one && d.shipped && d.bin_on && !!d.text?.includes("Its archived card goes to") && d.default_target === "Shipped (the column before)" && d.shipped_gone && d.done_kept; })(),
    labels: lb.created && !!lb.duplicate_refused && lb.only_one && !!lb.remove_confirm?.includes("1 card loses it.") && lb.removed,
    branch: br.added && br.shown && br.empty_spot && br.removed && br.development_locked,
    props_new_label: !!(out.props_new_label as { on_card: boolean }).on_card,
  };
  const failed = Object.entries(checks).filter(([, v]) => !v).map(([k]) => k);
  return { ok: failed.length === 0, failed, ...out };
}

/** Task page Run panel against the fake Claude Code: Run (it hangs), see it live, Stop, then Run again
 * without the hang and watch the card move to Testing. */
export async function runProbe(taskId: string, api: {
  getTask: (id: string) => Promise<{ stateName: string }>;
  clearHang: (id: string) => Promise<void>;
  lastRunStatus: (id: string) => Promise<string | undefined>;
}) {
  const runButton = () => [...document.querySelectorAll(".run-card button")].find((b) => b.textContent?.trim() === "Run") as HTMLButtonElement | undefined;
  const first = await waitFor(runButton, 6000);
  if (!first) return { ok: false, error: "no Run button" };
  first.click();
  const live = await waitFor(() => document.querySelector(".run-card.live") as HTMLElement | null, 6000);
  const started = !!(await waitFor(() => (document.querySelector(".run-card.live .run-stream")?.textContent ?? "").includes("Started") || null, 4000));
  buttonByText(document.querySelector(".run-card.live") ?? document, "Stop")?.click();
  let stopped: string | undefined;
  for (let i = 0; i < 60 && stopped !== "cancelled"; i++) { await sleep(100); stopped = await api.lastRunStatus(taskId); }
  await api.clearHang(taskId);
  const again = await waitFor(() => (!document.querySelector(".run-card.live") ? runButton() : undefined), 6000);
  again?.click();
  let state = "";
  for (let i = 0; i < 80 && state !== "Testing"; i++) { await sleep(100); state = (await api.getTask(taskId)).stateName; }
  const shown = !!(await waitFor(() => (document.querySelector(".run-card")?.textContent ?? "").includes("Ready for testing") || null, 4000));
  const ok = !!live && started && stopped === "cancelled" && state === "Testing" && shown;
  return { ok, live_panel: !!live, stream_started: started, stopped, state, result_shown: shown };
}

/** Chat page against the fake Claude Code: the setup panel opens the Chief's form (HT-49: only the basics), saving it
 * makes the Chief, then a message streams an answer whose tool card shows its create_task, refused since HT-46. */
export async function chatProbe(listTitles: () => Promise<string[]>) {
  const setup = await waitFor(() => document.querySelector(".chat-setup .btn.primary") as HTMLButtonElement | null, 6000);
  if (!setup) return { ok: false, error: "no setup panel" };
  setup.click();
  const dialog = await waitFor(() => document.querySelector("[role=dialog]") as HTMLElement | null);
  if (!dialog) return { ok: false, error: "the agent form did not open" };
  const onTeam = window.location.hash.startsWith("#/team");
  // HT-49: the Chief's form keeps only the basics (Runs on, Model, Effort and Instructions): no Name, Role or Chat to set
  const basics = !dialog.querySelector("#a-name") && !dialog.querySelector("#a-role") && !dialog.querySelector("#a-chat");
  await waitFor(() => (dialog.querySelector(".cm-content")?.textContent ?? "").includes("Chat page") || null, 3000);
  buttonByText(dialog, "Add agent")?.click();
  const agentPage = !!(await waitFor(() => (document.querySelector(".entity-head h1")?.textContent ?? "") === "Chief" || null, 4000));
  window.location.hash = "#/chat";
  // GA-41: the text box is a Markdown editor without a toolbar.
  const box = await waitFor(composer, 4000);
  if (!box) return { ok: false, error: "no composer", basics, onTeam, agentPage };
  // HT-53: the empty box's height as the chat first shows, and a second later (Jefsev's odd space: taller at one open)
  const opened = { first: tallBoxHeight(), later: NaN };
  await sleep(1000);
  opened.later = tallBoxHeight();
  typeIn(box, "create task Chat probe task in KADE");
  await sleep(50);
  enter(box);
  // HT-46: making a card is a project's Coordinator's work now, so the Chief's create_task (through the real hersir-mcp shim
  // and socket) is refused with the card's words, the answer says so ("Here is the overview.": no card made) and no card is made
  const card = await waitFor(() => [...document.querySelectorAll(".tool-card")].find((e) => (e.textContent ?? "").includes("create_task")) ?? null, 15000);
  const reply = !!(await waitFor(() => [...document.querySelectorAll(".chat-msg.agent")].some((e) => (e.textContent ?? "").includes("Here is the overview.")) || null, 15000));
  // Without this answer the start has failed, and each check after it would wait for an answer too, past the start's 40 s:
  // report now, with what the chat says went wrong.
  if (!card || !reply) return { ok: false, error: "no first answer from the Chief to its create_task", notes: textsOf(".chat-note"), tool_card: card?.textContent, reply };
  const made = (await listTitles()).includes("Chat probe task");
  // HT-9: the first message goes in the one chat you write in: the address stays #/chat, and there is no list of chats
  const thread = window.location.hash === "#/chat" && !document.querySelector(".chat-threads, .chat-read-only");
  const main = await mainChat();
  const mainMessages = await chatMessages(main.id);
  const refusedCall = mainMessages.find((m) => m.toolName === "mcp__hersir__create_task")?.tool ?? null;
  const refused = refusedCall?.isError === true
    && String(refusedCall.result ?? "") === "create_task is the Coordinator's now: hand the request to the project's Coordinator with hand_to_coordinator.";
  const threads = (await listChatThreads()).map((t) => t.id);
  const listed = threads.join() === main.id && mainMessages.some((m) => m.role === "user");
  const first = onTeam && basics && agentPage && !!card && reply && refused && !made && thread && listed;
  const layout = await composerLayoutProbe(opened);
  const runsOn = await pillAndQueueProbe();
  const linksAndFiles = await chatPickerAndFilesProbe();
  const ok = first && layout.ok && runsOn.ok && linksAndFiles.ok;
  return { ok, on_team: onTeam, basics, agent_page: agentPage, tool_card: card?.textContent, reply, refused, refused_call: refusedCall, task_made: made,
    stays_at_chat: thread, in_main_chat: listed, threads: threads.length, composer_layout: layout, runs_on: runsOn, links_and_files: linksAndFiles };
}

const rectOf = (el: Element | null | undefined) => el?.getBoundingClientRect();
const round = (n: number | undefined) => (n === undefined ? undefined : Math.round(n * 10) / 10);

/** HT-53: the chat's own box (composer-tall), as tall as it is now. HT-78: the board's text box is the same box, so the chat's
 *  is the one in .chat-composer. */
const tallBoxHeight = () => document.querySelector(".chat-composer .composer-box.composer-tall")?.getBoundingClientRect().height ?? NaN;

/** GA-83, HT-53 (like Claude's), HT-65 (like T3 Code), in a chat that has answered once, in the 1280x720 window: the composer
 * is one rounded box (radius 20), 760 wide and, while empty, 100 to 125 high: two lines of room for the text, from its line
 * height (112 at the chat's 16px). The text spans the box, its first line (the placeholder) near the box's top left, and
 * under it, at the box's foot, one row: + (36 square) 9 px in from its left edge and a round Send (36) 9 px in from its
 * right edge, both 9 px up from its bottom, and nothing else. Under the box, 6 px below it, a quiet 28 px row: the @ hint
 * on the left, whole, with no Enter or Shift Enter tips and no Runs on, and (HT-97) the pills on the right (pillsUnderBox):
 * HT-123: one trigger there, "Chief · C Opus 5.5" ("Chief ·" whole, the CLI's letter, the model, a caret; the effort in its
 * title), and no pill. A
 * press on the hint, the box's edge or the room between + and Send puts the cursor in the text. The empty box has the same
 * height when the chat first showed and a second later (`opened`, measured by chatProbe), now, and back from the board, at
 * once and a second later. */
async function composerLayoutProbe(opened: { first: number; later: number }) {
  const pillEl = await waitFor(() => (!document.querySelector(".composer-box .stop-btn") ? trigger() : null), 8000);
  const boxEl = document.querySelector(".composer-box") as HTMLElement | null;
  const footEl = document.querySelector(".composer-foot") as HTMLElement | null;
  if (!pillEl || !boxEl || !footEl) return { ok: false, error: "no idle composer with the trigger under its box" };
  const rowEl = boxEl.querySelector(".composer-actions");
  const pills = pillsUnderBox(boxEl, footEl);
  const oneBox = document.querySelectorAll(".composer-box").length === 1 && document.querySelectorAll(".composer-foot").length === 1
    && boxEl.classList.contains("composer-tall")
    && boxEl.nextElementSibling === footEl && footEl.parentElement?.lastElementChild === footEl
    && !boxEl.querySelector(".composer-foot, .composer-hint") && !!footEl.querySelector(".composer-hint") && footEl.contains(pillEl)
    // HT-123: one trigger, the Chief's, in the pills' place (HT-97: under the box, none in its row), and no pill
    && document.querySelectorAll('.runs-on-trigger[data-who="chief"]').length === 1 && document.querySelectorAll(".runs-on-pill").length === 0
    && pills.pills.join() === "chief" && !rowEl?.querySelector(".runs-on-trigger, .runs-on-pill")
    // in the row under the box, only the trigger is a button
    && [...footEl.querySelectorAll("button")].every((b) => b.classList.contains("runs-on-trigger-btn"))
    && !footEl.querySelector("select") && !document.querySelector('select[aria-label="Runs on"]');
  const radius = parseFloat(getComputedStyle(boxEl).borderTopLeftRadius);
  const boxR = rectOf(boxEl)!;
  const row = rectOf(rowEl)!;
  const editor = rectOf(boxEl.querySelector(".composer-editor"))!;
  const line = rectOf(boxEl.querySelector(".cm-line"))!;
  const foot = rectOf(footEl)!;
  const plus = rectOf(boxEl.querySelector(".composer-plus"))!;
  const sendEl = boxEl.querySelector('button[aria-label="Send"]') as HTMLElement;
  const send = rectOf(sendEl)!;
  const hint = rectOf(footEl.querySelector(".composer-hint"))!;
  const pillR = rectOf(pillEl)!;
  const mid = (r: DOMRect) => r.top + r.height / 2;
  const size = Math.abs(boxR.width - 760) <= 1 && boxR.height >= 100 && boxR.height <= 125;
  const buttons = plus.width === 36 && plus.height === 36 && send.width === 36 && send.height === 36 && getComputedStyle(sendEl).borderTopLeftRadius === "50%";
  // the text across the box above the row; its first line at the top left (the box's border and padding, and the text's 6)
  const textAbove = editor.left - boxR.left <= 10 && boxR.right - editor.right <= 10 && editor.bottom <= row.top + 0.5 && rowEl?.parentElement === boxEl
    && line.top - boxR.top <= 16 && line.left - boxR.left <= 16;
  // + and Send in one row at the box's foot, + at the left and Send at the right
  const atFoot = Math.abs(plus.left - boxR.left - 9) <= 1 && Math.abs(boxR.right - send.right - 9) <= 1 && Math.abs(boxR.bottom - send.bottom - 9) <= 1
    && Math.abs(mid(plus) - mid(send)) <= 1 && line.bottom <= plus.top;
  // HT-65, HT-97: the pill under the box, last on the right of the row under it, 10 px in from its right edge, on its middle
  const pillUnder = pills.ok && pillR.top >= boxR.bottom && Math.abs(foot.right - pillR.right - 10) <= 1 && Math.abs(mid(pillR) - mid(foot)) <= 1;
  // and in the box's row nothing between + and Send
  const nothingBetween = !!rowEl && [...rowEl.querySelectorAll("button")].every((b) => b === sendEl || b.classList.contains("composer-plus"));
  const pillWords = { who: textOf(pillEl.querySelector(".runs-on-trigger-who")), letter: textOf(pillEl.querySelector(".sb-cli")),
    line: textOf(pillEl.querySelector(".runs-on-trigger-text")), title: pillEl.title };
  // HT-123: "Chief ·" whole, not cut, inside the trigger
  const whoEl = pillEl.querySelector<HTMLElement>(".runs-on-trigger-who");
  const whoR = rectOf(whoEl);
  const chiefWhole = !!whoEl && !!whoR && whoR.width > 0 && whoR.right <= pillR.right + 0.5 && whoEl.scrollWidth <= whoEl.clientWidth + 1;
  const pillSays = pillWords.who === "Chief ·" && chiefWhole && pillWords.letter === "C" && pillWords.line.length > 0 && !!pillEl.querySelector(".lucide-chevron-down")
    && pillWords.title.startsWith("What the Chief answers on: ") && pillWords.title.endsWith(". A change applies from the next message");
  const under = Math.abs(foot.top - boxR.bottom - 6) <= 1 && Math.abs(foot.height - 28) <= 0.5;
  const tips = [...footEl.querySelectorAll(".composer-hint > span")].map((s) => ({ text: textOf(s), r: rectOf(s)! }));
  // the hint whole, not cut, in this 760 wide box beside the two pills
  const tipEl = footEl.querySelector<HTMLElement>(".composer-hint > span");
  const whole = !!tipEl && tipEl.scrollWidth <= tipEl.clientWidth + 1 && tipEl.getBoundingClientRect().width > 0;
  const onlyAt = tips.length === 1 && tips[0]!.text === "@ links a task, project, client or agent" && tips[0]!.r.right <= hint.right + 0.5 && whole
    && !/Enter|Shift/.test(textOf(footEl));
  // two lines of room for the empty text: its content without its padding, in its line height
  const content = boxEl.querySelector(".cm-content") as HTMLElement;
  const cs = getComputedStyle(content);
  const lines = (rectOf(content)!.height - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom)) / parseFloat(cs.lineHeight);
  const twoLines = lines > 1.8 && lines < 2.2;
  // A press on the @ hint, on the box's own edge, then on the room between + and Send, focuses the text and keeps the press
  // from doing anything else.
  const pressFocuses = (el: Element) => {
    (document.activeElement as HTMLElement | null)?.blur();
    const quiet = !el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    return quiet && content.contains(document.activeElement);
  };
  const tipFocuses = pressFocuses(footEl.querySelector(".composer-hint > span")!);
  const edgeFocuses = pressFocuses(boxEl);
  const rowFocuses = !!rowEl && pressFocuses(rowEl);
  // Back from the board: the empty box opens at the same height, and a second later it still is. (HT-78: the board's own text
  // box is the Chief chat's box too, composer-tall and all, so the chat's is waited for in .chat-composer.)
  window.location.hash = "#/board";
  const left = !!(await waitFor(() => (document.querySelector(".chat-composer .composer-tall") ? null : true), 4000));
  window.location.hash = "#/chat";
  const backAgain = await waitFor(() => document.querySelector(".chat-composer .composer-tall .cm-content"), 5000);
  const back = { first: backAgain ? tallBoxHeight() : NaN, later: NaN };
  await sleep(1000);
  back.later = tallBoxHeight();
  const heights = [opened.first, opened.later, boxR.height, back.first, back.later];
  const sameHeight = left && heights.every((h) => Math.abs(h - boxR.height) <= 0.5);
  const ok = oneBox && radius === 20 && size && buttons && textAbove && atFoot && nothingBetween && under && onlyAt && pillUnder && pillSays
    && twoLines && tipFocuses && edgeFocuses && rowFocuses && sameHeight;
  return { ok, one_box: oneBox, radius, size, buttons, text_above: textAbove, row_at_foot: atFoot, nothing_between: nothingBetween, row_under_box: under,
    only_at_hint: onlyAt, hint_whole: whole, hint_texts: tips.map((t) => t.text), empty_lines: round(lines), pill_under: pillUnder, pills, pill_says: pillSays,
    pill: pillWords, chief_whole: chiefWhole,
    tip_focuses: tipFocuses, edge_focuses: edgeFocuses, row_focuses: rowFocuses, same_height: sameHeight, heights: heights.map(round),
    px: { box: [round(boxR.left), round(boxR.right), round(boxR.width), round(boxR.height)], editor: [round(editor.left), round(editor.right), round(editor.height)],
      first_line: [round(line.top - boxR.top), round(line.left - boxR.left)], row: [round(row.top - boxR.top), round(boxR.bottom - row.bottom)],
      plus: [round(plus.left), round(plus.width), round(plus.height)], send: [round(send.right), round(send.width), round(send.height)],
      foot: [round(foot.top - boxR.bottom), round(foot.height)], hint_w: round(hint.width),
      pill: [round(pillR.left), round(pillR.right), round(pillR.width), round(pillR.height), round(foot.right - pillR.right)] } };
}

/** HT-97: the pills of a text box (`box` its .composer-box, `foot` the row under it) are under it, none in the box's own row
 * (+, Stop and Send only): in .composer-pills, on the right of that row, 10 px in from its right edge, with the @ hint
 * on their left, 10 px in from its left edge. Each pill is 24 px high, within the 28 px row, with 12 px words in the
 * hint's colour (quiet, while the pointer isn't on it and it isn't open). `pills` lists each pill's data-who in order.
 * HT-123: the Chief chat's one trigger (.runs-on-trigger) is its pill. */
function pillsUnderBox(box: Element | null, foot: Element | null) {
  const group = foot?.querySelector(".composer-pills") ?? null;
  const pills = [...(group?.querySelectorAll<HTMLElement>(".runs-on-pill, .runs-on-trigger") ?? [])];
  const hint = foot?.querySelector(".composer-hint") ?? null;
  const footR = rectOf(foot), groupR = rectOf(group), hintR = rectOf(hint);
  const hintColor = hint ? getComputedStyle(hint).color : null;
  const sizes = pills.map((p) => {
    const btn = p.querySelector<HTMLElement>(".runs-on-pill-btn, .runs-on-trigger-btn");
    const r = rectOf(btn);
    const cs = btn ? getComputedStyle(btn) : null;
    const within = !!r && !!footR && r.top >= footR.top - 0.5 && r.bottom <= footR.bottom + 0.5;
    return { height: round(r?.height), font: cs?.fontSize ?? null, quiet: !!cs && cs.color === hintColor, within };
  });
  const small = sizes.length > 0 && sizes.every((s) => s.height === 24 && s.font === "12px" && s.quiet && s.within);
  const noneInBox = !!box && !box.querySelector(".runs-on-pill, .runs-on-trigger, .composer-pills");
  const right = !!footR && !!groupR && Math.abs(footR.right - groupR.right - 10) <= 1;
  const hintLeft = !!footR && !!groupR && !!hintR && Math.abs(hintR.left - footR.left - 10) <= 1 && hintR.right <= groupR.left + 0.5;
  const ok = noneInBox && small && right && hintLeft;
  return { ok, pills: pills.map((p) => p.dataset.who ?? ""), none_in_box: noneInBox, small, right, hint_left: hintLeft, sizes,
    px: { foot: [round(footR?.left), round(footR?.right)], group: [round(groupR?.left), round(groupR?.right)], hint: [round(hintR?.left), round(hintR?.right)] } };
}

const enter = (el: HTMLElement) => el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true, cancelable: true }));
const composer = () => document.querySelector(".composer-box .cm-content") as HTMLElement | null;
/** Types into a CodeMirror editor the way a keyboard would: focused, at the cursor. */
function typeIn(el: HTMLElement, text: string) {
  el.focus();
  document.execCommand("insertText", false, text);
}
const sentCount = () => document.querySelectorAll(".chat-msg.user:not(.queued)").length;

/** GA-41 in a chat that is not answering: + opens a menu upward with Add files and Link an item; Link an item types @ and
 * opens the picker above the text box with the kinds; @task. lists tasks; Enter links one without sending; Shift+Enter adds
 * a line; Enter sends, and the sent message shows the link as a chip. Then files: Tauri's drag-and-drop events (sent
 * through Tauri's event system, as the native drop sends them; a real OS drop can't be made headless) show the drop state
 * and add the file as a removable chip, refusing a folder with why; sending sends the file, the message shows it and the
 * Team Lead's prompt names it; after reopening the chat the chips and the file are still there. */
async function chatPickerAndFilesProbe() {
  const idle = await waitFor(() => { const c = composer(); return c && !document.querySelector(".composer-box .stop-btn") ? c : null; }, 15000);
  const plus = document.querySelector(".composer-box .composer-plus") as HTMLButtonElement | null;
  if (!idle || !plus) return { ok: false, error: "no idle composer or no + button" };
  const threadId = (await mainChat()).id;
  // GA-190: a long chat has only the messages in sight on the page, so what was sent is counted where it is saved
  const savedUsers = async () => (await chatMessages(threadId)).filter((m) => m.role === "user").length;
  const savedBefore = await savedUsers();
  // GA-83: the empty text box's height (two lines), which it gets back after a send.
  const cmHeight = () => rectOf(document.querySelector(".composer-editor .cm-editor"))?.height ?? NaN;
  const emptyH = cmHeight();
  plus.click();
  const menu = await waitFor(() => document.querySelector('.composer-box .pop.up[role="menu"]') as HTMLElement | null, 2000);
  const items = menu ? textsOf("button", menu) : [];
  const menuUp = !!menu && menu.getBoundingClientRect().bottom <= plus.getBoundingClientRect().top + 1;
  if (menu) buttonByText(menu, "Link an item")?.click();
  const kinds = await pickerReady((r) => r.length === 6);
  const menuClosed = !document.querySelector('.composer-box .pop[role="menu"]');
  const content = composer()!;
  const typedAt = docOf(content) === "@";
  const pk = document.querySelector(".item-picker")?.getBoundingClientRect();
  const pickerUp = !!pk && pk.bottom <= content.getBoundingClientRect().bottom && pk.top < content.getBoundingClientRect().top;
  typeIn(content, "task.");
  const tasks = await pickerReady(onlyTasks);
  const before = sentCount();
  enter(content);
  await sleep(300);
  const linked = docOf(content);
  const enterLinks = /^\[[A-Z][A-Z0-9]*-\d+ - [^\]]+\]\(hersir:task\/[A-Z][A-Z0-9]*-\d+\) $/.test(linked) && sentCount() === before;
  const chipInBox = !!content.querySelector(".cm-item-chip");
  press(content, "Enter", 13, { shiftKey: true });
  typeIn(content, "please look");
  await sleep(100);
  const twoLines = docOf(content).split("\n").length === 2 && sentCount() === before;
  enter(content);
  const sentChip = await waitFor(() => [...document.querySelectorAll(".chat-msg.user:not(.queued) .bubble a.item-chip.kind-task")].pop() as HTMLElement | null, 4000);
  const cleared = !!(await waitFor(() => (docOf(composer()!) === "" ? true : null), 3000));
  await sleep(100);
  const sentBackToTwo = Math.abs(cmHeight() - emptyH) <= 1;
  await waitFor(() => (!document.querySelector(".composer-box .stop-btn") && !document.querySelector(".chat-working") ? true : null), 15000);

  // Files, dropped the way Tauri reports a native drop: physical pixels over the Chat page.
  const data = (await appInfo()).data_dir;
  const file = `${data}/gizai.db`;
  const main = document.querySelector(".chat-main")!.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const position = { x: Math.round((main.left + main.width / 2) * dpr), y: Math.round((main.top + main.height / 3) * dpr) };
  let emitError: string | null = null;
  try {
    await emit("tauri://drag-enter", { paths: [file, data], position });
    await emit("tauri://drag-over", { position });
  } catch (e) { emitError = String(e); }
  if (emitError) return { ok: false, error: `couldn't send Tauri's drag events: ${emitError}` };
  const dropState = textOf(await waitFor(() => document.querySelector(".chat-main.dropping .chat-drop"), 2000));
  await emit("tauri://drag-drop", { paths: [file, data], position });
  const chips = await waitFor(() => { const n = textsOf(".composer-box .files.compact li b"); return n.length ? n : null; }, 4000);
  // GA-83: the chips sit above the text, inside the box.
  const chipsAbove = (rectOf(document.querySelector(".composer-box .files.compact"))?.bottom ?? Infinity)
    <= (rectOf(document.querySelector(".composer-box .composer-editor"))?.top ?? -Infinity) + 0.5;
  const dropGone = !document.querySelector(".chat-drop");
  const refused = textOf(await waitFor(() => document.querySelector(".chat-composer .chat-banner.warn"), 2000));
  (document.querySelector('.composer-box button[aria-label="Remove gizai.db"]') as HTMLButtonElement | null)?.click();
  const removed = !!(await waitFor(() => (!document.querySelector(".composer-box .files.compact") ? true : null), 2000));
  await emit("tauri://drag-enter", { paths: [file], position });
  await emit("tauri://drag-drop", { paths: [file], position });
  const again = await waitFor(() => { const n = textsOf(".composer-box .files.compact li b"); return n.length ? n : null; }, 4000);
  typeIn(composer()!, "here is a file");
  enter(composer()!);
  const sentFile = await waitFor(() => [...document.querySelectorAll(".chat-msg.user:not(.queued)")].pop()?.querySelector(".msg-files b") ?? null, 5000);
  const chipsCleared = !!(await waitFor(() => (!document.querySelector(".composer-box .files.compact") ? true : null), 3000));
  await waitFor(() => (!document.querySelector(".composer-box .stop-btn") && !document.querySelector(".chat-working") ? true : null), 15000);
  const saved = (await chatMessages(threadId)).filter((m) => m.role === "user").pop();

  // The text box grows with its lines up to 200 px, then scrolls; emptied again by hand.
  const box = composer()!;
  const cm = () => document.querySelector(".composer-editor .cm-editor") as HTMLElement;
  const oneLine = cm().getBoundingClientRect().height;
  // HT-53: the box keeps its empty height for two lines, then grows a line at a time; + and Send stay at its foot
  const emptyBox = tallBoxHeight();
  const byLines: number[] = [];
  typeIn(box, "line");
  for (let i = 0; i < 14; i++) {
    press(box, "Enter", 13, { shiftKey: true }); typeIn(box, "line");
    if (i < 3) { await sleep(50); byLines.push(tallBoxHeight() - emptyBox); }
  }
  await sleep(200);
  const tall = cm().getBoundingClientRect().height;
  const scroller = document.querySelector(".composer-editor .cm-scroller") as HTMLElement;
  const overflow = scroller.scrollHeight - scroller.clientHeight;
  const sentSaved = (await savedUsers()) - savedBefore;
  const lineH = parseFloat(getComputedStyle(box).lineHeight);
  const byLine = byLines.length === 3 && byLines.every((d, i) => Math.abs(d - i * lineH) <= 1);
  const fullBox = rectOf(document.querySelector(".composer-box.composer-tall"))!;
  const fullPlus = rectOf(document.querySelector(".composer-box .composer-plus"))!;
  const fullSend = rectOf(document.querySelector(".composer-box .composer-send"))!;
  const rowAtFoot = Math.abs(fullBox.bottom - fullPlus.bottom - 9) <= 1 && Math.abs(fullBox.bottom - fullSend.bottom - 9) <= 1
    && cm().getBoundingClientRect().bottom <= fullPlus.top + 0.5;
  const grows = oneLine < 60 && tall > 150 && tall <= 201 && overflow > 20 && sentSaved === 2 && byLine && rowAtFoot;
  const view = EditorView.findFromDOM(box)!;
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: "" } });
  await sleep(100);
  const shrinks = sentBackToTwo && Math.abs(cmHeight() - emptyH) <= 1;

  // While the Team Lead is paused: the text box, + and drops are off.
  const leadId = (await listChatThreads()).find((t) => t.id === threadId)?.agentId ?? "";
  await setAgentStatus(leadId, "paused");
  const off = !!(await waitFor(() => document.querySelector(".composer-box.disabled"), 4000));
  const plusOff = !!(document.querySelector(".composer-box .composer-plus") as HTMLButtonElement | null)?.disabled;
  (document.querySelector(".composer-box .composer-plus") as HTMLElement | null)?.click();
  await sleep(150);
  const noMenu = !document.querySelector('.composer-box .pop[role="menu"]');
  await emit("tauri://drag-enter", { paths: [file], position });
  await emit("tauri://drag-over", { position });
  await sleep(300);
  const noDropState = !document.querySelector(".chat-drop");
  await emit("tauri://drag-drop", { paths: [file], position });
  await sleep(500);
  const noDrop = !document.querySelector(".composer-box .files.compact");
  await setAgentStatus(leadId, "active");
  const on = !!(await waitFor(() => (document.querySelector(".composer-box") && !document.querySelector(".composer-box.disabled") ? true : null), 4000));
  const pausedOk = off && plusOff && noMenu && noDropState && noDrop && on;

  // Reopened: the link and the file are still shown.
  window.location.hash = "#/chats";
  await waitFor(() => (!document.querySelector(".chat-msg.user") ? true : null), 3000);
  window.location.hash = "#/chat";
  const reopenedChip = await waitFor(() => document.querySelector(".chat-msg.user .bubble a.item-chip.kind-task") as HTMLElement | null, 5000);
  const reopenedFile = textOf(await waitFor(() => document.querySelector(".chat-msg.user .msg-files b"), 5000));
  // A click on the chip opens the task: beside the chat since GA-297 (a Card tab, the chat stays), its page with Ctrl+click
  // (Cmd+click on macOS).
  const chatHash = window.location.hash;
  reopenedChip?.click();
  const chipKey = decodeURIComponent((reopenedChip?.getAttribute("href") ?? "").replace(/^hersir:task\//, "")).toUpperCase();
  const beside = await waitFor(() => (document.querySelector(`.chat-side .card-tab[aria-selected=true][data-tab="card:${chipKey}"]`) && window.location.hash === chatHash ? chipKey : null), 3000);
  reopenedChip?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ctrlKey: !isMac(), metaKey: isMac() }));
  const opened = await waitFor(() => (window.location.hash.startsWith("#/task/") ? window.location.hash : null), 3000);

  const ok = JSON.stringify(items) === JSON.stringify(["Add files", "Link an item"]) && menuUp && menuClosed && JSON.stringify(kinds) === JSON.stringify(KINDS)
    && typedAt && pickerUp && !!tasks && enterLinks && chipInBox && twoLines && !!sentChip && cleared
    && dropState === "Drop to add to this message" && JSON.stringify(chips) === '["gizai.db"]' && dropGone && refused.includes("is a folder, not a file") && removed
    && JSON.stringify(again) === '["gizai.db"]' && textOf(sentFile) === "gizai.db" && chipsCleared && saved?.files?.[0]?.name === "gizai.db"
    && !!reopenedChip && reopenedFile === "gizai.db" && !!beside && !!opened && grows && pausedOk && chipsAbove && shrinks;
  return { ok, grows: { ok: grows, one_line: oneLine, tall, overflow, by_line: byLines, row_at_foot: rowAtFoot, sent_saved: sentSaved, sent_in_page: sentCount() - before, back_to_two_lines: shrinks, sent_back_to_two_lines: sentBackToTwo, empty: emptyH }, chips_above_text: chipsAbove, paused: { ok: pausedOk, off, plus_off: plusOff, no_menu: noMenu, no_drop_state: noDropState,
    no_drop: noDrop, on_again: on }, menu: items, menu_up: menuUp, menu_closed: menuClosed, kinds, typed_at: typedAt, picker_up: pickerUp, tasks: tasks?.slice(0, 3),
    enter_links_without_sending: enterLinks, chip_in_box: chipInBox, shift_enter_new_line: twoLines, sent_chip: sentChip?.textContent, cleared,
    drop_state: dropState, chips, drop_state_gone: dropGone, refused, removed, dropped_again: again, sent_file: textOf(sentFile), chips_cleared: chipsCleared,
    saved_files: saved?.files?.map((f) => f.name), reopened_chip: reopenedChip?.textContent, reopened_file: reopenedFile, chip_beside: beside, chip_opens: opened };
}
/** HT-123: the Chief chat's one trigger under the text box on the right (HT-97's place), "Chief · C Opus 5.5", and its panel. */
const trigger = () => document.querySelector('.composer-foot .composer-pills .runs-on-trigger[data-who="chief"] .runs-on-trigger-btn') as HTMLButtonElement | null;
const triggerPanel = () => document.querySelector('.runs-on-trigger[data-who="chief"] .runs-on-panel') as HTMLElement | null;
/** A row of the open panel, by its name: "Chief", "Coordinators", "HT Coordinator", a project's name. */
const panelRow = (name: string) => triggerPanel()?.querySelector<HTMLTableRowElement>(`tr.rop-row[data-who="${CSS.escape(name)}"]`) ?? null;
/** A row's CLI switch: its buttons. */
const switchOf = (row: Element | null) => [...(row?.querySelectorAll<HTMLButtonElement>(".rop-row-clis button") ?? [])];
const userSaid = (text: string) => [...document.querySelectorAll(".chat-msg.user:not(.queued)")].some((e) => (e.textContent ?? "").includes(text));

/** GA-50, HT-65, HT-123, in a chat that has answered once: the one trigger under the text box opens a panel upward over the
 * chat, from the row under the box: its right edge on the row's, no wider than the row and inside the window (HT-97). It has a
 * row per line, the Chief's first, then the Coordinators' (the demo data's projects have Coordinators), then one per
 * Coordinator in this chat ("HT Coordinator"). The Chief's row has, all in sight, its CLI switch (each coding CLI's letter
 * and its name in the title; Codex there, a choice or greyed saying why), the model's select (the account's models, one
 * chosen) and Reasoning (the efforts, one chosen). The focus starts on the Chief's CLI; every control is reachable with Tab,
 * and Tab on the last goes to the first, Shift+Tab on the first to the last; Esc closes it and gives the trigger the focus,
 * and so does a click outside. Claude Code 2 on the Chief's row, then Medium, save at once: the Chief's line in Settings →
 * Defaults is Claude Code 2 with Medium, the main chat has no Runs on of its own, the panel stays open, and the trigger's
 * title says Claude Code 2 and Medium. Then, while a slow answer is written, the row under the box keeps the @ hint (and the
 * trigger), Stop shows before Send, and the text box says the Chief reads a message at its next step (HT-63); Enter sends a
 * message into that answer: it shows in the chat at once, not queued, and as this fake doesn't read it, it is answered next by
 * itself, once; that answer runs on Claude Code 2 ("Now on Claude Code 2."). */
async function pillAndQueueProbe() {
  // The first answer's text shows before its turn has ended: wait for the turn to end.
  const btn = await waitFor(() => (!document.querySelector(".composer-box .stop-btn") ? trigger() : null), 8000);
  if (!btn) return { ok: false, error: "no trigger under the text box" };
  btn.click();
  const popEl = await waitFor(triggerPanel, 3000);
  if (!popEl) return { ok: false, error: "a click on the trigger opened no panel" };
  const popR = rectOf(popEl)!, rowR = rectOf(btn.closest(".composer-foot"))!;
  const upward = popR.bottom <= rectOf(btn)!.top + 0.5 && btn.getAttribute("aria-expanded") === "true" && popR.top >= 0
    && Math.abs(popR.right - rowR.right) <= 1 && popR.left >= rowR.left - 0.5 && popR.right <= window.innerWidth;
  // the rows: the Chief's, the Coordinators', then each Coordinator's (read once the panel is open)
  await sleep(300);
  const rows = [...(triggerPanel()?.querySelectorAll<HTMLTableRowElement>("tr.rop-row") ?? [])].map((r) => r.dataset.who ?? "");
  const rowsOk = rows[0] === "Chief" && rows[1] === "Coordinators" && rows.slice(2).every((n) => / Coordinator$/.test(n));
  // the focus starts on the Chief's CLI
  const chiefRow = panelRow("Chief");
  const focusOnChief = !!chiefRow && document.activeElement === chiefRow.querySelector('.rop-row-clis [aria-pressed="true"]');
  // HT-106: a CLI that isn't a choice is greyed (aria-disabled, so a click says why), not disabled. Codex runs the chat since
  // HT-102: in the switch with its letter, a choice, or greyed with its own reason (not found, not signed in, too old) here
  const rail = switchOf(chiefRow).map((b) => ({ title: b.title, letter: textOf(b), disabled: b.disabled || b.getAttribute("aria-disabled") === "true" }));
  const codexOn = rail.some((r) => r.letter === "X" && (r.disabled ? r.title.startsWith("Codex: ") : r.title === "Codex"));
  const accounts = rail.filter((r) => !r.disabled).map((r) => r.title);
  const railOk = codexOn && accounts.includes("Claude Code") && accounts.includes("Claude Code 2");
  // the model's select: the account's list (claude_models, from the fake), one chosen; Reasoning: the efforts, one chosen
  const select = (label: string) => triggerPanel()?.querySelector<HTMLSelectElement>(`select[aria-label="${label}"]`) ?? null;
  const optionsOf = (label: string) => [...(select(label)?.options ?? [])].map((o) => o.text.trim());
  const listed = !!(await waitFor(() => (!select("Chief: model")?.disabled && optionsOf("Chief: model").length > 1 ? true : null), 8000));
  const models = optionsOf("Chief: model");
  const chosenModel = select("Chief: model")?.selectedOptions[0]?.text.trim() ?? "";
  const efforts = optionsOf("Chief: reasoning");
  const reasoningOk = ["Low", "Medium", "High", "Extra high", "Max"].every((e) => efforts.includes(e)) && !!select("Chief: reasoning")?.selectedOptions[0];
  // all in sight at once, inside the panel: the switch, the model and Reasoning
  const inPanel = (el: Element | null) => {
    const r = rectOf(el);
    return !!r && r.width > 0 && r.height > 0 && r.left >= popR.left - 0.5 && r.right <= popR.right + 0.5 && r.top >= popR.top - 0.5 && r.bottom <= popR.bottom + 0.5;
  };
  const allInSight = inPanel(chiefRow?.querySelector(".rop-row-clis") ?? null) && inPanel(select("Chief: model")) && inPanel(select("Chief: reasoning"));
  // Tab: every control can take the focus; from the last to the first, and Shift+Tab from the first to the last
  const key = (el: Element | null, k: string, shiftKey = false) => el?.dispatchEvent(new KeyboardEvent("keydown", { key: k, shiftKey, bubbles: true, cancelable: true }));
  // (the panel's own list: a select still asking for its models is disabled until they come)
  const controls = [...(triggerPanel()?.querySelectorAll<HTMLElement>("button:not(:disabled), select:not(:disabled), input:not(:disabled)") ?? [])];
  const tabbable = controls.length > 3 && controls.every((c) => c.tabIndex >= 0);
  controls[controls.length - 1]?.focus();
  key(document.activeElement, "Tab");
  const tabWraps = document.activeElement === controls[0];
  key(document.activeElement, "Tab", true);
  const shiftTabWraps = document.activeElement === controls[controls.length - 1];
  // Esc closes it and gives the trigger the focus
  key(document.activeElement, "Escape");
  const escCloses = !!(await waitFor(() => (!triggerPanel() ? true : null), 2000)) && document.activeElement === btn && btn.getAttribute("aria-expanded") === "false";
  // a click outside closes it
  btn.click();
  const reopened = !!(await waitFor(triggerPanel, 2000));
  document.querySelector(".chat-scroll")?.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
  const outsideCloses = reopened && !!(await waitFor(() => (!triggerPanel() ? true : null), 2000));

  // Claude Code 2 on the Chief's row, then Medium: the Chief's line, saved at once
  const cc2 = (await chatClis()).find((c) => c.name === "Claude Code 2");
  btn.click();
  await waitFor(triggerPanel, 2000);
  switchOf(panelRow("Chief")).find((b) => b.title === "Claude Code 2")?.click();
  const onCc2 = !!(await waitFor(() => (switchOf(panelRow("Chief")).find((b) => b.title === "Claude Code 2")?.getAttribute("aria-pressed") === "true"
    && !select("Chief: model")?.disabled && optionsOf("Chief: model").length > 1 ? true : null), 8000));
  const effortSel = await waitFor(() => select("Chief: reasoning"), 3000);
  if (effortSel) {
    effortSel.value = "medium";
    effortSel.dispatchEvent(new Event("change", { bubbles: true }));
  }
  const mainId = (await mainChat()).id;
  let saved = false;
  for (let i = 0; i < 40 && !saved && cc2; i++) {
    await sleep(100);
    const chief = (await runsOnDefaults()).chief;
    saved = chief.cli === cc2.id && chief.effort === "medium";
  }
  const chatCleared = !(await listChatThreads()).find((t) => t.id === mainId)?.cli;
  // a change doesn't close the panel; Esc does
  const stillOpen = !!triggerPanel();
  key(triggerPanel(), "Escape");
  const closed = stillOpen && !!(await waitFor(() => (!triggerPanel() ? true : null), 2000));
  const pillSays = !!(await waitFor(() => {
    const title = trigger()?.title ?? "";
    return title.startsWith("What the Chief answers on: Claude Code 2 · ") && title.includes(" · Medium. A change applies") ? true : null;
  }, 3000));

  const box = composer();
  if (!box) return { ok: false, error: "no composer" };
  typeIn(box, "FAKE_CHAT_SLOW what is next?");
  await sleep(50);
  enter(box);
  const answering = !!(await waitFor(() => document.querySelector(".composer-box .stop-btn"), 4000));
  // HT-63: a message goes into the answer once its Claude Code has started (before that it waits in the queue): the working
  // line has left "Starting Claude Code"
  const started = !!(await waitFor(() => {
    const line = textOf(document.querySelector(".chat-working"));
    return line && !line.startsWith("Starting") ? true : null;
  }, 4000));
  // HT-65: while it answers, the row under the box keeps the @ hint; Stop shows before Send (once typed). HT-63: the text
  // box says the Chief reads a message at its next step
  const hintWhile = textsOf(".composer-foot .composer-hint > span");
  const onlyAtWhile = hintWhile.length === 1 && hintWhile[0] === "@ links a task, project, client or agent";
  const placeholderWhile = textOf(document.querySelector(".composer-box .cm-placeholder"));
  const readsNext = placeholderWhile === "Message the Chief. It reads it at its next step";
  const box2 = composer();
  let stopFirst = false;
  let noQueueButton = false;
  if (box2) {
    typeIn(box2, "and one more thing");
    await sleep(50);
    const stop = rectOf(document.querySelector(".composer-box .stop-btn"));
    const sendBtn = rectOf(document.querySelector('.composer-box button[aria-label="Send"]'));
    stopFirst = !!stop && !!sendBtn && stop.right <= sendBtn.left && Math.abs(stop.top - sendBtn.top) <= 1;
    noQueueButton = !document.querySelector('.composer-box button[aria-label="Queue"]');
    enter(box2);
  }
  // HT-63: Enter sends it into the answer: it shows in the chat at once, while the Chief still answers, and not as queued
  const shownAtOnce = !!(await waitFor(() => (userSaid("and one more thing") ? true : null), 3000));
  const whileAnswering = !!document.querySelector(".composer-box .stop-btn");
  const notQueued = ![...document.querySelectorAll(".chat-queue .chat-msg")].some((e) => (e.textContent ?? "").includes("and one more thing"));
  // this fake doesn't read it, so it goes as the next answer by itself: after it, the Chief's text comes from two answers (the
  // one under way, then its own), and it shows once
  const mine = (m: { role: string; bodyMd?: string | null }) => m.role === "user" && (m.bodyMd ?? "").includes("and one more thing");
  let answeredAfter = false;
  for (let i = 0; i < 200 && !answeredAfter; i++) {
    const msgs = await chatMessages(mainId);
    const at = msgs.findIndex(mine);
    answeredAfter = at >= 0 && new Set(msgs.slice(at + 1).filter((m) => m.role === "agent" && m.runId).map((m) => m.runId)).size >= 2;
    if (!answeredAfter) await sleep(100);
  }
  const done = !!(await waitFor(() => (!document.querySelector(".composer-box .stop-btn") ? true : null), 15000));
  const shownOnce = (await chatMessages(mainId)).filter(mine).length === 1 && !document.querySelector(".chat-queue");
  const note = [...document.querySelectorAll(".chat-note")].some((e) => (e.textContent ?? "").includes("Now on Claude Code 2."));
  const ok = upward && rowsOk && focusOnChief && railOk && listed && !!chosenModel && reasoningOk && allInSight && tabbable && tabWraps && shiftTabWraps
    && escCloses && outsideCloses && !!cc2 && onCc2 && saved && chatCleared && closed && pillSays
    && answering && started && onlyAtWhile && readsNext && stopFirst && noQueueButton && shownAtOnce && whileAnswering && notQueued && answeredAfter && done
    && shownOnce && note;
  return { ok, upward, rows, rows_ok: rowsOk, focus_on_chief: focusOnChief, rail, rail_ok: railOk, listed, models, chosen_model: chosenModel, efforts,
    reasoning_ok: reasoningOk, all_in_sight: allInSight, controls: controls.length, tabbable, tab_wraps: tabWraps, shift_tab_wraps: shiftTabWraps,
    esc_closes: escCloses, outside_closes: outsideCloses, cc2: cc2?.id, on_cc2: onCc2, saved, chat_cleared: chatCleared,
    still_open: stillOpen, closed, pill_says: pillSays, pill: textOf(trigger()), pill_title: trigger()?.title, answering, started, only_at_while: onlyAtWhile, hint_while: hintWhile, placeholder_while: placeholderWhile,
    reads_next: readsNext, stop_before_send: stopFirst, no_queue_button: noQueueButton, shown_at_once: shownAtOnce, while_answering: whileAnswering,
    not_queued: notQueued, answered_after: answeredAfter, answer_done: done, shown_once: shownOnce, switch_note: note };
}

const DAY = 86_400_000;
const textOf = (el: Element | null | undefined) => (el?.textContent ?? "").trim();
const textsOf = (sel: string, root: ParentNode = document) => [...root.querySelectorAll(sel)].map((e) => textOf(e));
const cellsOf = (tr: Element) => [...tr.querySelectorAll("td")].map((td) => textOf(td));
/** A sidebar row's name, without what it shows at its right end (HT-91: the foot's Memory row has the characters the
 *  Chief's notes use there, like "3,114"). */
const rowLabel = (a: Element) => textOf(a.querySelector(":scope > span:not(.meta)"));

/** GA-389: a page's group in the Settings window's sidebar (Usage, Users, Settings), and one of its items' links. */
const windowGroup = (page: string) => [...document.querySelectorAll(".sw-side .sw-group")].find((g) => textOf(g.querySelector(".sw-group-row")) === page) ?? null;
const windowItemLink = (page: string, item: string) => [...(windowGroup(page)?.querySelectorAll<HTMLAnchorElement>(".sw-item") ?? [])].find((a) => textOf(a) === item) ?? null;

/** GA-391, HT-41: chooses `item` among the rows at the sidebar's foot (Usage, Users and Settings since HT-41, Figma frame
 *  20; they replace the menu of your name; Memory after Usage since HT-67). Says which rows the foot lists, by their names
 *  (HT-91: without Memory's count), and whether it had `item`. A Settings window open already goes first (back to the page
 *  under it), so what opens after is the row's doing. */
async function viaSideFoot(item: string) {
  if (q(".sw-scrim")) {
    window.location.hash = "#/tasks";
    await waitFor(() => (q(".sw-scrim") ? null : true), 4000);
  }
  const foot = await waitFor(() => q(".side .side-foot-rows"), 4000);
  if (!foot) return { items: [] as string[], chose: false, error: "no rows at the sidebar's foot" };
  const rows = [...foot.querySelectorAll<HTMLAnchorElement>("a.nav-item")];
  const items = rows.map(rowLabel);
  const row = rows.find((a) => rowLabel(a) === item);
  row?.click();
  return { items, chose: !!row, error: row ? null : `no ${item} at the sidebar's foot` };
}

/** GA-33, against prep_usage's runs (today: $0.57 of the Backend Agent on KADE and GFW, a Codex run on KADE with tokens but
 * no cost, a Team Lead chat turn of $0.03; 20 days ago: $1.00 on KADE). GA-391, HT-41: the sidebar's foot
 * lists Usage, Users and Settings, and its Usage opens the Settings window at Usage. GA-62: it opens on
 * Subscription, the first tab, with a block per coding CLI entry and the limits prep_usage kept (Claude Code, Claude Code 2,
 * Codex, and OpenCode, an Other CLI whose limits can't be read), no period switch and no table cut off. HT-98: a Claude Code account shows its weekly
 * and Fable limits only, also with the session reading prep_usage kept, and no block lists agents or chats. Then Total: the
 * period switch and the labels; today's numbers on each tab, which agree with each other; 30 days takes in the older run;
 * then the Projects list's AI usage column, sorted by a click on its header. */
export async function usageProbe() {
  const viaMenu = await viaSideFoot("Usage");
  if (!(await waitFor(() => q(".usage-tab"), 6000))) return { ok: false, error: "the Usage page shows no tab", menu: viaMenu, page: textOf(q(".main")).slice(0, 300) };
  // GA-389: Usage is in the Settings window, its tabs the items under Usage in the window's sidebar, the open one highlighted
  // and its row open; the period's days follow the item's name in the content's header
  const usageOn = textOf(q(".sw-side .sw-group-row.open")) === "Usage";
  const tabs = textsOf(".sw-item", windowGroup("Usage") ?? undefined);
  const selectedTab = () => textOf(q('.sw-side .sw-item[aria-current="page"]'));
  const pressedChip = () => textOf(q('[aria-label="Period"] .chip[aria-pressed="true"]'));
  const shownDays = () => textOf(q(".sw-head .sw-extra"));
  const now = new Date();
  const today = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate());
  const sinceOf: Record<string, number> = { Today: today, "7 days": today - 6 * DAY, "30 days": today - 29 * DAY, "This month": Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), 1) };
  const daysOf = (label: string) => periodDays(sinceOf[label], today + DAY);
  const period = async (label: string) => {
    buttonByText(q('[aria-label="Period"]') ?? document, label)?.click();
    return !!(await waitFor(() => (pressedChip() === label && shownDays() === daysOf(label) ? true : null), 4000));
  };
  const tab = async (label: string) => {
    windowItemLink("Usage", label)?.click();
    return !!(await waitFor(() => (selectedTab() === label ? true : null), 2000));
  };
  const table = (label: string) => q(`table[aria-label="${label}"]`);
  const rows = (label: string) => [...(table(label)?.querySelectorAll("tbody tr") ?? [])].map(cellsOf);
  const total = (label: string) => [...(table(label)?.querySelectorAll("tfoot td") ?? [])].map((td) => textOf(td));
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

  // GA-62: the page opens on Subscription, the first tab, with a block per coding CLI entry (prep_usage's four) and no period
  // switch. Each block shows its own limits, or why it has none; no table is cut off at the block's edge.
  const blocks = (await waitFor(() => {
    const all = [...document.querySelectorAll(".limits .limits-block")];
    return all.length >= 4 ? all : null;
  }, 4000)) ?? [];
  const blockOf = (name: string) => blocks.find((b) => b.getAttribute("aria-label") === name);
  const limitRows = (name: string) => [...(blockOf(name)?.querySelectorAll("tbody tr") ?? [])].map(cellsOf);
  const subscription = {
    tab: selectedTab(), chips: document.querySelectorAll('[aria-label="Period"]').length, days: shownDays(),
    blocks: blocks.map((b) => b.getAttribute("aria-label")),
    claude: limitRows("Claude Code"), claude2: limitRows("Claude Code 2"), codex: limitRows("Codex"),
    other: textOf(blockOf("OpenCode")), other_tables: blockOf("OpenCode")?.querySelectorAll("table").length,
    // HT-98: no list of agents and no line about chats under a block, only its table and the note
    agents: blocks.map((b) => b.querySelectorAll(".limits-agents, .limits-agent").length),
    leftovers: blocks.filter((b) => /Agents on it|No agent runs on|chat runs here|picked it under Runs on|Session limit/.test(textOf(b)))
      .map((b) => b.getAttribute("aria-label")),
    states: blocks.map((b) => [...b.querySelectorAll("tbody tr")].map((tr) => tr.className)),
    clipped: blocks.filter((b) => b.scrollWidth > b.clientWidth + 1).map((b) => b.getAttribute("aria-label")),
    foot: textOf(q(".usage-foot")),
  };
  const asOf = (r: string[] | undefined) => !!r && r[3]?.startsWith("as of ") === true;
  const subscriptionOk = subscription.tab === "Subscription" && subscription.chips === 0 && subscription.days === ""
    && same(subscription.blocks, ["Claude Code", "Claude Code 2", "Codex", "OpenCode"])
    // HT-98: prep_usage keeps a session reading on both Claude Code accounts (42%, and a limit hit on Claude Code 2): it doesn't show
    && same(subscription.claude.map((r) => r.slice(0, 2)), [["Weekly limit", "85%"], ["Fable limit", "Not reported yet"]])
    && asOf(subscription.claude[0]) && subscription.claude[0]?.[2] !== "" && subscription.claude[1]?.[3] === ""
    && same(subscription.claude2.map((r) => r.slice(0, 3)), [["Weekly limit", "35%", subscription.claude2[0]?.[2]], ["Fable limit", "Not reported yet", ""]])
    && asOf(subscription.claude2[0]) && subscription.claude2[0]?.[2] !== ""
    && same(subscription.codex.map((r) => r.slice(0, 2)), [["5-hour limit", "24%"], ["Weekly limit", "41%"]]) && asOf(subscription.codex[0])
    && subscription.other.includes("OpenCode doesn't report your plan's limits to Hersir.") && subscription.other_tables === 0
    && same(subscription.agents, [0, 0, 0, 0])
    && subscription.leftovers.length === 0
    && same(subscription.states, [["limit-near", "limit-unread"], ["limit-ok", "limit-unread"], ["limit-ok", "limit-ok"], []])
    && subscription.clipped.length === 0 && subscription.foot.includes("it never asks Anthropic or OpenAI");

  // Then the Total tab, with the period switch.
  const toTotal = await tab("Total");
  await sleep(200);
  const chips = textsOf('[aria-label="Period"] .chip');
  const first = { tab: selectedTab(), period: pressedChip(), days: shownDays(), want_days: daysOf("This month"), bars: q(".usage-bars")?.children.length,
    want_bars: now.getUTCDate() };
  const labels = textsOf(".usage-tab .stat-card h4");
  const subs = textsOf(".usage-tab .stat-card .sub");
  const foot = textOf(q(".usage-foot"));
  const labelled = labels.includes("API cost") && labels.includes("Input tokens (incl. cache)") && labels.includes("Output tokens")
    && subs.includes("An estimate at API prices, not a bill") && foot.includes("API cost: what these tokens would cost at API prices")
    && foot.includes("Input tokens include cache reads and writes");

  // Today, on each tab: [name, runs, input tokens, output tokens, API cost, share].
  const toToday = await period("Today");
  await sleep(300);
  const metrics = textsOf(".usage-tab .usage-metric");
  const unknownLine = textOf(q(".usage-tab .stat-card .sub.usage-unknown"));
  const totalOk = same(metrics, ["$0.60", "23K", "4K", "4"]) && unknownLine === "+ an unknown cost for 1 run";
  const wantTotal = ["Total", "3 runs · 1 chat turn", "23K", "4K", "$0.60 + unknown", ""];
  await tab("Agents");
  const agents = rows("Usage per agent");
  const agentsTotal = total("Usage per agent");
  const agentsOk = same(agents, [
    ["Backend Agent", "2 runs", "16K", "3.4K", "$0.57", "95%"],
    ["Chief", "1 chat turn", "2K", "100", "$0.03", "5%"],
    ["Codex Agent", "1 run", "5K", "500", "Unknown", "0%"],
  ]) && same(agentsTotal, wantTotal);
  await tab("Projects");
  const projects = rows("Usage per project");
  const projectsTotal = total("Usage per project");
  const projectsOk = same(projects, [
    ["Kade portalKADE", "2 runs", "17K", "3.5K", "$0.42 + unknown", "70%"],
    ["Groene Fiets webshopGFW", "1 run", "4K", "400", "$0.15", "25%"],
    ["Chat (no project)", "1 chat turn", "2K", "100", "$0.03", "5%"],
  ]) && same(projectsTotal, wantTotal);
  // The other periods: the dates change; 30 days takes in the run of 20 days ago.
  const to7 = await period("7 days");
  const to30 = await period("30 days");
  await sleep(300);
  const projects30 = rows("Usage per project");
  const total30 = total("Usage per project");
  const thirtyOk = projects30[0]?.[0] === "Kade portalKADE" && projects30[0]?.[4] === "$1.42 + unknown" && same(total30, ["Total", "4 runs · 1 chat turn", "24K", "4.1K", "$1.60 + unknown", ""]);
  const toMonth = await period("This month");
  const periodsOk = toToday && to7 && to30 && toMonth;

  // The Projects list: AI usage this month, sortable.
  window.location.hash = "#/projects";
  const th = await waitFor(() => [...document.querySelectorAll("table.grid th")].find((h) => textOf(h).startsWith("AI usage")) as HTMLElement | undefined, 4000);
  if (!th) return { ok: false, error: "no AI usage column on the Projects list", menu: viaMenu, first, labelled, totalOk, agents, projects };
  const heads = textsOf("table.grid thead th");
  const at = heads.findIndex((h) => h.startsWith("AI usage")), nameAt = heads.findIndex((h) => h.startsWith("Project"));
  const list = () => [...document.querySelectorAll("table.grid tbody tr")].map(cellsOf).filter((c) => c.length === heads.length).map((c) => [c[nameAt], c[at]]);
  const oldInMonth = new Date(Date.now() - 20 * DAY).getUTCMonth() === now.getUTCMonth();
  const kade = list().find(([n]) => n.startsWith("Kade portal"))?.[1], gfw = list().find(([n]) => n.startsWith("Groene Fiets"))?.[1];
  const column = { kade, gfw, title: th.title, footer: textOf(q(".tablefoot")) };
  const columnOk = kade === (oldInMonth ? "$1.42 + unknown" : "$0.42 + unknown") && gfw === "$0.15" && th.title.includes("API cost this month")
    && column.footer.includes("AI usage: the API cost this month, an estimate at API prices, not a bill");
  const sorted = async () => {
    th.click();
    await sleep(200);
    const arrow = textOf(th.querySelector(".arr"));
    const names = list().map(([n]) => n);
    const want = ["Kade portal", "Groene Fiets"];
    const firsts = (arrow === "↓" ? names : [...names].reverse()).slice(0, 2);
    return { arrow, names, ok: (arrow === "↓" || arrow === "↑") && want.every((w, i) => firsts[i]?.startsWith(w)) };
  };
  const sort1 = await sorted(), sort2 = await sorted();
  const sortOk = sort1.ok && sort2.ok && sort1.arrow !== sort2.arrow;

  // HT-67: Memory is at the sidebar's foot too, after Usage
  const menuOk = same(viaMenu.items, ["Usage", "Memory", "Users", "Settings"]) && viaMenu.chose && usageOn;
  const firstOk = same(tabs, ["Subscription", "Total", "Agents", "Projects"]) && same(chips, ["Today", "7 days", "30 days", "This month"])
    && toTotal && first.tab === "Total" && first.period === "This month" && first.days === first.want_days && first.bars === first.want_bars;
  const ok = menuOk && subscriptionOk && firstOk && labelled && totalOk && agentsOk && projectsOk && periodsOk && thirtyOk && columnOk && sortOk;
  return { ok, menu: viaMenu, menu_ok: menuOk, usage_on: usageOn, tabs, subscription, subscription_ok: subscriptionOk, chips, first, labelled, metrics,
    unknown_line: unknownLine, total_ok: totalOk,
    agents, agents_total: agentsTotal, projects, projects_total: projectsTotal, periods: { today: toToday, d7: to7, d30: to30, month: toMonth },
    projects_30: projects30, total_30: total30, column, column_ok: columnOk, sort: [sort1, sort2] };
}

/** HT-9 (GA-46 before it), against prep_chats' 36 chats: "Chat 1", the one you wrote in last, is the main chat, and the
 * Chief's question "Which database?" waits in it (its own chat became an item there at the start, HT-7). #/chat shows that one
 * chat: no list of chats, no New chat, no title and no crumb (HT-39); a line with the day above its messages, the question where it was asked, and
 * the text box. Earlier chats, the quiet link above its first message, opens #/chats (Chat / Earlier chats, the search box
 * focused) over the 35 other chats, the newest first. A word from the Chief's message in the oldest chat finds that chat alone
 * (the same word in Chat 33's tool call and note doesn't), with the word marked; "0%" finds only "50% done"; a word nowhere
 * says so. The hit opens to read: "An earlier chat. Read only.", its messages, the crumb back to Earlier chats, no text box;
 * Back to the chat goes to #/chat. #/inbox, gone with HT-13, opens the chat. HT-82: the question is its block in the chat, where
 * it was asked (its title, "Question · The Chief asks", its text, Type your own answer and ×); as the block under the chat's
 * last answer, Waiting for you at the end of the chat leaves it out (only GFW-2's Ready for review, HT-83) and the pill still
 * counts it. Its Type your own answer opens the chat at it, the text box saying that the next message answers it, the
 * message in view; so does its address (#/chat?item=<id>) opened from another page, as its notification opens it. */
export async function chatArchiveProbe() {
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const says = (text: string) => [...document.querySelectorAll(".chat-msg")].some((m) => textOf(m).includes(text));
  const crumbs = () => textOf(q(".topbar .crumbs"));
  const noList = () => !q(".chat-threads") && ![...document.querySelectorAll("button, a")].some((b) => textOf(b) === "New chat" || b.getAttribute("aria-label") === "New chat");
  // HT-82: the question is its ask block in the chat (labelled by its title, also when it is folded)
  const asked = () => [...document.querySelectorAll<HTMLElement>(".chat-msg.agent")].find((m) => m.querySelector(".ask-block")?.getAttribute("aria-label") === "Which database?") ?? null;
  const inView = (el: Element | null) => {
    const r = el?.getBoundingClientRect(), s = q(".chat-scroll")?.getBoundingClientRect();
    return !!r && !!s && r.height > 0 && r.bottom > s.top && r.top < s.bottom;
  };
  if (!(await waitFor(() => (location.hash === "#/chat" && says("Hello from chat 1") && asked() ? true : null), 8000))) {
    return { ok: false, error: "#/chat doesn't show Chat 1 with the question Which database?", hash: location.hash, page: textOf(q(".main")).slice(0, 300) };
  }

  // 1. the one chat
  const main = await mainChat();
  const link = await waitFor(() => q<HTMLAnchorElement>(".chat-older a"), 4000);
  const first = q(".chat-row");
  const order = textsOf(".chat-row .chat-msg");
  const one = { title: main.title, crumbs: crumbs(), no_list: noList(), box: !!q(".composer-box"), read_only: !!q(".chat-read-only"), days: textsOf(".chat-day"),
    day_first: !!first && first.firstElementChild?.className === "chat-day", asked_last: order.length === 2 && order[0] === "Hello from chat 1" && order[1]!.includes("Postgres or SQLite for the portal?"),
    answering: !!q(".answering"), link: link ? `${textOf(link)} ${link.getAttribute("href")}` : null,
    link_above: !!link && !!first && link.getBoundingClientRect().bottom <= first.getBoundingClientRect().top };
  const days = one.days.length >= 1 && one.days.length <= 2 && one.days.every((d) => d === "Today" || d === "Yesterday");
  // HT-39: the main chat's top bar has no crumb; Earlier chats and an earlier chat keep theirs, with the way back
  const mainOk = one.title === "Chat 1" && one.crumbs === "" && one.no_list && one.box && !one.read_only && days && one.day_first && one.asked_last
    && !one.answering && one.link === "Earlier chats #/chats" && one.link_above;

  // 2. Earlier chats
  link?.click();
  const opened = !!(await waitFor(() => (location.hash === "#/chats" && q(".chat-archive") ? true : null), 4000));
  const rows = () => [...document.querySelectorAll(".archive-row")];
  const rowTitles = () => rows().map((r) => textOf(r.querySelector(".title")));
  const all = (await waitFor(() => (rows().length > 0 ? true : null), 4000)) ? rowTitles() : [];
  const allOk = same(all, ["Which database?", ...Array.from({ length: 34 }, (_, i) => `Chat ${i + 2}`)]);
  const firstRow = rows()[0];
  // "Which database?" was asked half an hour before the seed ran; it waits in the main chat now, so here it doesn't say Question
  const rowOk = /^3\dm ago$/.test(textOf(firstRow?.querySelector(".when"))) && !firstRow?.querySelector(".badge.needs") && !firstRow?.querySelector(".snippet");
  const listCrumbs = crumbs();
  const search = q<HTMLInputElement>(".chat-archive input.archive-search");
  const focused = !!search && document.activeElement === search;
  const focusedEl = `${document.activeElement?.tagName} ${document.activeElement?.className}`;
  const chatNavOn = textOf(q('.side a.nav-item[aria-current="page"]')) === "Chat";
  const listNoBox = noList() && !q(".composer-box");
  const searchOnTop = !!search && !!firstRow && search.getBoundingClientRect().bottom <= firstRow.getBoundingClientRect().top;

  const find = async (text: string, done: () => boolean) => {
    if (search) typeInto(search, text);
    return !!(await waitFor(() => (done() ? true : null), 4000));
  };
  const flamingo = await find("FLAMINGO", () => same(rowTitles(), ["Chat 35"]));
  await sleep(400); // a later answer would add Chat 33 if the search took tool calls or notes
  const hit = rows()[0];
  const found = { titles: rowTitles(), who: textOf(hit?.querySelector(".snippet .who")), snippet: textOf(hit?.querySelector(".snippet")),
    marks: textsOf(".snippet mark", hit ?? document) };
  const hitOk = flamingo && found.titles.length === 1 && found.who === "Chief:" && found.snippet === "Chief: The old flamingo plan is in the docs." && same(found.marks, ["flamingo"]);
  const percent = await find("0%", () => same(rowTitles(), ["Chat 34"]));
  await sleep(400);
  const percentOk = percent && same(rowTitles(), ["Chat 34"]) && same(textsOf(".snippet mark"), ["0%"]);
  const none = await find("zebra-crossing", () => textOf(q(".chat-archive .empty b")) === "No chats match “zebra-crossing”." && rows().length === 0);
  await find("flamingo", () => same(rowTitles(), ["Chat 35"]));

  // 3. the hit opens to read, and Back to the chat goes back
  q<HTMLAnchorElement>(".archive-row")?.click();
  const openedChat = !!(await waitFor(() => (location.hash.startsWith("#/chat/") && q(".chat-read-only") && says("flamingo plan") ? true : null), 5000));
  await sleep(300);
  const earlier = { line: textOf(q(".chat-read-only span")), back: textOf(q(".chat-read-only a")), crumbs: crumbs(), box: !!q(".composer-box"), editable: !!q(".chat-main [contenteditable=true]"),
    no_list: noList(), day: q(".chat-row")?.firstElementChild?.className === "chat-day", older: !!q(".chat-older"), focus: document.activeElement?.className ?? "" };
  const earlierOk = openedChat && earlier.line === "An earlier chat. Read only." && earlier.back === "Back to the chat" && earlier.crumbs === "Chat/Earlier chats"
    && !earlier.box && !earlier.editable && earlier.no_list && earlier.day && !earlier.older && earlier.focus === "chat-scroll";
  q<HTMLAnchorElement>(".chat-read-only a")?.click();
  const back = !!(await waitFor(() => (location.hash === "#/chat" && says("Hello from chat 1") && q(".composer-box") && !q(".chat-read-only") ? true : null), 5000));

  // 4. #/inbox (HT-13) opens the chat: from Projects, so the chat is drawn anew. HT-82: the question is its block in the chat,
  // which Waiting for you leaves out as the block under the chat's last answer; the pill still counts it.
  await goTo("#/projects", ".page-island .topbar");
  location.hash = "#/inbox";
  const inboxGone = !!(await waitFor(() => (location.hash === "#/inbox" && q(".chat-main") && says("Hello from chat 1") && q(".composer-box") ? true : null), 5000));
  const askBlock = () => asked()?.querySelector<HTMLElement>(".ask-block") ?? null;
  const blocks = () => [...document.querySelectorAll<HTMLElement>(".waiting-for-you .waiting-block, .waiting-for-you .ask-block")];
  // HT-83: the demo data's GFW-2, in Review, waits for your review too
  await waitFor(() => (askBlock() && blocks().length > 0 && q(".waiting-pill .wf-count") ? true : null), 5000);
  const block = askBlock();
  const own = block ? [...block.querySelectorAll<HTMLButtonElement>(".ask-row")].find((b) => textOf(b) === "Type your own answer") ?? null : null;
  const waiting = { head: textOf(block?.querySelector(".ask-title")), who: textOf(block?.querySelector(".ask-who")), text: textOf(block?.querySelector(".ask-text")),
    own: !!own, dismiss: !!block?.querySelector('button[aria-label^="Dismiss"]'), blocks: blocks().map((b) => b.getAttribute("aria-label")),
    count: textOf(q(".waiting-pill .wf-count")), title: textOf(q(".waiting-for-you .wf-title")), inbox_gone: inboxGone };
  own?.click();
  const atIt = !!(await waitFor(() => (/^#\/chat\?item=./.test(location.hash) && asked() && q(".answering") ? true : null), 5000));
  await sleep(300);
  // where the question is in the chat's scroll: [its top, its bottom, the view's height, scrollTop, scrollHeight]
  const where = () => {
    const sc = q(".chat-scroll"), ar = asked()?.getBoundingClientRect(), sr = sc?.getBoundingClientRect();
    return ar && sr ? [Math.round(ar.top - sr.top), Math.round(ar.bottom - sr.top), Math.round(sr.height), sc!.scrollTop, sc!.scrollHeight] : null;
  };
  const item = { hash: location.hash, in_view: inView(asked()), answering: textOf(q(".answering .answering-what")), read_only: !!q(".chat-read-only"), says_main: says("Hello from chat 1"),
    at: where() };
  // its address opened from another page, as its notification opens it: the chat is drawn anew at it
  const address = location.hash;
  await goTo("#/projects", ".page-island .topbar");
  location.hash = address;
  const again = !!(await waitFor(() => (location.hash === address && asked() && q(".answering") ? true : null), 5000));
  await sleep(500);
  const notified = { in_view: inView(asked()), answering: textOf(q(".answering .answering-what")), at: where() };
  const itemOk = inboxGone && waiting.title === "Waiting for you" && same(waiting.blocks, ["Ready for review"]) && waiting.count === "2 waiting for you"
    && waiting.head === "Which database?" && waiting.who === "Question · The Chief asks" && waiting.text === "Postgres or SQLite for the portal?" && waiting.own
    && waiting.dismiss && atIt && item.in_view && item.answering === "Which database?" && !item.read_only && item.says_main
    && again && notified.in_view && notified.answering === "Which database?";

  const ok = mainOk && opened && allOk && rowOk && listCrumbs === "Chat/Earlier chats" && focused && chatNavOn && listNoBox && searchOnTop && hitOk && percentOk && none
    && earlierOk && back && itemOk;
  return { ok, main_ok: mainOk, main: one, opened, all: all.length, all_ok: allOk, row_ok: rowOk, row: textOf(firstRow), crumbs: listCrumbs, focused, focused_el: focusedEl,
    chat_nav_on: chatNavOn, list_no_box: listNoBox, search_on_top: searchOnTop, found, hit_ok: hitOk, percent_ok: percentOk, no_match: none,
    earlier_ok: earlierOk, earlier, back, waiting, item_ok: itemOk, item, notified };
}

/** HT-62, against prep_chats' data, where the Chief's question "Which database?" waits in the main chat (Chat 1), and (HT-83)
 * the demo data's GFW-2, in Review, waits for your review: the pill counts 2. HT-82: the question is the block under the
 * chat's last answer, which Waiting for you leaves out, so the block to hide is GFW-2's Ready for review. Phase a:
 * Hide for later in its block's head takes the block away from the end of the chat; the pill still says "2 waiting for you"
 * and has Show 1 hidden, and localStorage (hersir.waiting.hidden) keeps it. Phase b, a restart on the same WebKit storage:
 * the block is still hidden, with the same pill; Show 1 hidden brings it back, marked current and in view, the button goes
 * and nothing is kept any more. */
export async function waitingHideProbe(phase: "a" | "b") {
  const block = () => [...document.querySelectorAll<HTMLElement>(".waiting-for-you .waiting-block")].find((b) => b.getAttribute("aria-label") === "Ready for review") ?? null;
  const pill = () => ({ count: textOf(q(".waiting-pill .wf-count")), show: textOf(q(".waiting-pill .wf-show")),
    blocks: [...document.querySelectorAll(".waiting-for-you .waiting-block")].map((x) => textOf(x).slice(0, 80)) });
  const kept = () => { try { return localStorage.getItem("hersir.waiting.hidden"); } catch { return null; } };
  const inView = (el: Element | null) => {
    const r = el?.getBoundingClientRect(), s = q(".chat-scroll")?.getBoundingClientRect();
    return !!r && !!s && r.height > 0 && r.top >= s.top - 1 && r.bottom <= s.bottom + 1;
  };
  const asked = () => [...document.querySelectorAll(".chat-msg.agent")].some((m) => m.querySelector(".ask-block")?.getAttribute("aria-label") === "Which database?");
  if (!(await waitFor(() => (q(".composer-box") && asked() && q(".waiting-pill .wf-count") ? true : null), 8000))) {
    return { ok: false, phase, error: "the chat with the question Which database? and the pill did not show", hash: location.hash, page: textOf(q(".main")).slice(0, 300) };
  }
  if (phase === "a") {
    const b = await waitFor(block, 5000);
    const hide = b ? [...b.querySelectorAll<HTMLButtonElement>(".wf-head button")].find((x) => x.getAttribute("aria-label") === "Hide for later") ?? null : null;
    // HT-82: Ready for review has no × (the question's block, with Hide for later before ×, is in the chat, not here)
    const button = { found: !!hide, text: textOf(hide), title: hide?.getAttribute("title") ?? null, icon: !!hide?.querySelector("svg"),
      last: !!hide && !hide.nextElementSibling };
    const before = pill();
    hide?.click();
    const gone = !!(await waitFor(() => (!block() && pill().show === "Show 1 hidden" ? true : null), 4000));
    await sleep(300);
    const after = { ...pill(), block: !!block(), kept: kept() };
    const keptOk = !!after.kept && after.kept.includes('"since"');
    const ok = button.found && button.text === "Hide for later" && button.title === "Hide for later" && button.icon && button.last
      && before.count === "2 waiting for you" && before.show === "" && gone && after.count === "2 waiting for you" && !after.block && keptOk;
    return { ok, phase, button, before, gone, after, kept_ok: keptOk };
  }
  // b: after a restart
  const still = !!(await waitFor(() => (pill().show === "Show 1 hidden" ? true : null), 5000));
  await sleep(500);
  const before = { ...pill(), block: !!block(), kept: kept() };
  q<HTMLButtonElement>(".waiting-pill .wf-show")?.click();
  const back = await waitFor(block, 4000);
  await sleep(1000); // the scroll is smooth
  const after = { ...pill(), block: !!back, current: !!back?.classList.contains("current"), in_view: inView(back), kept: kept() };
  const ok = still && before.count === "2 waiting for you" && !before.block && !!before.kept
    && after.block && after.current && after.in_view && after.show === "" && after.count === "2 waiting for you" && after.kept === null;
  return { ok, phase, still, before, after };
}

/** HT-85, against prep_chats' data (route chat), with its paused Chief resumed: the Chief chat's text box keeps its draft. Phase a: text typed in the box is
 * still there after the board and back, and localStorage (hersir.chat.drafts) keeps it. Phase b, a restart on the same
 * WebKit storage: the text is back; then the box is emptied, and its draft goes (the later starts share this storage). */
export async function chatDraftProbe(phase: "a" | "b") {
  const TEXT = "Draft kept while I look at the board";
  // HT-78: the board has the same text box (with a draft of its own), so the chat's is the one in .chat-composer
  const box = () => q(".chat-composer .composer-tall .cm-content");
  // the box's text, without its placeholder
  const text = () => [...(box()?.querySelectorAll(".cm-line") ?? [])]
    .map((l) => [...l.childNodes].filter((n) => !(n instanceof Element && n.classList.contains("cm-placeholder"))).map((n) => n.textContent ?? "").join(""))
    .join("\n");
  const kept = () => { try { return localStorage.getItem("hersir.chat.drafts"); } catch { return null; } };
  const key = (el: HTMLElement, k: string, ctrl = false) =>
    el.dispatchEvent(new KeyboardEvent("keydown", { key: k, ctrlKey: ctrl, metaKey: false, bubbles: true, cancelable: true }));
  // empties the box as the keyboard would (Ctrl+A, Backspace)
  const empty = async () => {
    const el = box()!;
    el.focus();
    key(el, "a", true);
    key(el, "Backspace");
    if (text() !== "") { document.execCommand("selectAll"); document.execCommand("delete"); }
    return !!(await waitFor(() => (text() === "" ? true : null), 2000));
  };
  if (!(await waitFor(box, 8000))) return { ok: false, phase, error: "the chat's text box did not show", hash: location.hash };
  // prep_chats' Chief is paused, and a paused Chief's text box takes no typing: Resume first (it stays resumed for phase b)
  const resume = await waitFor(() => [...document.querySelectorAll<HTMLButtonElement>(".chat-composer .chat-banner .btn")].find((x) => textOf(x) === "Resume") ?? null, 2000);
  resume?.click();
  if (!(await waitFor(() => q(".chat-composer .composer-box.composer-tall:not(.disabled)"), 6000))) {
    return { ok: false, phase, error: "the chat's text box stayed off (the Chief not resumed?)", resume: !!resume };
  }
  await sleep(300);
  if (phase === "a") {
    // a draft an earlier run of this script left (its phase b failed) goes first
    const leftover = text();
    const before = leftover === "" || (await empty()) ? text() : leftover;
    typeIn(box()!, TEXT);
    await sleep(600); // the draft is saved once typing stops for a moment
    const typed = text();
    const keptTyped = (kept() ?? "").includes(TEXT);
    location.hash = "#/board";
    const left = !!(await waitFor(() => (box() ? null : true), 4000));
    const board = !!(await waitFor(() => q(".col:not(.rail)"), 5000));
    await sleep(300);
    location.hash = "#/chat";
    const backBox = !!(await waitFor(box, 5000));
    const back = !!(await waitFor(() => (text() === TEXT ? true : null), 3000));
    const after = text();
    const ok = before === "" && typed === TEXT && keptTyped && left && board && backBox && back;
    return { ok, phase, leftover, before, typed, kept_typed: keptTyped, left, board, back, after };
  }
  // b: after a restart
  const back = !!(await waitFor(() => (text() === TEXT ? true : null), 4000));
  const restarted = text();
  const emptied = await empty();
  await sleep(700); // the empty box's draft goes once typing stops for a moment
  const left = kept();
  const ok = back && emptied && !(left ?? "").includes(TEXT);
  return { ok, phase, back, restarted, emptied, kept: left };
}

// ---------- GA-42: Settings → Appearance ----------
type Box = { fs: number | null; h: number | null; w: number | null; family: string };
const box = (el: Element | null | undefined): Box => {
  if (!el) return { fs: null, h: null, w: null, family: "" };
  const cs = getComputedStyle(el), r = el.getBoundingClientRect();
  return { fs: parseFloat(cs.fontSize), h: Math.round(r.height * 10) / 10, w: Math.round(r.width * 10) / 10,
    family: (cs.fontFamily.split(",")[0] ?? "").replace(/["']/g, "").trim() };
};
const near = (a: number | null | undefined, b: number, by = 0.6) => a != null && Math.abs(a - b) <= by;
const goTo = async (hash: string, ready: string, ms = 6000) => { location.hash = hash; const ok = !!(await waitFor(() => q(ready), ms)); await sleep(250); return ok; };
/** The task list or the board. The page keeps its List/Board switch in localStorage, which the next start (and the board
 * probe) shares: the probe sets it for a moment and puts it back (restoreView). */
const VIEW_PREF = "gizai-tasks-view";
let view0: string | null | undefined;
const showTasks = (view: "list" | "board") => {
  if (view0 === undefined) view0 = localStorage.getItem(VIEW_PREF);
  localStorage.setItem(VIEW_PREF, JSON.stringify(view));
  return view === "list" ? goTo("#/tasks", ".task-row") : goTo("#/board", ".col:not(.rail) .card");
};
const restoreView = () => {
  if (view0 === undefined) return;
  if (view0 === null) localStorage.removeItem(VIEW_PREF); else localStorage.setItem(VIEW_PREF, view0);
};
const appearancePanel = () => q('.settings-panel[aria-label="Appearance"]');
const pick = async (group: string, label: string) => {
  const b = [...(appearancePanel()?.querySelectorAll(`[aria-label="${group}"] button`) ?? [])].find((x) => textOf(x) === label) as HTMLElement | undefined;
  b?.click();
  await sleep(150);
  return !!b;
};
const pressedIn = (group: string) => textsOf(`[aria-label="${group}"] button[aria-pressed="true"]`, appearancePanel() ?? document);
const SIZE_KEYS = ["gizai-font", "gizai-size-chat", "gizai-size-ui", "gizai-size-docs", "gizai-theme", "gizai-density", "gizai-band"];
const kept = () => Object.fromEntries(SIZE_KEYS.map((k) => [k, localStorage.getItem(k)]).filter(([, v]) => v !== null));
const htmlVars = () => {
  const s = document.documentElement.style;
  return Object.fromEntries([...Array(s.length).keys()].map((i) => s.item(i)).filter((n) => n.startsWith("--")).map((n) => [n, s.getPropertyValue(n).trim()]));
};
/** GA-290 (design/islands), flat since HT-38 (Figma hersir-slim frames 01, 20, 21; design/islands/README.md → Now: one flat
 *  window): the window as it shows now. .app is one flat bg, with no gradient, no glow, no padding and no gap; the sidebar
 *  runs from the window's top left corner down its full height, in side, with a 1px line on its right and square corners;
 *  the page fills the rest edge to edge, on bg with square corners, right of the sidebar's line and under the top bar's
 *  row; .main is solid bg too; the page's top bar sits at the window's top, size-topbar high, with no fill and no line.
 *  The mountains are gone: no .band, no data-band. */
const islandsState = () => {
  const html = document.documentElement, app = q(".app"), side = q(".side"), main = q(".main"), page = q(".main > .page-island"), bar = q(".page-island .topbar");
  const rect = (el: Element | null) => { const r = el?.getBoundingClientRect(); return r ? { l: Math.round(r.left), t: Math.round(r.top), r: Math.round(r.right), b: Math.round(r.bottom), h: Math.round(r.height * 10) / 10 } : null; };
  const look = (el: Element | null) => { const cs = el ? getComputedStyle(el) : null; return cs ? { bg: cs.backgroundColor, image: cs.backgroundImage, radius: cs.borderTopLeftRadius,
    border: [cs.borderTopWidth, cs.borderRightWidth, cs.borderBottomWidth, cs.borderLeftWidth].join(" "), line: cs.borderRightColor, shadow: cs.boxShadow } : null; };
  const acs = app ? getComputedStyle(app) : null;
  return { W: html.clientWidth, H: window.innerHeight, attr: html.dataset.band ?? null, kept: localStorage.getItem("gizai-band"), band: !!q(".band"),
    app_bg: acs?.backgroundImage ?? null, app_color: acs?.backgroundColor ?? null, app_pad: acs?.paddingTop ?? null, app_gap: acs?.columnGap ?? null,
    side: rect(side), side_look: look(side), main: rect(main), main_look: look(main), page: rect(page), page_look: look(page), page_in_main: !!page && page.parentElement === main,
    bar: rect(bar), bar_look: look(bar), bar_in_page: !!bar && !!page?.contains(bar),
    // what is at the window's top left corner (under the Settings window's dimmed layer when it is open, GA-389): the
    // sidebar, now that nothing is round the window's edge
    corner: (() => { const e = document.elementsFromPoint(2, 2).find((x) => !x.closest(".sw-scrim")); return e ? (e.closest(".side") ? "side" : `${e.tagName.toLowerCase()}.${String(e.className).split(" ")[0]}`) : null; })() };
};
type IslandsState = ReturnType<typeof islandsState>;
/** The tokens as the WebView computes them: bg (= island, Figma's since HT-37), the sidebar's side and its line (HT-38);
 *  dark's darker since HT-68. */
const ISLANDS = { dark: { island: "rgb(20, 21, 24)", side: "rgb(15, 16, 18)", line: "rgb(40, 42, 47)" },
  light: { island: "rgb(252, 252, 253)", side: "rgb(243, 244, 247)", line: "rgb(229, 231, 235)" } };
/** The flat window in `theme`, with a top bar `bar` px high (52 at the defaults, 57 at the largest interface size). */
const islandsOn = (s: IslandsState, theme: "dark" | "light", bar: number) => {
  const c = ISLANDS[theme], none4 = "0px 0px 0px 0px";
  return s.attr === null && s.kept === null && !s.band
    // one flat bg: no gradient, no glow, no padding round the window, no gap between its parts
    && s.app_bg === "none" && s.app_color === c.island && s.app_pad === "0px" && ["normal", "0px"].includes(s.app_gap ?? "") && s.corner === "side"
    // the sidebar: from the window's top left, its full height, side with a 1px line on its right, square corners
    && !!s.side && s.side.l === 0 && s.side.t === 0 && s.side.b === s.H
    && !!s.side_look && s.side_look.bg === c.side && s.side_look.image === "none" && s.side_look.radius === "0px" && s.side_look.border === "0px 1px 0px 0px"
    && s.side_look.line === c.line && s.side_look.shadow === "none"
    // the main column solid bg; the page edge to edge right of the sidebar, under the top bar's row, square
    && !!s.main_look && s.main_look.bg === c.island && s.main_look.image === "none"
    && s.page_in_main && !!s.page && s.page.l === s.side.r && s.page.r === s.W && s.page.b === s.H && s.page.t === bar
    && !!s.page_look && s.page_look.bg === c.island && s.page_look.radius === "0px" && s.page_look.border === none4 && s.page_look.shadow === "none"
    // the top bar at the window's top, over the page's width, no fill of its own and no line under it
    && s.bar_in_page && !!s.bar && s.bar.t === 0 && s.bar.h === bar && s.bar.l === s.page.l && s.bar.r === s.page.r
    && !!s.bar_look && s.bar_look.bg === "rgba(0, 0, 0, 0)" && s.bar_look.border === none4;
};
/** GA-294 QA (design/islands-pages): the work pages and what floats over them, measured in the window. `ui` is what the
 *  interface size adds to rows and controls (--ui-box: 0 at the defaults, 5 at the largest). Projects' and Clients'
 *  toolbars are their island's header (HT-42: the task list's controls are in its top bar, checked by dragProbe): at the island's top, its width, 44 + ui high, no fill and no
 *  line under it. A card's page (flat since HT-38) is one surface on bg: the card (bg, square corners, no border; its
 *  header 40 + ui with Card, Changes (and Screenshots) as 28 + ui tabs, the selected one in `selected`, no underline) and
 *  Properties (as tall, right after it up to the page's right edge with no gap, 320 wide, bg, square corners, one 1px line
 *  on its left; its header 40 + ui with Properties and Close properties (])). N there opens nothing (HT-14: no New task).
 *  The New project drawer, opened on Projects, sits 6px in from the window's top, right and bottom edges, min(1024, window − 48) wide, 10px corners all round, float with a 1px line-2 border all round, a
 *  shadow and its content kept to the corners, over a scrim covering the window; the sidebar and the page don't move. The
 *  palette (Ctrl K) and the Filters popover are float with a 1px line-2 border and a shadow. */
async function islandsPagesState(taskId: string, ui: number) {
  const W = document.documentElement.clientWidth, H = window.innerHeight, clear = "rgba(0, 0, 0, 0)", none4 = "0px 0px 0px 0px";
  const rect = (el: Element | null) => { const r = el?.getBoundingClientRect(); return r ? { l: Math.round(r.left), t: Math.round(r.top), r: Math.round(r.right), b: Math.round(r.bottom), w: Math.round(r.width), h: Math.round(r.height) } : null; };
  const look = (el: Element | null) => { const cs = el ? getComputedStyle(el) : null; return cs ? { bg: cs.backgroundColor,
    radii: [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomRightRadius, cs.borderBottomLeftRadius].join(" "),
    border: [cs.borderTopWidth, cs.borderRightWidth, cs.borderBottomWidth, cs.borderLeftWidth].join(" "),
    colours: [...new Set([cs.borderTopColor, cs.borderRightColor, cs.borderBottomColor, cs.borderLeftColor])], left: cs.borderLeftColor, shadow: cs.boxShadow, overflow: cs.overflow } : null; };
  // the tokens as this theme computes them
  const probe = document.createElement("div");
  probe.style.cssText = "position:fixed;left:-60px;top:0;width:10px;height:10px;background:var(--float);border:1px solid var(--line-2);color:var(--selected);outline:1px solid var(--island);caret-color:var(--line)";
  document.body.appendChild(probe);
  const pcs = getComputedStyle(probe);
  const tok = { float: pcs.backgroundColor, line2: pcs.borderTopColor, selected: pcs.color, island: pcs.outlineColor, line: pcs.caretColor };
  probe.remove();
  const floats = (l: ReturnType<typeof look>) => !!l && l.bg === tok.float && l.border === "1px 1px 1px 1px" && l.colours.length === 1 && l.colours[0] === tok.line2 && l.shadow !== "none";

  // the toolbars
  const bars: Record<string, any> = {};
  for (const hash of ["#/projects", "#/clients"]) {
    await goTo(hash, ".main > .page-island .toolbar");
    await sleep(150);
    const bar = q(".main > .page-island .toolbar"), page = q(".main > .page-island");
    bars[hash] = { island_bar: !!bar?.classList.contains("island-bar"), bar: rect(bar), page: rect(page), look: look(bar) };
  }
  const barOk = (b: any) => !!b && b.island_bar && !!b.bar && !!b.page && b.bar.t === b.page.t && b.bar.l === b.page.l && b.bar.r === b.page.r && b.bar.h === 44 + ui
    && b.look.bg === clear && b.look.border === none4;
  const barsOk = Object.values(bars).every(barOk);

  // a card's page
  await goTo(`#/task/${taskId}`, ".task-page > .card-island > .island-head .tab");
  if (!q(".task-page > .props")) { q<HTMLElement>('.topbar [aria-label="Show properties"]')?.click(); await waitFor(() => q(".task-page > .props"), 2000); }
  await sleep(200);
  const page = q(".main > .page-island"), card = q(".task-page > .card-island"), head = q(".task-page > .card-island > .island-head"), props = q(".task-page > .props"), phead = q(".task-page > .props > .props-head");
  const tabs = [...document.querySelectorAll(".card-island > .island-head .task-tabs .tab")];
  const cardPage = { page: rect(page), page_look: look(page), card: rect(card), card_look: look(card), head: rect(head), props: rect(props), props_look: look(props), props_head: rect(phead),
    props_title: (phead?.firstChild?.textContent ?? "").trim(), close: phead?.querySelector("button")?.getAttribute("title") ?? null,
    tabs: tabs.map((t) => { const cs = getComputedStyle(t); return { text: textOf(t), selected: t.getAttribute("aria-selected") === "true", h: Math.round(t.getBoundingClientRect().height), bg: cs.backgroundColor, under: cs.borderBottomWidth }; }) };
  const c = cardPage;
  const square = "0px 0px 0px 0px";
  const cardOk = !!c.page && !!c.card && !!c.props && !!c.head && !!c.props_head && c.page_look?.bg === tok.island && c.page_look.radii === square
    && c.card.t === c.page.t && c.card.l === c.page.l && c.card.b === c.page.b && c.props.r === c.page.r && c.props.t === c.card.t && c.props.b === c.card.b
    && c.props.w === 320 && c.props.l === c.card.r
    && c.card_look?.bg === tok.island && c.card_look.radii === square && c.card_look.border === none4
    && c.props_look?.bg === tok.island && c.props_look.radii === square && c.props_look.border === "0px 0px 0px 1px" && c.props_look.left === tok.line
    && c.head.t === c.card.t && c.head.h === 40 + ui && c.props_head.t === c.props.t && c.props_head.h === 40 + ui && c.props_title === "Properties" && c.close === "Close properties (])"
    && c.tabs.length >= 2 && c.tabs[0]?.text === "Card" && (c.tabs[1]?.text ?? "").startsWith("Changes")
    && c.tabs.every((t) => t.h === 28 + ui && t.under === "0px" && (t.selected ? t.bg === tok.selected : t.bg === clear)) && c.tabs.filter((t) => t.selected).length === 1 && !!c.tabs[0]?.selected;

  // HT-14: N on it opens nothing
  (document.activeElement as HTMLElement | null)?.blur?.();
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "n", code: "KeyN", bubbles: true, cancelable: true }));
  await sleep(500);
  const nNothing = !q(".drawer") && !q("[role=dialog]");

  // the New project drawer, over Projects
  await goTo("#/projects", ".main > .page-island .toolbar");
  await sleep(150);
  const before = { side: rect(q(".side")), page: rect(q(".main > .page-island")) };
  buttonByText(q(".main > .page-island") ?? document, "New project")?.click();
  const drawerEl = await waitFor(() => q(".drawer"), 4000);
  await sleep(450); // its slide-in (.2s) is over
  const scrimEl = q(".scrim");
  const drawer = { label: drawerEl?.getAttribute("aria-label") ?? null, rect: rect(drawerEl), look: look(drawerEl), scrim: rect(scrimEl), scrim_bg: scrimEl ? getComputedStyle(scrimEl).backgroundColor : null,
    side: rect(q(".side")), page: rect(q(".main > .page-island")), n_nothing: nNothing, W, H };
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
  const drawerClosed = !!(await waitFor(() => (q(".drawer") ? null : true), 3000));
  const d = drawer, same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const drawerOk = nNothing && drawerClosed && d.label === "New project" && !!d.rect && d.rect.t === 6 && d.rect.r === W - 6 && d.rect.b === H - 6 && d.rect.w === Math.min(1024, W - 48)
    && floats(d.look) && d.look?.radii === "10px 10px 10px 10px" && d.look.overflow === "hidden"
    && !!d.scrim && d.scrim.l === 0 && d.scrim.t === 0 && d.scrim.r === W && d.scrim.b === H && d.scrim_bg !== clear
    && same(d.side, before.side) && same(d.page, before.page);

  // the palette and a popover
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: true, bubbles: true, cancelable: true }));
  const pal = await waitFor(() => q(".pal"), 3000);
  const palette = { look: look(pal), radii: pal ? getComputedStyle(pal).borderTopLeftRadius : null };
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: true, bubbles: true, cancelable: true }));
  const palClosed = !!(await waitFor(() => (q(".pal") ? null : true), 2000)) || (q<HTMLElement>(".pal-backdrop")?.click(), !!(await waitFor(() => (q(".pal") ? null : true), 2000)));
  await showTasks("list");
  const filtersBtn = [...document.querySelectorAll<HTMLElement>(".board-tools .pop-wrap > span")].find((s) => textOf(s).startsWith("Filters"));
  filtersBtn?.click();
  const pop = await waitFor(() => q('.board-tools .pop[aria-label="Filters"]'), 2000);
  const btnRect = rect(filtersBtn?.parentElement ?? null), popRect = rect(pop); // under its .pop-wrap, aligned right
  const popover = { look: look(pop), under: popRect && btnRect ? popRect.t - btnRect.b : null, right: popRect && btnRect ? popRect.r - btnRect.r : null };
  filtersBtn?.click();
  const popClosed = !!(await waitFor(() => (q('.board-tools .pop[aria-label="Filters"]') ? null : true), 2000));
  const floatsOk = floats(palette.look) && palette.radii === "14px" && palClosed && floats(popover.look) && popover.look?.radii === "10px 10px 10px 10px" && popover.under === 6 && popover.right === 0 && popClosed;

  return { ok: barsOk && cardOk && drawerOk && floatsOk, bars_ok: barsOk, card_ok: cardOk, drawer_ok: drawerOk, floats_ok: floatsOk, ui, tok, bars, card_page: cardPage, drawer, palette, popover };
}
/** Elements wider than their box (they would scroll sideways or be cut off at the side); the page itself first. */
function sideways(sels: string[]): string[] {
  const out: string[] = [];
  if (document.documentElement.scrollWidth > window.innerWidth + 1) out.push(`page ${document.documentElement.scrollWidth}>${window.innerWidth}`);
  for (const sel of sels) for (const el of document.querySelectorAll(sel)) {
    if (el.scrollWidth > el.clientWidth + 1) out.push(`${sel} "${textOf(el).slice(0, 24)}" ${el.scrollWidth}>${el.clientWidth}`);
  }
  return out;
}
/** Rows and controls whose text is taller than they are (cut off at the top or bottom). */
function cutOff(sels: string[]): string[] {
  return sels.flatMap((sel) => [...document.querySelectorAll(sel)].filter((el) => el.scrollHeight > el.clientHeight + 1)
    .map((el) => `${sel} "${textOf(el).slice(0, 24)}" ${el.scrollHeight}>${el.clientHeight}`));
}
const ROWS = [".side .nav-item", ".topbar", ".btn", ".tab", ".task-row", ".group-head", ".panel-row", ".label-pill", ".badge", ".input", ".select"];
/** The small things on the task list and in the sidebar: IDs, label pills, dates, avatars, group labels, badges, hints, icons. */
const smallThings = () => ({
  id: box(q(".task-row .id")).fs, pill: box(q(".label-pill")).fs, pill_h: box(q(".label-pill")).h, date: box(q(".task-row .date")).fs,
  avatar: box(q(".task-row .avatar")).w, nav_label: box(q(".side .nav-label")).fs, badge: box(q(".badge")).fs, kbd: box(q(".kbd")).fs,
  icon: box(q(".side .nav-item svg")).w, row_icon: box(q(".task-row svg")).w,
});
const FAMILIES: Record<string, [string, string]> = {
  atkinson: ["Atkinson Hyperlegible Next", "Atkinson Hyperlegible Mono"], "jetbrains-mono": ["JetBrains Mono", "JetBrains Mono"],
  inter: ["Inter", "JetBrains Mono"], geist: ["Geist", "Geist Mono"], hack: ["Hack", "Hack"],
};
/** The text font and the code font the app uses now (a code element is added for a moment). */
function appFonts(): [string, string] {
  const code = document.createElement("span");
  code.className = "mono";
  code.textContent = "KADE-1";
  q(".main")?.appendChild(code);
  const fams: [string, string] = [box(q(".side .nav-item")).family, box(code).family];
  code.remove();
  return fams;
}

// ---------- GA-291 QA: the sidebar closes to a small toolbar at the top left (design/islands → A sidebar that closes) ----------
// HT-24 (Figma hersir-slim frames 01 and 20): it starts closed, "1" kept under hersir.sidebar.open while open and nothing
// while closed; its head is the mark and "Hersir" with Close sidebar at the right; closed, the toolbar is one menu button.
const SIDE_KEPT = "hersir.sidebar.open";
type Rect = { l: number; t: number; r: number; b: number; w: number; h: number };
const sideRect = (el: Element | null | undefined): Rect | null => {
  const r = el?.getBoundingClientRect();
  return r ? { l: Math.round(r.left), t: Math.round(r.top), r: Math.round(r.right), b: Math.round(r.bottom), w: Math.round(r.width), h: Math.round(r.height) } : null;
};
/** Ctrl+\ (or what `more` makes of it) as the WebView sends it, on `target`; whether something took it (preventDefault). */
const sideKey = (target: EventTarget, more: KeyboardEventInit = {}) => {
  const e = new KeyboardEvent("keydown", { key: "\\", code: "Backslash", ctrlKey: true, bubbles: true, cancelable: true, ...more });
  // xterm.js reads the legacy keyCode (220 for \), which KeyboardEventInit can't set
  Object.defineProperty(e, "keyCode", { get: () => 220 });
  Object.defineProperty(e, "which", { get: () => 220 });
  target.dispatchEvent(e);
  return e.defaultPrevented;
};
/** The sidebar open: its head (the mark and "Hersir") with Close sidebar at the top right of the island, the Work section
 *  with the Chat row right after it; no New task or Search row (HT-24), no Inbox row (HT-13). */
const sideOpenState = () => {
  const side = q(".side"), top = q(".side .side-main > .side-top"), close = q<HTMLElement>('.side .side-top > button.tool[aria-label="Close sidebar"]'), name = q(".side .side-top > .side-name");
  const list = q(".side .side-main");
  // the name's own text, without the mark's <title>
  const nameText = name ? [...name.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent ?? "").join("").trim() : null;
  return { side: sideRect(side), side_id: side?.id ?? null, scrollbar: list ? list.offsetWidth - list.clientWidth : null, first_row: !!top && q(".side .side-main")?.firstElementChild === top,
    name: sideRect(name), name_text: nameText, mark: sideRect(q(".side .side-top .side-mark svg")), next: top?.nextElementSibling?.querySelector("a.nav-item")?.getAttribute("href") ?? null,
    gone: [...document.querySelectorAll(".side .nav-item")].map((r) => textOf(r)).filter((t) => /^(New task|Search|Inbox)/.test(t) || /\binbox\b/i.test(t)),
    inbox_row: !!q('.side a[href^="#/inbox"]'),
    close: close ? { ...sideRect(close)!, title: close.title, expanded: close.getAttribute("aria-expanded"), controls: close.getAttribute("aria-controls"),
      icon: close.querySelector("svg")?.getAttribute("class") ?? "", toggle: close.hasAttribute("data-side-toggle"), fill: getComputedStyle(close).backgroundColor } : null,
    tools: !!q(".side-tools"), app: q(".app")?.className ?? null, kept: localStorage.getItem(SIDE_KEPT) };
};
const sideOpenOk = (s: ReturnType<typeof sideOpenState>) => !!s.side && !!s.close && !!s.name && !!s.mark && s.side_id === "sidebar" && s.first_row && s.name_text === "Hersir"
  && s.mark.w === 16 && s.mark.h === 16 && s.next === "#/chat" && s.gone.length === 0 && !s.inbox_row
  && s.close.w === 32 && s.close.h === 32 && s.close.l - s.name.r === 4 && Math.abs((s.close.t + s.close.b) - (s.name.t + s.name.b)) <= 2
  // HT-38: the sidebar's 1px line on its right is inside its box, so Close sidebar sits 8px (HT-41) and the scrollbar's room from it
  && s.scrollbar !== null && s.side.r - 1 - s.close.r === 8 + s.scrollbar && s.close.title === "Close sidebar (Ctrl+\\)" && s.close.expanded === "true" && s.close.controls === "sidebar"
  && /\blucide-panel-left(\s|$)/.test(s.close.icon) && s.close.toggle && s.close.fill === "rgba(0, 0, 0, 0)" && !s.tools && s.app === "app" && s.kept === "1";
/** The sidebar closed: the toolbar at the top left, the page's top bar after it, the page the width of the window. */
const sideClosedState = () => {
  const app = q(".app"), tools = q(".side-tools"), bar = q(".page-island .topbar"), page = q(".main > .page-island");
  const items = tools ? [...tools.querySelectorAll<HTMLElement>(":scope > .tool")] : [];
  const t = sideRect(tools);
  const kids = bar ? [...bar.querySelectorAll(":scope > *, .actions > *")].filter((x) => x.getBoundingClientRect().width > 0) : [];
  const b = bar?.getBoundingClientRect();
  return { side: !!q(".side"), app_class: app?.className ?? null, app: sideRect(app), tools: t, tools_bg: tools ? getComputedStyle(tools).backgroundColor : null,
    group: tools ? [tools.getAttribute("role"), tools.getAttribute("aria-label")] : null,
    items: items.map((el) => ({ tag: el.tagName.toLowerCase(), label: el.getAttribute("aria-label"), title: el.title, ...sideRect(el)!, icon: (el.querySelector("svg")?.getAttribute("class") ?? "").replace(/lucide |icon/g, "").trim(),
      fill: getComputedStyle(el).backgroundColor, href: el.getAttribute("href"), toggle: el.hasAttribute("data-side-toggle"), expanded: el.getAttribute("aria-expanded") })),
    count: textOf(q(".side-tools .count")), bar: sideRect(bar), bar_pad: bar ? getComputedStyle(bar).paddingLeft : null, first: sideRect(kids[0]), page: sideRect(page),
    bar_over: bar ? bar.scrollWidth - bar.clientWidth : null,
    // what of the top bar runs under the toolbar, or out of the top bar's sides
    under: t ? kids.filter((x) => { const r = x.getBoundingClientRect(); return r.left < t.r - 0.5 && r.right > t.l && r.top < t.b && r.bottom > t.t; }).map((x) => textOf(x).slice(0, 24) || String(x.className)) : ["no toolbar"],
    outside: b ? kids.filter((x) => { const r = x.getBoundingClientRect(); return r.left < b.left - 0.5 || r.right > b.right + 0.5; }).map((x) => textOf(x).slice(0, 24) || String(x.className)) : ["no top bar"],
    kept: localStorage.getItem(SIDE_KEPT) };
};
type SideClosed = ReturnType<typeof sideClosedState>;
/** Closed as the notes draw it (HT-24: one menu button, with no count on it since HT-13), in a top bar row `row` px high
 *  (52 since HT-38). */
const sideClosedOk = (s: SideClosed | null, row = 52) => {
  if (!s || s.side || s.app_class !== "app side-closed" || !s.app || !s.tools || !s.bar || !s.first || !s.page) return false;
  const [show] = s.items;
  const mid = (r: Rect) => r.t + r.b;
  return s.items.length === 1 && !!show
    && JSON.stringify(s.group) === '["group","Sidebar actions"]' && s.tools_bg === "rgba(0, 0, 0, 0)"
    && show.tag === "button" && show.label === "Show sidebar" && show.title === "Show sidebar (Ctrl+\\)"
    && show.icon === "lucide-panel-left" && show.toggle && show.expanded === "false" && s.count === ""
    // HT-38: 12px from the window's left edge, at its top, as tall as the top bar's row and in it; the button 32px high,
    // centred, 32 wide (HT-41), the toolbar no wider than it
    && s.tools.l === s.app.l + 12 && s.tools.t === s.app.t && s.tools.h === row && s.bar.t === s.tools.t && s.bar.h === row
    && show.h === 32 && show.w === 32 && Math.abs(mid(show) - mid(s.tools)) <= 1 && show.fill === "rgba(0, 0, 0, 0)"
    && show.l === s.tools.l && show.r === s.tools.r
    // the top bar starts where the toolbar ends, and its crumbs 12px after it; nothing of it runs under the toolbar or out
    && s.bar.l - s.tools.r >= 0 && s.bar.l - s.tools.r <= 1 && s.bar_pad === "12px" && s.first.l - s.tools.r >= 12 && s.first.l - s.tools.r <= 13 && s.under.length === 0 && s.outside.length === 0 && (s.bar_over ?? 9) <= 1
    // the page takes the sidebar's width: from the window's left edge to its right edge, with no gap (HT-38)
    && s.page.l === s.app.l && s.page.r === s.app.r && s.page.t === s.app.t + row
    && s.kept === null;
};

/** GA-291 at the defaults (dark), in the "set" phase of the appearance probe; it leaves the sidebar open on Settings →
 *  Appearance. The sidebar open (App opens it at a self-test start, HT-24) has its head: the mark (16px) and "Hersir", and
 *  Close sidebar at the top right, 4px after the name (32px, panel-left since HT-41, its tooltip, aria-expanded, aria-controls
 *  #sidebar); the Work section with the Chat row right after it, no New task, Search or Inbox row; kept as "1". A click on Close sidebar (with the
 *  keyboard focus on it) closes it, kept at once (nothing kept), and the focus moves to the menu button. Closed, on every
 *  page (but #/terminal: it starts a shell) and again at 900 × 600: no sidebar, the toolbar 12px from the window's left
 *  edge at its top (HT-38), in the top bar's 52px row, one menu button (Show sidebar, panel-left, 32px since HT-41) with no count on it
 *  (HT-13); the top bar from its right edge, the crumbs 12px after it, nothing under it or cut off; the page
 *  the window's width, edge to edge. Ctrl+K opens Search with it closed, and N opens nothing (HT-14). Ctrl+\ opens and closes it, also from a
 *  text field; not Ctrl+Shift+\ or Ctrl+Alt+\; in a terminal (xterm.js with the app's key filter, no shell) the key goes to the terminal
 *  as its quit signal (\x1c) and the sidebar stays. Show sidebar, with the focus on it, opens it and the focus moves to
 *  Close sidebar. (A start with the sidebar closed is left to SidebarClose.test.tsx and AppSidebarKey.test.tsx: App's
 *  self-test start wants the sidebar's rows, so leaving it closed for the next start would fail every start after it.) */
async function sidebarCloseProbe() {
  const tasks = await listTasks().catch(() => []);
  const task = tasks.find((t) => t.identifier === "KADE-1") ?? tasks[0];
  await goTo("#/chat", ".page-island .topbar");
  await sleep(600);
  const open = sideOpenState();
  // 1. Close sidebar, from the keyboard focus
  const closeBtn = q<HTMLElement>('.side [aria-label="Close sidebar"]');
  closeBtn?.focus();
  closeBtn?.click();
  await sleep(200); await nextFrame();
  const closed = { ...sideClosedState(), focus: document.activeElement?.getAttribute("aria-label") ?? null };
  // 2. every page, at the window's size, then at 900 × 600
  // GA-389: Users, Usage and Settings are in the Settings window, over one of these, no longer pages of their own
  const PAGES = ["#/tasks", "#/board", ...(task ? [`#/task/${task.id}`] : []), "#/chat", "#/chats", "#/projects", "#/clients", "#/team",
    "#/memory/shared", "#/editor"];
  const visit = async (hash: string) => {
    if (hash === "#/tasks" || hash === "#/board") await showTasks(hash === "#/tasks" ? "list" : "board"); else await goTo(hash, ".page-island .topbar .crumbs, .page-island .topbar");
    await sleep(250); await nextFrame();
  };
  const pages: Record<string, SideClosed> = {}, small: Record<string, SideClosed> = {};
  for (const hash of PAGES) { await visit(hash); pages[hash] = sideClosedState(); }
  const appEl = q<HTMLElement>(".app");
  if (appEl) { appEl.style.width = "900px"; appEl.style.height = "600px"; }
  for (const hash of PAGES) { await visit(hash); small[hash] = sideClosedState(); }
  if (appEl) { appEl.style.width = ""; appEl.style.height = ""; }
  await sleep(200);
  // 3. HT-24: Search has no button any more; Ctrl+K opens it with the sidebar closed. HT-14: N opens nothing
  await goTo("#/projects", ".page-island .topbar");
  (document.activeElement as HTMLElement | null)?.blur?.();
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: true, bubbles: true, cancelable: true }));
  const palette = !!(await waitFor(() => q('.pal[role="dialog"]'), 3000));
  q<HTMLElement>(".pal-backdrop")?.click();
  await sleep(250);
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "n", code: "KeyN", bubbles: true, cancelable: true }));
  await sleep(500);
  const buttons = { palette, palette_gone: !q(".pal"), n_nothing: !q(".drawer") && !q("[role=dialog]"), still_closed: !q(".side") && !!q(".side-tools") };
  // 4. the keys
  (document.activeElement as HTMLElement | null)?.blur?.();
  const keys: Record<string, unknown> = {};
  /** The key on `target`, then what shows once React has drawn it. */
  const pressOn = async (target: EventTarget, more: KeyboardEventInit = {}) => {
    const took = sideKey(target, more);
    await sleep(150); await nextFrame();
    return { took, side: !!q(".side"), tools: !!q(".side-tools"), kept: localStorage.getItem(SIDE_KEPT) };
  };
  keys.open = await pressOn(document.body);
  keys.close = await pressOn(document.body);
  await showTasks("list");
  const field = q<HTMLInputElement>('.page-island input.search-input[aria-label="Search tasks"]');
  field?.focus();
  const before = field?.value;
  keys.field_open = { field: !!field, focused: document.activeElement === field, ...(field ? await pressOn(field) : {}) };
  keys.field_close = { ...(field ? await pressOn(field) : {}), same_text: field?.value === before };
  (document.activeElement as HTMLElement | null)?.blur?.();
  keys.shift = await pressOn(document.body, { shiftKey: true, key: "|" });
  keys.alt = await pressOn(document.body, { altKey: true });
  keys.plain = await pressOn(document.body, { ctrlKey: false });
  // a terminal: xterm.js as the app's terminals make it (lib/terminals: termKey lets Gizai's own keys through), no shell
  const term: Record<string, unknown> = {};
  const host = document.createElement("div");
  host.style.cssText = "position:fixed;left:300px;top:200px;width:400px;height:200px;z-index:50";
  document.body.appendChild(host);
  try {
    const { Terminal: XTerm } = await import("@xterm/xterm");
    const { termKey } = await import("./lib/terminals");
    const xt = new XTerm({ cols: 40, rows: 8 });
    xt.attachCustomKeyEventHandler((e) => !termKey(e, "linux", xt.hasSelection()));
    const sent: string[] = [];
    xt.onData((d) => sent.push(d));
    xt.open(host);
    await sleep(200);
    xt.textarea?.focus();
    term.in_xterm = !!xt.textarea?.closest(".xterm");
    term.closed_took = xt.textarea ? sideKey(xt.textarea) : null;
    await sleep(150);
    term.closed_side = !!q(".side");
    term.closed_sent = sent.map((d) => [...d].map((c) => c.charCodeAt(0)));
    sideKey(document.body); // open it, and try again from the terminal
    await sleep(150);
    xt.textarea?.focus();
    term.open_took = xt.textarea ? sideKey(xt.textarea) : null;
    await sleep(150);
    term.open_side = !!q(".side");
    term.sent = sent.map((d) => [...d].map((c) => c.charCodeAt(0)));
    xt.dispose();
  } catch (e) { term.error = String(e); }
  host.remove();
  keys.term = term;
  // 5. Show sidebar, from the keyboard focus (close it first with the key)
  if (q(".side")) sideKey(document.body);
  await sleep(150);
  const showBtn = q<HTMLElement>(".side-tools button[data-side-toggle]");
  showBtn?.focus();
  showBtn?.click();
  await sleep(200); await nextFrame();
  const shown = { side: !!q(".side"), tools: !!q(".side-tools"), kept: localStorage.getItem(SIDE_KEPT), focus: document.activeElement?.getAttribute("aria-label") ?? null };
  (document.activeElement as HTMLElement | null)?.blur?.();
  await goTo("#/settings/appearance", '.settings-panel[aria-label="Appearance"]');

  const k = keys as Record<string, Record<string, unknown>>;
  const openOk = sideOpenOk(open);
  const closedOk = sideClosedOk(closed) && !!closed.focus?.startsWith("Show sidebar");
  const pagesFailing = PAGES.filter((h) => !sideClosedOk(pages[h] ?? null));
  const smallFailing = PAGES.filter((h) => !sideClosedOk(small[h] ?? null) || small[h]!.app!.w !== 900 || small[h]!.app!.h !== 600);
  const buttonsOk = buttons.palette && buttons.palette_gone && buttons.n_nothing && buttons.still_closed;
  const keysOk = k.open!.took === true && k.open!.side === true && k.open!.tools === false && k.open!.kept === "1"
    && k.close!.took === true && k.close!.side === false && k.close!.tools === true && k.close!.kept === null
    && k.field_open!.field === true && k.field_open!.focused === true && k.field_open!.took === true && k.field_open!.side === true
    && k.field_close!.took === true && k.field_close!.side === false && k.field_close!.same_text === true
    && ["shift", "alt", "plain"].every((n) => k[n]!.took === false && k[n]!.side === false && k[n]!.tools === true && k[n]!.kept === null);
  const termOk = term.in_xterm === true && term.closed_side === false && term.open_side === true
    && JSON.stringify(term.closed_sent) === "[[28]]" && JSON.stringify(term.sent) === "[[28],[28]]";
  const shownOk = shown.side && !shown.tools && shown.kept === "1" && shown.focus === "Close sidebar";
  const ok = openOk && closedOk && pagesFailing.length === 0 && smallFailing.length === 0 && buttonsOk && keysOk && termOk && shownOk;
  return { ok, open_ok: openOk, closed_ok: closedOk, pages_failing: pagesFailing, small_failing: smallFailing, buttons_ok: buttonsOk, keys_ok: keysOk, term_ok: termOk, shown_ok: shownOk,
    open, closed, buttons, keys, shown, pages: Object.fromEntries(pagesFailing.map((h) => [h, pages[h]])), small: Object.fromEntries(smallFailing.map((h) => [h, small[h]])),
    sample: { chat: pages["#/chat"], small_tasks: small["#/tasks"], small_chat: small["#/chat"] } };
}

/** GA-42, against prep_chats' data (the demo plus a paused Team Lead and 36 chats). Phase "set": Settings → Appearance opens
 * on its own tab with Font, the three text sizes, Theme, Density and Reset to defaults; at the defaults nothing is on <html> and
 * the sizes are the design system's; each font choice shows in its own font and every font loads from the app (bundled).
 * Then the largest sizes (chat 20, interface 16.5, tasks and docs 20), picked with clicks: they show at once and are kept;
 * reading text grows fully, titles half, small things at most 1px; rows grow so nothing is cut off; the chat column, the
 * sidebar and board columns get wider; in a 1280 px window nothing scrolls sideways on the task list, board, task page and
 * chat, in dark and in light. Then Compact, and each font everywhere at once. It leaves Geist, light, compact and the
 * largest sizes kept. Phase "kept" (the next start): they are all still there, and Reset to defaults brings everything back.
 * GA-292: the tab ends with Background → Glass; in the cage (Linux, not Hyprland: no blur) its checkbox is off and disabled
 * with the no-blur hint (HT-38's words), and everything stays solid. */
export async function appearanceProbe(phase: "set" | "kept") {
  if (!(await waitFor(() => appearancePanel(), 6000))) return { ok: false, error: "Settings → Appearance did not open", page: textOf(q(".main")).slice(0, 300) };
  await sleep(300);
  if (phase === "kept") return appearanceKeptProbe();
  // GA-291 QA: the sidebar closes, at the defaults; it leaves the sidebar open on Settings → Appearance
  const sidebar = await sidebarCloseProbe();
  await sleep(300);

  // The tab, its controls, and the default look. GA-389: the tabs are the Settings window's items under Settings, the open
  // one highlighted, Save settings in the content's header.
  const tabs = { labels: textsOf(".sw-item", windowGroup("Settings") ?? undefined), selected: textOf(q('.sw-side .sw-item[aria-current="page"]')),
    shown: [...document.querySelectorAll(".settings-panel")].filter((p) => p.getClientRects().length > 0).map((p) => p.getAttribute("aria-label")),
    address: location.hash };
  const panel = appearancePanel()!;
  const controls = { sections: textsOf(".form-section > header h3", panel), groups: [...panel.querySelectorAll('[role="group"], [role="radiogroup"]')].map((g) => g.getAttribute("aria-label")),
    fonts: textsOf(".font-choice .fc-name", panel), reset_disabled: (q<HTMLButtonElement>("button.link", panel))?.disabled ?? null,
    reset_text: textOf(q("button.link", panel)) };
  const defaults = { html_vars: htmlVars(), font_attr: document.documentElement.dataset.font ?? null, theme: document.documentElement.dataset.theme ?? null,
    density: document.documentElement.dataset.density ?? null, kept: kept(),
    nav: box(q(".side .nav-item")), side: box(q(".side")).w, topbar: box(q(".topbar")).h, save: box(q(".sw-head .btn.primary")).h, tab: box(q(".sw-side .sw-item")).fs,
    bubble: box(q(".chat-sample .bubble")).fs, agent: box(q(".chat-sample .prose")).fs, docs: box(q(".docs-sample .prose")).fs, docs_h3: box(q(".docs-sample h3")).fs,
    pressed: { chat: pressedIn("Chat size"), ui: pressedIn("Interface size"), docs: pressedIn("Tasks and docs size"), theme: pressedIn("Theme"), density: pressedIn("Density") } };
  // HT-32: Agents and runs is split into Coding CLIs, Defaults and Runs. HT-113: Team, with the team rules, after Runs.
  const tabOk = JSON.stringify(tabs.labels) === JSON.stringify(["General", "Appearance", "Notifications", "Coding CLIs", "Defaults", "Runs", "Team", "GitHub and Bitbucket", "Hersir Cloud"])
    && tabs.selected === "Appearance" && JSON.stringify(tabs.shown) === '["Appearance"]';
  const controlsOk = JSON.stringify(controls.groups) === JSON.stringify(["Font", "Chat size", "Interface size", "Tasks and docs size", "Theme", "Density"])
    && JSON.stringify(controls.fonts) === JSON.stringify(["Atkinson Hyperlegible", "JetBrains Mono", "Inter", "Geist", "Hack"])
    && controls.reset_disabled === true && controls.reset_text === "Reset to defaults";
  // tab: an item's name in the Settings window's sidebar (GA-389), the size of the app's sidebar rows
  const defaultsOk = Object.keys(defaults.html_vars).length === 0 && defaults.font_attr === null && defaults.theme === "dark" && defaults.density === null
    && Object.keys(defaults.kept).length === 0 && defaults.nav.fs === 13.5 && defaults.nav.h === 30 && defaults.side === 248 && defaults.topbar === 52
    && defaults.save === 30 && defaults.tab === 13.5 && defaults.bubble === 16 && defaults.agent === 16 && defaults.docs === 15 && defaults.docs_h3 === 15.5
    && JSON.stringify(defaults.pressed) === JSON.stringify({ chat: ["16"], ui: ["13.5"], docs: ["15"], theme: ["Dark"], density: ["Comfortable"] })
    && defaults.nav.family === "Atkinson Hyperlegible Next";
  // GA-290, flat since HT-38: the window at the defaults (Settings has a top bar), in dark; the mountains' checkbox is gone.
  // GA-292: Background → Glass in its place, with its one checkbox, in HT-38's words (the sidebar is the see-through part).
  // The cage isn't Hyprland (no HYPRLAND_INSTANCE_SIGNATURE) and WebKitGTK's user agent is Linux's: no blur, so the checkbox
  // is off and disabled with the no-blur hint, and everything stays solid (no html.glass, html and body opaque, the sidebar
  // side and the rest one flat bg, as islandsOn checks).
  const glassField = [...panel.querySelectorAll(".field")].find((f) => textOf(f.querySelector(":scope > label")) === "Glass") ?? null;
  const glassBox = glassField ? q<HTMLInputElement>('input[type="checkbox"]', glassField) : null;
  const islands = { dark: islandsState(), checkboxes: panel.querySelectorAll('input[type="checkbox"]').length,
    glass: { label: textOf(glassBox?.closest("label")), checked: glassBox?.checked ?? null, disabled: glassBox?.disabled ?? null,
      hint: textOf(glassField ? q(".hint", glassField) : null), html_glass: document.documentElement.classList.contains("glass"),
      html_bg: getComputedStyle(document.documentElement).backgroundColor, body_bg: getComputedStyle(document.body).backgroundColor,
      linux_ua: !/Macintosh|Mac OS X|Windows/.test(navigator.userAgent), kept: localStorage.getItem("gizai-glass") } };
  const islandsOk = islandsOn(islands.dark, "dark", 52) && islands.checkboxes === 1 && controls.sections[controls.sections.length - 1] === "Background"
    && islands.glass.label === "Show the desktop through the sidebar" && islands.glass.checked === false && islands.glass.disabled === true
    && islands.glass.hint === "Your system doesn't blur windows behind Hersir, so the sidebar stays solid."
    && !islands.glass.html_glass && islands.glass.html_bg === ISLANDS.dark.island && islands.glass.body_bg === ISLANDS.dark.island
    && islands.glass.linux_ua && islands.glass.kept === null;

  // The window's items under Settings work like Usage's, in the address; an edit not saved yet survives opening another and back.
  const tabTo = async (label: string) => {
    windowItemLink("Settings", label)?.click();
    return !!(await waitFor(() => (textOf(q('.sw-side .sw-item[aria-current="page"]')) === label ? true : null), 3000));
  };
  const shownPanels = () => [...document.querySelectorAll(".settings-panel")].filter((p) => p.getClientRects().length > 0).map((p) => p.getAttribute("aria-label"));
  await tabTo("Runs");
  const onAgents = { address: location.hash, shown: shownPanels() };
  const runsAtOnce = q<HTMLInputElement>("#s-max");
  const before = runsAtOnce?.value ?? "";
  const edited = before === "9" ? "8" : "9";
  if (runsAtOnce) typeInto(runsAtOnce, edited);
  await sleep(150);
  await tabTo("General");
  const onGeneral = { address: location.hash, shown: shownPanels(), quit_first: textOf(q('.settings-panel[aria-label="General"] .form-section > header h3')),
    value: q<HTMLInputElement>("#s-max")?.value };
  await tabTo("Runs");
  const back = q<HTMLInputElement>("#s-max")?.value;
  if (runsAtOnce) typeInto(runsAtOnce, before); // nothing was saved; put the field back as it was
  await tabTo("Appearance");
  const switching = { on_agents: onAgents, on_general: onGeneral, back, edited, address: location.hash };
  const switchingOk = onAgents.address === "#/settings/runs" && JSON.stringify(onAgents.shown) === '["Runs"]' && !!runsAtOnce
    && onGeneral.address === "#/settings/general" && JSON.stringify(onGeneral.shown) === '["General"]' && onGeneral.quit_first === "Quit"
    && onGeneral.value === edited && back === edited && switching.address === "#/settings/appearance" && !!appearancePanel()?.getClientRects().length;

  // Each font choice in its own font, and every font loads from the app.
  const choices = [...panel.querySelectorAll(".font-choice")].map((c) => [c.getAttribute("data-font") ?? "", box(c.querySelector(".fc-name")).family, box(c.querySelector(".fc-sample .mono")).family]);
  const loads: Record<string, number> = {};
  for (const fam of new Set(Object.values(FAMILIES).flat())) {
    try { loads[fam] = (await document.fonts.load(`16px "${fam}"`, "Export KADE-41")).filter((f) => f.status === "loaded").length; } catch { loads[fam] = -1; }
  }
  const choicesOk = choices.length === 5 && choices.every(([k = "", sans, mono]) => FAMILIES[k]?.[0] === sans && FAMILIES[k]?.[1] === mono)
    && Object.values(loads).every((n) => n > 0);

  // The small things and rows at the defaults, on the task list; the board's columns.
  await showTasks("list");
  const small0 = smallThings();
  const row0 = { row: box(q(".task-row")).h, title: box(q(".task-row .title")).fs };
  await showTasks("board");
  // HT-75: an open column takes its share of the board, so its width depends on the window; the Interface size grows its
  // minimum (min-width, size-board-col: 192 at the default size), which is what these checks read.
  const colMin = () => { const c = q(".board > .col:not(.rail)"); return c ? parseFloat(getComputedStyle(c).minWidth) : null; };
  const col0 = colMin();

  // GA-290, flat since HT-38: every page's top bar sits at the window's top, 52px high, the page's width, no fill and no
  // line, its buttons (not primary or danger) with no fill until hovered; the page right under it, down to the window's
  // bottom edge. Then the app drawn at 900 × 600 (the window's least size; the cage's window is larger, so its media queries
  // stay as they are): nothing is cut off sideways or at the bottom of an island (they clip what doesn't fit), and the top
  // bar's crumbs and actions fit in it. (#/terminal is left out: it starts a shell.)
  const barState = () => {
    const bar = q(".page-island .topbar"), page = q(".main > .page-island"), side = q(".side"), app = q(".app");
    const b = bar?.getBoundingClientRect(), p = page?.getBoundingClientRect(), cs = bar ? getComputedStyle(bar) : null;
    if (!b || !p || !cs || !bar || !page || !side || !app) return null;
    const over = (el: Element) => [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight];
    const outside = [...bar.querySelectorAll(":scope > *, .actions > *")].filter((x) => { const r = x.getBoundingClientRect(); return r.width > 0 && (r.left < b.left - 0.5 || r.right > b.right + 0.5); }).map((x) => textOf(x).slice(0, 24) || x.className);
    return { t: Math.round(b.top), h: Math.round(b.height), l: Math.round(b.left - p.left), r: Math.round(p.right - b.right), page_t: Math.round(p.top), page_b: Math.round(p.bottom),
      app_b: Math.round(app.getBoundingClientRect().bottom), bg: cs.backgroundColor, border: [cs.borderTopWidth, cs.borderRightWidth, cs.borderBottomWidth, cs.borderLeftWidth].join(" "),
      fills: [...bar.querySelectorAll(".btn:not(.primary):not(.danger)")].map((x) => getComputedStyle(x).backgroundColor).filter((c) => c !== "rgba(0, 0, 0, 0)"),
      bar_over: over(bar)[0], page_over: over(page), side_over: over(side), outside,
      // what sticks out of the island's right edge (its clip cuts it off): the outermost such elements, and the width they need
      sticking: over(page)[0] > 1 ? [...page.querySelectorAll("*")].filter((x) => { const r = x.getBoundingClientRect(); return r.width > 0 && r.right > p.right + 1 && !bar.contains(x)
        && !(x.parentElement && x.parentElement !== page && x.parentElement.getBoundingClientRect().right > p.right + 1); })
        .slice(0, 6).map((x) => { const r = x.getBoundingClientRect(); return { el: `${x.tagName.toLowerCase()}.${String(x.className).split(" ").join(".")}`, w: Math.round(r.width), out: Math.round(r.right - p.right),
          need: Math.round(x.parentElement ? x.parentElement.scrollWidth : r.width), text: textOf(x).slice(0, 30) }; }) : [] };
  };
  // GA-389: Users, Usage and Settings are in the Settings window, no longer pages with a top bar
  const BAR_PAGES = ["#/tasks", "#/board", "#/chat", "#/chats", "#/projects", "#/clients", "#/team", "#/memory/shared", "#/editor"];
  const bars: Record<string, unknown> = {}, small: Record<string, unknown> = {};
  for (const hash of BAR_PAGES) {
    if (hash === "#/tasks" || hash === "#/board") await showTasks(hash === "#/tasks" ? "list" : "board"); else await goTo(hash, ".page-island .topbar .crumbs, .page-island .topbar");
    await sleep(150);
    bars[hash] = barState();
  }
  const appEl = q<HTMLElement>(".app");
  if (appEl) { appEl.style.width = "900px"; appEl.style.height = "600px"; }
  for (const hash of BAR_PAGES) {
    if (hash === "#/tasks" || hash === "#/board") await showTasks(hash === "#/tasks" ? "list" : "board"); else await goTo(hash, ".page-island .topbar .crumbs, .page-island .topbar");
    await sleep(250);
    small[hash] = barState();
  }
  if (appEl) { appEl.style.width = ""; appEl.style.height = ""; }
  await sleep(200);
  // GA-294 QA: the work pages in islands and what floats, at the defaults in dark (islandsPagesState)
  const tasks294 = await listTasks();
  const task294 = tasks294.find((t) => t.identifier === "KADE-1") ?? tasks294[0];
  const pages294 = task294 ? await islandsPagesState(task294.id, 0) : null;
  const barOk = (b: any) => !!b && b.t === 0 && b.h === 52 && b.l === 0 && b.r === 0 && b.page_t === 52 && b.bg === "rgba(0, 0, 0, 0)" && b.border === "0px 0px 0px 0px" && b.fills.length === 0;
  const fitsOk = (b: any) => barOk(b) && b.app_b === 600 && b.page_b === 600 && b.bar_over <= 1 && b.page_over.every((n: number) => n <= 1) && b.side_over.every((n: number) => n <= 1) && b.outside.length === 0;
  const barsOk = BAR_PAGES.every((h) => barOk(bars[h]));
  // GA-290 QA found the task list's toolbar (list view: then New task, the search, the view switch, Filters, Sort, Group and
  // Archived cards) 74px too wide at 900; since GA-300 it folds to fit (useFold), so #/tasks counts here again like the rest.
  const SMALL_KNOWN = new Set<string>();
  const smallOk = BAR_PAGES.every((h) => SMALL_KNOWN.has(h) ? barOk(small[h]) : fitsOk(small[h]));

  // The largest sizes, picked with clicks on Settings → Appearance: at once, and kept.
  await goTo("#/settings/appearance", '.settings-panel[aria-label="Appearance"]');
  const clicked = [await pick("Chat size", "20"), await pick("Interface size", "16.5"), await pick("Tasks and docs size", "20")];
  await sleep(200);
  const big = { html_vars: htmlVars(), kept: kept(), reset_disabled: (q<HTMLButtonElement>("button.link", appearancePanel() ?? document))?.disabled ?? null,
    nav: box(q(".side .nav-item")), side: box(q(".side")).w, topbar: box(q(".topbar")).h, save: box(q(".sw-head .btn.primary")).h, tab: box(q(".sw-side .sw-item")).fs,
    bubble: box(q(".chat-sample .bubble")).fs, agent: box(q(".chat-sample .prose")).fs, docs: box(q(".docs-sample .prose")).fs, docs_h3: box(q(".docs-sample h3")).fs,
    section: box(q(".settings-panel:not([hidden]) .form-section > header h3")).fs, settings_cut: cutOff([...ROWS, ".sw-side .nav-item", ".sw-head"]),
    settings_wide: sideways([".side", ".main", ".content", ".sw-side", ".sw-head", ".sw-body"]),
    islands: islandsState() };
  // HT-39: the chat's default is 16, so its largest size (20) grows it 4px, your message and the Chief's answer alike
  const bigOk = clicked.every(Boolean) && big.html_vars["--chat-grow"] === "4px" && big.html_vars["--ui-grow"] === "3px" && big.html_vars["--docs-grow"] === "5px"
    && JSON.stringify(big.kept) === JSON.stringify({ "gizai-size-chat": "20", "gizai-size-ui": "16.5", "gizai-size-docs": "20" }) && big.reset_disabled === false
    && big.nav.fs === 16.5 && big.nav.h === 35 && big.side === 266 && big.topbar === 57 && big.save === 35 && big.tab === 16.5
    && big.bubble === 20 && big.agent === 20 && big.docs === 20 && big.docs_h3 === 18 && near(big.section, 16.5, 0.01)
    && big.settings_cut.length === 0 && big.settings_wide.length === 0 && islandsOn(big.islands, "dark", 57);

  // Dark, then light: the task list, the board, a task page with its editor and the New project drawer, a doc, a chat.
  const tasks = await listTasks();
  // a task with a description and acceptance criteria (and comments, if the demo has one)
  let task = tasks.find((t) => t.identifier === "KADE-1") ?? tasks[0];
  for (const t of tasks.slice(0, 20)) { const full = await getTask(t.id); if (full.descriptionMd.trim() && full.acceptanceMd?.trim()) { task = t; break; } }
  let docId = "";
  for (const p of await listProjects()) { const d = (await listDocs(p.id)).find((x) => x.title === "Requirements"); if (d) { docId = d.id; break; } }
  const chat = await mainChat(); // prep_chats' Chat 1, with the Chief's question in it: the one with a text box (HT-9)
  const pages = async () => {
    const out: Record<string, unknown> = {};
    await showTasks("list");
    out.tasks = { small: smallThings(), row: box(q(".task-row")).h, title: box(q(".task-row .title")).fs, cut: cutOff(ROWS), wide: sideways([".side", ".side .nav-item", ".main", ".content", ".task-list", ".task-row"]) };
    await showTasks("board");
    out.board = { col: box(q(".col:not(.rail)")).w, col_min: colMin(), card: box(q(".col .card")).fs, cut: cutOff([...ROWS, ".col-head"]), wide: sideways([".side", ".main", ".col", ".col .card", ".col-head"]) };
    if (task) {
      await goTo(`#/task/${task.id}`, ".md-click");
      const blocks = [...document.querySelectorAll(".md-click")];
      out.task = { identifier: task.identifier, description: box(blocks[0]?.querySelector(".prose")).fs, acceptance: box(blocks[1]?.querySelector(".prose")).fs, title: box(q(".title-input")).fs,
        comment: box(q(".comment .prose")).fs, id: box(q(".topbar .id, .task-head .id, .id")).fs, cut: cutOff(ROWS), wide: sideways([".side", ".main", ".content", ".split", ".split > *", ".topbar"]) };
    }
    if (docId) {
      await goTo(`#/doc/${docId}`, ".cm-editor, .prose");
      out.doc = { text: box(q(".main .cm-editor") ?? q(".main .prose")).fs, wide: sideways([".main", ".content", ".split", ".split > *"]) };
    }
    if (chat) {
      await goTo("#/chat", ".chat-msg.agent .prose");
      const col = q(".chat-scroll .chat-col") ?? q(".chat-col");
      out.chat = { user: box(q(".chat-msg.user .bubble")).fs, agent: box(q(".chat-msg.agent .prose")).fs, composer: box(q(".composer-editor .cm-editor")).fs,
        col_max: col ? parseFloat(getComputedStyle(col).maxWidth) : null, col_w: box(col).w, time: box(q(".answer-time")).fs,
        cut: cutOff(ROWS), wide: sideways([".side", ".main", ".chat-scroll", ".chat-col", ".chat-day", ".composer-box", ".chat-msg"]) };
    }
    return out;
  };
  const dark = await pages();
  // The editors: the description's and the acceptance criteria's on the task page (opened, then Escape: nothing saved), and
  // the New project drawer's Goal (HT-14: no New task drawer).
  let editors: Record<string, unknown> = {};
  if (task) {
    await goTo(`#/task/${task.id}`, ".md-click");
    const edit = async (i: number) => {
      (document.querySelectorAll(".md-click")[i] as HTMLElement | undefined)?.click();
      const cm = await waitFor(() => q<HTMLElement>(".md-edit-box .cm-content"), 4000);
      const fs = box(q(".md-edit-box .cm-editor")).fs;
      if (cm) { cm.focus(); press(cm, "Escape", 27); }
      const closed = !!(await waitFor(() => (q(".md-edit-box") ? null : true), 3000));
      await sleep(200);
      return { fs, closed };
    };
    const description = await edit(0);
    const acceptance = await edit(1);
    location.hash = "#/projects";
    await waitFor(() => q(".topbar"), 4000);
    await sleep(300);
    buttonByText(q(".main > .page-island") ?? document, "New project")?.click();
    const drawer = await waitFor(() => q('[role="dialog"] .cm-editor'), 4000);
    const inDrawer = box(drawer).fs;
    const drawerTitle = box(q('[role="dialog"] h2, [role="dialog"] .t-drawer-title')).fs;
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
    const drawerClosed = !!(await waitFor(() => (q('[role="dialog"]') ? null : true), 3000));
    editors = { description: description.fs, description_closed: description.closed, acceptance: acceptance.fs, acceptance_closed: acceptance.closed,
      drawer: inDrawer, drawer_title: drawerTitle, drawer_closed: drawerClosed };
  }
  await goTo("#/settings/appearance", '.settings-panel[aria-label="Appearance"]');
  await pick("Theme", "Light");
  // GA-290, flat since HT-38: light is the same flat window in its own colours (bg #fcfcfd, the sidebar side, its line)
  const light = { theme: document.documentElement.dataset.theme, bg: getComputedStyle(document.documentElement).backgroundColor, kept: localStorage.getItem("gizai-theme"),
    islands: islandsState() };
  const lightPages = await pages();
  // GA-294 QA: the same in light, at the largest sizes (--ui-box 5px)
  const pages294Light = task294 ? await islandsPagesState(task294.id, 5) : null;

  const growsOk = (p: Record<string, any>) => {
    const s = p.tasks?.small ?? {};
    const smallOk = Object.entries(small0).every(([k, v]) => v == null || (s[k] != null && s[k] - v >= -0.01 && s[k] - v <= 1.01));
    return smallOk && near(p.tasks?.title, (row0.title ?? 14) + 3, 0.01) && (p.tasks?.row ?? 0) >= (row0.row ?? 40) + 5
      && near(col0, 192, 0.5) && near(p.board?.col_min, 192 + 24, 0.5) && (p.board?.col ?? 0) >= (p.board?.col_min ?? 216) - 0.6
      && (!task || (p.task?.description === 20 && (p.task?.acceptance == null || p.task?.acceptance === 20) && p.task?.title === 24.5 && (p.task?.comment == null || p.task?.comment === 18.5)))
      && (!docId || p.doc?.text === 20)
      && (!chat || (p.chat?.user === 20 && p.chat?.agent === 20 && (p.chat?.composer == null || p.chat?.composer === 20) && near(p.chat?.col_max, 760 * 1.25 + 48, 0.5)))
      && ["tasks", "board", "task", "doc", "chat"].every((k) => !p[k] || ((p[k].cut ?? []).length === 0 && (p[k].wide ?? []).length === 0));
  };
  const editorsOk = !task || (editors.description === 20 && editors.description_closed === true && editors.acceptance === 20 && editors.acceptance_closed === true
    && editors.drawer === 20 && editors.drawer_closed === true);
  const lightOk = light.theme === "light" && light.bg === "rgb(252, 252, 253)" && light.kept === "light" && islandsOn(light.islands, "light", 57);

  // Compact, then each font everywhere at once; Geist stays for the next start.
  await goTo("#/settings/appearance", '.settings-panel[aria-label="Appearance"]');
  await pick("Density", "Compact");
  const compact = { density: document.documentElement.dataset.density, nav_h: box(q(".side .nav-item")).h, box: htmlVars()["--ui-box"], kept: localStorage.getItem("gizai-density") };
  const compactOk = compact.density === "compact" && compact.nav_h === 31 && compact.box === "1px" && compact.kept === "compact";
  const fonts: Record<string, unknown> = {};
  for (const key of ["jetbrains-mono", "inter", "hack", "atkinson", "geist"]) {
    q<HTMLInputElement>(`.font-choice[data-font="${key}"] input`, appearancePanel() ?? document)?.click();
    await sleep(200);
    fonts[key] = { attr: document.documentElement.dataset.font ?? null, fams: appFonts(), kept: localStorage.getItem("gizai-font"),
      checked: q(".font-choice.on", appearancePanel() ?? document)?.getAttribute("data-font") };
  }
  const fontsOk = Object.entries(fonts).every(([key, f]: [string, any]) => JSON.stringify(f.fams) === JSON.stringify(FAMILIES[key]) && f.checked === key
    && (key === "atkinson" ? f.attr === null && f.kept === null : f.attr === key && f.kept === key));
  // GA-290: an older Hersir kept the mountains' switch as gizai-band; leave one, as it would, for the next start to take out
  localStorage.setItem("gizai-band", "false");
  const bandLeftOk = localStorage.getItem("gizai-band") === "false";
  restoreView();
  await sleep(1500); // WebKit writes localStorage to disk a moment later

  const ok = tabOk && switchingOk && controlsOk && defaultsOk && choicesOk && bigOk && growsOk(dark) && growsOk(lightPages) && editorsOk && lightOk && compactOk && fontsOk
    && islandsOk && bandLeftOk && barsOk && smallOk && sidebar.ok && !!pages294?.ok && !!pages294Light?.ok;
  return { ok, phase, sidebar_ok: sidebar.ok, sidebar, pages294_ok: !!pages294?.ok, pages294_light_ok: !!pages294Light?.ok, tab_ok: tabOk, switching_ok: switchingOk, controls_ok: controlsOk, defaults_ok: defaultsOk, choices_ok: choicesOk, big_ok: bigOk, dark_ok: growsOk(dark),
    light_pages_ok: growsOk(lightPages), editors_ok: editorsOk, light_ok: lightOk, compact_ok: compactOk, fonts_ok: fontsOk, islands_ok: islandsOk, band_left_ok: bandLeftOk, bars_ok: barsOk, small_ok: smallOk,
    bars_failing: BAR_PAGES.filter((h) => !barOk(bars[h])), small_failing: BAR_PAGES.filter((h) => !fitsOk(small[h])), small_known: [...SMALL_KNOWN],
    tabs, switching, controls, defaults, choices, loads, small0, row0, col0, big, dark, light, light_pages: lightPages, editors, compact, fonts, islands, bars, small,
    pages294, pages294_light: pages294Light, found: { task: task?.identifier ?? null, doc: !!docId, chat: !!chat } };
}

/** The next start: what the "set" phase left is still there, then Reset to defaults brings everything back. */
async function appearanceKeptProbe() {
  const html = document.documentElement;
  const start = { font: html.dataset.font ?? null, theme: html.dataset.theme ?? null, density: html.dataset.density ?? null, vars: htmlVars(), kept: kept(),
    pressed: { chat: pressedIn("Chat size"), ui: pressedIn("Interface size"), docs: pressedIn("Tasks and docs size"), theme: pressedIn("Theme"), density: pressedIn("Density") },
    checked: q(".font-choice.on", appearancePanel() ?? document)?.getAttribute("data-font") ?? null, fams: appFonts(), nav: box(q(".side .nav-item")), islands: islandsState() };
  const startOk = start.font === "geist" && start.theme === "light" && start.density === "compact" && start.vars["--chat-grow"] === "4px"
    && start.vars["--ui-grow"] === "3px" && start.vars["--docs-grow"] === "5px" && start.vars["--ui-box"] === "1px"
    && JSON.stringify(start.pressed) === JSON.stringify({ chat: ["20"], ui: ["16.5"], docs: ["20"], theme: ["Light"], density: ["Compact"] })
    && start.checked === "geist" && JSON.stringify(start.fams) === JSON.stringify(FAMILIES.geist) && start.nav.fs === 16.5 && start.nav.h === 31
    && islandsOn(start.islands, "light", 53); // GA-290: the gizai-band the "set" phase left is gone; HT-38: the flat window in light (compact: the top bar 52 + 5 - 4)
  const reset = q<HTMLButtonElement>("button.link", appearancePanel() ?? document);
  const resetEnabled = !!reset && !reset.disabled;
  reset?.click();
  await sleep(300);
  const after = { font: html.dataset.font ?? null, theme: html.dataset.theme ?? null, density: html.dataset.density ?? null, vars: htmlVars(), kept: kept(),
    pressed: { chat: pressedIn("Chat size"), ui: pressedIn("Interface size"), docs: pressedIn("Tasks and docs size"), theme: pressedIn("Theme"), density: pressedIn("Density") },
    reset_disabled: reset?.disabled ?? null, fams: appFonts(), nav: box(q(".side .nav-item")), bg: getComputedStyle(document.documentElement).backgroundColor,
    islands: islandsState() };
  const afterOk = after.font === null && after.theme === "dark" && after.density === null && Object.keys(after.vars).length === 0 && Object.keys(after.kept).length === 0
    && JSON.stringify(after.pressed) === JSON.stringify({ chat: ["16"], ui: ["13.5"], docs: ["15"], theme: ["Dark"], density: ["Comfortable"] })
    && after.reset_disabled === true && JSON.stringify(after.fams) === JSON.stringify(FAMILIES.atkinson) && after.nav.fs === 13.5 && after.nav.h === 30
    && after.bg === ISLANDS.dark.island && islandsOn(after.islands, "dark", 52); // Reset to defaults: the flat window in dark, the top bar 52 (HT-38)
  // whatever happened, leave the defaults for the next test's start
  if (Object.keys(kept()).length) resetAppearance();
  await sleep(1500);
  return { ok: startOk && resetEnabled && afterOk, phase: "kept", start_ok: startOk, reset_enabled: resetEnabled, after_ok: afterOk, start, after };
}

// ---------- GA-68: the Memory page ----------
/** The sidebar's foot rows (HT-41, HT-67): "<name>:<href>", with ":on" while marked. HT-91: the name without Memory's
 *  count, which memCount reads. */
const footRows = () => [...document.querySelectorAll(".side .side-foot-rows .nav-item")]
  .map((e) => `${rowLabel(e)}:${e.getAttribute("href") ?? ""}${e.classList.contains("on") ? ":on" : ""}`);
/** HT-91: the foot's Memory row: the characters the Chief's notes use, at its right end ("3,114"), and its tooltip. */
const memCount = () => {
  const row = q('.side .side-foot-rows a.nav-item[href="#/memory"]');
  return { count: textOf(row?.querySelector(":scope > .meta")), title: row?.getAttribute("title") ?? null };
};
/** HT-91: the bar above the tree, how full Memory is: its words ("3,114 of 10,000 characters"), its meter, its fill (the
 *  share of the limit, in --accent) and whether it sits between Notes' header and the search box, above the tree. */
const memBar = () => {
  const bar = q<HTMLElement>(".mem-files .mem-size");
  if (!bar) return null;
  const meter = bar.querySelector<HTMLElement>('[role="meter"]'), fill = meter?.querySelector<HTMLElement>(":scope > span") ?? null;
  const head = q(".mem-files .mem-files-head"), search = q(".mem-files .mem-search"), tree = q(".mem-files .mem-tree");
  const below = (a: Element | null, b: Element | null) => !!a && !!b && a.getBoundingClientRect().bottom <= b.getBoundingClientRect().top + 1;
  return {
    text: textOf(bar.querySelector(":scope > span:not(.mem-size-bar)")),
    meter: meter ? [meter.getAttribute("aria-label"), meter.getAttribute("aria-valuenow"), meter.getAttribute("aria-valuemax"), meter.getAttribute("aria-valuetext")].join("|") : "none",
    share: fill && meter ? Math.round((fill.getBoundingClientRect().width / Math.max(1, meter.getBoundingClientRect().width)) * 1000) / 1000 : -1,
    fill: fill ? getComputedStyle(fill).backgroundColor : "none",
    placed: below(head, bar) && below(bar, search) && (!tree || below(bar, tree)),
  };
};
/** HT-91: what memBar should read for `s`, the bar's colour being --accent as this theme computes it. */
const memBarWants = (s: MemorySize) => ({
  text: sizeWords(s), meter: `Memory used|${Math.min(s.chars, s.limit)}|${s.limit}|${sizeWords(s)}`,
  share: Math.round(Math.min(1, s.chars / s.limit) * 1000) / 1000, fill: tokenColour("--accent"), placed: true,
});
/** HT-91: memBar matches memBarWants (the fill's share within a pixel or so of the bar's width). */
const memBarOk = (b: ReturnType<typeof memBar>, s: MemorySize) => {
  const w = memBarWants(s);
  return !!b && b.text === w.text && b.meter === w.meter && Math.abs(b.share - w.share) <= 0.02 && b.fill === w.fill && b.placed;
};
/** The Memory page's Folder (HT-67) in its top bar: gone since HT-90, as Memory is the Chief's. */
const memFolder = () => q<HTMLSelectElement>('.topbar select[aria-label="Folder"]');
/** The tree's top folders, by name. */
const memTop = () => [...document.querySelectorAll(".mem-tree > [role=treeitem]")].map((e) => e.getAttribute("aria-label"));
/** How full Memory is as the page writes it (HT-90), like "1,423 of 10,000 characters". */
const sizeWords = (s: MemorySize) => `${s.chars.toLocaleString("en-US")} of ${s.limit.toLocaleString("en-US")} characters`;
/** The buttons a tree row offers (New note, New folder, Rename), by their names. */
const rowActs = (row: Element | null) => [...(row?.querySelectorAll(".mem-acts button") ?? [])].map((b) => b.getAttribute("aria-label"));

/** GA-68 on the demo data (no Chief, no notes), on the old route memory/shared, which opens #/memory (HT-91): Memory is
 *  the Chief's. HT-67: the sidebar has no Memory section; its foot reads Usage, Memory, Users, Settings, Memory marked.
 *  HT-91: Memory's row there says 0, its tooltip "Memory: 0 of 10,000 characters", and the bar above the tree "0 of
 *  10,000 characters", empty. HT-90: no Folder in the top bar; the page says what Memory is (the Chief's, at most 10,000
 *  characters, Chief/Archive/ read only), its tree has only Chief, and New note's Folder only Chief, its hint saying how
 *  full Memory is (0 of 10,000 characters now); HT-91: with no Type and no template to pick. From the board the foot's
 *  Memory opens #/memory, every note, in the window itself (no Settings window), marked there. */
export async function memoryEmptyProbe() {
  await waitFor(() => (footRows().length === 4 && q(".mem-empty") ? true : null), 6000);
  const nav = footRows();
  const navOk = JSON.stringify(nav) === JSON.stringify(["Usage:#/usage", "Memory:#/memory:on", "Users:#/users", "Settings:#/settings"])
    && !q('.side .nav-section[aria-label="Memory"]') && !q('.side .nav-section a[href^="#/memory"]');
  const noFolder = !memFolder();
  const empty = q(".mem-empty");
  const emptyText = textOf(empty);
  const emptyOk = textOf(empty?.querySelector("b")) === "No notes yet" && emptyText.includes("Memory is what the Chief keeps for later")
    && emptyText.includes("at most 10,000 characters") && emptyText.includes("Chief/Archive/") && !!buttonByText(empty ?? document, "New note");
  const top = memTop();
  const topOk = JSON.stringify(top) === JSON.stringify(["Chief"]);
  const crumbs = textOf(q(".topbar .crumbs"));
  // HT-91: how full Memory is, in the foot's Memory row and in the bar above the tree: nothing yet
  const size = await memorySize();
  await waitFor(() => (memCount().count === "0" && memBar() ? true : null), 4000);
  const count = memCount(), bar = memBar();
  const sizeOk = size.chars === 0 && size.limit === 10000 && count.count === "0" && count.title === "Memory: 0 of 10,000 characters"
    && memBarOk(bar, size) && bar?.text === "0 of 10,000 characters";
  // New note: its Folder lists only Chief, and its hint says how full Memory is; HT-91: no Type, no template
  buttonByText(empty ?? document, "New note")?.click();
  const folderBox = await waitFor(() => q<HTMLSelectElement>("#mem-folder"), 3000);
  const hintOf = () => textOf(folderBox?.parentElement?.querySelector(".hint"));
  await waitFor(() => (hintOf().includes("now)") ? true : null), 3000);
  const newNote = { folders: [...(folderBox?.options ?? [])].map((o) => o.value), value: folderBox?.value ?? null, hint: hintOf(),
    type: !!q("#mem-type"), template: !!q(".mem-template"), fields: [...document.querySelectorAll(".drawer .fields label")].map((l) => textOf(l)) };
  const newNoteOk = JSON.stringify(newNote.folders) === JSON.stringify(["Chief"]) && newNote.value === "Chief"
    && newNote.hint === "Notes go in Chief/, at most 10,000 characters in all (0 of 10,000 characters now); Chief/Archive/ is read only."
    && !newNote.type && !newNote.template && JSON.stringify(newNote.fields) === JSON.stringify(["Title", "Folder"]);
  buttonByText(q(".drawer") ?? document, "Cancel")?.click();
  const drawerClosed = !!(await waitFor(() => (q("#mem-folder") ? null : true), 3000));
  // From another page: the foot's Memory opens every note in this window, and is marked there (not on the board)
  location.hash = "#/board";
  const onBoard = !!(await waitFor(() => (location.hash === "#/board" && !q(".mem-tree") && !footRows().some((r) => r.endsWith(":on")) ? true : null), 5000));
  q<HTMLAnchorElement>('.side .side-foot-rows a.nav-item[href="#/memory"]')?.click();
  const opened = !!(await waitFor(() => (location.hash === "#/memory" && q(".mem-empty") && footRows()[1] === "Memory:#/memory:on" ? true : null), 5000));
  const noWindow = !q(".sw");
  const allCrumbs = textOf(q(".topbar .crumbs"));
  const allTop = memTop();
  return { ok: navOk && noFolder && emptyOk && topOk && crumbs === "Memory/All notes" && sizeOk && newNoteOk && drawerClosed && onBoard && opened && noWindow
      && allCrumbs === "Memory/All notes" && JSON.stringify(allTop) === JSON.stringify(["Chief"]),
    nav_ok: navOk, nav, no_folder: noFolder, empty_ok: emptyOk, empty: emptyText.slice(0, 160), top_ok: topOk, top, crumbs,
    size_ok: sizeOk, size, count, bar, bar_wants: memBarWants(size), new_note_ok: newNoteOk, new_note: newNote,
    drawer_closed: drawerClosed, on_board: onBoard, opened, no_window: noWindow, all_crumbs: allCrumbs, all_top: allTop, hash: location.hash };
}

const MEMORY_PREFS = ["gizai.memory.mode", "gizai.memory.open", "gizai.memory.closed", "gizai.memory.panel", "gizai.memory.folders"];
const memSection = (title: string) => [...document.querySelectorAll(".mem-side .mem-section")].find((s) => textOf(s.querySelector(".mem-section-head span")) === title) ?? null;
const treeNotes = () => [...document.querySelectorAll(".mem-tree .mem-item.note")].map((e) => e.getAttribute("title") ?? "");
const wikiLinks = () => [...document.querySelectorAll(".mem-note .note-view a.wikilink")] as HTMLAnchorElement[];
const wikiLink = (text: string) => wikiLinks().find((a) => textOf(a) === text) ?? null;
const noteTitle = () => q<HTMLInputElement>('input[aria-label="Note title"]')?.value ?? "";
const hitPaths = () => [...document.querySelectorAll(".mem-hit")].map((h) => `${textOf(h.querySelector(":scope > .faint"))}/${textOf(h.querySelector(".mem-hit-title"))}`);
const resultsCount = () => textOf(q(".mem-results > div.faint.mem-pad"));
const mouse = (el: Element, type: "mouseover" | "mouseout") => el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, relatedTarget: type === "mouseout" ? document.body : null }));
/** GA-300: a strip icon's tooltip, drawn as the notes' Islands/Tooltip (.strip-tip) in place of the browser's title, once the
 *  pointer rests on the icon: "<label>|<key>|<px between it and the icon>|<px off the icon's middle>|<described>", or "none";
 *  it goes again when the pointer leaves. */
async function stripTip(b: HTMLElement | null): Promise<string> {
  if (!b) return "no icon";
  mouse(b, "mouseover");
  const tip = await waitFor(() => q<HTMLElement>(".strip-tip"), 2000);
  let out = "none";
  if (tip) {
    // the gap as in a window the app fits: a probe that draws the app wider than the cage's window (1920 in 1280) gives the
    // page a scrollbar, and the tooltip (fixed, placed from the window's width) sits that much further left
    const r = b.getBoundingClientRect(), t = tip.getBoundingClientRect(), bar = window.innerWidth - document.documentElement.clientWidth;
    out = [textOf(tip.firstElementChild), textOf(tip.querySelector(".key")), Math.round(r.left - t.right - bar), Math.round(Math.abs((t.top + t.bottom) / 2 - (r.top + r.bottom) / 2)),
      tip.getAttribute("role") === "tooltip" && b.getAttribute("aria-describedby") === tip.id ? "described" : "not described"].join("|");
    // off its place: what it was placed by (the window's width, the page's without a scrollbar, its right, the icon's left)
    if (Math.round(r.left - t.right - bar) !== 6) out += `|window ${window.innerWidth}, page ${document.documentElement.clientWidth}, right ${getComputedStyle(tip).right}, icon at ${Math.round(r.left)}`;
  }
  mouse(b, "mouseout");
  const gone = await waitFor(() => (q(".strip-tip") ? null : true), 2000);
  return gone ? out : `${out}|stays`;
}

/** GA-68, against prep_memory's notes, starting on Chief/Use SQLite (`noteId`); `agentId`: the Backend Agent. HT-67: the
 *  sidebar has no Memory section (Docs, right under Agents, is the list's last); its foot reads Usage, Memory, Users,
 *  Settings, Memory marked. HT-91: Memory's row there has the characters the Chief's notes use, like 1,423, as memory_size
 *  answers, and the bar above the tree "1,423 of 10,000 characters", filled that far in the accent colour. HT-90: Memory
 *  is the Chief's, so the top bar has no Folder and the tree one top folder, Chief, with its archive, Chief/Archive, in it. The note reads with its links: Deploy steps and an alias to its #Rollback
 *  heading, Backup plan dashed (no such note), Release checklist embedded, KADE-1 a card chip; the panel has its outgoing
 *  links (Backup plan with Make it), outline, properties and tags. Resting on a link previews the note, which closes when
 *  the mouse leaves the link and stays when it moves into the preview (until it leaves that too); clicking it opens Deploy
 *  steps, selected in the tree, with Use SQLite as a linked mention and Flaky tests as an unlinked one, which Link makes a
 *  link. Search finds by tag: and by words with path:, marked; a tag in the panel filters the tree; Ctrl+K finds a note. In
 *  the tree a rename (the embed that names the note follows), and a drag of Flaky tests into the archive and out of it
 *  again; an archived note has no Rename, the archive and its folders no New note or New folder. The missing link makes
 *  the note from the New note drawer (Title and Folder only, HT-91: no Type or template; its Folder only Chief, its hint
 *  how full Memory is), a note of type note, after which the link finds it; in the new note's editor [[ lists notes,
 *  [[Note# their headings, and Ctrl+click opens a link. KADE-1 opens the card. The foot's Memory opens Recently changed
 *  with every note, and by agents only the Chief's Notes, written in a run on KADE-1; the foot's count and the bar have
 *  followed the new note (as memory_size answers now). Search finds archived notes too (path:"Chief/Archive" only those),
 *  and an archived note reads with its link to Use SQLite. HT-91: it opens read only, though Edit was chosen last: Read,
 *  Edit off, no Save, "Read only · version N", its title and properties not to change, a double-click doesn't edit, and
 *  both New note buttons are off; back in Chief/ they are on again. The old addresses #/memory/agent/<id> and
 *  #/memory/shared, and their note and graph forms, open #/memory's notes (Recently changed), from a note's page. The
 *  Memory page's prefs are put back at the end. */
export async function memoryProbe(noteId: string, agentId: string) {
  // GA-69: MODE=memory:graph-a|graph-b|graph-c|graph-d <agent id> <note id> runs the graph's probe on prep_graph's notes instead.
  if (agentId.startsWith("graph-")) return memoryGraphProbe(agentId);
  const prefs = Object.fromEntries(MEMORY_PREFS.map((k) => [k, localStorage.getItem(k)]));
  const out: Record<string, unknown> = {};
  try {
    // HT-67: no Memory section in the sidebar; its foot reads Usage, Memory, Users, Settings, Memory marked on this note's
    // page. HT-90: no Folder in the top bar, and one top folder in the tree: Chief.
    await waitFor(() => (footRows().length === 4 && memTop().length > 0 ? true : null), 6000);
    out.nav = footRows();
    out.top = memTop();
    out.folder = !!memFolder();
    const navOk = JSON.stringify(footRows()) === JSON.stringify(["Usage:#/usage", "Memory:#/memory:on", "Users:#/users", "Settings:#/settings"])
      && !q('.side .nav-section[aria-label="Memory"]') && !q('.side .nav-section a[href^="#/memory"]')
      && !memFolder() && JSON.stringify(out.top) === JSON.stringify(["Chief"]);
    // HT-91: how full Memory is, in the foot's Memory row (its tooltip with the limit) and in the bar above the tree
    const firstSize = await memorySize();
    const countWords = (sz: MemorySize) => sz.chars.toLocaleString("en-US");
    await waitFor(() => (memCount().count === countWords(firstSize) && memBarOk(memBar(), firstSize) ? true : null), 5000);
    out.size = { answer: firstSize, count: memCount(), bar: memBar(), wants: memBarWants(firstSize) };
    const sizeOk = firstSize.limit === 10000 && firstSize.chars > 0 && firstSize.chars < 10000 && memCount().count === countWords(firstSize)
      && memCount().title === `Memory: ${sizeWords(firstSize)}` && memBarOk(memBar(), firstSize);
    // the list's last sections: Agents, then Docs right under it
    const navLabels = [...document.querySelectorAll(".side .nav-section")].slice(-2).map((e) => textOf(e.querySelector(".nav-label")));
    out.last_sections = navLabels;
    const agentsFirst = JSON.stringify(navLabels) === JSON.stringify(["Agents", "Docs"]);

    // Read, with the panel and its sections open (a shot may have left them otherwise).
    if (!(await waitFor(() => q(".mem-note-bar"), 6000))) return { ok: false, error: "the note did not open", page: textOf(q(".main")).slice(0, 300) };
    const readBtn = q<HTMLButtonElement>(".mem-note-bar .seg button:nth-child(1)");
    if (readBtn?.getAttribute("aria-pressed") !== "true") { readBtn?.click(); await sleep(200); }
    if (!q(".mem-side")) { q<HTMLButtonElement>(".mem-toggle")?.click(); await sleep(200); }
    for (const h of document.querySelectorAll<HTMLButtonElement>('.mem-side .mem-section-head[aria-expanded="false"]')) h.click();
    await sleep(200);
    // GA-295: Notes, the note and About this note, each an island of its own
    const islands = memoryIslands();
    out.islands = islands;

    // The reading view: links, the missing one dashed, the embed and the card chip.
    await waitFor(() => (wikiLinks().length >= 3 && q(".mem-note .note-view a.item-chip") ? true : null), 6000);
    const links = wikiLinks().map((a) => ({ text: textOf(a), missing: a.classList.contains("missing"), title: a.title }));
    out.links = links;
    const linksOk = JSON.stringify(links) === JSON.stringify([
      { text: "Deploy steps", missing: false, title: "Chief/Deploy steps" }, { text: "roll back", missing: false, title: "Chief/Deploy steps" },
      { text: "Backup plan", missing: true, title: "No note called Backup plan yet: click to make it" }]);
    const missingLink = wikiLink("Backup plan");
    const missingDashed = !!missingLink && getComputedStyle(missingLink).textDecorationStyle === "dashed"
      && getComputedStyle(wikiLink("Deploy steps") ?? missingLink).textDecorationStyle !== "dashed";
    const embed = q(".mem-note .note-view .embed");
    out.embed = textOf(embed).slice(0, 120);
    const embedOk = !!embed && textOf(embed.querySelector(".embed-title")) === "Release checklist" && textOf(embed).includes("EMBED-MARK");
    const chip = q<HTMLAnchorElement>(".mem-note .note-view a.item-chip");
    const chipOk = textOf(chip) === "KADE-1" && (chip?.getAttribute("href") ?? "").startsWith("hersir:task/");
    const selectedOk = treeNotes().includes("Chief/Use SQLite") && !!q('.mem-tree .mem-item.note.on[title="Chief/Use SQLite"]');

    // The panel.
    const rows = (title: string, sel: string) => [...(memSection(title)?.querySelectorAll(sel) ?? [])].map((e) => textOf(e));
    out.outgoing = { found: rows("Outgoing links", "button.mem-row .ellipsis:first-of-type"), missing: rows("Outgoing links", ".mem-row.missing") };
    const outgoingOk = JSON.stringify(out.outgoing) === JSON.stringify({ found: ["Deploy steps", "Release checklist"], missing: ["Backup plan"] })
      && !!buttonByText(memSection("Outgoing links") ?? document, "Make it");
    out.outline = rows("Outline", "button.mem-row");
    out.properties = [...(memSection("Properties")?.querySelectorAll(".mem-prop:not(.add)") ?? [])]
      .map((p) => `${textOf(p.querySelector("label"))}=${(p.querySelector("select, input") as HTMLInputElement | null)?.value ?? ""}`);
    out.tags = rows("Tags", ".mem-tag");
    const panelOk = JSON.stringify(out.outline) === JSON.stringify(["Use SQLite"]) && JSON.stringify(out.properties) === JSON.stringify(["type=decision", "tags=storage"])
      && (out.tags as string[]).includes("storage1") && (out.tags as string[]).includes("ops1");

    // Resting on a link shows the note; a link to nothing offers to make it.
    const deploy = wikiLink("Deploy steps")!;
    mouse(deploy, "mouseover");
    const preview = await waitFor(() => { const p = q(".note-preview"); return p && textOf(p).includes("PREVIEW-MARK") ? p : null; }, 3000);
    out.preview = textOf(preview).slice(0, 120);
    // The link the mouse rests on is still the same element once the preview shows (a browser sends mouseout to it).
    out.link_kept = deploy.isConnected;
    // The mouse moves off the link onto the text around it, as WebKit reports it: mouseout on the element it was over,
    // then mouseover on the one it is over now.
    const around = deploy.closest("p") ?? q(".mem-note .note-view p");
    deploy.dispatchEvent(new MouseEvent("mouseout", { bubbles: true, cancelable: true, relatedTarget: around }));
    around?.dispatchEvent(new MouseEvent("mouseover", { bubbles: true, cancelable: true, relatedTarget: deploy }));
    const previewGone = !!(await waitFor(() => (q(".note-preview") ? null : true), 3000));
    if (!previewGone) { mouse(q(".note-preview")!, "mouseover"); mouse(q(".note-preview")!, "mouseout"); await waitFor(() => (q(".note-preview") ? null : true), 3000); }
    // The mouse moves from the link into the preview: it stays open; leaving the preview closes it.
    const deploy2 = wikiLink("Deploy steps")!;
    mouse(deploy2, "mouseover");
    const preview2 = await waitFor(() => q(".note-preview"), 3000);
    let previewStays = false;
    let previewLeft = false;
    if (preview2) {
      deploy2.dispatchEvent(new MouseEvent("mouseout", { bubbles: true, cancelable: true, relatedTarget: preview2 }));
      preview2.dispatchEvent(new MouseEvent("mouseover", { bubbles: true, cancelable: true, relatedTarget: deploy2 }));
      await sleep(700);
      previewStays = q(".note-preview") === preview2 && preview2.isConnected;
      const outside = deploy2.closest("p") ?? document.body;
      preview2.dispatchEvent(new MouseEvent("mouseout", { bubbles: true, cancelable: true, relatedTarget: outside }));
      outside.dispatchEvent(new MouseEvent("mouseover", { bubbles: true, cancelable: true, relatedTarget: preview2 }));
      previewLeft = !!(await waitFor(() => (q(".note-preview") ? null : true), 3000));
    }
    out.preview_stays = previewStays;
    out.preview_left = previewLeft;
    if (!previewLeft && q(".note-preview")) { mouse(q(".note-preview")!, "mouseover"); mouse(q(".note-preview")!, "mouseout"); await waitFor(() => (q(".note-preview") ? null : true), 3000); }
    const backup = wikiLink("Backup plan")!;
    mouse(backup, "mouseover");
    const offer = await waitFor(() => { const p = q(".note-preview"); return p && textOf(p).includes("No note called Backup plan yet") && buttonByText(p, "Make it") ? p : null; }, 3000);
    mouse(backup, "mouseout");
    await waitFor(() => (q(".note-preview") ? null : true), 3000);

    // Opening a note through a link.
    wikiLink("Deploy steps")?.click();
    const opened = !!(await waitFor(() => (location.hash.startsWith("#/memory/") && !location.hash.includes(noteId) && noteTitle() === "Deploy steps" ? true : null), 5000));
    out.opened_hash = location.hash;
    const deployOn = !!(await waitFor(() => q('.mem-tree .mem-item.note.on[title="Chief/Deploy steps"]'), 3000));
    const crumbs = textOf(q(".topbar .crumbs"));
    const linked = () => [...(memSection("Backlinks")?.querySelectorAll(".mem-mention > button.mem-row") ?? [])].map((e) => textOf(e));
    const unlinked = () => [...(memSection("Backlinks")?.querySelectorAll(".mem-mention > .mem-row-line > button.mem-row") ?? [])].map((e) => textOf(e));
    await waitFor(() => (linked().length ? true : null), 3000);
    out.backlinks = { linked: linked(), unlinked: unlinked() };
    const backlinksOk = JSON.stringify(out.backlinks) === JSON.stringify({ linked: ["Use SQLite"], unlinked: ["Flaky tests"] });
    buttonByText(memSection("Backlinks") ?? document, "Link")?.click();
    // in the order of their paths: Chief/Flaky tests, then Chief/Use SQLite
    const linkedNow = !!(await waitFor(() => (JSON.stringify(linked()) === JSON.stringify(["Flaky tests", "Use SQLite"]) && unlinked().length === 0 ? true : null), 5000));
    out.backlinks_after_link = { linked: linked(), unlinked: unlinked() };

    // Search: tag:, then words in a path: folder, marked.
    const search = q<HTMLInputElement>('input[aria-label="Search notes"]');
    const hits = () => [...document.querySelectorAll(".mem-hit")].map((h) => ({ title: textOf(h.querySelector(".mem-hit-title")), marks: textsOf("mark", h) }));
    if (search) typeInto(search, "tag:ops");
    const byTag = !!(await waitFor(() => (JSON.stringify(hits().map((h) => h.title)) === JSON.stringify(["Deploy steps"]) ? true : null), 4000));
    out.search_tag = hits();
    if (search) typeInto(search, "changelog path:Chief");
    const byWord = !!(await waitFor(() => { const h = hits(); return h.length === 1 && h[0]?.title === "Release checklist" && h[0].marks.some((m) => m.toLowerCase() === "changelog") ? true : null; }, 4000));
    out.search_words = hits();
    if (search) typeInto(search, 'changelog path:"Chief/Archive"');
    const narrowed = !!(await waitFor(() => (textOf(q(".mem-results")).includes("No note matches") ? true : null), 4000));
    if (search) typeInto(search, "");
    await waitFor(() => q(".mem-tree"), 3000);

    // A tag in the panel filters the tree, and back.
    [...document.querySelectorAll<HTMLButtonElement>(".mem-side .mem-tag")].find((b) => textOf(b).startsWith("ops"))?.click();
    const filtered = !!(await waitFor(() => (JSON.stringify(treeNotes()) === JSON.stringify(["Chief/Deploy steps"]) && q(".mem-filter") ? true : null), 3000));
    out.filtered_tree = treeNotes();
    q<HTMLButtonElement>(".mem-filter button")?.click();
    const unfiltered = !!(await waitFor(() => (treeNotes().includes("Chief/Use SQLite") && !q(".mem-filter") ? true : null), 3000));

    // Ctrl+K finds notes.
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: !isMac(), metaKey: isMac(), bubbles: true, cancelable: true }));
    const pal = await waitFor(() => q<HTMLInputElement>(".pal input"), 3000);
    if (pal) typeInto(pal, "flaky");
    const palItem = await waitFor(() => [...document.querySelectorAll<HTMLButtonElement>(".pal-item")].find((b) => textOf(b).includes("Flaky tests") && textOf(b.querySelector(".kind")) === "Note") ?? null, 3000);
    out.palette = textOf(palItem);
    palItem?.click();
    const palOpened = !!(await waitFor(() => (noteTitle() === "Flaky tests" && !q(".pal") ? true : null), 4000));

    // The tree: rename Release checklist (the embed that names it follows); drag Flaky tests into the archive, and out of it
    // again (HT-90: a note moves into Chief/Archive and back to Chief).
    const folderRow = (name: string) => q(`.mem-tree [role=treeitem][aria-label="${name}"] > .mem-item.folder`);
    const noteRow = (path: string) => q(`.mem-tree .mem-item.note[title="${path}"]`);
    await waitFor(() => (treeNotes().includes("Chief/Release checklist") ? true : null), 3000);
    q<HTMLButtonElement>('.mem-tree button[aria-label="Rename Release checklist"]')?.click();
    const nameInput = await waitFor(() => q<HTMLInputElement>(".mem-tree input.mem-name"), 3000);
    if (nameInput) { typeInto(nameInput, "Release list"); nameInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true, cancelable: true })); }
    const renamed = !!(await waitFor(() => (treeNotes().includes("Chief/Release list") && !treeNotes().includes("Chief/Release checklist") ? true : null), 5000));
    const flakyRow = noteRow("Chief/Flaky tests"), archiveRow = folderRow("Archive");
    if (flakyRow && archiveRow) await pointerDrag(flakyRow, archiveRow);
    const archived = !!(await waitFor(() => (treeNotes().includes("Chief/Archive/Flaky tests") && !treeNotes().includes("Chief/Flaky tests") ? true : null), 5000));
    out.tree_archived = treeNotes();
    const archivedRow = noteRow("Chief/Archive/Flaky tests"), chiefRow = folderRow("Chief");
    if (archivedRow && chiefRow) await pointerDrag(archivedRow, chiefRow);
    const unarchived = !!(await waitFor(() => (treeNotes().includes("Chief/Flaky tests") && !treeNotes().includes("Chief/Archive/Flaky tests") ? true : null), 5000));
    out.tree_after_moves = treeNotes();
    // which folders are open is kept for the next start
    const openKept = ["Chief", "Chief/Archive"].every((f) => (JSON.parse(localStorage.getItem("gizai.memory.open") ?? "[]") as string[]).includes(f));
    // Read only: an archived note has no Rename, the archive and its folders no New note or New folder; Chief has both, and a
    // note in it Rename.
    if (q('.mem-tree [role=treeitem][aria-label="Lessons"]')?.getAttribute("aria-expanded") !== "true") folderRow("Lessons")?.click();
    await waitFor(() => (treeNotes().includes("Chief/Archive/Lessons/Old lesson") ? true : null), 3000);
    out.read_only = { old_lesson: noteRow("Chief/Archive/Lessons/Old lesson") ? rowActs(noteRow("Chief/Archive/Lessons/Old lesson")) : "not shown",
      archive: rowActs(folderRow("Archive")), lessons: rowActs(folderRow("Lessons")), chief: rowActs(folderRow("Chief")), use_sqlite: rowActs(noteRow("Chief/Use SQLite")) };
    const readOnlyOk = JSON.stringify(out.read_only) === JSON.stringify({ old_lesson: [], archive: [], lessons: [], chief: ["New note in Chief", "New folder in Chief"],
      use_sqlite: ["Rename Use SQLite"] });

    // The missing link makes the note (New note, its title and folder filled in; Folder lists only Chief, and its hint says
    // how full Memory is), and then finds it.
    location.hash = `#/memory/${encodeURIComponent(noteId)}`;
    await waitFor(() => (noteTitle() === "Use SQLite" && wikiLink("Backup plan") ? true : null), 5000);
    const embedFollowed = !!(await waitFor(() => { const e = q(".mem-note .note-view .embed"); return e && textOf(e.querySelector(".embed-title")) === "Release list" && textOf(e).includes("EMBED-MARK") ? true : null; }, 4000));
    out.embed_after_rename = textOf(q(".mem-note .note-view .embed")).slice(0, 80);
    wikiLink("Backup plan")?.click();
    const drawer = await waitFor(() => q<HTMLInputElement>("#mem-title"), 3000);
    const folderBox = q<HTMLSelectElement>("#mem-folder");
    const sizeBefore = await memorySize();
    const hintOf = () => textOf(folderBox?.parentElement?.querySelector(".hint"));
    await waitFor(() => (hintOf().includes("now)") ? true : null), 3000);
    // HT-91: Title and Folder only: no Type and no template to pick, the note is of type note
    out.new_note = { title: drawer?.value ?? null, folder: folderBox?.value ?? null, type: !!q("#mem-type"), template: !!q(".mem-template"),
      fields: [...document.querySelectorAll(".drawer .fields label")].map((l) => textOf(l)), folders: [...(folderBox?.options ?? [])].map((o) => o.value), hint: hintOf() };
    const drawerOk = JSON.stringify(out.new_note) === JSON.stringify({ title: "Backup plan", folder: "Chief", type: false, template: false, fields: ["Title", "Folder"],
      folders: ["Chief"], hint: `Notes go in Chief/, at most 10,000 characters in all (${sizeWords(sizeBefore)} now); Chief/Archive/ is read only.` });
    const make = [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) => textOf(b) === "Make the note");
    make?.click();
    const made = await waitFor(() => { const c = q(".mem-note .doc-editor .cm-content"); return noteTitle() === "Backup plan" && c ? c : null; }, 5000);
    const madeText = made ? docOf(made) : "";
    out.made = madeText.slice(0, 80);
    const madeOk = !!made && madeText.startsWith("---\ntype: note\n") && madeText.includes("# Backup plan") && treeNotes().includes("Chief/Backup plan");

    // The new note's editor: [[ lists notes (Enter links one), [[Note# its headings; the links are styled; Ctrl+click opens one.
    const view = made ? EditorView.findFromDOM(made as HTMLElement) : null;
    const wikiRowsShown = () => [...document.querySelectorAll(".wiki-picker .opt")].map((e) => textOf(e));
    let editorOk = false;
    if (view && made) {
      view.dispatch({ selection: { anchor: view.state.doc.length } });
      view.focus();
      await sleep(100);
      write("See [[deploy");
      const noteRows = await waitFor(() => (wikiRowsShown().length ? wikiRowsShown() : null), 3000);
      out.wiki_note_rows = noteRows;
      out.wiki_label = textOf(q(".wiki-picker .pop-label"));
      press(made as HTMLElement, "Enter", 13);
      await sleep(200);
      write(" and [[Deploy steps#ro");
      const headRows = await waitFor(() => (q('.wiki-picker[aria-label="Link a heading"]') && wikiRowsShown().length ? wikiRowsShown() : null), 3000);
      out.wiki_heading_rows = headRows;
      press(made as HTMLElement, "Enter", 13);
      await sleep(300);
      const text = view.state.doc.toString();
      out.wiki_text = text.slice(text.indexOf("See "));
      const styled = [...made.querySelectorAll(".cm-wikilink")].map((e) => ({ text: textOf(e), missing: e.classList.contains("missing") }));
      out.wiki_styled = styled;
      editorOk = JSON.stringify(noteRows) === JSON.stringify(["Deploy stepsChief"]) && out.wiki_label === "Link a note"
        && JSON.stringify(headRows) === JSON.stringify(["RollbackH2"]) && text.endsWith("See [[Deploy steps]] and [[Deploy steps#Rollback]]")
        && styled.length >= 2 && styled.every((s) => !s.missing);
      // Ctrl+click on the first link opens Deploy steps (what was typed is saved on the way)
      const link = made.querySelector(".cm-wikilink") as HTMLElement | null;
      const r = link?.getBoundingClientRect();
      if (link && r) link.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, clientX: r.left + 4, clientY: r.top + r.height / 2, ctrlKey: !isMac(), metaKey: isMac() }));
    }
    const ctrlClicked = !!(await waitFor(() => (noteTitle() === "Deploy steps" ? true : null), 4000));
    q<HTMLButtonElement>(".mem-note-bar .seg button:nth-child(1)")?.click();
    location.hash = `#/memory/${encodeURIComponent(noteId)}`;
    const nowFound = !!(await waitFor(() => { const l = wikiLink("Backup plan"); return noteTitle() === "Use SQLite" && l && !l.classList.contains("missing") ? true : null; }, 5000));

    // KADE-1 opens the card.
    q<HTMLAnchorElement>(".mem-note .note-view a.item-chip")?.click();
    const card = !!(await waitFor(() => (location.hash.startsWith("#/task/") ? true : null), 4000));
    out.card_hash = location.hash;

    // HT-67: from the card, the foot's Memory opens every note: Recently changed lists each note once; by agents only the
    // Chief's Notes, written in a run on KADE-1. HT-91: the bar says how full Memory is, not Recently changed; the foot's
    // count and the bar have followed Backup plan, as memory_size answers now.
    q<HTMLAnchorElement>('.side .side-foot-rows a.nav-item[href="#/memory"]')?.click();
    const every = await memoryNotes(true);
    const size = await memorySize();
    const recentLine = "Who wrote each note last, and when: review what the Chief adds here.";
    const sizeShown = () => textOf(q(".mem-recent > p.faint"));
    const recentShown = !!(await waitFor(() => (location.hash === "#/memory" && !q(".mem-note-bar") && textsOf(".mem-change").length === Math.min(every.length, 30)
      && sizeShown() === recentLine && memCount().count === countWords(size) && memBarOk(memBar(), size) ? true : null), 5000));
    const everyone = textsOf(".mem-change").length;
    buttonByText(q(".mem-recent") ?? document, "Agents")?.click();
    await sleep(200);
    const byAgents = textsOf(".mem-change");
    buttonByText(q(".mem-recent") ?? document, "Everyone")?.click();
    // what memory_size counts: the notes in Chief/ outside its archive
    const live = every.filter((n) => n.path.startsWith("Chief/") && !n.path.startsWith("Chief/Archive/"));
    out.recent = { hash: location.hash, crumbs: textOf(q(".topbar .crumbs")), top: memTop(), folder: !!memFolder(), line: sizeShown(), size_answer: size,
      count: memCount(), bar: memBar(), live_chars: live.reduce((s, n) => s + [...n.bodyMd].length, 0), notes: every.map((n) => n.path).sort(), everyone, agents: byAgents };
    const recentOk = recentShown && everyone === every.length && footRows()[1] === "Memory:#/memory:on" && textOf(q(".topbar .crumbs")) === "Memory/Chief"
      && !memFolder() && JSON.stringify(memTop()) === JSON.stringify(["Chief"]) && size.limit === 10000 && size.chars > firstSize.chars && size.chars < 10000
      && byAgents.length === 1 && byAgents[0]!.startsWith("NotesChiefChief in a run on KADE-1");

    // Search finds archived notes too: both Notes say "learned", the Chief's and the Backend Agent's from before HT-90, now in
    // the archive; path:"Chief/Archive" keeps to the archive.
    const searchFor = async (text: string, done: () => boolean) => {
      const box = q<HTMLInputElement>('input[aria-label="Search notes"]');
      if (box) typeInto(box, text);
      await waitFor(() => (done() ? true : null), 4000);
      await sleep(400);
      return { hits: hitPaths(), count: resultsCount() };
    };
    const sorted = (a: string[]) => [...a].sort();
    const learned = await searchFor("learned", () => hitPaths().length >= 2);
    const inArchive = await searchFor('path:"Chief/Archive" learned', () => hitPaths().length === 1);
    out.search = { learned, archive: inArchive };
    const searchOk = JSON.stringify(sorted(learned.hits)) === JSON.stringify(["Chief/Archive/Agents/Backend Agent/Notes", "Chief/Notes"]) && learned.count === "2 notes"
      && JSON.stringify(inArchive.hits) === JSON.stringify(["Chief/Archive/Agents/Backend Agent/Notes"]) && inArchive.count === "1 note";
    // An archived note opens from search and reads with its link to Use SQLite, which found its note in Chief/ when it moved.
    // HT-91: Edit was the view chosen last, and the archived note opens in Read all the same.
    await searchFor('path:"Chief/Archive/Lessons"', () => hitPaths().length === 1);
    localStorage.setItem("gizai.memory.mode", "edit");
    q<HTMLButtonElement>(".mem-hit")?.click();
    const oldOpened = !!(await waitFor(() => (noteTitle() === "Old lesson" && wikiLink("Use SQLite") ? true : null), 5000));
    const oldLink = wikiLink("Use SQLite");
    const cleared = q<HTMLInputElement>('input[aria-label="Search notes"]');
    if (cleared) typeInto(cleared, "");
    const oldOn = !!(await waitFor(() => q('.mem-tree .mem-item.note.on[title="Chief/Archive/Lessons/Old lesson"]'), 3000));
    out.archived_note = { opened: oldOpened, on: oldOn, link: oldLink ? { title: oldLink.title, missing: oldLink.classList.contains("missing") } : null,
      crumbs: textOf(q(".topbar .crumbs")) };
    const archivedOk = oldOpened && oldOn && oldLink?.title === "Chief/Use SQLite" && !oldLink.classList.contains("missing");

    // HT-91: the archived note is read only: Read pressed, Edit off and why, no Save, "Read only · version N" in the note
    // bar, the title read only, the properties as text (nothing to change or add); a double-click leaves it in Read; both
    // New note buttons (the top bar's and Notes' header's) are off and say why. Back on Use SQLite, in Chief/, Edit (still
    // the choice) and both New note buttons are on.
    const viewBtn = (name: string) => [...document.querySelectorAll<HTMLButtonElement>(".mem-note-bar .seg button")].find((b) => textOf(b) === name) ?? null;
    const offWhy = (b: HTMLButtonElement | null | undefined) => (b ? `${b.disabled ? "off" : "on"}|${b.title}` : "none");
    const newNoteBtns = () => ({ top: offWhy(buttonByText(q(".topbar .actions") ?? document, "New note")), files: offWhy(q<HTMLButtonElement>('.mem-files-head button[aria-label="New note"]')) });
    const readOnly = () => ({
      read: viewBtn("Read")?.getAttribute("aria-pressed") ?? null, edit: offWhy(viewBtn("Edit")), save: !!buttonByText(q(".mem-note-bar") ?? document, "Save"),
      editor: !!q(".mem-note .doc-editor"), status: textOf(q(".mem-note-bar [role=status]")).split(" · ").slice(0, 2).join(" · "),
      title: q<HTMLInputElement>('input[aria-label="Note title"]')?.readOnly ?? null,
      props: [...(memSection("Properties")?.querySelectorAll(".mem-prop.read") ?? [])].map((p) => `${textOf(p.querySelector(".mem-prop-key"))}=${textOf(p.querySelector(".ellipsis"))}`),
      prop_fields: memSection("Properties")?.querySelectorAll("input, select, .mem-prop.add").length ?? -1, new_note: newNoteBtns(),
    });
    const ARCHIVE_WHY = "Chief/Archive/ is read only";
    const roWant = { read: "true", edit: `off|${ARCHIVE_WHY}: move the note out of it to edit it`, save: false, editor: false, title: true, props: ["type=lesson"],
      prop_fields: 0, new_note: { top: `off|${ARCHIVE_WHY}`, files: `off|${ARCHIVE_WHY}` } };
    const roWanted = (r: ReturnType<typeof readOnly>) => {
      const { status, ...rest } = r;
      return JSON.stringify(rest) === JSON.stringify(roWant) && /^Read only · version \d+$/.test(status);
    };
    await waitFor(() => (roWanted(readOnly()) ? true : null), 3000);
    const roFirst = readOnly();
    q(".mem-note .note-view p")?.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, detail: 2 }));
    await sleep(300);
    const roAfterDbl = readOnly();
    location.hash = `#/memory/${encodeURIComponent(noteId)}`;
    await waitFor(() => (noteTitle() === "Use SQLite" && viewBtn("Edit") && !viewBtn("Edit")!.disabled ? true : null), 5000);
    const backInChief = { edit: offWhy(viewBtn("Edit")), pressed: viewBtn("Edit")?.getAttribute("aria-pressed") ?? null, save: !!buttonByText(q(".mem-note-bar") ?? document, "Save"),
      new_note: newNoteBtns() };
    viewBtn("Read")?.click();
    await waitFor(() => (viewBtn("Read")?.getAttribute("aria-pressed") === "true" ? true : null), 3000);
    out.read_only_note = { first: roFirst, after_double_click: roAfterDbl, back_in_chief: backInChief };
    const archivedReadOnlyOk = roWanted(roFirst) && roWanted(roAfterDbl) && JSON.stringify(backInChief) === JSON.stringify({ edit: "on|Edit the note's Markdown", pressed: "true", save: true,
      new_note: { top: "on|", files: "on|New note" } });

    // HT-91: the old addresses open #/memory, the notes with Recently changed, each from Use SQLite's page: an agent's
    // (#/memory/agent/<id>) and the shared notes' (#/memory/shared), and their note and graph forms after them.
    const oldRoute = async (hash: string) => {
      location.hash = `#/memory/${encodeURIComponent(noteId)}`;
      await waitFor(() => (noteTitle() === "Use SQLite" ? true : null), 5000);
      location.hash = hash;
      await waitFor(() => (location.hash === hash && !q(".mem-note-bar") && textsOf(".mem-change").length === everyone ? true : null), 5000);
      await frames(3);
      return { hash: location.hash, crumbs: textOf(q(".topbar .crumbs")), top: memTop(), folder: !!memFolder(), changes: textsOf(".mem-change").length,
        note: !!q(".mem-note-bar"), graph: !!globalCanvas(), view: textOf(q('.mem-views button[aria-pressed="true"]')) };
    };
    const agent = encodeURIComponent(agentId), id = encodeURIComponent(noteId);
    const oldRoutes = [`#/memory/agent/${agent}`, "#/memory/shared", `#/memory/shared/${id}`, `#/memory/agent/${agent}/${id}`, `#/memory/agent/${agent}/graph`, "#/memory/shared/graph"];
    const routes: Awaited<ReturnType<typeof oldRoute>>[] = [];
    for (const hash of oldRoutes) routes.push(await oldRoute(hash));
    out.old_routes = routes;
    const routeOk = (r: Awaited<ReturnType<typeof oldRoute>>) => r.crumbs === "Memory/Chief" && JSON.stringify(r.top) === JSON.stringify(["Chief"]) && !r.folder
      && r.changes === everyone && !r.note && !r.graph && r.view === "Notes";
    const oldRoutesOk = routes.length === oldRoutes.length && routes.every(routeOk);

    const ok = navOk && sizeOk && agentsFirst && linksOk && missingDashed && embedOk && chipOk && selectedOk && outgoingOk && panelOk && !!preview && previewGone
      && !!offer && opened && deployOn && backlinksOk && linkedNow && byTag && byWord && narrowed && filtered && unfiltered && palOpened && openKept && renamed
      && archived && unarchived && readOnlyOk && embedFollowed && drawerOk && madeOk && editorOk && ctrlClicked && nowFound && card && recentOk && searchOk
      && archivedOk && archivedReadOnlyOk && oldRoutesOk && previewStays && previewLeft && islands.ok;
    return { ok, islands_ok: islands.ok, nav_ok: navOk, size_ok: sizeOk, agents_first: agentsFirst, links_ok: linksOk, missing_dashed: missingDashed, embed_ok: embedOk, chip_ok: chipOk,
      selected_ok: selectedOk, outgoing_ok: outgoingOk, panel_ok: panelOk, previewed: !!preview, preview_gone: previewGone, offer: !!offer, opened,
      deploy_on: deployOn, crumbs, backlinks_ok: backlinksOk, linked_now: linkedNow, by_tag: byTag, by_word: byWord, narrowed, filtered, unfiltered,
      pal_opened: palOpened, open_kept: openKept, renamed, archived, unarchived, read_only_ok: readOnlyOk, embed_followed: embedFollowed, drawer_ok: drawerOk,
      made_ok: madeOk, editor_ok: editorOk, ctrl_clicked: ctrlClicked, now_found: nowFound, card, recent_ok: recentOk, search_ok: searchOk,
      archived_ok: archivedOk, archived_read_only_ok: archivedReadOnlyOk, old_routes_ok: oldRoutesOk, ...out };
  } finally {
    for (const [k, v] of Object.entries(prefs)) { if (v === null) localStorage.removeItem(k); else localStorage.setItem(k, v); }
  }
}

/** GA-295 QA (design/islands-settings: 1. Memory), flat since HT-38: with a note open, three panes right of the sidebar on
 *  one surface, with no gap between them and as high as each other: Notes (260), the note (the rest) and About this note
 *  (300), each on bg with square corners, the note and About this note with one 1px line on their left, Notes with none;
 *  the page itself on bg too. Notes' header is the scope's name
 *  (t-body-strong, text) with New note and New folder, above the bar with how full Memory is (HT-91) and the search box; the note bar is the note island's header (40,
 *  no line), at its top; About this note has no header: Outline, Properties, Tags, History, Backlinks and Outgoing links,
 *  in that order; the open note's row is selected with its icon in text; the panel toggle shows pressed in the top bar. */
function memoryIslands() {
  const errors: string[] = [];
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const split = q<HTMLElement>(".split.memory.islands");
  const files = q<HTMLElement>(".split.memory.islands > .mem-files"), note = q<HTMLElement>(".split.memory.islands > .mem-note");
  const side = q<HTMLElement>(".split.memory.islands > .mem-side"), sidebar = q<HTMLElement>(".side");
  if (!split || !files || !note || !side || !sidebar) return { ok: false, errors: [`the panes are missing (${[split, files, note, side, sidebar].map((x) => !!x).join(", ")})`] };
  // bg and line as this theme computes them
  const probe = document.createElement("div");
  probe.style.cssText = "position:fixed;left:-60px;top:0;width:10px;height:10px;background:var(--bg);border-left:1px solid var(--line)";
  document.body.appendChild(probe);
  const island = getComputedStyle(probe).backgroundColor, line = getComputedStyle(probe).borderLeftColor;
  probe.remove();
  const look = (el: Element) => { const s = getComputedStyle(el); return { bg: s.backgroundColor, radius: s.borderTopLeftRadius, border: [s.borderLeftWidth, s.borderRightWidth].join(" "), left: s.borderLeftColor }; };
  const f = files.getBoundingClientRect(), n = note.getBoundingClientRect(), a = side.getBoundingClientRect();
  const out = { island, line, notes: { ...look(files), w: Math.round(f.width) }, note: look(note), about: { ...look(side), w: Math.round(a.width) },
    gaps: [Math.round(n.left - f.right), Math.round(a.left - n.right)], page_bg: getComputedStyle(split.parentElement ?? split).backgroundColor };
  check(out.notes.bg === island && out.notes.radius === "0px" && out.notes.border === "0px 0px", `Notes: bg, square, no line (${JSON.stringify(out.notes)}, bg ${island})`);
  for (const [name, l] of [["the note", out.note], ["About this note", out.about]] as const)
    check(l.bg === island && l.radius === "0px" && l.border === "1px 0px" && l.left === line, `${name}: bg, square, one 1px line on its left (${JSON.stringify(l)}, bg ${island}, line ${line})`);
  // as today: 260 and 300, or 230 and 270 in a window up to 1300 wide (the cage's is 1280)
  const [nw, aw] = window.innerWidth > 1300 ? [260, 300] : [230, 270];
  check(out.notes.w === nw && out.about.w === aw, `Notes ${nw} and About this note ${aw} wide in a ${window.innerWidth}px window (${out.notes.w}, ${out.about.w})`);
  check(out.gaps.every((g) => g === 0) && [f, n, a].every((r) => Math.round(r.top) === Math.round(f.top) && Math.round(r.bottom) === Math.round(f.bottom)), `side by side, with no gap, as high as each other (${out.gaps})`);
  check(out.page_bg === island, `the page is solid bg under them (${out.page_bg})`);
  // Notes' header: the scope's name with New note and New folder, above the search box; HT-91: how full Memory is, the
  // bar, between them
  const head = files.firstElementChild as HTMLElement | null;
  const title = head?.querySelector<HTMLElement>(".island-title");
  const acts = [...(head?.querySelectorAll(".acts button") ?? [])].map((b) => b.getAttribute("aria-label"));
  check(head?.classList.contains("island-head") && Math.round(head.getBoundingClientRect().height) === 40 && textOf(title) === "Chief"
    && getComputedStyle(title!).color === getComputedStyle(document.body).color && getComputedStyle(title!).textTransform === "none"
    && JSON.stringify(acts) === JSON.stringify(["New note", "New folder"]) && head.nextElementSibling?.classList.contains("mem-size")
    && head.nextElementSibling.nextElementSibling?.classList.contains("mem-search"),
    `Notes' header: Chief with New note and New folder, then the bar, above the search (${head?.className}, ${textOf(title)}, ${acts}, ${head?.nextElementSibling?.className})`);
  // the note bar: the note island's header, at its top, 40 high, no line under it
  const bar = note.firstElementChild as HTMLElement | null;
  check(bar?.classList.contains("mem-note-bar") && Math.round(bar.getBoundingClientRect().height) === 40 && Math.round(bar.getBoundingClientRect().top) === Math.round(n.top)
    && getComputedStyle(bar).borderBottomWidth === "0px", `the note bar is the note island's header (${bar?.className}, ${bar?.getBoundingClientRect().height})`);
  // the note scrolls under it: its body scrolls, the bar stays
  const body = note.querySelector<HTMLElement>(".mem-note-body");
  check(body && getComputedStyle(body).overflowY === "auto" && getComputedStyle(note).overflowY === "hidden", "the note scrolls under its bar");
  // About this note: no header, its sections in the frame's order
  const sections = [...side.querySelectorAll(".mem-section-head")].map((h) => textOf(h).replace(/\d+$/, "").trim());
  check(JSON.stringify(sections) === JSON.stringify(["Outline", "Properties", "Tags", "History", "Backlinks", "Outgoing links"])
    && side.firstElementChild?.classList.contains("mem-section"), `About this note: no header, the sections in order (${sections.join(", ")})`);
  const row = q(".mem-tree .mem-item.note.on");
  check(row && getComputedStyle(row.querySelector(".icon")!).color === getComputedStyle(row).color, "the open note's row: its icon in text");
  const toggle = q<HTMLElement>(".topbar .mem-toggle.on");
  check(toggle && getComputedStyle(toggle).backgroundColor !== "rgba(0, 0, 0, 0)", `the panel toggle shows pressed in the top bar (${toggle ? getComputedStyle(toggle).backgroundColor : "missing"})`);
  return { ok: errors.length === 0, errors, ...out, sections };
}

// ---- GA-69: the memory graph --------------------------------------------------------------------------------------------

let graphStage = "";
type GDot = { id: string; kind: string; label: string; x: number; y: number; r: number };
const GRAPH_PREFS = ["gizai.memory.graph", "gizai.memory.local", "gizai.memory.panel", "gizai.memory.mode"];
const globalCanvas = () => q<HTMLCanvasElement>(".graph-wrap:not(.local) > canvas.graph-canvas");
const localCanvas = () => q<HTMLCanvasElement>(".mem-local canvas.graph-canvas");
const gdots = (c: HTMLCanvasElement | null): GDot[] => graphProbe(c)?.dots ?? [];
const dotNamed = (c: HTMLCanvasElement | null, label: string) => gdots(c).find((d) => d.label === label) ?? null;
const noteIndex = (label: string) => (/^Note (\d+)$/.exec(label) ? Number(/^Note (\d+)$/.exec(label)![1]) : -1);
const hexRgb = (hex: string): [number, number, number] => { const n = parseInt(hex.trim().replace("#", ""), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; };
const cssVar = (k: string) => getComputedStyle(document.documentElement).getPropertyValue(k).trim();
const nearRgb = (a: readonly number[], b: readonly number[], tol = 40) => Math.abs(a[0]! - b[0]!) + Math.abs(a[1]! - b[1]!) + Math.abs(a[2]! - b[2]!) <= tol;
const frames = async (n: number) => { for (let i = 0; i < n; i++) await nextFrame(); };

/** A canvas pixel at a point on screen: [r, g, b, a] (the canvas is see-through where nothing is drawn). */
function pixel(c: HTMLCanvasElement, x: number, y: number): number[] {
  const r = c.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  return [...c.getContext("2d")!.getImageData(Math.round((x - r.left) * dpr), Math.round((y - r.top) * dpr), 1, 1).data];
}
function hsv(r: number, g: number, b: number) {
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
  const h = d === 0 ? 0 : max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { hue: (h * 60 + 360) % 360, sat: max ? d / max : 0, val: max / 255 };
}
/** How many drawn pixels of the canvas are the teal (--live) or gold (--needs) of this theme: near the token's colour
 *  (within 120 of its RGB and 18° of its hue). Pixels only of that hue (where two dots' edges blend) are listed apart. */
const huePixels: { at: number[]; rgba: number[] }[] = [];
function reservedPixels(c: HTMLCanvasElement): number {
  const tokens = ["--live", "--needs"].map((k) => hexRgb(cssVar(k)));
  const hues = tokens.map((rgb) => hsv(...rgb).hue);
  const d = c.getContext("2d")!.getImageData(0, 0, c.width, c.height).data;
  let n = 0;
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3]! < 60) continue;
    const p = hsv(d[i]!, d[i + 1]!, d[i + 2]!);
    if (p.sat < 0.35 || p.val < 0.25) continue;
    const k = hues.findIndex((h) => Math.min(Math.abs(p.hue - h), 360 - Math.abs(p.hue - h)) < 18);
    if (k < 0) continue;
    if (nearRgb([d[i]!, d[i + 1]!, d[i + 2]!], tokens[k]!, 120)) n++;
    else if (huePixels.length < 40) huePixels.push({ at: [(i / 4) % c.width, Math.floor(i / 4 / c.width)], rgba: [d[i]!, d[i + 1]!, d[i + 2]!, d[i + 3]!] });
  }
  return n;
}
/** Every colour the canvas is given to draw with (fillStyle and strokeStyle) while `f` runs. */
async function coloursDrawn(f: () => Promise<void>): Promise<string[]> {
  const proto = CanvasRenderingContext2D.prototype;
  const fd = Object.getOwnPropertyDescriptor(proto, "fillStyle")!, sd = Object.getOwnPropertyDescriptor(proto, "strokeStyle")!;
  const seen = new Set<string>();
  Object.defineProperty(proto, "fillStyle", { configurable: true, get: fd.get, set(this: CanvasRenderingContext2D, v: string) { seen.add(String(v)); fd.set!.call(this, v); } });
  Object.defineProperty(proto, "strokeStyle", { configurable: true, get: sd.get, set(this: CanvasRenderingContext2D, v: string) { seen.add(String(v)); sd.set!.call(this, v); } });
  try { await f(); } finally { Object.defineProperty(proto, "fillStyle", fd); Object.defineProperty(proto, "strokeStyle", sd); }
  return [...seen];
}
/** The colours that are teal or gold: within 18° of --live's or --needs's hue and colourful (any theme's tokens). */
const reservedColours = (colours: string[], tokens: string[]) => {
  const hues = tokens.map((t) => hsv(...hexRgb(t)).hue);
  return colours.filter((c) => /^#[0-9a-f]{6}$/i.test(c)).filter((c) => { const p = hsv(...hexRgb(c)); return p.sat >= 0.35 && hues.some((h) => Math.min(Math.abs(p.hue - h), 360 - Math.abs(p.hue - h)) < 18); });
};
async function fps(ms: number) {
  let n = 0;
  const t0 = performance.now();
  while (performance.now() - t0 < ms) { await nextFrame(); n++; }
  return Math.round((n * 1000) / (performance.now() - t0));
}
const settledIn = async (c: () => HTMLCanvasElement | null, ms: number) => {
  const t0 = performance.now();
  const ok = await waitFor(() => (graphProbe(c())?.settled ? true : null), ms);
  return ok ? Math.round(performance.now() - t0) : -1;
};
const wheel = (c: HTMLCanvasElement, x: number, y: number, deltaY: number) =>
  c.dispatchEvent(new WheelEvent("wheel", { deltaY, deltaMode: 0, clientX: x, clientY: y, bubbles: true, cancelable: true }));
/** A spot on the canvas at least 25 px from every dot, for panning and moving away. */
function emptySpot(c: HTMLCanvasElement): { x: number; y: number } | null {
  const r = c.getBoundingClientRect();
  const ds = gdots(c);
  for (let y = r.bottom - 30; y > r.top + 60; y -= 20) for (let x = r.right - 30; x > r.left + 30; x -= 20) {
    if (ds.every((d) => Math.hypot(d.x - x, d.y - y) > 25)) return { x, y };
  }
  return null;
}
/** Each label drawn per frame: fillText and clearRect (once a frame) counted while `f` runs. */
async function labelsPerFrame(f: () => Promise<void>) {
  const proto = CanvasRenderingContext2D.prototype;
  const fill = proto.fillText, clear = proto.clearRect;
  let texts = 0, draws = 0;
  proto.fillText = function (this: CanvasRenderingContext2D, ...a: Parameters<typeof fill>) { texts++; return fill.apply(this, a); };
  proto.clearRect = function (this: CanvasRenderingContext2D, ...a: Parameters<typeof clear>) { draws++; return clear.apply(this, a); };
  try { await f(); } finally { proto.fillText = fill; proto.clearRect = clear; }
  return draws ? Math.round(texts / draws) : -1;
}
const checkbox = (root: ParentNode, label: string) =>
  [...root.querySelectorAll("label.graph-check")].find((l) => textOf(l) === label)?.querySelector("input") as HTMLInputElement | null;
const slider = (root: ParentNode, label: string) => {
  const l = [...root.querySelectorAll(".graph-slider label")].find((x) => textOf(x) === label) as HTMLLabelElement | undefined;
  return l ? (document.getElementById(l.htmlFor) as HTMLInputElement | null) : null;
};
const accessibleName = (el: Element) => el.getAttribute("aria-label") || textOf(el) || ((el as HTMLInputElement).labels?.length ? textOf((el as HTMLInputElement).labels![0]) : "");

/** GA-69, against prep_graph's 500 notes (`args`: "graph-a|graph-b|graph-c <Backend Agent's id> <Note 0's id>"). Each part
 *  is one start (smoke-cage gives a start 40 s). a: #/memory/graph loads every note and lays out quickly and smoothly; a
 *  dot's size follows its links (Note 0, the hub, is the biggest), a link to a missing note ends at a dim dot; pointing at
 *  the hub lights it and its lines in the accent and dims the rest; a click opens it; Graph shows it in the accent and
 *  Notes goes back to it, as does the browser's Back; dragging a dot moves it, the layout follows and nothing opens; the
 *  wheel zooms around the pointer and labels show only once zoomed in; dragging the background pans; the zoom buttons
 *  and the + - 0 keys; the arrow keys pick a dot and list its connections; no teal or gold pixel, in dark and light. b:
 *  the settings panel's Filters, Groups (a colour per top folder: since HT-90 one, Chief), Display and Forces each do what
 *  they say and are kept when the page opens again; Animate grows the graph in the order the notes were made; Restore puts
 *  the defaults back. c: the local graph beside Note 0 lists its connections, follows depth, incoming and outgoing, and
 *  follows the note that is opened; an agent's old graph (#/memory/agent/<id>/graph) opens #/memory's notes, no graph
 *  (HT-91); #/memory/graph shows every note (HT-90), and the Filters keep the agent's old folder in Chief/Archive/ with
 *  what its notes name; reduced motion gives a layout that doesn't move. d: a click on a dim
 *  dot offers New note with its name, next to the note that links it (in Chief when that note is archived); on a card, an
 *  agent or a tag dot opens the card, the agent, or the tree filtered by the tag. The graph's prefs are put back at the
 *  end. */
async function memoryGraphProbe(args: string) {
  const [part = "", agentId = "", hubId = ""] = args.split(" ");
  const prefs = Object.fromEntries(GRAPH_PREFS.map((k) => [k, localStorage.getItem(k)]));
  try {
    if (part === "graph-a") return await graphPartA(hubId);
    if (part === "graph-b") return await graphPartB();
    if (part === "graph-d") return await graphPartD(agentId);
    return await graphPartC(agentId, hubId);
  } catch (e) {
    return { ok: false, part, stage: graphStage, error: String(e) };
  } finally {
    for (const [k, v] of Object.entries(prefs)) { if (v === null) localStorage.removeItem(k); else localStorage.setItem(k, v); }
  }
}

async function graphPartA(hubId: string) {
  const out: Record<string, unknown> = {};
  const t0 = performance.now();
  if (location.hash !== "#/memory/graph") location.hash = "#/memory/graph";
  const loaded = await waitFor(() => (gdots(globalCanvas()).filter((d) => d.kind === "note").length >= 500 ? true : null), 10000);
  if (!loaded) return { ok: false, error: "the graph did not load 500 notes", dots: gdots(globalCanvas()).length, page: textOf(q(".main")).slice(0, 300) };
  out.load_ms = Math.round(performance.now() - t0);
  out.since_start_ms = Math.round(performance.now());
  out.fps_layout = await fps(1000);
  out.settle_ms = await settledIn(globalCanvas, 10000);
  const c = globalCanvas()!;
  out.frame_ms = Math.round((graphProbe(c)?.frameMs ?? -1) * 10) / 10;
  const all = gdots(c);
  const notes = all.filter((d) => d.kind === "note");
  out.count = textOf(q(".graph-count"));
  out.kinds = [...new Set(all.map((d) => d.kind))].sort();
  // Responsive: loaded within 4 s, a frame's work under 16 ms, at least 30 frames a second while it lays out, settled within 6 s.
  const fast = (out.load_ms as number) < 4000 && (out.frame_ms as number) < 16 && (out.fps_layout as number) >= 30 && (out.settle_ms as number) >= 0 && (out.settle_ms as number) < 6000;
  const countOk = (out.count as string).startsWith(`${notes.length} notes · `) && notes.length >= 500;
  // Kinds: notes, dim dots for the missing notes, the card, the agent (tags are off by default).
  const kindsOk = JSON.stringify(out.kinds) === JSON.stringify(["agent", "card", "missing", "note"]);

  // A dot's size follows its links: Note 0 is the hub and the biggest note; a note linked twice is smaller.
  const hub = notes.find((d) => d.label === "Note 0")!;
  const bySize = [...notes].sort((a, b) => b.r - a.r);
  const small = notes.find((d) => d.label === "Note 479")!;
  out.sizes = { hub: Math.round(hub.r * 10) / 10, biggest: bySize[0]?.label, small: Math.round(small.r * 10) / 10 };
  const sizeOk = bySize[0]?.label === "Note 0" && hub.r > small.r * 1.5;

  // Dim dots: a missing note's dot is drawn see-through, a note's solid.
  const missing = all.filter((d) => d.kind === "missing");
  const alpha = (d: GDot) => pixel(c, d.x, d.y)[3]!;
  out.alpha = { missing: missing.map(alpha), notes: notes.slice(0, 8).map(alpha) };
  // 12 links to Missing <n> from the 480, 20 to Not here <n> from the agent's notes, and the Team Lead's own.
  const dimOk = missing.length >= 32 && missing.every((d) => alpha(d) < 200) && notes.slice(0, 40).filter((d) => alpha(d) >= 250).length >= 35;

  // Pointing at the hub: it turns the accent, its lines too, and the rest dims.
  const accent = hexRgb(cssVar("--accent"));
  const others = notes.filter((d) => d.label !== "Note 0");
  const solidBefore = others.filter((d) => alpha(d) >= 250).length;
  c.dispatchEvent(pe("pointermove", hub.x, hub.y));
  await frames(3);
  // The dot's middle and four points around it (a neighbour's label can cover one).
  const hubPxs = [[0, 0], [-1, -1], [1, -1], [-1, 1], [1, 1]].map(([dx, dy]) => pixel(c, hub.x + dx! * hub.r * 0.5, hub.y + dy! * hub.r * 0.5));
  const hubPx = hubPxs.find((p) => nearRgb(p, accent) && p[3]! >= 250) ?? hubPxs[0]!;
  const dimmed = others.filter((d) => alpha(d) < 120).length;
  // A lit line: the middle of a line from the hub to a dot that stayed solid is the accent.
  const litLines = others.filter((d) => alpha(d) >= 250).filter((d) => { const p = pixel(c, (hub.x + d.x) / 2, (hub.y + d.y) / 2); return p[3]! > 100 && nearRgb(p, accent, 90); }).length;
  out.hover = { hub: hubPx, solid_before: solidBefore, dimmed, lit_lines: litLines, cursor: c.style.cursor };
  out.reserved_hover = reservedPixels(c);
  const hoverOk = hubPxs.filter((p) => nearRgb(p, accent) && p[3]! >= 250).length >= 3 && dimmed >= others.length * 0.7 && solidBefore >= others.length * 0.8 && litLines >= 5 && c.style.cursor === "pointer";
  const away = emptySpot(c);
  if (away) c.dispatchEvent(pe("pointermove", away.x, away.y));
  await frames(3);
  const undimmed = others.filter((d) => alpha(d) >= 250).length >= others.length * 0.8;

  // A click opens the note.
  const tClick = performance.now();
  const h = dotNamed(c, "Note 0")!;
  c.dispatchEvent(pe("pointerdown", h.x, h.y));
  c.dispatchEvent(pe("pointerup", h.x, h.y));
  const opened = !!(await waitFor(() => (location.hash === `#/memory/${hubId}` && noteTitle() === "Note 0" ? true : null), 5000));
  out.click_ms = Math.round(performance.now() - tClick);

  // Notes | Graph: Graph shows the note open last in the accent; Notes goes back to it; so does the browser's Back.
  const views = () => [...document.querySelectorAll(".mem-views button")] as HTMLButtonElement[];
  out.views = views().map((b) => `${textOf(b)}:${b.getAttribute("aria-pressed")}`);
  views().find((b) => textOf(b) === "Graph")?.click();
  await waitFor(() => (location.hash === "#/memory/graph" && gdots(globalCanvas()).length > 500 ? true : null), 5000);
  out.crumbs = textOf(q(".topbar .crumbs"));
  await settledIn(globalCanvas, 8000);
  const c2 = globalCanvas()!;
  const focus = dotNamed(c2, "Note 0")!;
  const focusPx = pixel(c2, focus.x, focus.y);
  out.focus_px = focusPx;
  out.reserved_open = reservedPixels(c2);
  views().find((b) => textOf(b) === "Notes")?.click();
  const notesBack = !!(await waitFor(() => (location.hash === `#/memory/${hubId}` && noteTitle() === "Note 0" ? true : null), 5000));
  history.back();
  const backOk = !!(await waitFor(() => (location.hash === "#/memory/graph" && gdots(globalCanvas()).length > 500 ? true : null), 5000));
  const switchOk = (out.crumbs as string).endsWith("/Graph") && nearRgb(focusPx, accent) && notesBack && backOk
    && JSON.stringify(out.views) === JSON.stringify(["Notes:true", "Graph:false"]);
  await settledIn(globalCanvas, 8000);

  // Dragging a dot: it follows the pointer, the layout follows it, nothing opens.
  const c3 = globalCanvas()!;
  const before = new Map(gdots(c3).map((d) => [d.id, d]));
  const target = gdots(c3).find((d) => d.label === "Note 7")!;
  c3.dispatchEvent(pe("pointerdown", target.x, target.y));
  for (let i = 1; i <= 10; i++) { c3.dispatchEvent(pe("pointermove", target.x + i * 9, target.y + i * 6)); await nextFrame(); }
  await frames(5);
  const held = gdots(c3).find((d) => d.id === target.id)!;
  const follows = Math.hypot(held.x - (target.x + 90), held.y - (target.y + 60)) < 4;
  c3.dispatchEvent(pe("pointerup", target.x + 90, target.y + 60));
  await sleep(500);
  const moved = gdots(c3).filter((d) => d.id !== target.id && Math.hypot(d.x - before.get(d.id)!.x, d.y - before.get(d.id)!.y) > 1).length;
  out.drag = { follows, moved, hash: location.hash };
  const dragOk = follows && moved >= 3 && location.hash === "#/memory/graph";
  await settledIn(globalCanvas, 8000);

  // The wheel zooms around the pointer; labels show only once zoomed in; dragging the background pans.
  const pair = () => { const ds = gdots(c3); const a = ds.find((d) => d.label === "Note 0")!, b = ds.find((d) => d.label === "Note 240")!; return { a, b, dist: Math.hypot(a.x - b.x, a.y - b.y) }; };
  const rect = c3.getBoundingClientRect();
  const mid = { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
  // The pointer still rests on the dragged dot, which shows its and its neighbours' labels: move it away first.
  const off = emptySpot(c3);
  if (off) c3.dispatchEvent(pe("pointermove", off.x, off.y));
  await frames(2);
  const labelsFit = await labelsPerFrame(async () => { wheel(c3, mid.x, mid.y, -1); await frames(3); });
  const z0 = pair();
  const anchor = z0.a;
  wheel(c3, anchor.x, anchor.y, -400);
  await frames(2);
  const z1 = pair();
  const zoomOk = z1.dist / z0.dist > 1.8 && Math.hypot(z1.a.x - anchor.x, z1.a.y - anchor.y) < 2;
  const labelsZoomed = await labelsPerFrame(async () => { wheel(c3, anchor.x, anchor.y, -400); await frames(3); });
  out.zoom = { ratio: Math.round((z1.dist / z0.dist) * 100) / 100, labels_fit: labelsFit, labels_zoomed: labelsZoomed };
  const labelsOk = labelsFit <= 2 && labelsZoomed >= 8;
  const spot = emptySpot(c3) ?? { x: rect.right - 20, y: rect.bottom - 20 };
  const p0 = pair().a;
  c3.dispatchEvent(pe("pointerdown", spot.x, spot.y));
  for (let i = 1; i <= 8; i++) { c3.dispatchEvent(pe("pointermove", spot.x - i * 10, spot.y - i * 5)); await nextFrame(); }
  c3.dispatchEvent(pe("pointerup", spot.x - 80, spot.y - 40));
  await frames(2);
  const p1 = pair().a;
  const panOk = Math.abs(p1.x - p0.x + 80) < 2 && Math.abs(p1.y - p0.y + 40) < 2 && location.hash === "#/memory/graph";
  out.pan = { dx: Math.round(p1.x - p0.x), dy: Math.round(p1.y - p0.y) };

  // The fit button puts every dot in view; Zoom out and the keys.
  q<HTMLButtonElement>('button[aria-label="Fit the graph in view"]')?.click();
  await sleep(1200);
  const inView = gdots(c3).every((d) => d.x >= rect.left - 1 && d.x <= rect.right + 1 && d.y >= rect.top - 1 && d.y <= rect.bottom + 1);
  const f0 = pair().dist;
  q<HTMLButtonElement>('button[aria-label="Zoom out"]')?.click();
  await frames(2);
  const f1 = pair().dist;
  c3.focus();
  keyOn(c3, "+");
  await frames(2);
  const f2 = pair().dist;
  keyOn(c3, "0");
  await sleep(1200);
  const f3 = pair().dist;
  out.zoom_tools = { fit: inView, out: Math.round((f1 / f0) * 100) / 100, plus: Math.round((f2 / f1) * 100) / 100, zero: Math.round((f3 / f0) * 100) / 100 };
  const toolsOk = inView && f1 / f0 < 0.85 && f2 / f1 > 1.15 && Math.abs(f3 / f0 - 1) < 0.05;

  // The keyboard: an arrow key picks a dot and lists its connections; the list's buttons can be reached; Escape closes it.
  keyOn(c3, "ArrowRight");
  const conn = await waitFor(() => q(".graph-connections"), 3000);
  const connName = conn?.getAttribute("aria-label") ?? "";
  const connButtons = [...(conn?.querySelectorAll(".graph-conn-list button") ?? [])] as HTMLButtonElement[];
  connButtons[0]?.focus();
  const reachable = !!connButtons[0] && document.activeElement === connButtons[0];
  c3.focus();
  keyOn(c3, "ArrowDown");
  await frames(2);
  const connName2 = q(".graph-connections")?.getAttribute("aria-label") ?? "";
  out.keyboard = { first: connName, then: connName2, buttons: connButtons.length, reachable, canvas_label: c3.getAttribute("aria-label"), tab: c3.tabIndex };
  keyOn(c3, "Escape");
  await frames(2);
  const keyboardOk = connName === "Connections of Note 0" && connButtons.length >= 10 && reachable && connName2.startsWith("Connections of ") && connName2 !== connName
    && !q(".graph-connections") && c3.tabIndex === 0 && (c3.getAttribute("aria-label") ?? "").startsWith("Graph of ");

  // No teal or gold anywhere, also in the light theme (where the accent is the light one): no pixel of those colours in
  // the dark theme, and no colour drawn with in either theme (light dots' edges blend, so its pixels are only counted).
  out.reserved_settled = reservedPixels(c3);
  const tokens = [cssVar("--live"), cssVar("--needs")];
  const dark = await coloursDrawn(async () => { c3.dispatchEvent(pe("pointermove", dotNamed(c3, "Note 0")!.x, dotNamed(c3, "Note 0")!.y)); await frames(3); const o = emptySpot(c3); if (o) c3.dispatchEvent(pe("pointermove", o.x, o.y)); await frames(3); });
  const theme0 = document.documentElement.dataset.theme;
  document.documentElement.dataset.theme = "light";
  const lightTokens = [cssVar("--live"), cssVar("--needs")];
  const light = await coloursDrawn(async () => { wheel(c3, mid.x, mid.y, -1); await frames(3); c3.dispatchEvent(pe("pointermove", dotNamed(c3, "Note 0")!.x, dotNamed(c3, "Note 0")!.y)); await frames(3); const o = emptySpot(c3); if (o) c3.dispatchEvent(pe("pointermove", o.x, o.y)); await frames(3); });
  out.colours = { dark, light, reserved: reservedColours([...dark, ...light], [...tokens, ...lightTokens]) };
  const lightFocus = dotNamed(c3, "Note 0")!;
  out.light = { blended_px: reservedPixels(c3), focus: pixel(c3, lightFocus.x, lightFocus.y), accent: cssVar("--accent") };
  const lightOk = (out.colours as { reserved: string[] }).reserved.length === 0 && dark.length >= 5 && light.length >= 5 && nearRgb(pixel(c3, lightFocus.x, lightFocus.y), hexRgb(cssVar("--accent")));
  if (theme0 === undefined) delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = theme0;
  out.hue_only = huePixels.slice(0, 12);
  out.hue_only_count = huePixels.length;
  const noReserved = out.reserved_hover === 0 && out.reserved_open === 0 && out.reserved_settled === 0 && lightOk;

  const ok = fast && countOk && kindsOk && sizeOk && dimOk && hoverOk && undimmed && opened && switchOk && dragOk && zoomOk && labelsOk && panOk && toolsOk && keyboardOk && noReserved;
  return { ok, part: "a", fast, count_ok: countOk, kinds_ok: kindsOk, size_ok: sizeOk, dim_ok: dimOk, hover_ok: hoverOk, undimmed, opened, switch_ok: switchOk, drag_ok: dragOk,
    zoom_ok: zoomOk, labels_ok: labelsOk, pan_ok: panOk, tools_ok: toolsOk, keyboard_ok: keyboardOk, no_reserved: noReserved, ...out };
}

async function graphPartB() {
  const out: Record<string, unknown> = {};
  if (location.hash !== "#/memory/graph") location.hash = "#/memory/graph";
  if (!(await waitFor(() => (gdots(globalCanvas()).length > 500 ? true : null), 10000))) return { ok: false, error: "the graph did not load" };
  await settledIn(globalCanvas, 8000);
  const c = () => globalCanvas()!;
  const kinds = () => [...new Set(gdots(c()).map((d) => d.kind))].sort().join(",");
  const notesShown = () => gdots(c()).filter((d) => d.kind === "note");

  // Groups to start with: a colour per top folder. HT-90: every note is in Chief/ (the older ones in Chief/Archive/), so one
  // colour for all, none grey: an archived Lessons note, an archived Decisions note and a note in Chief/ alike.
  const grey = hexRgb(cssVar("--text-3"));
  const at = (label: string) => { const d = dotNamed(c(), label)!; return pixel(c(), d.x, d.y); };
  const lessons = at("Note 3"), decisions = at("Note 0"), chief = at("Note 8");
  out.group_px = { lessons, decisions, chief };
  const groupColoursOk = nearRgb(lessons, decisions, 6) && nearRgb(lessons, chief, 6) && !nearRgb(lessons, grey, 30);

  // The panel and its four sections, every one opened.
  q<HTMLButtonElement>("button.graph-panel-open")?.click();
  const panel = await waitFor(() => q(".graph-panel"), 3000);
  if (!panel) return { ok: false, error: "no settings panel" };
  for (let i = 0; i < 4; i++) { const h = q<HTMLButtonElement>('.graph-panel .graph-section-head[aria-expanded="false"]'); if (!h) break; h.click(); await frames(2); }
  const P = () => q(".graph-panel") ?? document;
  const p = P();
  out.sections = textsOf(".graph-section-head", p);
  out.checks = textsOf("label.graph-check", p);
  out.sliders = textsOf(".graph-slider label", p);
  out.groups = [...p.querySelectorAll<HTMLInputElement>(".graph-group input.input")].map((i) => i.value);
  const swatches = [...p.querySelectorAll<HTMLElement>(".graph-swatch")].map((s) => s.style.background);
  const unnamed = [...p.querySelectorAll("input, button")].filter((e) => !accessibleName(e)).length;
  const panelOk = JSON.stringify(out.sections) === JSON.stringify(["Filters", "Groups", "Display", "Forces"])
    && JSON.stringify(out.checks) === JSON.stringify(["Tags", "Orphans", "Existing notes only", "Cards", "Projects", "Clients", "Agents", "People", "Arrows"])
    && JSON.stringify(out.sliders) === JSON.stringify(["Text fade threshold", "Node size", "Link thickness", "Centre force", "Repel force", "Link force", "Link distance"])
    && !!buttonByText(p, "Animate") && !!p.querySelector('input[aria-label="Search the graph"]') && unnamed === 0;
  // One group per top folder that has notes: since HT-90 only Chief, with its colour.
  const groupsOk = JSON.stringify(out.groups) === JSON.stringify(["path:Chief/"]) && swatches.length === 1;

  // Filters.
  graphStage = "filters";
  const click = async (el: HTMLElement | null) => { el?.click(); await frames(2); };
  const before = gdots(c()).length;
  await click(checkbox(P(), "Tags"));
  const withTags = kinds();
  await click(checkbox(P(), "Tags"));
  await click(checkbox(P(), "Cards"));
  await click(checkbox(P(), "Agents"));
  const withoutExtras = kinds();
  await click(checkbox(P(), "Cards"));
  await click(checkbox(P(), "Agents"));
  await click(checkbox(P(), "Existing notes only"));
  const existing = kinds();
  await click(checkbox(P(), "Existing notes only"));
  graphStage = "search";
  const search = q<HTMLInputElement>('input[aria-label="Search the graph"]')!;
  typeInto(search, "path:Chief/Archive/Lessons/");
  await frames(2);
  const lessonsOnly = notesShown().map((d) => noteIndex(d.label));
  const countLessons = textOf(q(".graph-count"));
  typeInto(search, "tag:topic1");
  await frames(2);
  const tagged = notesShown().map((d) => noteIndex(d.label));
  typeInto(search, "zzqq");
  await frames(2);
  const noneText = textOf(q(".graph-empty"));
  typeInto(search, "");
  await frames(2);
  out.filters = { before, with_tags: withTags, without_extras: withoutExtras, existing, lessons: lessonsOnly.length, count_lessons: countLessons, tagged, none: noneText };
  const filtersOk = withTags === "agent,card,missing,note,tag" && withoutExtras === "missing,note" && existing === "agent,card,note"
    && lessonsOnly.length === 53 && lessonsOnly.every((i) => i % 9 === 3) && countLessons.startsWith("53 notes")
    && tagged.length > 0 && tagged.every((i) => i % 8 === 0 && i % 3 === 1) && noneText === "No dot matches these filters." && gdots(c()).length === before;

  // A group colours what its query matches: the first group's query made tag:topic1 keeps its colour on those notes, and
  // the others, which no group matches now, turn grey.
  await settledIn(globalCanvas, 8000);
  const recolour = tagged.slice(0, 4).map((i) => `Note ${i}`);
  const untagged = ["Note 3", "Note 0", "Note 8"];
  const was = recolour.map(at);
  graphStage = "group query";
  const firstQuery = q<HTMLInputElement>(".graph-panel .graph-group input.input")!;
  typeInto(firstQuery, "tag:topic1");
  await frames(3);
  const now = recolour.map(at);
  const greyed = untagged.map(at);
  out.recoloured = { notes: recolour, was, now, untagged, greyed };
  const groupQueryOk = now.length > 0 && now.every((px, i) => nearRgb(px, was[i]!, 20) && nearRgb(px, now[0]!, 6) && !nearRgb(px, grey, 30))
    && greyed.every((px) => !nearRgb(px, now[0]!, 30));

  // Display and Forces change the drawing and the layout; arrows on.
  graphStage = "display";
  await click(checkbox(P(), "Arrows"));
  const setSlider = async (label: string, v: number) => { const s = slider(P(), label); if (s) typeInto(s, String(v)); await frames(2); };
  const nudge = async () => { const r = c().getBoundingClientRect(); wheel(c(), r.left + r.width / 2, r.top + r.height / 2, -1); await frames(3); };
  const labelsDefault = await labelsPerFrame(nudge);
  await setSlider("Text fade threshold", -3);
  const labelsLow = await labelsPerFrame(nudge);
  q<HTMLButtonElement>('button[aria-label="Fit the graph in view"]')?.click();
  await sleep(1200);
  const hub0 = dotNamed(c(), "Note 0")!.r;
  await setSlider("Node size", 3);
  await settledIn(globalCanvas, 8000);
  await sleep(800);
  const hub1 = dotNamed(c(), "Note 0")!.r;
  await setSlider("Link thickness", 2);
  await setSlider("Repel force", 20);
  const moving = graphProbe(c())?.settled === false;
  await setSlider("Link distance", 200);
  await setSlider("Link force", 0.5);
  await setSlider("Centre force", 0.2);
  const resettled = await settledIn(globalCanvas, 8000);
  out.display = { hub_r: [Math.round(hub0 * 10) / 10, Math.round(hub1 * 10) / 10], labels_default: labelsDefault, labels_low_fade: labelsLow, moving, resettled };
  const displayOk = hub1 > hub0 * 1.5 && labelsLow >= labelsDefault + 8 && moving && resettled >= 0;

  // Kept: the page opened again shows the same settings.
  graphStage = "kept";
  const kept = JSON.parse(localStorage.getItem("gizai.memory.graph") ?? "{}").global ?? {};
  out.kept = { arrows: kept.arrows, nodeSize: kept.nodeSize, repel: kept.repel, linkDistance: kept.linkDistance, linkForce: kept.linkForce, centre: kept.centre, textFade: kept.textFade,
    linkThickness: kept.linkThickness, panel: kept.panel, groups: kept.groups?.[0] };
  location.hash = "#/tasks";
  await waitFor(() => (!globalCanvas() ? true : null), 3000);
  await sleep(300);
  location.hash = "#/memory/graph";
  const again = await waitFor(() => q(".graph-panel"), 5000);
  const output = (label: string) => textOf(slider(again ?? document, label)?.parentElement?.querySelector("output"));
  out.reopened = { panel: !!again, arrows: checkbox(again ?? document, "Arrows")?.checked, node: output("Node size"), repel: output("Repel force"), dist: output("Link distance"),
    group: q<HTMLInputElement>(".graph-group input.input", again ?? document)?.value };
  const keptOk = kept.arrows === true && kept.nodeSize === 3 && kept.repel === 20 && kept.linkDistance === 200 && kept.linkForce === 0.5 && kept.centre === 0.2 && kept.textFade === -3
    && kept.linkThickness === 2 && kept.panel === true && kept.groups?.[0]?.query === "tag:topic1"
    && !!again && checkbox(again, "Arrows")?.checked === true && output("Node size") === "3.00" && output("Repel force") === "20.0" && output("Link distance") === "200"
    && q<HTMLInputElement>(".graph-group input.input", again)?.value === "tag:topic1";
  await waitFor(() => (gdots(globalCanvas()).length > 500 ? true : null), 5000);
  await settledIn(globalCanvas, 8000);

  graphStage = "animate";
  // Animate: the graph grows again in the order the notes were made.
  const total = gdots(c()).length;
  buttonByText(q(".graph-panel")!, "Animate")?.click();
  const samples: { n: number; maxNote: number; agentNotes: number }[] = [];
  for (let i = 0; i < 40; i++) {
    await sleep(100);
    const ds = gdots(c());
    samples.push({ n: ds.length, maxNote: Math.max(-1, ...ds.map((d) => noteIndex(d.label))), agentNotes: ds.filter((d) => d.label.startsWith("Agent note")).length });
    if (ds.length === total && i > 3 && graphProbe(c())?.settled) break;
  }
  const grows = samples.every((s, i) => i === 0 || s.n >= samples[i - 1]!.n);
  const half = samples.find((s) => s.n >= total * 0.4 && s.n <= total * 0.7);
  out.animate = { total, first: samples[0], half, last: samples[samples.length - 1], samples: samples.length };
  const animateOk = !!samples[0] && samples[0].n < total * 0.3 && grows && !!half && half.maxNote < 400 && half.agentNotes === 0 && samples[samples.length - 1]!.n === total;

  // Restore puts the defaults back (the panel stays open).
  q<HTMLButtonElement>('button[aria-label="Restore the default settings"]')?.click();
  await frames(2);
  const reset = JSON.parse(localStorage.getItem("gizai.memory.graph") ?? "{}").global ?? {};
  const resetOk = reset.arrows === false && reset.nodeSize === 1 && reset.repel === 10 && reset.groups === null && reset.panel === true;
  q<HTMLButtonElement>('button[aria-label="Close the settings"]')?.click();
  await frames(2);
  const closed = !q(".graph-panel") && JSON.parse(localStorage.getItem("gizai.memory.graph") ?? "{}").global?.panel === false;

  const ok = groupColoursOk && panelOk && groupsOk && filtersOk && groupQueryOk && displayOk && keptOk && animateOk && resetOk && closed;
  return { ok, part: "b", group_colours_ok: groupColoursOk, panel_ok: panelOk, groups_ok: groupsOk, filters_ok: filtersOk, group_query_ok: groupQueryOk, display_ok: displayOk,
    kept_ok: keptOk, animate_ok: animateOk, reset_ok: resetOk, closed, unnamed, ...out };
}

async function graphPartC(agentId: string, hubId: string) {
  const out: Record<string, unknown> = {};
  location.hash = `#/memory/${hubId}`;
  if (!(await waitFor(() => (noteTitle() === "Note 0" ? true : null), 8000))) return { ok: false, error: "Note 0 did not open" };
  // Open local graph (from the top bar), next to the note.
  const openBtn = q<HTMLButtonElement>('button[aria-label="Open local graph"]');
  out.open_button = !!openBtn;
  openBtn?.click();
  await waitFor(() => (gdots(localCanvas()).length > 1 ? true : null), 5000);
  await settledIn(localCanvas, 6000);
  const listed = () => [...document.querySelectorAll(".mem-local-list .graph-conn-list button")] as HTMLButtonElement[];
  const local = () => gdots(localCanvas());
  const d1 = local().length;
  const centre = local().find((d) => d.label === "Note 0");
  const accent = hexRgb(cssVar("--accent"));
  const centrePx = centre ? pixel(localCanvas()!, centre.x, centre.y) : [];
  out.local = { dots: d1, listed: listed().length, head: textOf(q(".mem-local-head .faint")), count: textOf(q(".mem-local-list .mem-sub .faint")), centre: centrePx };
  const localOk = !!openBtn && d1 > 20 && listed().length === d1 - 1 && textOf(q(".mem-local-list .mem-sub .faint")) === String(d1 - 1)
    && textOf(q(".mem-local-head .faint")) === "Note 0" && nearRgb(centrePx, accent) && localStorage.getItem("gizai.memory.local") === "on";
  listed()[0]?.focus();
  const reachable = document.activeElement === listed()[0];

  // Depth, incoming and outgoing.
  q<HTMLButtonElement>('button[aria-label="Local graph settings"]')?.click();
  const lp = await waitFor(() => q(".mem-local .graph-panel"), 3000);
  if (!lp) return { ok: false, error: "no local settings", ...out };
  const depth = slider(lp, "Depth");
  if (depth) typeInto(depth, "2");
  await frames(2);
  const d2 = local().length;
  checkbox(lp, "Incoming links")?.click();
  await frames(2);
  const outOnly = local().length;
  checkbox(lp, "Outgoing links")?.click();
  await frames(2);
  const neither = local().length;
  const neitherText = textOf(q(".mem-local-list > p"));
  checkbox(lp, "Incoming links")?.click();
  await frames(2);
  const inOnly = local().length;
  checkbox(lp, "Outgoing links")?.click();
  if (depth) typeInto(depth, "1");
  await frames(2);
  const back1 = local().length;
  out.depth = { d1, d2, out_only: outOnly, in_only: inOnly, neither, neither_text: neitherText, back1, labels: textsOf(".mem-local .graph-panel label.graph-check", document).slice(0, 2) };
  const depthOk = d2 > d1 && outOnly < d2 && inOnly < d2 && neither === 1 && neitherText === "Incoming and outgoing links are both off." && back1 === d1;
  q<HTMLButtonElement>('.mem-local .graph-panel button[aria-label="Close the settings"]')?.click();

  // It follows the note that is opened: a connection opens its note, and the local graph centres on it.
  const next = listed().find((b) => /\/Note \d+$/.test(b.title));
  const nextTitle = next ? next.title.slice(next.title.lastIndexOf("/") + 1) : "";
  next?.click();
  const followed = !!(await waitFor(() => (noteTitle() === nextTitle && textOf(q(".mem-local-head .faint")) === nextTitle
    && local().some((d) => d.label === nextTitle) ? true : null), 5000));
  await settledIn(localCanvas, 6000);
  const newCentre = local().find((d) => d.label === nextTitle);
  out.follow = { to: nextTitle, head: textOf(q(".mem-local-head .faint")), dots: local().length, listed: listed().length,
    centre_px: newCentre ? pixel(localCanvas()!, newCentre.x, newCentre.y) : null };
  const followOk = !!next && followed && !!newCentre && nearRgb(pixel(localCanvas()!, newCentre.x, newCentre.y), accent) && listed().length === local().length - 1;
  q<HTMLButtonElement>('button[aria-label="Close the local graph"]')?.click();
  await frames(2);
  const closedOk = !q(".mem-local") && localStorage.getItem("gizai.memory.local") === "off";

  // HT-91: Memory is the Chief's (HT-90), so an agent's old graph (#/memory/agent/<id>/graph) opens #/memory: the notes
  // with Recently changed, no graph. #/memory/graph shows every note, the archived ones too.
  graphStage = "old address";
  const every = await memoryNotes(true);
  const agentHash = `#/memory/agent/${agentId}/graph`;
  location.hash = agentHash;
  const oldOpened = !!(await waitFor(() => (location.hash === agentHash && !globalCanvas() && q(".mem-tree") && q(".mem-recent") && !q(".mem-note-bar") ? true : null), 6000));
  await frames(3);
  out.old_address = { opened: oldOpened, graph: !!globalCanvas(), tree: !!q(".mem-tree"), recent: !!q(".mem-recent"), crumbs: textOf(q(".topbar .crumbs")),
    view: textOf(q('.mem-views button[aria-pressed="true"]')) };
  const oldAddressOk = oldOpened && !globalCanvas() && textOf(q(".topbar .crumbs")) === "Memory/Chief" && textOf(q('.mem-views button[aria-pressed="true"]')) === "Notes";
  graphStage = "every note";
  location.hash = "#/memory/graph";
  await waitFor(() => (location.hash === "#/memory/graph" && gdots(globalCanvas()).filter((d) => d.kind === "note").length === every.length ? true : null), 6000);
  await frames(3);
  const graphNotes = gdots(globalCanvas()).filter((d) => d.kind === "note").length;
  out.graph = { notes: graphNotes, every: every.length, count: textOf(q(".graph-count")), crumbs: textOf(q(".topbar .crumbs")) };
  const everyOk = graphNotes === every.length && graphNotes >= 500 && textOf(q(".graph-count")).startsWith(`${every.length} notes`)
    && textOf(q(".topbar .crumbs")) === "Memory/Chief/Graph";

  // The Filters on top of the page, on the Backend Agent's folder from before HT-90, now in the archive: a path: query keeps
  // its 20 notes and what they name (KADE-2 and Not here <n>), nothing else; Existing notes only drops the Not here dots,
  // Cards off drops KADE-2; a path: query keeps Agent note 1 and 10 to 19 with theirs; the count top left follows what is
  // drawn. Everything is put back for the reduced-motion check below.
  graphStage = "archive filters";
  const folder = "Chief/Archive/Agents/Backend Agent/";
  const inFolder = every.filter((n) => n.path.startsWith(folder)).length;
  q<HTMLButtonElement>("button.graph-panel-open")?.click();
  await waitFor(() => q(".graph-panel"), 3000);
  const AP = () => q(".graph-panel") ?? document;
  if (!checkbox(AP(), "Cards")) { [...AP().querySelectorAll<HTMLButtonElement>(".graph-section-head")].find((h) => textOf(h) === "Filters")?.click(); await frames(2); }
  const toggle = async (label: string) => { checkbox(AP(), label)?.click(); await frames(3); };
  const dotsNow = () => gdots(globalCanvas());
  const notesNow = () => dotsNow().filter((d) => d.kind === "note");
  const own = (d: GDot) => (d.kind === "note" && (d.label.startsWith("Agent note") || d.label === "Notes")) || d.label === "KADE-2" || d.label.startsWith("Not here");
  const look = () => ({ notes: notesNow().length, not_here: dotsNow().filter((d) => d.label.startsWith("Not here")).length,
    cards: dotsNow().filter((d) => d.kind === "card").map((d) => d.label), foreign: dotsNow().filter((d) => !own(d)).map((d) => `${d.kind}:${d.label}`).slice(0, 12),
    count: textOf(q(".graph-count")) });
  const aSearch = q<HTMLInputElement>('input[aria-label="Search the graph"]');
  if (aSearch) typeInto(aSearch, `path:"${folder}"`);
  await frames(3);
  const inArchive = look();
  await toggle("Existing notes only");
  const existingOn = look();
  await toggle("Existing notes only");
  await toggle("Cards");
  const cardsOff = look();
  await toggle("Cards");
  if (aSearch) typeInto(aSearch, `path:"${folder}Agent note 1"`);
  await frames(3);
  const queried = { ...look(), labels: notesNow().map((d) => d.label).sort() };
  if (aSearch) typeInto(aSearch, "");
  await frames(3);
  const back = look();
  q<HTMLButtonElement>('button[aria-label="Close the settings"]')?.click();
  await frames(2);
  out.archive_filters = { in_folder: inFolder, in_archive: inArchive, existing_on: existingOn, cards_off: cardsOff, queried, back };
  const wantQueried = ["Agent note 1", ...Array.from({ length: 10 }, (_, k) => `Agent note ${10 + k}`)].sort();
  const archiveFiltersOk = !!aSearch && inFolder >= 20
    && inArchive.notes === inFolder && inArchive.not_here === 20 && JSON.stringify(inArchive.cards) === JSON.stringify(["KADE-2"]) && inArchive.foreign.length === 0
    && inArchive.count.startsWith(`${inFolder} notes`)
    && existingOn.not_here === 0 && existingOn.notes === inFolder && existingOn.count.startsWith(`${inFolder} notes`)
    && cardsOff.cards.length === 0 && cardsOff.notes === inFolder
    && JSON.stringify(queried.labels) === JSON.stringify(wantQueried) && queried.not_here === 11 && JSON.stringify(queried.cards) === JSON.stringify(["KADE-2"])
    && queried.foreign.length === 0 && queried.count.startsWith("11 notes")
    && back.notes === every.length && back.count.startsWith(`${every.length} notes`) && !q(".graph-panel");

  // Reduced motion: the layout is worked out at once and doesn't move.
  const mm = window.matchMedia;
  window.matchMedia = ((query: string) => ({ matches: query.includes("prefers-reduced-motion: reduce"), media: query, onchange: null,
    addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, dispatchEvent: () => false })) as unknown as typeof window.matchMedia;
  let still = false, quick = -1, drift = -1;
  try {
    location.hash = "#/tasks";
    await waitFor(() => (!globalCanvas() ? true : null), 3000);
    await sleep(200);
    location.hash = "#/memory/graph";
    const t0 = performance.now();
    // Settled at once, with every kind of dot there (the cards and agents load a moment after the notes).
    await waitFor(() => (gdots(globalCanvas()).length > 500 && gdots(globalCanvas()).some((d) => d.kind === "card") && gdots(globalCanvas()).some((d) => d.kind === "agent")
      && graphProbe(globalCanvas())?.settled ? true : null), 6000);
    quick = Math.round(performance.now() - t0);
    const a = new Map(gdots(globalCanvas()).map((d) => [d.id, d]));
    const moved = (d: GDot) => { const o = a.get(d.id); return o ? Math.hypot(d.x - o.x, d.y - o.y) : Infinity; };
    // Every 100 ms for 1.5 s: how far the dots went since the last look, and whether the view only moved or scaled.
    const steps: { at: number; n: number; max: number; ratio: number; settled: boolean | undefined; w: number }[] = [];
    const pairDist = (ds: GDot[]) => { const x = ds.find((d) => d.label === "Note 0"), y = ds.find((d) => d.label === "Note 240"); return x && y ? Math.hypot(x.x - y.x, x.y - y.y) : 0; };
    let prev = gdots(globalCanvas());
    for (let i = 1; i <= 15; i++) {
      await sleep(100);
      const cur = gdots(globalCanvas());
      const pm = new Map(prev.map((d) => [d.id, d]));
      steps.push({ at: i * 100, n: cur.length, max: Math.round(Math.max(0, ...cur.map((d) => { const o = pm.get(d.id); return o ? Math.hypot(d.x - o.x, d.y - o.y) : 999; })) * 10) / 10,
        ratio: Math.round((pairDist(cur) / (pairDist(prev) || 1)) * 1000) / 1000, settled: graphProbe(globalCanvas())?.settled, w: Math.round(globalCanvas()?.getBoundingClientRect().width ?? 0) });
      prev = cur;
    }
    // No movement from then on (one re-fit of the view once everything has loaded is a jump, not motion).
    out.reduced_steps = steps.filter((s) => s.max > 0 || s.ratio !== 1);
    const b = gdots(globalCanvas());
    drift = Math.max(...b.map(moved));
    still = b.length === a.size && steps.every((s) => s.at < 300 || (s.max < 0.5 && s.ratio === 1));
    const last = new Map(b.map((d) => [d.id, d]));
    // A drag moves only the dot.
    const t = b.find((d) => d.label === "Note 7")!;
    const c = globalCanvas()!;
    c.dispatchEvent(pe("pointerdown", t.x, t.y));
    for (let i = 1; i <= 6; i++) { c.dispatchEvent(pe("pointermove", t.x + i * 10, t.y)); await nextFrame(); }
    c.dispatchEvent(pe("pointerup", t.x + 60, t.y));
    await frames(3);
    const after = gdots(globalCanvas());
    const othersMoved = after.filter((d) => { const o = last.get(d.id); return d.id !== t.id && (!o || Math.hypot(d.x - o.x, d.y - o.y) > 0.5); }).length;
    out.reduced = { quick, drift: Math.round(drift * 100) / 100, others_moved: othersMoved, dragged: Math.round(after.find((d) => d.id === t.id)!.x - t.x) };
    still = still && othersMoved === 0;
  } finally {
    window.matchMedia = mm;
    location.hash = "#/tasks";
  }
  const reducedOk = still && quick >= 0 && quick < 3000;

  const ok = localOk && reachable && depthOk && followOk && closedOk && oldAddressOk && everyOk && archiveFiltersOk && reducedOk;
  return { ok, part: "c", local_ok: localOk, reachable, depth_ok: depthOk, follow_ok: followOk, closed_ok: closedOk, old_address_ok: oldAddressOk, every_ok: everyOk,
    archive_filters_ok: archiveFiltersOk, reduced_ok: reducedOk, ...out };
}

async function graphPartD(agentId: string) {
  const out: Record<string, unknown> = {};
  const ready = async () => {
    await waitFor(() => (location.hash === "#/memory/graph" && gdots(globalCanvas()).some((d) => d.kind === "card") ? true : null), 6000);
    await settledIn(globalCanvas, 6000);
  };
  const clickDot = (label: string) => {
    const c = globalCanvas(), d = dotNamed(c, label);
    if (!c || !d) return false;
    c.dispatchEvent(pe("pointerdown", d.x, d.y));
    c.dispatchEvent(pe("pointerup", d.x, d.y));
    return true;
  };
  if (location.hash !== "#/memory/graph") location.hash = "#/memory/graph";
  await ready();
  const notes0 = textOf(q(".graph-count"));

  // A dim dot: New note with its name, in the folder of the note that links it; HT-90: Note 40 is in Chief/Archive/Clients,
  // which is read only, so in Chief. Nothing is made.
  clickDot("Missing 40");
  const title = await waitFor(() => q<HTMLInputElement>(".drawer #mem-title"), 4000);
  out.missing = { title: title?.value, folder: q<HTMLSelectElement>(".drawer #mem-folder")?.value, hash: location.hash };
  if (title) buttonByText(q(".drawer") ?? document, "Cancel")?.click();
  await waitFor(() => (!q(".drawer #mem-title") ? true : null), 3000);
  const missingOk = title?.value === "Missing 40" && q<HTMLSelectElement>("#mem-folder") === null && (out.missing as { folder?: string }).folder === "Chief"
    && location.hash === "#/memory/graph";

  // A card: its page.
  clickDot("KADE-1");
  const card = !!(await waitFor(() => (location.hash.startsWith("#/task/") ? true : null), 4000));
  out.card_hash = location.hash;
  history.back();
  await ready();

  // An agent: its page.
  clickDot("Backend Agent");
  const agent = !!(await waitFor(() => (location.hash === `#/agent/${agentId}` ? true : null), 4000));
  out.agent_hash = location.hash;
  history.back();
  await ready();

  // A tag (Tags on): the notes with it, in the tree.
  q<HTMLButtonElement>("button.graph-panel-open")?.click();
  const p = await waitFor(() => q(".graph-panel"), 3000);
  checkbox(p ?? document, "Tags")?.click();
  await waitFor(() => (dotNamed(globalCanvas(), "#topic1") ? true : null), 3000);
  await settledIn(globalCanvas, 6000);
  clickDot("#topic1");
  const filtered = await waitFor(() => q(".mem-filter"), 4000);
  out.tag = { hash: location.hash, filter: textOf(filtered), tree: document.querySelectorAll(".mem-tree .mem-item.note").length };
  const tagOk = !!filtered && textOf(filtered?.querySelector(".mem-tag.on")) === "topic1" && textOf(filtered?.querySelector(".faint")) === "20 notes" && !location.hash.endsWith("/graph");

  // every note: prep_graph's 500 and the Chief's Notes (HT-90: the archived ones too)
  const every = (await memoryNotes(true)).length;
  out.every = every;
  const ok = missingOk && card && agent && tagOk && textOf(q(".graph-count")) === "" && every >= 501 && notes0.startsWith(`${every} notes`);
  return { ok, part: "d", missing_ok: missingOk, card, agent, tag_ok: tagOk, notes0, ...out };
}

// ---- GA-112: a card's Changes view (prep_changes' cards) ----

/** Waits frame by frame (for timings finer than waitFor's 50 ms). */
async function waitFrames<T>(f: () => T | null | undefined, ms = 5000): Promise<T | null> {
  const t0 = performance.now();
  while (performance.now() - t0 < ms) { const v = f(); if (v) return v; await nextFrame(); }
  return null;
}
const key = (el: Element, k: string, mods: KeyboardEventInit = {}) =>
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...mods }));
const textIn = (sel: string, root: ParentNode = document) => (root.querySelector(sel)?.textContent ?? "").replace(/\s+/g, " ").trim();
/** A colour token as the browser computes it, for comparing with an element's computed colour. */
function tokenColour(name: string) {
  const el = document.body.appendChild(document.createElement("div"));
  el.style.backgroundColor = `var(${name})`;
  const c = getComputedStyle(el).backgroundColor;
  el.remove();
  return c;
}
/** The first box's code drawn: the first screen of the Changes view. */
const firstScreen = () => {
  const box = document.querySelector(".chg-diffs .chg-box");
  return box?.querySelector(".cm-content .cm-line, .chg-note:not(.faint)") ?? null;
};

/** GIZAI_SELFTEST_MODE=changes-a:<ids> (the view on the worktree card, its folds, numbers, colours, keys, a run's changes
 *  and each state) or changes-b:<ids> (speed: the 2,000-line and the 15,000-line, 245-file cards). <ids> as prep_changes
 *  prints them. */
export async function changesProbe(part: "a" | "b", ids: string[]) {
  const [card, noBranch, branchOnly, merged, none, e2000, f15000, run1, run2] = ids;
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const open = async (hash: string, ready: () => Element | null | undefined, ms = 8000) => {
    window.location.hash = hash;
    await sleep(150); // the page before has gone
    return waitFor(ready, ms);
  };
  if (part === "a") {
    await open(`#/task/${card}/changes`, () => document.querySelector(".chg .chg-file"));
    const rows = [...document.querySelectorAll<HTMLElement>(".chg-file")];
    out.files = rows.length;
    check(rows.length === 9, `9 changed files in the list, not ${rows.length}`);
    check(textIn(".chg-sum .src") === "Since main", `heading: ${textIn(".chg-sum .src")}`);
    check(document.querySelectorAll(".chg-file .chg-dot").length === 2 && /2 files not committed yet/.test(textIn(".chg-sum .unc")), "2 files not committed yet");
    const tab = textIn(".task-tabs .tab[aria-selected=true]");
    // a diffstat is two spans side by side, spaced by CSS (D1): its text has no space between the counts
    check(/^Changes \+\d+−\d+$/.test(tab), `the tab's counts: ${tab}`);
    // a click in the list scrolls its file to the top
    const diffs = document.querySelector<HTMLElement>(".chg-diffs")!;
    // the view opens on the first file shown (folders first, the top level last), not README.md, git's first path; its box
    // is at the top of the diffs, and n and p go forward and back from it at once
    const first = rows[0]?.getAttribute("data-path");
    out.opensOn = document.querySelector(".chg-file.on")?.getAttribute("data-path");
    check(first === "assets/logo.png" && out.opensOn === first, `the view opens on the first file shown, assets/logo.png: ${out.opensOn} (first row ${first})`);
    const firstBox = document.querySelector<HTMLElement>(".chg-diffs .chg-box");
    check(firstBox?.getAttribute("data-path") === first && diffs.scrollTop === 0
      && Math.abs(firstBox.getBoundingClientRect().top - diffs.getBoundingClientRect().top) <= 16, "the first file's box is at the top of the diffs");
    const chg0 = document.querySelector<HTMLElement>(".chg")!;
    key(chg0, "n");
    await sleep(300);
    out.nFromStart = document.querySelector(".chg-file.on")?.getAttribute("data-path");
    check(out.nFromStart === rows[1]?.getAttribute("data-path") && out.nFromStart === "src/added.rs", `n from the start goes to the second file shown: ${out.nFromStart}`);
    key(chg0, "p");
    await sleep(300);
    check(document.querySelector(".chg-file.on")?.getAttribute("data-path") === first, "p from there comes back to the first file");
    document.querySelector<HTMLElement>('.chg-file[data-path="src/big.ts"]')!.click();
    const big = await waitFor(() => document.querySelector<HTMLElement>('.chg-box[data-path="src/big.ts"] .cm-editor'));
    await sleep(600);
    const box = document.querySelector<HTMLElement>('.chg-box[data-path="src/big.ts"]')!;
    out.boxTop = Math.round(box.getBoundingClientRect().top - diffs.getBoundingClientRect().top);
    check(Math.abs(out.boxTop as number) <= 16, `a click in the list puts src/big.ts at the top (${out.boxTop}px off)`);
    check(document.querySelector('.chg-file.on')?.getAttribute("data-path") === "src/big.ts", "src/big.ts is the current file");
    // git's diff: 40 scattered one-line changes, not big blocks, and the list's +40 −40
    const view = big && EditorView.findFromDOM(big);
    const chunks = view ? getChunks(view.state)?.chunks ?? [] : [];
    const orig = view ? getOriginalDoc(view.state) : null;
    let add = 0, del = 0, widest = 0;
    for (const c of chunks) {
      const a = c.toA > c.fromA ? orig!.lineAt(c.endA).number - orig!.lineAt(c.fromA).number + 1 : 0;
      const b = c.toB > c.fromB ? view!.state.doc.lineAt(c.endB).number - view!.state.doc.lineAt(c.fromB).number + 1 : 0;
      add += b; del += a; widest = Math.max(widest, a, b);
    }
    out.bigTs = { chunks: chunks.length, add, del, widest, list: textIn('.chg-file[data-path="src/big.ts"] .diffstat') };
    check(chunks.length === 40 && widest === 1, `src/big.ts: 40 one-line changes, not ${chunks.length} (widest ${widest} lines)`);
    check(textIn('.chg-file[data-path="src/big.ts"] .diffstat') === `+${add}−${del}` && add === 40 && del === 40, `src/big.ts shows +${add} −${del}, the list ${textIn('.chg-file[data-path="src/big.ts"] .diffstat')}`);
    // removed lines show their old numbers (the first change is line 10)
    out.oldNumber = textIn(".cm-lineNumbers .cm-diffStack", box);
    check(out.oldNumber === "10", `the first removed line's old number: ${out.oldNumber}`);
    // folds: 3 lines around changes; the one between lines 10 and 47 hides 30, ↓ 20 shows 20, a click all
    const foldLabels = () => [...box.querySelectorAll(".cm-diffFold .fold-all")].map((b) => b.textContent);
    out.folds = foldLabels().slice(0, 3);
    check(foldLabels()[0] === "6 unchanged lines" && foldLabels()[1] === "30 unchanged lines", `fold labels: ${foldLabels().slice(0, 2).join(", ")}`);
    const fold = [...box.querySelectorAll<HTMLElement>(".cm-diffFold")].find((f) => f.textContent?.startsWith("30 unchanged lines"));
    fold?.querySelector<HTMLElement>('[data-how="down"]')?.click();
    await sleep(200);
    const after = [...box.querySelectorAll<HTMLElement>(".cm-diffFold")].find((f) => f.textContent?.startsWith("10 unchanged lines"));
    check(after && !after.querySelector(".fold-step"), "↓ 20 leaves 10 unchanged lines, without steps");
    after?.querySelector<HTMLElement>(".fold-all")?.click();
    await sleep(200);
    const labels = foldLabels();
    check(!labels.includes("10 unchanged lines") && labels[0] === "6 unchanged lines", `a click on the count shows all its lines: ${labels.slice(0, 3)}`);
    // the colours, in dark and in light
    const line = box.querySelector(".cm-changedLine"), deleted = box.querySelector(".cm-deletedChunk");
    const colours = () => ({ add: line && getComputedStyle(line).backgroundColor, del: deleted && getComputedStyle(deleted).backgroundColor,
      addSoft: tokenColour("--diff-add-soft"), delSoft: tokenColour("--diff-del-soft") });
    const dark = colours();
    const theme = document.documentElement.dataset.theme;
    document.documentElement.dataset.theme = "light";
    await nextFrame();
    const light = colours();
    if (theme) document.documentElement.dataset.theme = theme; else delete document.documentElement.dataset.theme;
    out.colours = { dark, light };
    check(dark.add === dark.addSoft && dark.del === dark.delSoft && light.add === light.addSoft && light.del === light.delSoft && dark.add !== light.add,
      `diff-add-soft and diff-del-soft on changed lines in dark and light: ${JSON.stringify({ dark, light })}`);
    // keys: n and p, Alt+↓, [ and Esc
    const chg = document.querySelector<HTMLElement>(".chg")!;
    chg.focus();
    key(chg, "n");
    await sleep(300);
    out.afterN = document.querySelector(".chg-file.on")?.getAttribute("data-path");
    check(out.afterN === "src/folder_rules.rs", `n goes to the next file: ${out.afterN}`);
    key(chg, "p");
    await sleep(300);
    check(document.querySelector(".chg-file.on")?.getAttribute("data-path") === "src/big.ts", "p goes back");
    // a filter, cleared again: n and p still work
    const filter = document.querySelector<HTMLInputElement>(".chg-filter input")!;
    typeInto(filter, "big");
    await sleep(200);
    out.filtered = [[...document.querySelectorAll(".chg-file")].map((r) => r.getAttribute("data-path")).join(), textIn(".chg-sum .tot")];
    check((out.filtered as string[])[0] === "src/big.ts" && /1 of 9 files$/.test(textIn(".chg-sum .tot")), `the filter "big": ${out.filtered}`);
    typeInto(filter, "");
    await sleep(300);
    check(document.querySelectorAll(".chg-file").length === 9, "clearing the filter shows the 9 files again");
    key(chg, "n");
    await sleep(300);
    const nAfterClear = document.querySelector(".chg-file.on")?.getAttribute("data-path");
    key(chg, "p");
    await sleep(300);
    out.afterClear = [nAfterClear, document.querySelector(".chg-file.on")?.getAttribute("data-path")];
    check(nAfterClear === "src/folder_rules.rs" && (out.afterClear as string[])[1] === "src/big.ts", `n and p after the filter is cleared: ${out.afterClear}`);
    await sleep(2100); // the click's pin ends
    // the highlight follows the scroll. A scroll that isn't the wheel (the scrollbar dragged), 2 s after n and p: src/added.rs
    // (120 added lines) at the top
    const addedBox = document.querySelector<HTMLElement>('.chg-box[data-path="src/added.rs"]')!;
    diffs.scrollTop = addedBox.offsetTop + 10;
    await sleep(300);
    out.followsScrollbar = document.querySelector(".chg-file.on")?.getAttribute("data-path");
    check(out.followsScrollbar === "src/added.rs", `2 s after p, the highlight follows a scroll that isn't the wheel (the scrollbar) to src/added.rs: ${out.followsScrollbar}`);
    // the wheel's scroll, back to the top: the first file
    diffs.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true }));
    diffs.scrollTop = 0;
    await sleep(300);
    out.followsWheel = document.querySelector(".chg-file.on")?.getAttribute("data-path");
    check(out.followsWheel === "assets/logo.png", `the highlight follows the wheel's scroll to assets/logo.png: ${out.followsWheel}`);
    // within a click's 2 s: a click on a fold's arrows in a box keeps the pin, so a scroll that isn't the wheel leaves the
    // clicked file current; a press on the scrollbar (the diffs' own element) or the wheel ends it at once, and the
    // highlight follows the scroll without the view jumping back to the clicked file
    const onFile = () => document.querySelector(".chg-file.on")?.getAttribute("data-path");
    const bigRow = document.querySelector<HTMLElement>('.chg-file[data-path="src/big.ts"]')!;
    bigRow.click();
    await sleep(300);
    const arrow = box.querySelector<HTMLElement>(".cm-diffFold .fold-step") ?? box.querySelector<HTMLElement>(".cm-diffFold [data-how]");
    arrow?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true }));
    arrow?.click();
    await sleep(100);
    diffs.scrollTop = addedBox.offsetTop + 10;
    await sleep(300);
    out.pinAfterFold = onFile();
    check(arrow && out.pinAfterFold === "src/big.ts", `within 2 s of a click on src/big.ts, a click on a fold's arrows in its box keeps the pin: ${arrow ? out.pinAfterFold : "no fold arrows"}`);
    for (const [how, end] of [["scrollbar", () => diffs.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true }))],
      ["wheel", () => diffs.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true }))]] as const) {
      bigRow.click();
      await sleep(300);
      end();
      const to = addedBox.offsetTop + 10;
      diffs.scrollTop = to;
      await sleep(300);
      out[`within2s_${how}`] = [onFile(), Math.round(diffs.scrollTop - to)];
      check(onFile() === "src/added.rs" && Math.abs(diffs.scrollTop - to) <= 2,
        `within 2 s of a click on src/big.ts, the ${how} ends the pin: the highlight follows to src/added.rs and the view stays (${out[`within2s_${how}`]})`);
    }
    // Alt+↓ from src/big.ts at the top, as after the click
    diffs.scrollTop = box.offsetTop - 8;
    await sleep(300);
    const top0 = diffs.scrollTop;
    key(chg, "ArrowDown", { altKey: true });
    await sleep(700);
    out.altDown = Math.round(diffs.scrollTop - top0);
    check(diffs.scrollTop > top0, "Alt+↓ scrolls to the next change");
    key(chg, "[");
    await sleep(100);
    check(chg.classList.contains("list-folded"), "[ folds the file list");
    key(chg, "[");
    key(chg, "Escape");
    await sleep(300);
    check(window.location.hash === `#/task/${encodeURIComponent(card)}`, `Esc goes back to Card: ${window.location.hash}`);
    // Show changes in the Runs tab, and one run's changes
    const runsTab = await waitFor(() => [...document.querySelectorAll<HTMLElement>(".doc .tabs .tab")].find((t) => t.textContent?.startsWith("Runs")));
    runsTab?.click();
    const shows = await waitFor(() => { const s = document.querySelectorAll(".run-line a.btn"); return s.length === 2 ? s : null; });
    check(shows, "Show changes beside both runs");
    await open(`#/task/${card}/changes/run/${run1}`, () => (textIn(".chg-run .src").startsWith("Run by Backend Agent") ? document.querySelector(".chg-file") : null));
    out.run1 = [...document.querySelectorAll(".chg-file")].map((r) => r.getAttribute("data-path"));
    check((out.run1 as string[]).join() === "src/added.rs,src/big.ts", `run 1 shows only its commit's files: ${out.run1}`);
    check(document.querySelectorAll(".chg-commits li").length === 1, "run 1's one commit");
    await open(`#/task/${card}/changes/run/${run2}`, () => (document.querySelectorAll(".chg-file").length === 5 ? document.querySelector(".chg-file") : null));
    out.run2 = document.querySelectorAll(".chg-file").length;
    check(out.run2 === 5, `run 2 shows its 5 files, not ${out.run2}`);
    // each state
    await open(`#/task/${noBranch}/changes`, () => document.querySelector(".chg-empty"));
    out.noBranch = textIn(".chg-empty b");
    // the Changes tab has no count (GA-185: the Screenshots tab after it says None)
    const changesTab = [...document.querySelectorAll(".task-tabs .tab")].find((t) => t.textContent?.startsWith("Changes"));
    check(out.noBranch === "No changes yet" && !!changesTab && !changesTab.querySelector(".diffstat, .n"), `no branch: ${out.noBranch}`);
    await open(`#/task/${branchOnly}/changes`, () => document.querySelector(".chg-sum .src") && document.querySelector(".chg-file"));
    out.branchOnly = textIn(".chg-sum .src");
    check(out.branchOnly === "From branch gizai/kade-changes-branch (its worktree was removed)", `branch only: ${out.branchOnly}`);
    await open(`#/task/${merged}/changes`, () => (textIn(".chg-sum .src").startsWith("As merged") ? document.querySelector(".chg-file") : null));
    out.merged = textIn(".chg-sum .src");
    check(out.merged === "As merged into main (pull request #81)" && document.querySelectorAll(".chg-file").length === 2, `merged: ${out.merged}`);
    await open(`#/task/${none}/changes`, () => document.querySelector(".chg-empty"));
    out.none = [textIn(".chg-empty b"), textIn(".task-tabs .tab .n")];
    check(textIn(".chg-empty b") === "No changes" && textIn(".task-tabs .tab .n") === "No changes", `no changes: ${out.none}`);
  } else {
    // speed: from Card to the first screen of Changes, then scrolling the whole column
    for (const [name, id] of [["d2000", e2000], ["d15000", f15000]] as const) {
      await open(`#/task/${id}`, () => document.querySelector(".task-tabs .tab .diffstat"), 15000);
      const t0 = performance.now();
      document.querySelectorAll<HTMLElement>(".task-tabs .tab")[1].click();
      const shown = await waitFrames(firstScreen, 5000);
      const first = Math.round(performance.now() - t0);
      const diffs = document.querySelector<HTMLElement>(".chg-diffs");
      // scroll by 60 px a frame for 3 seconds, and time every frame
      const gaps: number[] = [];
      let last = performance.now();
      const end = last + 3000;
      while (diffs && performance.now() < end) {
        diffs.scrollTop += 60;
        await nextFrame();
        const now = performance.now();
        gaps.push(now - last);
        last = now;
      }
      gaps.sort((x, y) => x - y);
      const longest = Math.round(gaps[gaps.length - 1] ?? 0);
      const fps = Math.round((gaps.length * 1000) / gaps.reduce((n, g) => n + g, 0));
      const editors = document.querySelectorAll(".chg-box .cm-editor").length;
      out[name] = { files: document.querySelectorAll(".chg-file").length, firstScreenMs: first, longestFrameMs: longest, fps, editors, scrolled: diffs?.scrollTop };
      check(shown, `${name}: the first file shows`);
      check(first <= 300, `${name}: the first screen took ${first} ms (at most 300)`);
      check(longest <= 100 && fps >= 30, `${name}: scrolling stalled (longest frame ${longest} ms, ${fps} fps)`);
      check(editors > 3, `${name}: files load as they come into sight (${editors} editors)`);
    }
  }
  return { ok: errors.length === 0, errors, ...out };
}

// ---------- GA-185: a card's Screenshots tab (prep_screenshots' card) ----------
// GIZAI_SELFTEST_MODE=screenshots:<ids> on route task/<card>/screenshots, <ids> as prep_screenshots prints them: GFW-2,
// then its six runs, oldest first (the browser mode's fixtures give GFW-2 the same sets). Card | Changes | Screenshots
// with the newest round's 6; the sets newest first, each with its agent, answer, when and count, its commit and View the
// run, and its thumbnails with caption, size, theme and file name, drawn from blob: URLs; the four older runs folded, with
// what was left out, the preview that didn't start and the runs that took none, each with why; Not taken this time; one
// run's set at …/screenshots/<run>. The larger view from the fix's first picture: Fit | 100% (also 1), Previous and Next
// (also ← →), Compare (C) side by side and with the slider, paired by file name (Unchanged, New), and Open; Esc closes it
// and gives the focus back to the picture. Leaving the tab frees every blob: URL. Then the board's sign, only on the card
// in Review, which opens the tab. (The Inbox row's "6 screenshots" went with the Inbox, HT-13.)

/** The newest set's pictures (QA's pass), and the fix's under it: name, caption, format · size · theme, and its pairing
 *  with the build before it. */
const PASS_SHOTS = ["01-ac1-slider-filters-desktop-dark.png", "02-ac3-no-bikes-desktop-dark.png"];
const FIX_SHOTS = [
  ["01-product-list-desktop-dark.png", "Product list with the price slider below the menu", "Desktop · 1280 × 800 · Dark", "Changed"],
  ["02-slider-dragged-desktop-dark.png", "Slider dragged to € 400 to € 900: 12 bikes left", "Desktop · 1280 × 800 · Dark", "Changed"],
  ["03-product-list-mobile-dark.png", "Product list on a phone, the filters folded", "Mobile · 390 × 844 · Dark", "Unchanged"],
  ["04-product-list-desktop-light.png", "Product list with the price slider, light", "Desktop · 1280 × 800 · Light", "New"],
];

export async function screenshotsProbe(ids: string[]) {
  const [card, , , build] = ids;
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const settle = async () => { await nextFrame(); await nextFrame(); };
  const sets = () => [...document.querySelectorAll<HTMLElement>(".shots .shot-set")];
  const head = (set: Element | undefined) => ({
    who: textOf(set?.querySelector(".shot-head .who")), answer: textOf(set?.querySelector(".shot-head > .badge")),
    meta: textOf(set?.querySelector(".shot-head .meta")), commit: textOf(set?.querySelector(".shot-head .commit")),
    sum: textOf(set?.querySelector(".shot-head .sum")), viewRun: !!set && !!buttonByText(set, "View the run"),
  });
  const shotNames = (set: Element | undefined) => [...(set?.querySelectorAll(".shot") ?? [])].map((s) => s.getAttribute("data-shot"));
  const notes = (set: Element | undefined) => (set ? textsOf(".shot-note", set) : []);
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const tabOpen = () => waitFor(() => (location.hash === `#/task/${card}/screenshots` && sets().length === 2 ? true : null), 5000);

  // Card | Changes | Screenshots, the last with the newest round's count: the fix's 4 and QA's 2 after it
  check(await waitFor(() => (sets().length >= 2 ? true : null), 10000), "the Screenshots tab shows the card's sets");
  check(location.hash === `#/task/${card}/screenshots`, `the tab's route: ${location.hash}`);
  const ident = textOf(q(".crumbs b.mono"));
  const tabs = [...document.querySelectorAll(".task-tabs .tab")];
  out.tabs = tabs.map((t) => textOf(t));
  check(tabs.length === 3 && textOf(tabs[0]) === "Card" && textOf(tabs[1]).startsWith("Changes") && textOf(tabs[2]).startsWith("Screenshots"),
    `Card | Changes | Screenshots: ${JSON.stringify(out.tabs)}`);
  check(tabs[2]?.getAttribute("aria-selected") === "true" && textOf(tabs[2]?.querySelector(".n")) === "6",
    `the Screenshots tab is open with the newest round's 6: ${textOf(tabs[2])}`);

  // the two newest sets: QA's pass, then the fix with its pairing to the build before it
  const [pass, fix] = sets();
  const ph = head(pass), fh = head(fix);
  out.sets = [ph, fh];
  check(ph.who === "QA Agent" && ph.answer === "QA passed" && / · 2 screenshots$/.test(ph.meta) && /^[0-9a-f]{7}$/.test(ph.commit) && ph.viewRun && !ph.sum
    && same(shotNames(pass), PASS_SHOTS) && notes(pass).length === 0, `the newest set, QA's pass: ${JSON.stringify(ph)} ${shotNames(pass)}`);
  check(fh.who === "Frontend Agent" && fh.answer === "Ready for testing" && / · 4 screenshots$/.test(fh.meta) && /^[0-9a-f]{7}$/.test(fh.commit) && fh.viewRun
    && fh.sum === "2 changed, 1 unchanged, 1 new", `the fix under it: ${JSON.stringify(fh)}`);
  check(same(notes(fix), ["Not taken this time: 04-filters-open-mobile-dark.png."]), `the fix's note: ${JSON.stringify(notes(fix))}`);
  const thumbs = [...(fix?.querySelectorAll<HTMLElement>(".shot") ?? [])];
  out.thumbs = thumbs.map((t) => [textOf(t.querySelector(".shot-cap")), textOf(t.querySelector(".shot-meta")), textOf(t.querySelector(".shot-file"))]);
  check(thumbs.length === 4 && FIX_SHOTS.every(([name, caption, meta, pairing], k) => {
    const t = thumbs[k];
    return t?.getAttribute("data-shot") === name && textOf(t.querySelector(".shot-cap")) === caption && textOf(t.querySelector(".shot-file")) === name
      && textOf(t.querySelector(".shot-meta")) === meta + pairing && textOf(t.querySelector(".shot-meta .badge")) === pairing;
  }), `the fix's thumbnails (caption, format · size · theme, pairing, file name): ${JSON.stringify(out.thumbs)}`);
  // each picture from a blob: URL, once it comes near the screen
  for (const t of thumbs) t.scrollIntoView({ block: "nearest" });
  const imgs = () => [...document.querySelectorAll<HTMLImageElement>(".shot-set .shot img")];
  const drawn = await waitFor(() => (imgs().length === 6 && imgs().every((i) => i.complete && i.naturalWidth > 0 && i.src.startsWith("blob:")) ? true : null), 8000);
  out.blobUrls = shotUrlCount();
  check(drawn && shotUrlCount() === 6, `the six pictures drawn from blob: URLs (${imgs().length} pictures, ${shotUrlCount()} URLs)`);
  pass?.scrollIntoView({ block: "nearest" });

  // the older runs, folded; open: QA's failure, the build (2 files left out), the run whose preview didn't start and the
  // question (no screen changed)
  const older = q<HTMLButtonElement>(".shots-older");
  out.older = textOf(older);
  check(older?.getAttribute("aria-expanded") === "false" && textOf(older.querySelector("b")) === "4 older runs"
    && textOf(older.querySelector(".faint")) === "Yesterday and 2 days ago: 2 sets of screenshots and 2 runs that took none", `the four older runs, folded: ${out.older}`);
  older?.click();
  check(await waitFor(() => (sets().length === 6 && older?.getAttribute("aria-expanded") === "true" ? true : null), 3000), `the older runs open: ${sets().length} sets`);
  const [, , failed, built, stopped, asked] = sets();
  out.olderSets = [failed, built, stopped, asked].map((s) => ({ ...head(s), shots: shotNames(s).length, notes: notes(s) }));
  check(head(failed).who === "QA Agent" && head(failed).answer === "QA failed" && shotNames(failed).length === 1, "QA's failure, with 1 picture");
  check(head(built).answer === "Ready for testing" && shotNames(built).length === 4 && same(notes(built),
    ["Left out 2: notes.txt isn’t a PNG, JPEG or WebP image; 05-product-list-full-desktop-dark.png is over 16,384 pixels high."]), "the build: 4 pictures, and what was left out and why");
  check(head(stopped).answer === "Stopped at the time limit" && / · no screenshots$/.test(head(stopped).meta) && same(notes(stopped),
    ["The preview didn’t start: it didn’t answer on port 47130 in 120 s, so the agent took none. Its last lines are in the run."]), "the run whose preview didn't start, and why");
  check(head(asked).answer === "Needs a decision" && same(notes(asked), ["No screen changed, the agent says, so it took none."]), "the question, which took none, and why");
  older?.click();
  await waitFor(() => (sets().length === 2 ? true : null), 3000);

  // one run's set: #/task/<card>/screenshots/<run>, and Show every run
  location.hash = `#/task/${card}/screenshots/${build}`;
  const one = await waitFor(() => (q(".shots-one") && sets().length === 1 ? sets()[0] : null), 3000);
  check(one && shotNames(one).length === 4 && notes(one).length === 1 && textOf(q(".shots-one")) === "One run’s screenshots. Show every run",
    `one run's set: ${textOf(q(".shots-one"))}, ${sets().length} sets`);
  q<HTMLAnchorElement>(".shots-one a")?.click();
  check(await tabOpen(), `Show every run: ${location.hash}`);

  // the larger view, from the fix's first picture
  const opener = sets()[1]?.querySelector<HTMLElement>(`.shot[data-shot="${FIX_SHOTS[0][0]}"]`) ?? null;
  opener?.focus();
  opener?.click();
  const dialog = await waitFor(() => q<HTMLElement>(".shot-view[role=dialog]"), 3000);
  await settle();
  const count = () => textOf(q(".shot-view .sv-count"));
  const caption = () => textOf(q(".shot-view .sv-cap b"));
  const badge = () => textOf(q(".shot-view .sv-meta .badge"));
  const pair = () => textOf(q(".shot-view .sv-pair"));
  const seg = (label: string) => textsOf(`.shot-view [aria-label="${label}"] button[aria-pressed="true"]`);
  const compare = () => q<HTMLButtonElement>(".shot-view .sv-cmp button");
  const pictures = () => waitFor(() => {
    const i = [...document.querySelectorAll<HTMLImageElement>(".shot-view img.sv-pic")];
    return i.length > 0 && i.every((x) => x.complete && x.naturalWidth > 0 && x.src.startsWith("blob:")) ? i.length : null;
  }, 5000);
  const press = async (k: string, el: Element | null = dialog) => { if (el) key(el, k); await settle(); };
  if (!dialog) {
    errors.push("a click on a picture opens the larger view");
    return { ok: false, errors, ...out };
  }
  check(document.activeElement === dialog, `the larger view takes the focus (${document.activeElement?.className})`);
  check(count() === "1 of 4" && caption() === FIX_SHOTS[0][1] && dialog.getAttribute("aria-label") === `Screenshot 1 of 4: ${FIX_SHOTS[0][1]}` && badge() === "Changed"
    && textOf(q(".shot-view .sv-meta .shot-file")) === FIX_SHOTS[0][0], `the picture clicked, its caption in the foot: ${count()}, ${caption()}, ${badge()}`);
  check(await pictures(), "the larger view draws the picture from a blob: URL");
  check(same(seg("Size"), ["Fit"]) && !q(".shot-view .sv-nav.prev") && q(".shot-view .sv-nav.next") && buttonByText(dialog, "Open"),
    `Fit, Next without Previous, and Open: ${JSON.stringify(seg("Size"))}`);
  // Fit | 100%: 1 switches, and so do the buttons
  await press("1");
  const full = same(seg("Size"), ["100%"]) && !!q(".shot-view .sv-scroll");
  await press("1");
  const fitted = same(seg("Size"), ["Fit"]) && !q(".shot-view .sv-scroll");
  buttonByText(dialog, "100%")?.click();
  await settle();
  const fullByClick = same(seg("Size"), ["100%"]);
  buttonByText(dialog, "Fit")?.click();
  await settle();
  check(full && fitted && fullByClick && same(seg("Size"), ["Fit"]), `Fit | 100%, by 1 and by a click: ${full} ${fitted} ${fullByClick}`);
  // Previous and Next, and ← →
  await press("ArrowRight");
  const second = count() === "2 of 4" && caption() === FIX_SHOTS[1][1] && !!q(".shot-view .sv-nav.prev");
  q<HTMLElement>(".shot-view .sv-nav.next")?.click();
  await settle();
  const third = count() === "3 of 4";
  q<HTMLElement>(".shot-view .sv-nav.prev")?.click();
  await settle();
  await press("ArrowLeft");
  const first = count() === "1 of 4";
  await press("ArrowLeft");
  check(second && third && first && count() === "1 of 4", `→, Next, Previous and ←, and ← stays on the first: ${second} ${third} ${first} ${count()}`);
  // Compare with the run before on a changed picture: side by side, then with the slider
  await press("ArrowRight");
  check(compare() && !compare()!.disabled && compare()!.getAttribute("aria-pressed") === "false", "Compare is on offer for a changed picture");
  await press("c");
  out.side = textsOf(".shot-view .sv-side .sv-pane figcaption .badge");
  check(compare()?.getAttribute("aria-pressed") === "true" && same(seg("How to compare"), ["Side by side"]) && same(out.side, ["The run before", "This run"]),
    `C: side by side, the run before and this run: ${JSON.stringify(out.side)}`);
  check(pair() === "Paired by file name with the run before’s picture, captioned “Slider dragged to € 400 to € 900: 12 bikes”.", `paired by file name: ${pair()}`);
  check((await pictures()) === 2, "both pictures drawn side by side");
  buttonByText(dialog, "Slider")?.click();
  await settle();
  const grip = q<HTMLElement>(".shot-view .sv-slider [role=slider]");
  const middle = grip?.getAttribute("aria-valuenow");
  grip?.focus();
  await press("ArrowRight", grip);
  const moved = grip?.getAttribute("aria-valuenow");
  await press("End", grip);
  check(same(seg("How to compare"), ["Slider"]) && middle === "50" && moved === "52" && grip?.getAttribute("aria-valuenow") === "100" && count() === "2 of 4",
    `the slider: its line at ${middle}, → ${moved}, End ${grip?.getAttribute("aria-valuenow")}, the picture stays: ${count()}`);
  // → in Compare goes to the next pair: the same picture as the run before; after it only a new one, so → stays
  dialog.focus();
  await press("ArrowRight");
  check(count() === "3 of 4" && pair() === "Unchanged: the same picture as the run before" && badge() === "Unchanged", `→ in Compare, an unchanged pair: ${count()}, ${pair()}`);
  await press("ArrowRight");
  check(count() === "3 of 4" && !q(".shot-view .sv-nav.next"), `→ in Compare stops at the last pair: ${count()}`);
  await press("c");
  check(compare()?.getAttribute("aria-pressed") === "false" && same(seg("Size"), ["Fit"]), "C again: Compare off");
  await press("ArrowRight");
  const [newName, newCaption, newMeta] = FIX_SHOTS[3];
  check(count() === "4 of 4" && caption() === newCaption && badge() === "New" && textOf(q(".shot-view .sv-meta")).startsWith(newMeta) && compare()?.disabled
    && compare()?.title === `New in this run: the run before has no ${newName}` && !q(".shot-view .sv-nav.next"),
    `the new picture: ${count()}, ${textOf(q(".shot-view .sv-meta"))}, Compare: ${compare()?.title}`);
  // Esc closes it, and the focus goes back to the picture it opened from
  await press("Escape");
  const closed = await waitFor(() => (q(".shot-view") ? null : true), 2000);
  await settle();
  check(closed && document.activeElement === opener, `Esc closes the larger view and gives the focus back to the picture (${document.activeElement?.getAttribute("data-shot")})`);

  // leaving the tab frees every blob: URL
  location.hash = `#/task/${card}`;
  check(await waitFor(() => (!q(".shots") && shotUrlCount() === 0 ? true : null), 3000), `leaving the tab frees every blob: URL (${shotUrlCount()} left)`);

  // the board's sign: only on the card in Review, "6"; a click opens the tab
  await showTasks("board");
  const signs = await waitFor(() => { const s = [...document.querySelectorAll<HTMLElement>("[data-card] .shot-sign")]; return s.length ? s : null; }, 5000);
  const sign = q<HTMLElement>(`[data-card="${ident}"] .shot-sign`);
  out.signs = (signs ?? []).map((s) => `${s.closest("[data-card]")?.getAttribute("data-card")}: ${textOf(s)}`);
  check(signs?.length === 1 && sign && textOf(sign) === "6" && sign.getAttribute("aria-label") === "6 screenshots: open the Screenshots tab"
    && sign.closest(".col")?.getAttribute("data-col") === "Review", `the board's sign, only on ${ident} in Review: ${JSON.stringify(out.signs)}`);
  sign?.click();
  check(await tabOpen(), `the board's sign opens the Screenshots tab: ${location.hash}`);
  restoreView();
  return { ok: errors.length === 0, errors, ...out };
}

// ---------- the terminal (GA-135, TF0) ----------
// GIZAI_SELFTEST_MODE=terminal:<folder> on route terminal (scripts/ui-test.sh, with /bin/sh as the shell and a scratch
// home folder): New terminal in <folder> (a card's worktree, by its identifier in the picker), then typing, leaving and
// coming back, 5,000 lines of scrollback, the colours and the font following the theme and Settings → Appearance at once,
// Gizai's keys reaching the shell, find, copy and paste, a second place taking the view (Show here), WebGL and the DOM
// renderer drawing the same screen (WebGL forced off, then its context lost), and yes for 10 s with Ctrl+C. GA-136 (TF1):
// Edit anyway for a card that isn't pinned to you, the sidebar's row, the tab and the top bar, + after the tabs, exit, and
// the sidebar's New terminal once every terminal is closed.

/** Every line of the terminal's buffer (scrollback and screen), or only the lines on screen. */
function termLines(term: Terminal, onScreen = false): string[] {
  const b = term.buffer.active;
  const [from, to] = onScreen ? [b.viewportY, b.viewportY + term.rows] : [0, b.length];
  const out: string[] = [];
  for (let i = from; i < to; i++) out.push(b.getLine(i)?.translateToString(true) ?? "");
  return out;
}

/** A key as the web view sends it to xterm.js's text field: keydown, then keypress when keydown didn't take it. */
function termKeyEvent(type: "keydown" | "keypress", init: { key: string; code: string; keyCode: number; charCode?: number; ctrlKey?: boolean; shiftKey?: boolean; altKey?: boolean }) {
  const e = new KeyboardEvent(type, { bubbles: true, cancelable: true, ...init });
  const want: Record<string, number> = { keyCode: init.keyCode, which: init.keyCode, charCode: init.charCode ?? 0 };
  for (const k of Object.keys(want)) if ((e as unknown as Record<string, number>)[k] !== want[k]) Object.defineProperty(e, k, { get: () => want[k] });
  return e;
}
function termType(term: Terminal, text: string) {
  const ta = term.textarea;
  if (!ta) return;
  for (const ch of text) {
    const enter = ch === "\r";
    const upper = ch.toUpperCase();
    const keyCode = enter ? 13 : ch === " " ? 32 : ch === "-" ? 189 : ch === ";" ? 186 : ch === "'" ? 222 : upper.charCodeAt(0);
    const code = enter ? "Enter" : ch === " " ? "Space" : ch === "-" ? "Minus" : ch === ";" ? "Semicolon" : ch === "'" ? "Quote" : /\d/.test(ch) ? `Digit${ch}` : `Key${upper}`;
    const down = termKeyEvent("keydown", { key: enter ? "Enter" : ch, code, keyCode });
    ta.dispatchEvent(down);
    if (!down.defaultPrevented && !enter) ta.dispatchEvent(termKeyEvent("keypress", { key: ch, code, keyCode: ch.charCodeAt(0), charCode: ch.charCodeAt(0) }));
  }
}
const termCtrl = (term: Terminal, letter: string, more: { shiftKey?: boolean } = {}) => {
  const e = termKeyEvent("keydown", { key: more.shiftKey ? letter.toUpperCase() : letter, code: `Key${letter.toUpperCase()}`, keyCode: letter.toUpperCase().charCodeAt(0), ctrlKey: true, ...more });
  term.textarea?.dispatchEvent(e);
  return e;
};
/** The height of one of the terminal's rows in CSS pixels: its screen's height over its rows. */
const termRowHeight = (term: Terminal) => (term.element?.querySelector(".xterm-screen")?.getBoundingClientRect().height ?? 0) / term.rows;
/** The rows the DOM renderer drew, as text. */
const domRows = (host: HTMLElement) => [...host.querySelectorAll(".xterm-rows > div")].map((r) => (r.textContent ?? "").replace(/ /g, " ").trimEnd());

export async function terminalProbe(folder: string) {
  // GA-137: MODE=terminal:panel-a:<card> and terminal:panel-b:<card> run the Editor's terminal panel's probe instead
  const panel = /^panel-([ab]):(.+)$/.exec(folder);
  if (panel) return terminalPanelProbe(panel[1] as "a" | "b", panel[2] ?? "");
  // GA-146: MODE=terminal:picker runs the folder picker's probe instead
  if (folder === "picker") return pickerProbe();
  // GA-151: MODE=terminal:rows runs the probe of the sidebar's Editor rows instead
  if (folder === "rows") return editorRowsProbe();
  // GA-157: MODE=terminal:order-a and terminal:order-b run the probe of the Editor list's order, before and after a restart
  if (folder === "order-a" || folder === "order-b") return editorOrderProbe(folder === "order-a" ? "a" : "b");
  // GA-278: MODE=terminal:chat-a and terminal:chat-b run the probe of the Chat's terminal panel, before and after a restart
  if (folder === "chat-a" || folder === "chat-b") return chatTerminalProbe(folder === "chat-a" ? "a" : "b");
  // GA-279: MODE=terminal:chat-run runs the probe of Open in terminal under a Chief answer
  if (folder === "chat-run") return chatRunProbe();
  // GA-297: MODE=terminal:chat-cards-a and terminal:chat-cards-b run the probe of the Card tab beside the chat, before and after a restart
  if (folder === "chat-cards-a" || folder === "chat-cards-b") return chatCardsProbe(folder === "chat-cards-a" ? "a" : "b");
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });

  // 1. #/terminal: New terminal, the picker titled "New terminal in", the folder
  window.location.hash = "#/terminal";
  const newBtn = await waitFor(() => q<HTMLButtonElement>(".term-new"));
  if (!newBtn) { errors.push("no New terminal on #/terminal"); return done(); }
  newBtn.click();
  const picker = await waitFor(() => q('.ed-picker[aria-label="New terminal in"]'));
  check(picker?.querySelector(".ed-picker-title")?.textContent === "New terminal in", "the picker is titled New terminal in");
  const opt = await waitFor(() => [...(picker?.querySelectorAll<HTMLElement>(".opt") ?? [])].find((o) => o.querySelector(".card-id")?.textContent === folder || o.querySelector(".label")?.textContent === folder), 8000);
  if (!opt) { errors.push(`${folder} isn't in the picker`); return done(); }
  opt.click();
  // GA-136: a card that isn't pinned to you asks first, under its row, with Edit anyway
  const notYours = await waitFor(() => picker?.querySelector<HTMLElement>(".ed-confirm") ?? null, 3000);
  out.asked = notYours?.querySelector(".grow")?.textContent ?? null;
  check(notYours && new RegExp(`^${folder} (is .+'s card|isn't assigned to anyone): a shell there can change its files, as an edit can\\.$`).test(String(out.asked)),
    `a card that isn't pinned to you asks first (${out.asked})`);
  if (notYours) buttonByText(notYours, "Edit anyway")?.click();
  const id = await waitFor(() => { const m = /^#\/terminal\/(.+)$/.exec(window.location.hash); return m ? decodeURIComponent(m[1] ?? "") : null; }, 10000);
  if (!id) { errors.push(`no terminal opened: ${q(".ed-bar.failed")?.textContent ?? "no error shown"}`); return done(); }
  const first = await waitFor(() => { const v = probeView(id); return v && v.renderer !== "none" && v.term.element?.isConnected ? v : null; }, 10000);
  if (!first) { errors.push("the terminal's view didn't show on its page"); return done(); }
  const term = first.term;
  out.size = `${term.cols} × ${term.rows}`;
  check(term.cols > 80 && term.rows > 24, `the view fits its page, not 80 × 24 (${term.cols} × ${term.rows})`);
  out.row = Math.round(termRowHeight(term) * 100) / 100;
  check(Math.abs(termRowHeight(term) - 20) < 0.5, `a row is the code's 20px line (${out.row}px)`);
  check(term.options.scrollback === 5000 && term.options.cursorBlink === false, "5,000 lines of scrollback and a cursor that doesn't blink");
  check(document.activeElement === term.textarea, "the terminal has the focus on its page");
  // GA-136 (TF1): the sidebar's Terminal, between Projects and Editor, has its row (the card's identifier in mono), selected;
  // the page has the folder's tab and the top bar says the shell and the size
  const sections = [...document.querySelectorAll<HTMLElement>(".side .nav-section")].map((s) => s.getAttribute("aria-label") ?? s.querySelector(".nav-label")?.firstChild?.textContent?.trim() ?? "");
  out.sections = sections;
  const placeOf = (name: string) => sections.indexOf(name);
  check(placeOf("Projects") >= 0 && placeOf("Terminal") === placeOf("Projects") + 1 && placeOf("Editor") === placeOf("Terminal") + 1, `the sidebar's Terminal sits between Projects and Editor (${sections.join(", ")})`);
  const sideRow = await waitFor(() => q<HTMLAnchorElement>(`.side [aria-label="Terminal"] a[data-term="${CSS.escape(id)}"]`), 3000);
  out.row = { id: sideRow?.querySelector(".card-id")?.textContent, title: sideRow?.querySelector(".faint")?.textContent, on: sideRow?.classList.contains("on"), tip: sideRow?.title };
  check(sideRow && sideRow.querySelector(".card-id")?.textContent === folder && sideRow.classList.contains("on") && !!q(".term-where .path") && getComputedStyle(sideRow.querySelector(".card-id")!).fontFamily === getComputedStyle(q(".term-where .path")!).fontFamily
      && getComputedStyle(sideRow.querySelector(".card-id")!).fontFamily !== getComputedStyle(sideRow).fontFamily,
    `the terminal has its row in the sidebar, the card's identifier in mono, selected (${JSON.stringify(out.row)})`);
  const pageTab = q(`.term-tabs [role=tab][data-term="${CSS.escape(id)}"]`);
  // GA-295 (design/islands-settings: A terminal's own page): the tabs are the island's header, size-island-head (40) high
  check(pageTab?.getAttribute("aria-selected") === "true" && Math.round(q(".term-page > .term-tabs")?.getBoundingClientRect().height ?? 0) === 40, `the page has the folder's tab, selected, in its island's 40px header (${q(".term-page > .term-tabs")?.getBoundingClientRect().height})`);
  await sleep(200);
  out.where = q(".term-where")?.textContent;
  check(out.where === `${q(".term-where .path")?.textContent}·sh·${term.cols} × ${term.rows}`, `the top bar says the folder, the shell and its size (${out.where})`);
  await waitFor(() => termLines(term).some((l) => l.trim()), 10000); // the prompt
  await sleep(300);

  // 2. typing echo gizai-probe shows it
  termType(term, "echo gizai-probe\r");
  out.echo = !!(await waitFor(() => termLines(term).some((l) => l.trim() === "gizai-probe"), 5000));
  check(out.echo, `echo gizai-probe didn't print (screen: ${JSON.stringify(termLines(term, true).filter(Boolean).slice(-4))})`);

  // 3. leave the page and come back: the same view, with what it printed meanwhile; off screen it holds no WebGL context
  termType(term, "sleep 1; echo printed-while-away\r");
  await sleep(150);
  window.location.hash = "#/tasks";
  await waitFor(() => (probeView(id)?.renderer === "none" ? true : null), 3000);
  check(probeView(id)?.renderer === "none" && !first.host.isConnected, "the view leaves the screen with the page (and its WebGL context with it)");
  await sleep(1800);
  window.location.hash = `#/terminal/${encodeURIComponent(id)}`;
  const back = await waitFor(() => { const v = probeView(id); return v && v.renderer !== "none" && v.term.element?.isConnected ? v : null; }, 5000);
  check(back?.term === term && q(".term-place .xterm") === term.element, "coming back shows the same terminal");
  out.away = termLines(term).some((l) => l.trim() === "printed-while-away") && termLines(term).some((l) => l.trim() === "gizai-probe");
  check(out.away, "what it printed while the page was left, and what it printed before, are there");

  // 4. 5,000 lines of scrollback
  termType(term, "seq 1 6000\r");
  await waitFor(() => termLines(term, true).some((l) => l.trim() === "6000"), 8000);
  out.scrollback = term.buffer.active.length - term.rows;
  check(out.scrollback === 5000, `5,000 lines of scrollback kept (${out.scrollback})`);

  // 5. the colours are the term-* tokens and follow the theme at once; the font follows Settings → Appearance
  const css = () => getComputedStyle(document.documentElement);
  const tok = (n: string) => css().getPropertyValue(`--${n}`).trim();
  const before = getAppearance();
  check(term.options.theme?.background === tok("term-bg") && term.options.theme?.red === tok("term-red") && term.options.theme?.cyan === tok("term-cyan"),
    `the colours are the term-* tokens (${term.options.theme?.background} on ${tok("term-bg")})`);
  setAppearance({ theme: before.theme === "dark" ? "light" : "dark" }, false);
  out.themed = term.options.theme?.background === tok("term-bg") && term.options.theme?.foreground === tok("term-fg") && term.options.theme?.blue === tok("term-blue");
  check(out.themed, `switching the theme recolours the terminal at once (${term.options.theme?.background}, wanted ${tok("term-bg")})`);
  const cols = term.cols;
  setAppearance({ font: "jetbrains-mono", ui: 15.5 }, false);
  out.refont = !!(await waitFor(() => (String(term.options.fontFamily).includes("JetBrains Mono") && term.options.fontSize === 14.5 ? true : null), 3000));
  await sleep(100);
  check(out.refont && term.cols < cols, `Settings → Appearance refonts the terminal and it fits again (${term.options.fontFamily} ${term.options.fontSize}px, ${cols} → ${term.cols} columns)`);
  out.row_grown = Math.round(termRowHeight(term) * 100) / 100;
  check(Math.abs(termRowHeight(term) - 14.5 * 1.6) <= 1, `the rows grow with the text, 1.6 times its size (${out.row_grown}px at 14.5px)`);
  setAppearance(before, false);
  await waitFor(() => (term.options.fontSize === 12.5 ? true : null), 3000);

  // 6. Ctrl+K, Ctrl+W, Ctrl+P, Ctrl+B, n, t and d go to the shell and do nothing in Gizai
  const typed: string[] = [];
  const sub = term.onData((d) => typed.push(d));
  const html = document.documentElement;
  const look = `${html.dataset.theme}/${html.dataset.density ?? ""}`;
  term.focus();
  for (const k of ["k", "w", "p", "b"]) termCtrl(term, k);
  termType(term, "ntd");
  await sleep(300);
  out.keys = JSON.stringify(typed.join(""));
  check(typed.join("") === "\x0b\x17\x10\x02ntd", `Gizai's keys reach the shell (${out.keys})`);
  check(!q(".pal") && !q(".drawer") && `${html.dataset.theme}/${html.dataset.density ?? ""}` === look && window.location.hash.startsWith("#/terminal/"),
    "Ctrl+K, n, t and d do nothing in Gizai while the terminal has the focus");
  term.input("\x05\x15", true); // the line empty again

  // 7. find (Ctrl+Shift+F; Cmd+F on macOS): a box at the top right, the terminal keeps its size. seq pushed the first
  // gizai-probe out of the 5,000 lines, so it is printed again
  termType(term, "echo gizai-probe\r");
  await waitFor(() => termLines(term, true).some((l) => l.trim() === "gizai-probe"), 3000);
  const size = `${term.cols} × ${term.rows}`;
  if (isMac()) term.textarea?.dispatchEvent(termKeyEvent("keydown", { key: "f", code: "KeyF", keyCode: 70 }));
  else termCtrl(term, "f", { shiftKey: true });
  const findBox = await waitFor(() => q<HTMLInputElement>(".term-find input"), 2000);
  check(findBox && document.activeElement === findBox, "Ctrl+Shift+F opens find with the focus in its box");
  if (findBox) {
    typeInto(findBox, "gizai-probe");
    out.find = (await waitFor(() => { const t = q(".term-find .count")?.textContent ?? ""; return /^\d+ of \d+$/.test(t) ? t : null; }, 3000)) ?? q(".term-find .count")?.textContent;
    check(/^\d+ of \d+$/.test(String(out.find)), `find counts the matches (${out.find})`);
    check(`${term.cols} × ${term.rows}` === size, "the terminal keeps its size while find shows");
    findBox.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, bubbles: true, cancelable: true }));
    await sleep(100);
    check(!q(".term-find") && document.activeElement === term.textarea, "Escape closes find and gives the terminal the focus");
  }

  // 8. copy and paste with the keys of the system (Ctrl+Shift+C and Ctrl+Shift+V on Linux, through the clipboard plugin)
  const at = termLines(term).findIndex((l) => l.trim() === "gizai-probe");
  term.select(0, at, "gizai-probe".length);
  typed.length = 0;
  if (!isMac()) {
    termCtrl(term, "c", { shiftKey: true });
    await sleep(200);
    const clip = await readClipboardText().catch((e) => `(${e})`);
    out.copied = clip;
    termCtrl(term, "v", { shiftKey: true });
    await sleep(400);
    out.pasted = JSON.stringify(typed.join(""));
    // a headless cage may have no clipboard to read: then only that nothing else was sent
    if (clip === "gizai-probe") check(typed.join("").includes("gizai-probe"), `Ctrl+Shift+V pastes what Ctrl+Shift+C copied (${out.pasted})`);
    else check(!typed.join("").includes("\x16") && !typed.join("").includes("\x03"), `Ctrl+Shift+C and V send no ^C or ^V to the shell (${out.pasted})`);
  }
  term.clearSelection();
  term.input("\x05\x15", true);
  sub.dispose();

  // 9. a second place asks for the view: it moves there, and the page says where it is with Show here
  const session = (await terminalList()).find((s) => s.id === id);
  const box = document.createElement("div");
  box.style.cssText = "position:fixed;right:0;bottom:0;width:520px;height:240px;display:flex;flex-direction:column;z-index:100";
  document.body.appendChild(box);
  const root = createRoot(box);
  root.render(createElement(TerminalView, { id, place: { kind: "panel", folder: session?.folder ?? "" } }));
  const moved = await waitFor(() => (box.contains(term.element ?? null) ? true : null), 3000);
  const pageAway = q(".term-page .term-away");
  out.awayText = pageAway?.textContent;
  check(moved && pageAway && buttonByText(pageAway, "Show here") && /is in .+'s Editor\.Show here$/.test(pageAway.textContent ?? ""),
    `the second place shows it, the page says where it is with Show here (${pageAway?.textContent})`);
  await sleep(150);
  out.panelSize = `${term.cols} × ${term.rows}`;
  check(term.rows >= 11, `it fits the other place in 20px rows: 11 in its 240px, less 8px above and below (${out.panelSize})`);
  if (pageAway) buttonByText(pageAway, "Show here")?.click();
  const home = await waitFor(() => (q(".term-page .term-place")?.contains(term.element ?? null) ? true : null), 3000);
  check(home && /is on its own page\.Show here$/.test(box.querySelector(".term-away")?.textContent ?? ""), "Show here moves it back, and the other place says it is on its own page");
  root.unmount();
  box.remove();
  await sleep(150);
  check(q(".term-page .term-place")?.contains(term.element ?? null), "the page keeps it when the other place goes");

  // 10. WebGL where a hardware WebGL2 context exists; the DOM renderer draws the same screen when it is off or lost
  out.webgl2 = hardwareWebgl2();
  await waitFor(() => (probeView(id)?.renderer === (out.webgl2 ? "webgl" : "dom") ? true : null), 2000);
  out.renderer = probeView(id)?.renderer;
  check(out.renderer === (out.webgl2 ? "webgl" : "dom"), `WebGL draws where hardware WebGL2 exists (webgl2 ${out.webgl2}, drawn by ${out.renderer})`);
  if (out.webgl2) check(first.host.querySelector(".xterm-screen canvas:not(.xterm-link-layer)"), "WebGL draws on a canvas");
  const screen = termLines(term, true).map((l) => l.trimEnd());
  setWebglAllowed(false);
  const dom = await waitFor(() => { const rows = domRows(first.host); return probeView(id)?.renderer === "dom" && rows.length === term.rows ? rows : null; }, 3000);
  check(dom && JSON.stringify(dom) === JSON.stringify(screen), "with WebGL off the DOM renderer draws the same screen");
  setWebglAllowed(true);
  if (out.webgl2) {
    await waitFor(() => (probeView(id)?.renderer === "webgl" ? true : null), 2000);
    const canvas = first.host.querySelector<HTMLCanvasElement>(".xterm-screen canvas:not(.xterm-link-layer)"); // not the links' 2D layer
    canvas?.getContext("webgl2")?.getExtension("WEBGL_lose_context")?.loseContext();
    const lost = await waitFor(() => { const rows = domRows(first.host); return probeView(id)?.renderer === "dom" && rows.length === term.rows ? rows : null; }, 6000);
    check(lost && JSON.stringify(lost) === JSON.stringify(termLines(term, true).map((l) => l.trimEnd())), "after the WebGL context is lost the DOM renderer draws the same screen");
    // WebGL again (as the next time the view shows), so yes runs on the renderer people get
    setWebglAllowed(false);
    setWebglAllowed(true);
    await waitFor(() => (probeView(id)?.renderer === "webgl" ? true : null), 2000);
  }

  // 11. yes for 10 s: the window keeps drawing, and Ctrl+C stops it within a second
  termType(term, "yes\r");
  let frames = 0, gap = 0, last = performance.now(), going = true, parsed = performance.now();
  const tick = () => { const now = performance.now(); gap = Math.max(gap, now - last); last = now; frames += 1; if (going) requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  const ws = term.onWriteParsed(() => { parsed = performance.now(); });
  await sleep(10000);
  going = false;
  out.yes = { frames, longestFrameMs: Math.round(gap), screen: termLines(term, true).filter((l) => l === "y").length, renderer: probeView(id)?.renderer };
  check(frames >= 100 && gap < 1000, `the window kept drawing while yes ran (${frames} frames in 10 s, the longest ${Math.round(gap)} ms)`);
  check((out.yes as { screen: number }).screen > term.rows / 2, "yes filled the screen");
  const stop = performance.now();
  termCtrl(term, "c");
  await waitFor(() => (performance.now() - parsed > 400 ? true : null), 5000);
  out.stoppedMs = Math.round(parsed - stop);
  check(Number(out.stoppedMs) < 1000, `Ctrl+C stopped yes within a second (${out.stoppedMs} ms)`);
  ws.dispose();
  termType(term, "echo after-yes\r");
  check(await waitFor(() => termLines(term, true).some((l) => l.trim() === "after-yes"), 4000), "the shell answers after yes");

  // 12. GA-136 (TF1): + after the tabs starts another terminal in the folder, without a picker; `exit` (code 0) closes it:
  // its tab and its sidebar row go, and the page shows the tab next to it again
  q<HTMLButtonElement>('.term-tabs > .btn[aria-label^="New terminal in"]')?.click();
  const id2 = await waitFor(() => { const m = /^#\/terminal\/(.+)$/.exec(window.location.hash); const x = m ? decodeURIComponent(m[1] ?? "") : null; return x && x !== id ? x : null; }, 10000);
  check(id2 && !q(".ed-picker"), `+ on the tabs starts another terminal in the folder, without a picker (${window.location.hash})`);
  if (id2) {
    const tabIds = await waitFor(() => { const t = [...document.querySelectorAll<HTMLElement>(".term-tabs [role=tab]")].map((x) => x.dataset.term); return t.length === 2 ? t : null; }, 3000);
    out.tabs = [...document.querySelectorAll<HTMLElement>(".term-tabs [role=tab] .name")].map((x) => x.textContent);
    check(tabIds?.join() === [id, id2].join(), `the folder's two terminals are its tabs (${JSON.stringify(out.tabs)})`);
    const second = await waitFor(() => { const v = probeView(id2); return v && v.term.element?.isConnected ? v : null; }, 10000);
    check(second, "the new terminal shows on its page");
    if (second) {
      await waitFor(() => termLines(second.term).some((l) => l.trim()), 10000); // its prompt
      await sleep(200);
      termType(second.term, "exit\r");
      const back = await waitFor(() => (window.location.hash === `#/terminal/${encodeURIComponent(id)}` ? true : null), 8000);
      check(back, `exit closes the terminal, and the page shows the tab next to it (${window.location.hash})`);
      check(await waitFor(() => (!q(`.side a[data-term="${CSS.escape(id2)}"]`) && !q(`.term-tabs [data-term="${CSS.escape(id2)}"]`) ? true : null), 3000),
        "after exit its sidebar row and its tab are gone");
    }
  }

  // the shell ends with the terminal
  await Promise.race([terminalClose(id).catch(() => {}), sleep(4000)]);
  check(await waitFor(() => (probeView(id) === null ? true : null), 3000), "closing the terminal disposes of its view");
  // GA-136: with every terminal closed, the sidebar's Terminal has one row, New terminal, and the page gives way to #/terminal
  check(await waitFor(() => (!q(".side a[data-term]") && [...document.querySelectorAll('.side [aria-label="Terminal"] .nav-item')].map((r) => r.textContent).join() === "New terminal" ? true : null), 3000),
    "with every terminal closed, the sidebar's Terminal has one row: New terminal");
  check(await waitFor(() => (window.location.hash === "#/terminal" ? true : null), 3000), `the closed terminal's page gives way to #/terminal (${window.location.hash})`);
  return done();
}

// ---------- the Editor's terminal panel (GA-137, TF2) ----------
// GIZAI_SELFTEST_MODE=terminal:panel-a:<card>, then terminal:panel-b:<card>, on route terminal (scripts/ui-test.sh: /bin/sh
// as the shell, a scratch home folder with ~/Herd/panel-site, the card's worktree with a README.md), two starts on the same
// WebKit storage. (a) The Terminal button between Fetch and Open in, off on a card that isn't pinned to you until Edit
// anyway; the panel at 30% of the code column with a terminal in the folder's root (pwd) that has the focus; the button and
// Ctrl+` hide it and the shell keeps running; Ctrl+` from inside the terminal; Ctrl+W, Ctrl+P and Ctrl+B go to the shell and
// Ctrl+Shift+F finds in the terminal, none of them reaching the Editor; the drag handle between 120px of code and 120px of
// terminal, a double click and ↑ ↓; another folder at the same height with its own terminals, Ctrl+Shift+` and closing its
// last tab; whether it shows kept per folder; a terminal opened elsewhere as a tab; Own page with the same view; the
// placeholder with Show here; Show in Editor opening the panel on its tab, which then shows again when the folder opens
// again, and once hidden stays hidden. (b) After the restart: the same height.

const PANEL_SHARE = "gizai.editor.panel";

async function terminalPanelProbe(phase: "a" | "b", card: string) {
  const errors: string[] = [];
  const out: Record<string, unknown> = { phase };
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });

  const folders = await editorFolders();
  const kade = folders.find((f) => f.kind === "card" && f.name === card);
  const site = folders.find((f) => f.kind === "root" && f.name === "panel-site");
  if (!kade || !site) { errors.push(`no folders ${card} and panel-site (${folders.map((f) => `${f.kind} ${f.name}`).join(", ")})`); return done(); }
  if (phase === "a") { localStorage.removeItem(PANEL_SHARE); localStorage.removeItem("gizai.editor.terminal"); }

  const btn = () => q<HTMLButtonElement>(".topbar .term-btn");
  const panel = () => q<HTMLElement>(".ed-main > .term-panel");
  const ht = (el: Element | null | undefined) => el?.getBoundingClientRect().height ?? 0;
  const sizes = () => ({ col: Math.round(ht(q(".ed-main")) * 10) / 10, panel: Math.round(ht(panel()) * 10) / 10, code: Math.round(ht(q(".ed-main > .ed-code-island > .ed-code")) * 10) / 10 }); // GA-293: the code is in the code island
  const shareNow = () => { const s = sizes(); return s.col ? (s.panel / s.col) * 100 : 0; };
  const openFolder = async (f: { id: string; name: string }) => {
    window.location.hash = `#/editor/${encodeURIComponent(f.id)}`;
    return waitFor(() => (q(".ed-crumbs b")?.textContent === f.name ? btn() : null), 8000);
  };
  /** Ctrl+` (Ctrl+Shift+` with shift) on the page, outside the terminal. */
  const backquote = (shift = false) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: shift ? "~" : "`", code: "Backquote", keyCode: 192, ctrlKey: true, shiftKey: shift, bubbles: true, cancelable: true }));
  const inFolder = async (f: { id: string }) => (await terminalList()).filter((s) => s.folder === f.id);
  const shownTab = () => q(".term-panel .term-tab[aria-selected=true]")?.getAttribute("data-term") ?? null;
  const viewInPanel = (id: string) => waitFor(() => { const v = probeView(id); return v && v.renderer !== "none" && panel()?.contains(v.term.element ?? null) ? v : null; }, 10000);
  const pwdIn = async (term: Terminal, path: string) => {
    await waitFor(() => termLines(term).some((l) => l.trim()), 10000); // the prompt
    await sleep(300);
    termType(term, "pwd\r");
    return waitFor(() => (termLines(term).some((l) => l.trim() === path) ? path : null), 5000);
  };

  if (phase === "b") {
    // after a restart: the share kept, in the card's folder and in another one
    const kept = Number(localStorage.getItem(PANEL_SHARE));
    out.kept = kept;
    check(kept >= 40 && kept <= 50, `the height kept before the restart is still there (${localStorage.getItem(PANEL_SHARE)})`);
    for (const f of [kade, site]) {
      if (!(await openFolder(f))) { errors.push(`no Terminal button in ${f.name}'s Editor`); continue; }
      if (f === kade) { buttonByText(document, "Edit anyway")?.click(); await waitFor(() => (btn()?.getAttribute("aria-disabled") !== "true" ? true : null), 3000); }
      btn()?.click();
      const id = await waitFor(shownTab, 10000);
      if (!id || !(await viewInPanel(id))) { errors.push(`the panel didn't open in ${f.name} after the restart: ${q(".error-banner")?.textContent ?? "no error shown"}`); continue; }
      await sleep(200);
      out[`share_${f.name}`] = { ...sizes(), share: Math.round(shareNow() * 10) / 10 };
      check(Math.abs(shareNow() - kept) < 0.6, `after the restart the panel in ${f.name} has the kept height (${JSON.stringify(out[`share_${f.name}`])}, kept ${kept})`);
    }
    for (const s of await terminalList()) await Promise.race([terminalClose(s.id).catch(() => {}), sleep(3000)]);
    return done();
  }

  // 1. the Terminal button, between Fetch and Open in; off on a card that isn't pinned to you, until Edit anyway
  if (!(await openFolder(kade))) { errors.push(`no Terminal button in ${card}'s Editor`); return done(); }
  const acts = [...(btn()?.parentElement?.children ?? [])].map((el) => (el.classList.contains("term-btn") ? "Terminal" : textOf(el)));
  out.topBar = acts;
  const at = acts.indexOf("Terminal");
  check(textOf(btn()) === "Terminal" && (acts[at + 1] ?? "").startsWith("Open in") && (at === 0 || /^Fetch/.test(acts[at - 1] ?? "")),
    `the Terminal button is between Fetch and Open in (${acts.join(" | ")})`);
  const offTitle = await waitFor(() => (btn()?.getAttribute("aria-disabled") === "true" && btn()?.title.includes(":") ? btn()!.title : null), 5000);
  out.offTitle = offTitle ?? btn()?.title;
  check(offTitle && new RegExp(`^${card} (is .+'s card|isn't assigned to anyone): press Edit anyway first, since a shell can change its files\\.$`).test(offTitle),
    `on a card that isn't pinned to you the button is off (aria-disabled), its tooltip saying why (${out.offTitle})`);
  check(!btn()?.disabled, "off is aria-disabled, not disabled, so its tooltip shows");
  btn()?.click();
  backquote();
  await sleep(800);
  check(!panel() && (await inFolder(kade)).length === 0, "while it is off the button and Ctrl+` start nothing");
  const edit = buttonByText(document, "Edit anyway");
  if (!edit) { errors.push("no Edit anyway"); return done(); }
  edit.click();
  const onTitle = await waitFor(() => (btn()?.getAttribute("aria-disabled") !== "true" ? btn()!.title : null), 3000);
  check(onTitle === "Show the terminal (Ctrl+`)" && btn()?.getAttribute("aria-pressed") === "false", `after Edit anyway the button is on (${onTitle})`);

  // 2. the button opens the panel at 30% of the column, with a terminal in the folder's root that has the focus
  btn()?.click();
  const id = await waitFor(shownTab, 10000);
  if (!id) { errors.push(`the button didn't open the panel with a terminal: ${q(".error-banner")?.textContent ?? "no error shown"}`); return done(); }
  const v = await viewInPanel(id);
  if (!v) { errors.push("the terminal's view didn't show in the panel"); return done(); }
  const term = v.term;
  await sleep(250);
  out.opened = { ...sizes(), share: Math.round(shareNow() * 10) / 10, rows: term.rows, cols: term.cols };
  check(Math.abs(shareNow() - 30) < 0.6, `the panel opens at 30% of the column (${JSON.stringify(out.opened)})`);
  check(btn()?.getAttribute("aria-pressed") === "true" && btn()?.title === "Hide the terminal (Ctrl+`)", `the button is pressed while the panel shows (${btn()?.title})`);
  check(document.activeElement === term.textarea, "the new terminal has the focus");
  const list1 = await inFolder(kade);
  check(list1.length === 1 && list1[0]?.id === id, `one terminal in the folder, in TF0's store (${list1.map((s) => s.name).join(", ")})`);
  const name = list1[0]?.name ?? "";
  out.tabsHeight = ht(q(".term-panel .term-tabs"));
  // GA-293 (design/islands: An island's header): the panel's tabs are its island's header, size-island-head (40) high
  check(Math.abs(Number(out.tabsHeight) - 40) < 0.6, `the panel's tabs are its island's header, 40px high (${out.tabsHeight})`);
  // GA-293: Own page and Hide are the header's icon buttons (26 × 26), named by their aria-label
  const own = q<HTMLButtonElement>('.term-panel .acts button[aria-label="Own page"]'), hide = q<HTMLButtonElement>('.term-panel .acts button[aria-label="Hide"]');
  out.headButtons = [...document.querySelectorAll<HTMLElement>(".term-panel .island-head > .acts > .btn")].map((b) => { const r = b.getBoundingClientRect(); return `${b.getAttribute("aria-label")} ${Math.round(r.width)}x${Math.round(r.height)}`; });
  check(JSON.stringify(out.headButtons) === JSON.stringify([`New terminal in ${card} 26x26`, "Own page 26x26", "Hide 26x26"]), `New terminal, Own page and Hide are 26px icon buttons on the header's right (${JSON.stringify(out.headButtons)})`);
  check(own?.title === `Open ${name} on its own page` && hide?.title === "Hide the terminal (Ctrl+`): its shells keep running", `the panel has Own page and Hide (${own?.title} | ${hide?.title})`);
  const plus = q<HTMLButtonElement>(`.term-panel .term-tabs button[aria-label="New terminal in ${card}"]`);
  check(plus?.title === `New terminal in ${card} (Ctrl+Shift+\`)` && plus.getAttribute("aria-disabled") !== "true", `+ is on, saying where (${plus?.title})`);
  out.pwd = await pwdIn(term, kade.id);
  check(out.pwd, `pwd prints the folder's root ${kade.id} (screen: ${JSON.stringify(termLines(term, true).filter(Boolean).slice(-4))})`);

  // 3. the button again hides it, the shell keeps running; Ctrl+` shows it again on the same terminal, without a new one
  btn()?.click();
  check(await waitFor(() => (!panel() ? true : null), 2000), "pressing the button again hides the panel");
  check(btn()?.getAttribute("aria-pressed") === "false" && btn()?.title === "Show the terminal (Ctrl+`)", "the button isn't pressed while the panel is hidden");
  const hidden = (await inFolder(kade)).find((s) => s.id === id);
  check(hidden && !hidden.ended, "the shell keeps running while the panel is hidden");
  term.input("echo printed-while-hidden\r", true);
  await sleep(400);
  backquote();
  check(await waitFor(() => (panel()?.contains(term.element ?? null) ? true : null), 3000), "Ctrl+` shows the panel again with the same terminal");
  check((await inFolder(kade)).length === 1, "showing it again starts no new terminal");
  check(await waitFor(() => (termLines(term).some((l) => l.trim() === "printed-while-hidden") && termLines(term).some((l) => l.trim() === kade.id) ? true : null), 3000),
    "what it printed before and while it was hidden is there");

  // 4. Ctrl+` hides it from inside the terminal too, and shows it again
  term.focus();
  term.textarea?.dispatchEvent(termKeyEvent("keydown", { key: "`", code: "Backquote", keyCode: 192, ctrlKey: true }));
  check(await waitFor(() => (!panel() ? true : null), 2000), "Ctrl+` hides the panel while the terminal has the focus");
  backquote();
  await waitFor(() => (panel()?.contains(term.element ?? null) ? true : null), 3000);
  check(await waitFor(() => (document.activeElement === term.textarea ? true : null), 2000), "shown with Ctrl+`, the terminal has the focus");

  // 5. with the focus in the terminal, Ctrl+W, Ctrl+P and Ctrl+B go to the shell and none reaches the Editor; Ctrl+Shift+F
  // finds in the terminal. A file is open first, so Ctrl+W has a tab to close.
  q<HTMLElement>('.ed-side [role=treeitem][data-path="README.md"]')?.click();
  const fileTab = () => q('.ed-main > .ed-code-island > .ed-tabs [role=tab][data-path="README.md"]'); // GA-293: in the code island's header
  check(await waitFor(fileTab, 3000), "README.md opens in a tab");
  await sleep(200);
  term.focus();
  const typed: string[] = [];
  const sub = term.onData((d) => typed.push(d));
  for (const k of ["w", "p", "b"]) termCtrl(term, k);
  await sleep(300);
  out.keys = JSON.stringify(typed.join(""));
  check(typed.join("") === "\x17\x10\x02", `Ctrl+W, Ctrl+P and Ctrl+B reach the shell (${out.keys})`);
  check(fileTab() && !q(".ed-goto-pal") && !q(".ed-ask") && q<HTMLElement>(".ed-side")?.hidden === false,
    "none of them reaches the Editor: the file's tab stays, Go to file doesn't open, the file tree stays");
  term.input("\x05\x15", true);
  termCtrl(term, "f", { shiftKey: true });
  const findBox = await waitFor(() => q<HTMLInputElement>(".term-panel .term-find input"), 2000);
  check(findBox && document.activeElement === findBox && !q(".ed-search-in"), "Ctrl+Shift+F finds in the terminal, not in the folder");
  if (findBox) {
    typeInto(findBox, "printed-while-hidden");
    out.find = (await waitFor(() => { const t = q(".term-panel .term-find .count")?.textContent ?? ""; return /^\d+ of \d+$/.test(t) ? t : null; }, 3000)) ?? q(".term-panel .term-find .count")?.textContent;
    check(/^\d+ of \d+$/.test(String(out.find)), `find in the terminal counts the matches (${out.find})`);
    findBox.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, bubbles: true, cancelable: true }));
    await sleep(100);
    check(!q(".term-find") && fileTab(), "Escape closes find; the file's tab is still there");
  }
  sub.dispose();

  // 6. the drag handle: a 1px line with a 6px grab area; the height follows the pointer between 120px of code and 120px of
  // terminal and is kept; a double click gives 30% back; ↑ and ↓ move it 5%
  const handle = q<HTMLElement>(".term-panel > .term-handle");
  if (!handle) { errors.push("no drag handle"); return done(); }
  out.handle = { h: ht(handle), grab: getComputedStyle(handle, "::before").height, cursor: getComputedStyle(handle).cursor, now: handle.getAttribute("aria-valuenow") };
  // HT-38 (design/islands: Now: one flat window): the handle is the 1px line between the code and the panel, in line, its
  // grab area size-handle (6px) centred on it, with the row-resize pointer
  check(ht(handle) === 1 && getComputedStyle(handle, "::before").height === "6px" && getComputedStyle(handle).cursor === "row-resize", `the handle is the 1px line with a 6px grab area and the row-resize pointer (${JSON.stringify(out.handle)})`);
  const islandBox = (el: Element | null) => { if (!el) return null; const r = el.getBoundingClientRect(), cs = getComputedStyle(el); return { top: Math.round(r.top * 10) / 10, bottom: Math.round(r.bottom * 10) / 10, left: Math.round(r.left * 10) / 10, right: Math.round(r.right * 10) / 10, bg: cs.backgroundColor, radius: cs.borderRadius,
    border: [cs.borderTopWidth, cs.borderRightWidth, cs.borderBottomWidth, cs.borderLeftWidth].join(" "), line: cs.borderRightColor, shadow: cs.boxShadow }; };
  const codeIsland = islandBox(q(".ed-main > .ed-code-island")), termIsland = islandBox(q(".term-panel > .term-panel-in")), filesIsland = islandBox(q(".ed > .ed-side")), gap = islandBox(handle);
  const pageIsland = q(".main > .page-island"), status = islandBox(q(".ed-code-island > .ed-status")), selTab = q(".ed-code-island > .ed-tabs > .ed-tab[aria-selected=true]");
  const restLine = getComputedStyle(handle, "::after").backgroundColor;
  const isl = { files: filesIsland, code: codeIsland, term: termIsland, gap, status, rest: { bg: gap?.bg, line: restLine }, page: pageIsland ? getComputedStyle(pageIsland).backgroundColor : null,
    tab: selTab ? { bg: getComputedStyle(selTab).backgroundColor, radius: getComputedStyle(selTab).borderRadius, shadow: getComputedStyle(selTab).boxShadow, h: ht(selTab) } : null };
  out.islands = isl;
  // HT-38: the three panes are one surface on bg (dark since HT-68: rgb(20, 21, 24)), square, no shadow; the files a 1px
  // line (dark: rgb(40, 42, 47)) on their right, the code and the panel none of their own (the handle is the line between them)
  const BG = "rgb(20, 21, 24)", LINE = "rgb(40, 42, 47)";
  const flat = (b: ReturnType<typeof islandBox>, border: string) => !!b && b.bg === BG && b.radius === "0px" && b.border === border && b.shadow === "none";
  check(flat(filesIsland, "0px 1px 0px 0px") && filesIsland?.line === LINE && flat(codeIsland, "0px 0px 0px 0px") && flat(termIsland, "0px 0px 0px 0px"),
    `the files panel, the code and the terminal panel are flat on bg, square, no shadow, the files with a 1px line on their right (${JSON.stringify(out.islands)})`);
  check(!!filesIsland && !!codeIsland && !!termIsland && !!gap && Math.abs(codeIsland.left - filesIsland.right) <= 0.6 && Math.abs(termIsland.top - codeIsland.bottom - 1) <= 0.6
    && Math.abs(gap.top - codeIsland.bottom) <= 0.6 && Math.abs(gap.bottom - termIsland.top) <= 0.6 && Math.abs(termIsland.left - codeIsland.left) <= 0.6 && Math.abs(termIsland.right - codeIsland.right) <= 0.6,
    `the panes sit edge to edge and the handle is the 1px line between the code and the terminal panel (${JSON.stringify(out.islands)})`);
  check(isl.page === BG && isl.rest.bg === LINE && (restLine === "rgba(0, 0, 0, 0)" || restLine === "transparent"),
    `the page is solid bg and the handle at rest is the 1px line (${JSON.stringify(isl.rest)}, page ${isl.page})`);
  check(!!status && !!codeIsland && Math.abs(status.bottom - codeIsland.bottom) <= 0.6, `the status bar is at the code island's bottom, above the terminal panel (${JSON.stringify(status)})`);
  check(isl.tab?.bg === "rgb(41, 44, 50)" && isl.tab.radius === "6px" && isl.tab.shadow === "none" && Math.abs(isl.tab.h - 28) < 0.6,
    `the open file's tab is a pill in selected, 28px high, radius 6, without the accent line (${JSON.stringify(isl.tab)})`);
  // dragging (HT-38): the line in accent, 2px with its shadow above it, the pointer kept
  {
    const r = handle.getBoundingClientRect();
    handle.dispatchEvent(pe("pointerdown", r.left + r.width / 2, r.top + r.height / 2));
    await nextFrame();
    const after = getComputedStyle(handle, "::after");
    const dr = { cls: handle.className, bg: getComputedStyle(handle).backgroundColor, shadow: getComputedStyle(handle).boxShadow, line: after.backgroundColor, h: Math.round(r.height * 10) / 10,
      w: Math.round(r.width), col: q(".ed-main")?.classList.contains("is-dragging") };
    out.dragging = dr;
    handle.dispatchEvent(pe("pointerup", r.left + r.width / 2, r.top + r.height / 2));
    await sleep(150);
    check(/\bis-drag\b/.test(dr.cls) && dr.bg === "rgb(143, 170, 240)" && dr.shadow.includes("rgb(143, 170, 240)") && dr.shadow.includes("-1px") && dr.h === 1
      && !!codeIsland && Math.abs(codeIsland.right - codeIsland.left - dr.w) <= 1 && dr.col === true,
      `while dragged the line is accent, 2px with its shadow, across the code column, the column is-dragging (${JSON.stringify(dr)})`);
    check(!handle.classList.contains("is-drag") && getComputedStyle(handle).backgroundColor === LINE, "letting go puts the line back at rest");
  }
  check(handle.getAttribute("role") === "separator" && handle.getAttribute("aria-label") === "Terminal panel's height" && handle.getAttribute("aria-valuenow") === "30",
    "the handle is a separator named Terminal panel's height, at 30");
  const drag = async (dy: number) => {
    const r = handle.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    handle.dispatchEvent(pe("pointerdown", x, y));
    for (let i = 1; i <= 4; i++) { handle.dispatchEvent(pe("pointermove", x, y + (dy * i) / 4)); await nextFrame(); }
    handle.dispatchEvent(pe("pointerup", x, y + dy));
    await sleep(150);
    return sizes();
  };
  const start = sizes();
  const grown = await drag(-80);
  out.drag = { start, grown };
  check(Math.abs(grown.panel - start.panel - 80) <= 2, `dragging the handle up 80px grows the panel 80px (${start.panel} → ${grown.panel})`);
  check(Math.abs(Number(localStorage.getItem(PANEL_SHARE)) - shareNow()) < 0.2, `the share is kept when the pointer lets go (${localStorage.getItem(PANEL_SHARE)})`);
  const top = await drag(-5000);
  const bottom = await drag(5000);
  out.drag = { start, grown, top, bottom };
  check(Math.abs(top.code - 120) <= 1.5, `dragging to the top stops at 120px of code (${JSON.stringify(top)})`);
  check(Math.abs(bottom.panel - 120) <= 1.5, `dragging to the bottom stops at 120px of terminal (${JSON.stringify(bottom)})`);
  out.rowsAt120 = term.rows;
  handle.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true }));
  await sleep(200);
  out.doubleClick = { ...sizes(), share: Math.round(shareNow() * 10) / 10, kept: localStorage.getItem(PANEL_SHARE) };
  check(Math.abs(shareNow() - 30) < 0.6 && localStorage.getItem(PANEL_SHARE) === "30" && handle.getAttribute("aria-valuenow") === "30", `a double click on the handle gives 30% back (${JSON.stringify(out.doubleClick)})`);
  handle.focus();
  keyOn(handle, "ArrowUp");
  await sleep(150);
  out.arrowUp = { share: Math.round(shareNow() * 10) / 10, now: handle.getAttribute("aria-valuenow") };
  check(Math.abs(shareNow() - 35) < 0.6 && handle.getAttribute("aria-valuenow") === "35", `↑ on the handle moves it 5% (${JSON.stringify(out.arrowUp)})`);
  keyOn(handle, "ArrowDown");
  await sleep(150);
  check(Math.abs(shareNow() - 30) < 0.6, "↓ moves it back");
  // 45% for the rest, and for the restart
  const col = sizes().col;
  await drag(-(0.45 * col - sizes().panel));
  const kept = Number(localStorage.getItem(PANEL_SHARE));
  out.kept = kept;
  check(kept >= 44 && kept <= 46, `dragged to 45% (${kept})`);

  // 7. another folder: hidden there until asked (kept per folder), then at the same height, with its own terminals; Ctrl+Shift+`
  // starts another there; closing its last tab hides the panel, which hides nothing in the card's folder
  if (!(await openFolder(site))) { errors.push("no Terminal button in panel-site's Editor"); return done(); }
  await sleep(400);
  check(!panel() && btn()?.title === "Show the terminal (Ctrl+`)" && btn()?.getAttribute("aria-disabled") !== "true", "in another folder the panel is hidden until it is asked for there, and the button is on");
  btn()?.click();
  const siteId = await waitFor(shownTab, 10000);
  const sv = siteId ? await viewInPanel(siteId) : null;
  if (!siteId || !sv) { errors.push(`the panel didn't open in panel-site: ${q(".error-banner")?.textContent ?? "no error shown"}`); return done(); }
  await sleep(250);
  out.otherFolder = { ...sizes(), share: Math.round(shareNow() * 10) / 10, kept };
  check(Math.abs(shareNow() - kept) < 0.6, `in another folder the panel has the same height (${JSON.stringify(out.otherFolder)})`);
  check(siteId !== id && !q(`.term-panel [data-term="${CSS.escape(id)}"]`), "its tabs are its own folder's terminals, not the card's");
  out.sitePwd = await pwdIn(sv.term, site.id);
  check(out.sitePwd, `pwd prints panel-site's root ${site.id}`);
  backquote(true);
  const second = await waitFor(() => { const t = shownTab(); return t && t !== siteId ? t : null; }, 10000);
  check(second && document.querySelectorAll(".term-panel .term-tab").length === 2 && (await inFolder(site)).length === 2, "Ctrl+Shift+` starts a new terminal in a new tab");
  for (const tid of [second, siteId]) {
    if (!tid) continue;
    q<HTMLButtonElement>(`.term-panel .term-tab[data-term="${CSS.escape(tid)}"] .x`)?.click();
    for (let i = 0; i < 40 && (await inFolder(site)).some((s) => s.id === tid); i++) await sleep(100);
    await sleep(200);
  }
  check(await waitFor(() => (!panel() ? true : null), 3000), "closing the last tab hides the panel");

  // back in the card's folder: the panel shows again (kept per folder), at the same height, on its terminal. Edit anyway
  // went with the page: + is off, saying why, and the button still shows and hides the panel
  if (!(await openFolder(kade))) { errors.push(`no Terminal button in ${card}'s Editor, the second time`); return done(); }
  check(await waitFor(() => (panel()?.contains(term.element ?? null) ? true : null), 5000), "back in the card's folder its panel shows again, on its terminal");
  await sleep(200);
  check(Math.abs(shareNow() - kept) < 0.6, `and at the same height (${Math.round(shareNow() * 10) / 10}, kept ${kept})`);
  const plus2 = await waitFor(() => { const b = q<HTMLButtonElement>(`.term-panel .term-tabs button[aria-label="New terminal in ${card}"]`); return b?.title === offTitle ? b : null; }, 3000)
    ?? q<HTMLButtonElement>(`.term-panel .term-tabs button[aria-label="New terminal in ${card}"]`);
  check(plus2?.getAttribute("aria-disabled") === "true" && plus2.title === offTitle && btn()?.getAttribute("aria-disabled") !== "true",
    `before Edit anyway + is off with the reason, while the button still works (${plus2?.title})`);
  btn()?.click();
  check(await waitFor(() => (!panel() ? true : null), 2000), "the button hides the panel");
  btn()?.click();
  check(await waitFor(() => (panel()?.contains(term.element ?? null) ? true : null), 3000) && (await inFolder(kade)).length === 1, "and shows it again, starting nothing");

  // 8. a terminal of the same folder opened elsewhere (the Terminal page, the sidebar) is a tab in the panel
  const other = await terminalOpen(kade.id, 0, 0, null);
  check(await waitFor(() => q(`.term-panel .term-tab[data-term="${CSS.escape(other.id)}"]`), 4000), "a terminal of the same folder opened elsewhere is a tab in the panel");
  out.tabs = [...document.querySelectorAll(".term-panel .term-tab")].map((t) => t.getAttribute("title"));

  // 9. Own page: the same view moves to #/terminal/<id>, with the same screen
  check(shownTab() === id, "the panel still shows the first terminal");
  const lines = termLines(term).filter((l) => l.trim()).slice(-3);
  q<HTMLButtonElement>('.term-panel .acts button[aria-label="Own page"]')?.click(); // GA-293: an icon button
  const onPage = await waitFor(() => (window.location.hash === `#/terminal/${encodeURIComponent(id)}` && q(".term-page .term-place")?.contains(term.element ?? null) ? true : null), 5000);
  check(onPage && probeView(id)?.term === term, `Own page shows the same terminal on its own page, #/terminal/<id> (${window.location.hash})`);
  check(lines.every((l) => termLines(term).some((x) => x.trim() === l.trim())) && termLines(term).some((l) => l.trim() === kade.id), "with the same screen: what it printed in the panel is there");

  // 10. Show in Editor (TF1 calls showIn for the folder's panel, then opens the Editor): the panel opens on that terminal's
  // tab, though another one was its tab, and also when it was hidden
  showIn(other.id, { kind: "panel", folder: kade.id });
  window.location.hash = `#/editor/${encodeURIComponent(kade.id)}`;
  const otherV = await waitFor(() => { const x = probeView(other.id); return x && x.renderer !== "none" && panel()?.contains(x.term.element ?? null) ? x : null; }, 5000);
  check(otherV && shownTab() === other.id, `Show in Editor opens the panel on that terminal's tab (${shownTab()})`);
  btn()?.click();
  await waitFor(() => (!panel() ? true : null), 2000);
  window.location.hash = `#/terminal/${encodeURIComponent(id)}`;
  await waitFor(() => (q(".term-page .term-place")?.contains(term.element ?? null) ? true : null), 5000);
  showIn(id, { kind: "panel", folder: kade.id });
  check(await waitFor(() => (/is in .+'s Editor\.Show here$/.test(q(".term-page .term-away")?.textContent ?? "") ? true : null), 2000), "the page says the terminal is in the Editor");
  window.location.hash = `#/editor/${encodeURIComponent(kade.id)}`;
  check(await waitFor(() => (panel()?.contains(term.element ?? null) && shownTab() === id ? true : null), 5000), "Show in Editor opens a hidden panel, on that terminal's tab");
  // shown by Show in Editor, the panel is kept as shown in the folder: it is there when the folder opens again
  window.location.hash = "#/tasks";
  await sleep(500);
  window.location.hash = `#/editor/${encodeURIComponent(kade.id)}`;
  out.shownAgain = !!(await waitFor(() => (panel()?.contains(term.element ?? null) ? true : null), 3000));
  check(out.shownAgain, `after Show in Editor opened it, the panel shows again when the folder opens again (kept: ${localStorage.getItem("gizai.editor.terminal")})`);
  if (!out.shownAgain) { btn()?.click(); await waitFor(() => (panel()?.contains(term.element ?? null) ? true : null), 3000); }
  // hidden after that, it stays hidden when the folder opens again: hiding clears what the folder keeps
  btn()?.click();
  await waitFor(() => (!panel() ? true : null), 2000);
  window.location.hash = "#/tasks";
  await sleep(500);
  window.location.hash = `#/editor/${encodeURIComponent(kade.id)}`;
  await waitFor(() => btn(), 3000);
  await sleep(700);
  out.hiddenAgain = !panel() && btn()?.getAttribute("aria-pressed") === "false";
  check(out.hiddenAgain, `hidden after Show in Editor, the panel stays hidden when the folder opens again (kept: ${localStorage.getItem("gizai.editor.terminal")})`);
  btn()?.click();
  check(await waitFor(() => (panel()?.contains(term.element ?? null) && shownTab() === id ? true : null), 3000), "the button shows it again, on the same terminal");

  // 11. while another place has the view (the page, in a second window later), the panel shows the placeholder with Show here,
  // and its tab says so; Show here brings the view back
  const box = document.createElement("div");
  box.style.cssText = "position:fixed;right:0;bottom:0;width:520px;height:240px;display:flex;flex-direction:column;z-index:100";
  document.body.appendChild(box);
  const root = createRoot(box);
  root.render(createElement(TerminalView, { id, place: { kind: "page" } }));
  const away = await waitFor(() => (box.contains(term.element ?? null) ? q(".term-panel .term-away") : null), 3000);
  out.placeholder = away?.textContent;
  check(away && away.textContent === `${name} is on its own page.Show here`, `the panel shows the placeholder with Show here (${away?.textContent})`);
  const tabEl = q(`.term-panel .term-tab[data-term="${CSS.escape(id)}"]`);
  check(tabEl?.getAttribute("title") === `${name} is on its own page.`, `the panel's tab says it is on its own page (${tabEl?.getAttribute("title")})`);
  if (away) buttonByText(away, "Show here")?.click();
  check(await waitFor(() => (panel()?.contains(term.element ?? null) ? true : null), 3000), "Show here brings the view back into the panel");
  check(/is in .+'s Editor\.Show here$/.test(box.querySelector(".term-away")?.textContent ?? ""), "and the other place says it is in the Editor");
  root.unmount();
  box.remove();
  await sleep(150);
  check(panel()?.contains(term.element ?? null), "the panel keeps it when the other place goes");

  // the shells end with their terminals; WebKit writes localStorage to disk a moment later
  for (const s of await terminalList()) await Promise.race([terminalClose(s.id).catch(() => {}), sleep(3000)]);
  check(await waitFor(() => (!panel() ? true : null), 3000), "closing its terminals hides the panel");
  check(Number(localStorage.getItem(PANEL_SHARE)) === kept, "the kept height is still 45%");
  await sleep(1500);
  return done();
}

// ---------- the Chat's side island and its tool strip (GA-296; GA-278's terminal panel before it) ----------
// GIZAI_SELFTEST_MODE=terminal:chat-a, then terminal:chat-b, on route terminal (scripts/ui-test.sh: prep_chats' Chief and
// chats, /bin/sh as the shell, a scratch home folder with ~/Herd/chat-site and ~/Herd/chat-other), two starts on the same
// WebKit storage. (a) In chat A, the chat you write in (#/chat, HT-9): the conversation is flat on bg (HT-38: square, no
// border, no line above the text box) over the page's whole width, with no list of chats, the page solid bg under it; the top bar has search, the status bar with the
// side-panel button (panel-right, "Side panel") at its end and the gear, and no Open, crumb or New chat (HT-39); Ctrl+Shift+`
// opens the picker titled "Open terminal in" under the side-panel button while the chat has no terminal; a pick starts a terminal
// in the side island right of the conversation (45% of the page's room), with the focus, its folder in mono, and the tool strip at the window's right edge: the Terminal icon with its
// count, selected (a pill in selected), its tooltip "Terminal, 1 open (Ctrl+`)"; New terminal in… adds a tab; the
// island's + (a menu) and Ctrl+Shift+` start one in the shown terminal's folder; × asks while a program runs; middle click,
// Ctrl+PgUp, Ctrl+PgDn, ← → and F2 on the tabs; Hide keeps sleep 600 running and the strip stays (none selected); a click on
// the icon shows the island, a click on the selected icon hides it; Ctrl+` (also from inside the terminal) and Alt+1 do the
// same; Alt+1 inside the terminal reaches the shell; Alt+4 does nothing with no card, Alt+3 opens the Board tab and Alt+2
// Open a file… (GA-298; the Board tab is closed again, the picker too); the icon's right-click menu
// (and the context menu key): its head, Hide or Show, Close all; the drag handle, the 1px line left of the panel (HT-38: the
// conversation, the panel and the strip edge to edge, the strip 41px with its line), between 360px of panel and 400px of
// conversation; chat B, an earlier chat, shows none of A's tabs (and its own one), Earlier chats none,
// another page and back: A's tabs are there, sleep 600 still running, also at A's own address and after a message sent there;
// Own page closes the tab here; in a narrow window the conversation keeps its 400px while there is room, and the strip stays; the largest text size and light; Close all asks while sleep runs, then closes
// every terminal of the chat: no island, no strip. (b) After the restart: the width kept.
// GA-302 (GA-296 started them at the left while the island showed): the messages and the text box stay centred in the
// conversation, each as wide as before the island or filling a narrower conversation, when the island opens, hidden, dragged
// 80px, to its widest and its narrowest and back with the keys, 1100 and 1000px wide, at 900 × 600 (filling the
// conversation, laid out to the pixel as with GA-296's rule, the text box in it in full, the page not scrolling sideways), at
// the largest text size and after Close all; Earlier chats (#/chats) with a terminal of its own beside it: its search and its list
// centred, one under the other, also with the island narrowed, and closing it leaves no island and no strip.

const CHAT_SHARE = "gizai.chat.panel";

async function chatTerminalProbe(phase: "a" | "b") {
  const errors: string[] = [];
  const out: Record<string, unknown> = { phase };
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });

  const folders = await editorFolders();
  const site = folders.find((f) => f.kind === "root" && f.name === "chat-site");
  const other = folders.find((f) => f.kind === "root" && f.name === "chat-other");
  if (!site || !other) { errors.push(`no folders chat-site and chat-other (${folders.map((f) => `${f.kind} ${f.name}`).join(", ")})`); return done(); }
  const threads = await listChatThreads(50);
  const chatA = await mainChat(), chatB = threads.find((t) => t.title === "Chat 2");
  if (!chatA || !chatB) { errors.push(`prep_chats' chats are missing (${threads.length})`); return done(); }
  if (phase === "a") localStorage.removeItem(CHAT_SHARE);

  const chat = () => q<HTMLElement>("div.chat");
  const island = () => q<HTMLElement>(".chat > .chat-side");
  const strip = () => q<HTMLElement>(".chat > .chat-strip");
  const termIcon = () => q<HTMLButtonElement>('.chat > .chat-strip .strip-btn[data-kind="terminal"]');
  // HT-39: the side-panel button at the status bar's end (the top bar's Open is gone); the side panel's own +
  const panelBtn = () => q<HTMLButtonElement>('.topbar .status-bar > button.sb-panel');
  const plusBtn = () => q<HTMLButtonElement>('.chat-side .island-head button[aria-label="Open beside the chat"]');
  const menuOf = (label: string) => q<HTMLElement>(`.pop[role="menu"][aria-label="${label}"]`);
  /** A menu's items: their own words (without the key), the key, disabled, danger. */
  const itemsOf = (m: Element | null) => [...(m?.querySelectorAll<HTMLButtonElement>(".opt") ?? [])].map((b) => ({
    label: (b.childNodes[0]?.textContent ?? "").trim(), kbd: textOf(b.querySelector(".kbd")), off: b.disabled, danger: b.classList.contains("danger") }));
  const itemIn = (m: Element | null, label: string) => [...(m?.querySelectorAll<HTMLButtonElement>(".opt") ?? [])].find((b) => (b.childNodes[0]?.textContent ?? "").trim() === label) ?? null;
  const closeMenus = () => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
  const shownTab = () => q(".chat-side .term-tab[aria-selected=true]")?.getAttribute("data-term") ?? null;
  const tabIds = () => [...document.querySelectorAll(".chat-side .term-tab")].map((t) => t.getAttribute("data-term") ?? "");
  const tabOf = (id: string) => q<HTMLElement>(`.chat-side .term-tab[data-term="${CSS.escape(id)}"]`);
  const wd = (el: Element | null | undefined) => el?.getBoundingClientRect().width ?? 0;
  const r1 = (n: number) => Math.round(n * 10) / 10;
  /** The island's share of the page's room (the conversation and the island), in %. */
  const shareNow = () => { const p = wd(island()), c = wd(q(".chat > .chat-main")); return p + c ? (p / (p + c)) * 100 : 0; };
  const sizes = () => ({ chat: r1(wd(chat())), talk: r1(wd(q(".chat > .chat-main"))), island: r1(wd(island())),
    strip: r1(wd(strip())), share: r1(shareNow()) });
  /** The strip's Terminal icon: pressed, its count, label and tooltip. */
  const iconState = () => { const b = termIcon(); return b ? { pressed: b.getAttribute("aria-pressed"), n: textOf(b.querySelector(".n")), label: b.getAttribute("aria-label"), title: b.title } : null; };
  /** Where each .chat-col of the conversation starts and ends against its column: left-aligned or centred. */
  // GA-302 QA: against the room its box gives it, so a box's scrollbar (Earlier chats' list scrolls: 10px in the cage) isn't
  // taken for room on the column's right; for the text box and Earlier chats' head that is the conversation's width
  const cols = () => [...document.querySelectorAll<HTMLElement>(".chat > .chat-main .chat-col")].map((c) => {
    const p = c.parentElement!, b = p.getBoundingClientRect(), r = c.getBoundingClientRect();
    const from = b.left + p.clientLeft, to = from + p.clientWidth;
    return { left: r1(r.left - from), right: r1(to - r.right), w: r1(r.width) };
  });
  const centred = () => { const c = cols(); return c.length > 0 && c.every((x) => Math.abs(x.left - x.right) <= 1.5); };
  /** GA-302: each .chat-col of the conversation (or Earlier chats) as wide as it may be (its max-width, 760px at the default
   *  sizes), or, in a box narrower than that, as wide as its box: it fills it, and nothing in it is cut off at the side. */
  const colFit = () => [...document.querySelectorAll<HTMLElement>(".chat > .chat-main .chat-col")].map((c) => {
    const room = c.parentElement?.clientWidth ?? 0, max = parseFloat(getComputedStyle(c).maxWidth);
    return { w: r1(c.getBoundingClientRect().width), want: r1(Math.min(max, room)), over: c.scrollWidth - c.clientWidth };
  });
  const fits = () => { const f = colFit(); return f.length > 0 && f.every((x) => Math.abs(x.w - x.want) <= 1 && x.over <= 1); };
  /** Centred and fitting, with what was measured for the message. */
  const colsOk = (where: string) => check(centred() && fits(), `${where}: the messages and the text box are centred in the conversation, as wide as they may be or filling it (${JSON.stringify({ cols: cols(), fit: colFit(), talk: r1(wd(q(".chat > .chat-main"))) })})`);
  // The cage's window is 1280px wide, which leaves the island no room between its limits. The app is
  // drawn 1920px wide for the width and the alignment, and narrower for the narrow window, the largest text size and light.
  const app = q<HTMLElement>(".app");
  const wide = (on: boolean) => { if (app) app.style.width = on ? "1920px" : ""; return sleep(250); };
  await wide(true);
  const viewInIsland = (id: string) => waitFor(() => { const v = probeView(id); return v && v.renderer !== "none" && island()?.contains(v.term.element ?? null) ? v : null; }, 10000);
  /** Ctrl+` (Ctrl+Shift+` with shift) on the page, outside the terminal. */
  const backquote = (shift = false) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: shift ? "~" : "`", code: "Backquote", keyCode: 192, ctrlKey: true, shiftKey: shift, bubbles: true, cancelable: true }));
  /** Alt+<n> (Option on macOS) on the page, outside the terminal. */
  const altDigit = (n: number) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: String(n), code: `Digit${n}`, keyCode: 48 + n, altKey: true, bubbles: true, cancelable: true }));
  const pwdIn = async (term: Terminal, path: string) => {
    await waitFor(() => termLines(term).some((l) => l.trim()), 10000); // the prompt
    await sleep(300);
    termType(term, "pwd\r");
    // the path may wrap in a narrow island: the screen's lines joined
    return waitFor(() => (termLines(term).map((l) => l.trimEnd()).join("").includes(`pwd${path}`) ? path : null), 5000);
  };
  /** New terminal with no terminal in the chat (Ctrl+Shift+`: the picker under the side-panel button, HT-39), or `item`
   *  from the side panel's + (New terminal in…), then a folder in the picker; the new terminal's id once its tab shows. */
  const pick = async (name: string, item = "New terminal") => {
    const before = tabIds();
    if (item === "New terminal") backquote(true);
    else {
      plusBtn()?.click();
      const m = await waitFor(() => menuOf("Open beside the chat"), 2000);
      itemIn(m, item)?.click();
    }
    const picker = await waitFor(() => q('.ed-picker[aria-label="Open terminal in"]'));
    const opt = await waitFor(() => [...(picker?.querySelectorAll<HTMLElement>(".opt") ?? [])].find((o) => textOf(o.querySelector(".label")) === name), 8000);
    if (!opt) return null;
    opt.click();
    return waitFor(() => { const t = shownTab(); return t && !before.includes(t) ? t : null; }, 10000);
  };
  const toChat = async (hash: string) => {
    window.location.hash = hash;
    return waitFor(() => (panelBtn() && chat() ? true : null), 8000);
  };
  const A = "#/chat", B = `#/chat/${encodeURIComponent(chatB.id)}`;

  if (phase === "b") {
    // after a restart: the width kept, and no terminal (quitting ended them)
    const kept = Number(localStorage.getItem(CHAT_SHARE));
    out.kept = kept;
    check(kept >= 54 && kept <= 56, `the width kept before the restart is still there (${localStorage.getItem(CHAT_SHARE)})`);
    if (!(await toChat(A))) { errors.push("no side-panel button on the Chat page"); return done(); }
    check(!island() && !strip() && (await terminalList()).length === 0, "after a restart the chat has no terminals, no island and no strip");
    const id = await pick("chat-site");
    if (!id || !(await viewInIsland(id))) { errors.push(`no terminal opened after the restart: ${textOf(q(".ed-row-note"))}`); return done(); }
    await sleep(250);
    out.afterRestart = sizes();
    check(Math.abs(shareNow() - kept) < 0.6, `after the restart the island has the kept width (${JSON.stringify(out.afterRestart)}, kept ${kept})`);
    for (const s of await terminalList()) await Promise.race([terminalClose(s.id).catch(() => {}), sleep(3000)]);
    return done();
  }

  // 1. chat A in its island; the top bar (HT-39): search, the status bar with the side-panel button at its end, the gear
  if (!(await toChat(A))) { errors.push("no side-panel button on the Chat page"); return done(); }
  await waitFor(() => q(".chat-msg"), 5000);
  const look = (el: Element | null) => { const cs = el ? getComputedStyle(el) : null; return cs ? { bg: cs.backgroundColor, radius: cs.borderTopLeftRadius,
    border: [cs.borderTopWidth, cs.borderRightWidth, cs.borderBottomWidth, cs.borderLeftWidth].join(" ") } : null; };
  const rectOf = (el: Element | null) => { const r = el?.getBoundingClientRect(); return r ? { l: r1(r.left), t: r1(r.top), r: r1(r.right), b: r1(r.bottom) } : null; };
  const ISLAND_DARK = "rgb(20, 21, 24)", ISLAND_LIGHT = "rgb(252, 252, 253)"; // bg (= island), Figma's since HT-37, dark's darker since HT-68
  const LINE_DARK = "rgb(40, 42, 47)", SELECTED_DARK = "rgb(41, 44, 50)", SELECTED_LIGHT = "rgb(230, 233, 240)";
  // HT-38: one flat surface: bg, square corners, no border of its own (the 1px lines are the handle and the strip's)
  const isIsland = (l: ReturnType<typeof look>, fill = ISLAND_DARK) => !!l && l.bg === fill && l.radius === "0px" && l.border === "0px 0px 0px 0px";
  // the tool strip: the line on its left (1px), 6px either side of its 28px buttons (HT-38)
  const STRIP_W = 41;
  const talk0 = q(".chat > .chat-main"), page0 = q(".main > .page-island");
  out.islandsBefore = { talk: look(talk0), page: look(page0), composer: getComputedStyle(q(".chat-composer") ?? document.body).borderTopWidth, chatR: rectOf(chat()), talkR: rectOf(talk0), pageR: rectOf(page0),
    children: [...(chat()?.children ?? [])].map((c) => c.className) };
  const I = out.islandsBefore as { chatR: { l: number; r: number } | null; talkR: { l: number; r: number } | null; children: string[] };
  check(isIsland(look(talk0)), `the conversation is flat on bg, square, no border (${JSON.stringify(out.islandsBefore)})`);
  check(look(page0)?.bg === ISLAND_DARK && look(page0)?.radius === "0px", `the page is solid bg under the chat, square (${JSON.stringify(look(page0))})`);
  // HT-9: no list of chats beside it: the conversation starts at the chat's left edge
  check(!q(".chat-threads") && same2(I.children, ["chat-main"]) && I.chatR && I.talkR && Math.abs(I.chatR.l - I.talkR.l) <= 6.5 && Math.abs(I.chatR.r - I.talkR.r) <= 6.5,
    `no list of chats: the conversation has the page's whole width (${JSON.stringify(out.islandsBefore)})`);
  check(getComputedStyle(q(".chat-composer") ?? document.body).borderTopWidth === "0px", "no line above the text box");
  const acts = [...(q(".topbar .chat-actions")?.children ?? [])].map((el) => (el.classList.contains("sb-room") ? "status bar" : el.getAttribute("aria-label") ?? textOf(el)));
  out.topBar = acts;
  // HT-39 QA: prep_chats' Chief is paused, as the text box's banner says: then a quiet "Chief paused" stands before the gear
  const chiefPaused = [...document.querySelectorAll(".chat-composer .chat-banner")].some((b) => textOf(b).includes("is paused"));
  out.chiefPaused = chiefPaused;
  check(same2(acts, chiefPaused ? ["Search", "status bar", "Chief paused", "Settings"] : ["Search", "status bar", "Settings"]) && !q(".topbar .crumbs") && !q(".topbar button.chat-open"),
    `the top bar has search, the status bar, "Chief paused" while the Chief is (${chiefPaused}) and the gear, with no Open, no crumb and no New chat (${acts.join(" | ")})`);
  const pb = panelBtn(), sbar = pb?.parentElement;
  out.panelButton = { title: pb?.title, label: pb?.getAttribute("aria-label"), pressed: pb?.getAttribute("aria-pressed"), last: !!pb && sbar?.lastElementChild === pb,
    icons: [...(pb?.querySelectorAll("svg") ?? [])].map((x) => x.getAttribute("class")), line: pb ? getComputedStyle(pb).borderLeftWidth : null };
  check(pb && pb.title === "Side panel" && pb.getAttribute("aria-label") === "Side panel" && pb.getAttribute("aria-pressed") === "false" && sbar?.lastElementChild === pb
    && !!pb.querySelector("svg.lucide-panel-right"), `the side-panel button (panel-right, Side panel) is the status bar's last, not pressed (${JSON.stringify(out.panelButton)})`);
  check(!island() && !strip() && chat()?.className === "chat" && centred(), `without anything open no island, no strip, the conversation centred (${chat()?.className}, ${JSON.stringify(cols())})`);
  out.colsBefore = cols();
  colsOk("without anything open");
  // with no terminal in the chat, New terminal (here Ctrl+Shift+`) opens the folder picker under the side-panel button
  backquote(true);
  const picker = await waitFor(() => q('.ed-picker[aria-label="Open terminal in"]'));
  out.picker = { title: textOf(picker?.querySelector(".ed-picker-title")), top: r1(picker?.getBoundingClientRect().top ?? 0), button: r1(panelBtn()?.getBoundingClientRect().bottom ?? 0) };
  check(textOf(picker?.querySelector(".ed-picker-title")) === "Open terminal in", `New terminal opens the picker titled Open terminal in (${JSON.stringify(out.picker)})`);
  check(picker && picker.getBoundingClientRect().top >= (panelBtn()?.getBoundingClientRect().bottom ?? 1e9) - 1, `the picker opens under the side-panel button (${JSON.stringify(out.picker)})`);
  picker?.querySelector<HTMLElement>("input")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
  await waitFor(() => (!q(".ed-picker") ? true : null), 2000);

  // 2. a pick starts a terminal in the side island, with the focus; the strip with the Terminal icon, 1, selected
  const id1 = await pick("chat-site");
  if (!id1) { errors.push(`picking chat-site opened no terminal: ${textOf(q(".ed-row-note"))}`); return done(); }
  const v1 = await viewInIsland(id1);
  if (!v1) { errors.push("the terminal's view didn't show in the chat's side island"); return done(); }
  const term = v1.term;
  check(!q(".ed-picker"), "the picker closes after a pick that starts");
  await sleep(300);
  out.opened = { ...sizes(), cls: chat()?.className, cols: term.cols, rows: term.rows, icon: iconState() };
  check(chat()?.className === "chat has-side has-strip" && island(), `the side island and the strip are the chat's last columns (${JSON.stringify(out.opened)})`);
  check(Math.abs(shareNow() - 45) < 0.6, `the island opens at 45% of the page's room (${JSON.stringify(out.opened)})`);
  check(await waitFor(() => (document.activeElement === term.textarea ? true : null), 2000), "the new terminal has the focus");
  check(textOf(q(".chat-term-where")) === site.path && /Mono|monospace/.test(getComputedStyle(q(".chat-term-where")!).fontFamily),
    `the island shows the terminal's folder in mono (${textOf(q(".chat-term-where"))})`);
  check(await waitFor(() => q(`.side [aria-label="Terminal"] a[data-term="${CSS.escape(id1)}"]`), 3000), "the sidebar's Terminal section lists it");
  // GA-302: while the island shows, the messages and the text box stay centred in the conversation (GA-296 started them at
  // its left), each as wide as before the island or filling the conversation when it is narrower than that
  out.withIsland = { cols: cols(), fit: colFit(), talk: r1(wd(q(".chat > .chat-main"))) };
  colsOk("while the island shows");
  const before = out.colsBefore as { w: number }[];
  check(before.length === cols().length && colFit().every((x, i) => Math.abs(x.w - Math.min(before[i].w, x.want)) <= 1),
    `while the island shows each column is as wide as before it, or as its box when that is narrower (${JSON.stringify({ before, now: colFit() })})`);
  // HT-38: the conversation, the side panel (its inner box) and the strip edge to edge, one 1px line (the handle) between
  // the conversation and the panel and one on the strip's left; the strip at the window's right edge
  const talk = q(".chat > .chat-main"), inner = q(".chat > .chat-side > .chat-side-in"), stripEl = strip(), btn = termIcon();
  const appRight = app?.getBoundingClientRect().right ?? window.innerWidth;
  const sideEdge = q(".chat > .chat-side > .term-handle");
  out.layout = { talk: rectOf(talk), island: rectOf(inner), strip: rectOf(stripEl), button: rectOf(btn), appRight: r1(appRight), islandLook: look(inner),
    edge: sideEdge ? { w: r1(sideEdge.getBoundingClientRect().width), bg: getComputedStyle(sideEdge).backgroundColor } : null,
    stripLine: stripEl ? { w: getComputedStyle(stripEl).borderLeftWidth, colour: getComputedStyle(stripEl).borderLeftColor } : null,
    btnLook: btn ? { bg: getComputedStyle(btn).backgroundColor, color: getComputedStyle(btn).color, h: r1(btn.getBoundingClientRect().height), w: r1(btn.getBoundingClientRect().width) } : null,
    stripRole: [stripEl?.getAttribute("role"), stripEl?.getAttribute("aria-label"), stripEl?.getAttribute("aria-orientation")] };
  const L = out.layout as Record<string, { l: number; t: number; r: number; b: number } | null>;
  check(isIsland(look(inner)), `the side panel is flat on bg, square, no border (${JSON.stringify(look(inner))})`);
  const E = out.layout as { edge: { w: number; bg: string } | null; stripLine: { w: string; colour: string } | null };
  check(L.talk && L.island && L.strip && Math.abs(L.island.l - L.talk.r - 1) <= 0.5 && Math.abs(L.strip.l - L.island.r) <= 0.5 && L.island.t === L.talk.t && L.island.b === L.talk.b
    && E.edge?.w === 1 && E.edge.bg === LINE_DARK && E.stripLine?.w === "1px" && E.stripLine.colour === LINE_DARK,
    `the conversation, the panel and the strip edge to edge, one 1px line between the conversation and the panel and one on the strip's left, the panel as tall as the conversation (${JSON.stringify(out.layout)})`);
  check(L.strip && Math.abs(appRight - L.strip.r) <= 0.5 && Math.abs(L.strip.r - L.strip.l - STRIP_W) <= 0.5 && L.strip.t === L.talk?.t,
    `the strip is ${STRIP_W}px wide (its line, 6px, a 28px button, 6px) at the window's right edge, from the conversation's top (${JSON.stringify(out.layout)})`);
  check(JSON.stringify(L.stripRole) === JSON.stringify(["toolbar", "Beside the chat", "vertical"]), `the strip is a vertical toolbar Beside the chat (${JSON.stringify(L.stripRole)})`);
  const btnLook = (out.layout as { btnLook: { bg: string; h: number; w: number } | null }).btnLook;
  check(btnLook && btnLook.bg === SELECTED_DARK && btnLook.h === 42 && btnLook.w === 28 && !!btn?.querySelector("svg.lucide-terminal"),
    `the Terminal icon is a 28 × 42 button, selected: a pill in selected (${JSON.stringify(btnLook)})`);
  check(JSON.stringify(iconState()) === JSON.stringify({ pressed: "true", n: "1", label: "Terminal, 1 open", title: "" }),
    `the Terminal icon says 1, selected, with its label and no title of its own (${JSON.stringify(iconState())})`);
  // GA-300: its tooltip is drawn as the notes say, 6px left of it and centred on it, its key after the label
  const tip1 = await stripTip(termIcon());
  check(tip1 === "Terminal, 1 open|Ctrl+`|6|0|described", `the Terminal icon's tooltip says Terminal, 1 open and Ctrl+\` (${tip1})`);
  out.pwd = await pwdIn(term, site.id);
  check(out.pwd, `pwd prints chat-site's folder ${site.id} (screen: ${JSON.stringify(termLines(term, true).filter(Boolean).slice(-4))})`);
  check(term.cols >= 30 && term.rows >= 10, `the terminal fits the island (${term.cols} × ${term.rows})`);

  // 3. New terminal in… adds a tab, shown, with the focus; the island's header; + and Ctrl+Shift+` start one in the shown
  // terminal's folder
  plusBtn()?.click();
  const menu1 = await waitFor(() => menuOf("Open beside the chat"), 2000);
  out.openMenu1 = itemsOf(menu1);
  check(JSON.stringify(itemsOf(menu1).map((i) => i.label)) === JSON.stringify(["Projects", "New terminal", "New terminal in…", "Open a file…", "Board"]), `with a terminal, +'s menu has Projects, New terminal, New terminal in…, Open a file… and Board (${JSON.stringify(out.openMenu1)})`);
  closeMenus();
  await waitFor(() => (!menuOf("Open beside the chat") ? true : null), 2000);
  const id2 = await pick("chat-other", "New terminal in…");
  const v2 = id2 ? await viewInIsland(id2) : null;
  check(v2 && same2(tabIds(), [id1, id2]), `New terminal in… adds a tab at the end (${tabIds().join(", ")})`);
  if (!id2 || !v2) return done();
  check(await waitFor(() => (document.activeElement === v2.term.textarea ? true : null), 2000), "the picked terminal has the focus");
  check(textOf(q(".chat-term-where")) === other.path, `the folder follows the shown terminal (${textOf(q(".chat-term-where"))})`);
  check(JSON.stringify(iconState()) === JSON.stringify({ pressed: "true", n: "2", label: "Terminal, 2 open", title: "" }), `the strip says 2 (${JSON.stringify(iconState())})`);
  const plus = q<HTMLButtonElement>('.chat-side .island-head button[aria-label="Open beside the chat"]');
  const own = q<HTMLButtonElement>('.chat-side .island-head button[aria-label="Own page"]'), hide = q<HTMLButtonElement>('.chat-side .island-head button[aria-label="Hide"]');
  out.head = { tabs: q(".chat-side .island-tabs")?.getAttribute("aria-label"), plus: [plus?.title, plus?.getAttribute("aria-haspopup")], own: own?.title, hide: hide?.title };
  check(q(".chat-side .island-tabs[role=tablist]")?.getAttribute("aria-label") === "Beside the chat" && plus?.title === "Open beside the chat" && plus.getAttribute("aria-haspopup") === "menu"
    && hide?.title === "Hide (Ctrl+`): terminals keep running" && !!own, `the header: the tabs Beside the chat, + (a menu), Own page and Hide with the notes' tooltips (${JSON.stringify(out.head)})`);
  plus?.click();
  const plusMenu = await waitFor(() => menuOf("Open beside the chat"), 2000);
  check(itemsOf(plusMenu).some((i) => i.label === "New terminal"), `+ opens a menu with New terminal (${JSON.stringify(itemsOf(plusMenu))})`);
  itemIn(plusMenu, "New terminal")?.click();
  const id3 = await waitFor(() => { const t = shownTab(); return t && t !== id1 && t !== id2 ? t : null; }, 10000);
  const v3 = id3 ? await viewInIsland(id3) : null;
  check(v3 && (await terminalList()).find((s) => s.id === id3)?.folder === other.id, "+ → New terminal starts another terminal in the shown terminal's folder");
  await sleep(300);
  backquote(true);
  const id4 = await waitFor(() => { const t = shownTab(); return t && ![id1, id2, id3].includes(t) ? t : null; }, 10000);
  out.ctrlShift = { tabs: tabIds().length, open: (await terminalList()).length, failed: textOf(q(".chat-side .ed-bar.failed")), icon: iconState() };
  check(id4 && (await terminalList()).find((s) => s.id === id4)?.folder === other.id && tabIds().length === 4 && iconState()?.n === "4",
    `Ctrl+Shift+\` starts one there too, and the strip says 4 (${JSON.stringify(out.ctrlShift)})`);

  // 4. × on a tab with a program running asks first; Cancel keeps it; Close ends it and the tab before shows. A middle click
  // on a waiting one closes it at once. Then the keys between tabs and F2.
  if (id4) await viewInIsland(id4);
  const t4 = id4 ? probeView(id4)?.term : null;
  if (t4 && id3 && id4) {
    await waitFor(() => termLines(t4).some((l) => l.trim()), 10000);
    await sleep(300);
    termType(t4, "sleep 600\r");
    const busy = await waitFor(() => (textOf(tabOf(id4)?.querySelector(".prog")) === "sleep" ? true : null), 6000);
    check(busy, `the tab says what runs in it (${textOf(tabOf(id4))})`);
    tabOf(id3)?.click();
    await waitFor(() => (shownTab() === id3 ? true : null), 2000);
    tabOf(id4)?.click();
    await waitFor(() => (shownTab() === id4 ? true : null), 2000);
    tabOf(id4)?.querySelector<HTMLButtonElement>(".x")?.click();
    const ask = await waitFor(() => q(".ed-ask"), 2000);
    out.ask = textOf(ask);
    check(ask && /sleep is still running in .+\. Close it and end sleep\?/.test(textOf(ask)), `× asks first while a program runs (${out.ask})`);
    if (ask) buttonByText(ask, "Cancel")?.click();
    await sleep(300);
    check(tabIds().includes(id4) && !(await terminalList()).find((s) => s.id === id4)?.ended, "Cancel keeps it running");
    tabOf(id4)?.querySelector<HTMLButtonElement>(".x")?.click();
    const ask2 = await waitFor(() => q(".ed-ask"), 2000);
    if (ask2) buttonByText(ask2, "Close")?.click();
    check(await waitFor(() => (!tabIds().includes(id4) ? true : null), 5000), "Close closes it");
    check(shownTab() === id3, `the tab before shows, as it was the last (${shownTab()})`);
    tabOf(id2)?.dispatchEvent(new MouseEvent("auxclick", { button: 1, bubbles: true, cancelable: true }));
    check(await waitFor(() => (!tabIds().includes(id2) && !q(".ed-ask") ? true : null), 5000), "a middle click closes a waiting terminal without asking");
    check(same2(tabIds(), [id1, id3]) && shownTab() === id3 && iconState()?.n === "2", `the shown tab stays, the strip says 2 (${tabIds().join(", ")} shown ${shownTab()}, ${JSON.stringify(iconState())})`);

    const t3 = probeView(id3)?.term;
    t3?.focus();
    t3?.textarea?.dispatchEvent(termKeyEvent("keydown", { key: "PageUp", code: "PageUp", keyCode: 33, ctrlKey: true }));
    check(await waitFor(() => (shownTab() === id1 ? true : null), 2000), `Ctrl+PgUp from inside the terminal shows the tab before (${shownTab()})`);
    await waitFor(() => (document.activeElement === term.textarea ? true : null), 2000);
    term.textarea?.dispatchEvent(termKeyEvent("keydown", { key: "PageDown", code: "PageDown", keyCode: 34, ctrlKey: true }));
    check(await waitFor(() => (shownTab() === id3 ? true : null), 2000), `Ctrl+PgDn shows the next tab (${shownTab()})`);
    tabOf(id3)?.focus();
    if (tabOf(id3)) keyOn(tabOf(id3)!, "ArrowLeft");
    check(await waitFor(() => (shownTab() === id1 ? true : null), 2000), `← on a tab shows the one before (${shownTab()})`);
    tabOf(id1)?.focus();
    if (tabOf(id1)) keyOn(tabOf(id1)!, "ArrowRight");
    check(await waitFor(() => (shownTab() === id3 ? true : null), 2000), `→ shows the next one (${shownTab()})`);
    if (tabOf(id3)) keyOn(tabOf(id3)!, "F2");
    const nameIn = await waitFor(() => tabOf(id3)?.querySelector<HTMLInputElement>("input.name-in") ?? null, 2000);
    if (nameIn) {
      typeInto(nameIn, "chat build");
      nameIn.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", bubbles: true, cancelable: true }));
    }
    check(nameIn && (await waitFor(() => (textOf(tabOf(id3)?.querySelector(".name")) === "chat build" ? true : null), 4000)), `F2 renames the tab (${textOf(tabOf(id3))})`);
  }

  // 5. Hide: sleep 600 keeps running in the first, the strip stays with none selected, the conversation centred; a click on
  // the icon shows the island again, a click on the selected icon hides it; Ctrl+` and Alt+1, also from inside the terminal
  tabOf(id1)?.click();
  await waitFor(() => (shownTab() === id1 && island()?.contains(term.element ?? null) ? true : null), 3000);
  termType(term, "sleep 600\r");
  await sleep(1200);
  q<HTMLButtonElement>('.chat-side button[aria-label="Hide"]')?.click();
  check(await waitFor(() => (!island() && strip() ? true : null), 2000), "Hide hides the island and the strip stays");
  // the app is drawn wider than the window, so it may have scrolled sideways since: its right edge now
  out.hidden = { cls: chat()?.className, icon: iconState(), strip: rectOf(strip()), talk: rectOf(q(".chat > .chat-main")), appR: r1(app?.getBoundingClientRect().right ?? window.innerWidth),
    bg: termIcon() ? getComputedStyle(termIcon()!).backgroundColor : null };
  check(chat()?.className === "chat has-strip" && JSON.stringify(iconState()) === JSON.stringify({ pressed: "false", n: "2", label: "Terminal, 2 open", title: "" })
    && (out.hidden as { bg: string }).bg === "rgba(0, 0, 0, 0)", `hidden: the strip with the Terminal icon, 2, none selected and no fill (${JSON.stringify(out.hidden)})`);
  const H = out.hidden as { strip: { l: number; r: number } | null; talk: { r: number } | null; appR: number };
  check(H.strip && H.talk && Math.abs(H.strip.l - H.talk.r) <= 0.5 && Math.abs(H.appR - H.strip.r) <= 0.5, `the conversation reaches the strip, its line right after it, at the window's edge (${JSON.stringify(out.hidden)})`);
  out.centredAgain = cols();
  check(centred(), `hidden, the conversation is centred as before (${JSON.stringify(out.centredAgain)})`);
  colsOk("hidden, the strip staying");
  const running = (await terminalList()).find((s) => s.id === id1);
  check(running && !running.ended && running.busy === "sleep", `its shell keeps running sleep 600 (${JSON.stringify(running && { busy: running.busy, ended: running.ended })})`);
  termIcon()?.click();
  check(await waitFor(() => (island()?.contains(term.element ?? null) && shownTab() === id1 ? true : null), 3000), "a click on the Terminal icon shows the island again, on the same terminal");
  check(iconState()?.pressed === "true", "and selects the icon");
  check(await waitFor(() => (document.activeElement === term.textarea ? true : null), 2000), "shown again, the terminal has the focus");
  termIcon()?.click();
  check(await waitFor(() => (!island() && strip() ? true : null), 2000), "a click on the selected icon hides the island");
  check((await terminalList()).find((s) => s.id === id1)?.busy === "sleep", "sleep 600 is still running");
  backquote();
  check(await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 3000), "Ctrl+` shows it again");
  await waitFor(() => (document.activeElement === term.textarea ? true : null), 2000);
  term.textarea?.dispatchEvent(termKeyEvent("keydown", { key: "`", code: "Backquote", keyCode: 192, ctrlKey: true }));
  check(await waitFor(() => (!island() && strip() ? true : null), 2000), "Ctrl+` hides it from inside the terminal");
  altDigit(1);
  check(await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 3000), "Alt+1 shows it");
  await waitFor(() => (document.activeElement === term.textarea ? true : null), 2000);
  // Alt+1 inside the terminal reaches the shell: the island stays
  term.textarea?.dispatchEvent(termKeyEvent("keydown", { key: "1", code: "Digit1", keyCode: 49, altKey: true }));
  await sleep(400);
  check(island() && iconState()?.pressed === "true", "Alt+1 inside the terminal reaches the shell: the island stays");
  (document.activeElement as HTMLElement | null)?.blur();
  altDigit(1);
  check(await waitFor(() => (!island() && strip() ? true : null), 2000), "Alt+1 on the page hides it");
  altDigit(1);
  await waitFor(() => (island() ? true : null), 2000);
  (document.activeElement as HTMLElement | null)?.blur();
  const now234 = () => ({ cls: chat()?.className, tabs: tabIds().join(","), shown: shownTab(), icons: [...document.querySelectorAll(".chat-strip .strip-btn")].map((b) => b.getAttribute("data-kind")) });
  // taken as the later ones are (with the tab shown), so the checks below compare like with like
  const before234 = now234();
  const shown234 = before234.shown;
  // GA-298: Alt+4 with no card does nothing; Alt+3 with no Board tab opens it (closed again here); Alt+2 with no Editor tab
  // opens Open a file…: the folder picker titled "Open a file in", as this chat has no project (closed again by a click outside)
  altDigit(4);
  await sleep(300);
  const after4 = now234();
  altDigit(3);
  const boardOpened = !!(await waitFor(() => q('.chat-side [data-tab="board:board"][aria-selected=true]'), 2000));
  q<HTMLButtonElement>('.chat-side [data-tab="board:board"] button.x')?.click();
  await waitFor(() => (!q('.chat-side [data-tab="board:board"]') ? true : null), 2000);
  // closing the Board shows the tab left of it (the last terminal): the one shown before is picked again, as the steps below use it
  if (shown234) q<HTMLElement>(`.chat-side .term-tab[data-term="${CSS.escape(shown234)}"]`)?.click();
  await waitFor(() => (shownTab() === shown234 ? true : null), 2000);
  (document.activeElement as HTMLElement | null)?.blur();
  altDigit(2);
  const filePicker = !!(await waitFor(() => q('.ed-picker[aria-label="Open a file in"]'), 3000));
  window.dispatchEvent(new MouseEvent("mousedown"));
  await waitFor(() => (!q(".ed-picker") ? true : null), 2000);
  const after234 = now234();
  out.alt234 = { before234, after4, boardOpened, filePicker, after234 };
  check(JSON.stringify(before234) === JSON.stringify(after4), `Alt+4 with no card does nothing (${JSON.stringify(out.alt234)})`);
  check(boardOpened && filePicker && JSON.stringify(before234) === JSON.stringify(after234) && JSON.stringify(after234.icons) === JSON.stringify(["terminal"]),
    `Alt+3 opens the Board tab, Alt+2 Open a file… (the picker "Open a file in"); both closed again, the terminals as they were (${JSON.stringify(out.alt234)})`);
  check((await terminalList()).find((s) => s.id === id1)?.busy === "sleep", "sleep 600 is still running after the keys");

  // 6. the icon's right-click menu: its head, Hide (on show) or Show with its key (hidden), a line, Close all in danger; the
  // context menu key opens it too; Show shows
  const ib = termIcon()!;
  const br = ib.getBoundingClientRect();
  ib.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: br.left + 10, clientY: br.top + 10, button: 2 }));
  const cm = await waitFor(() => menuOf("Terminal · 2 open"), 2000);
  out.stripMenu = { head: textOf(cm?.querySelector(".pop-head")), items: itemsOf(cm), sep: !!cm?.querySelector(".sep"), at: rectOf(cm) };
  check(cm && textOf(cm.querySelector(".pop-head")) === "Terminal · 2 open" && JSON.stringify(itemsOf(cm)) === JSON.stringify([
    { label: "Hide", kbd: "", off: false, danger: false }, { label: "Close all", kbd: "", off: false, danger: true }]) && !!cm.querySelector(".sep"),
  `the right-click menu: Terminal · 2 open, Hide, a line, Close all in danger (${JSON.stringify(out.stripMenu)})`);
  check(cm && Math.abs(cm.getBoundingClientRect().top - (br.top + 10)) <= 1 && cm.getBoundingClientRect().right <= window.innerWidth, `the menu opens at the pointer, inside the window (${JSON.stringify(out.stripMenu)})`);
  itemIn(cm, "Hide")?.click();
  check(await waitFor(() => (!island() && strip() && !menuOf("Terminal · 2 open") ? true : null), 2000), "the menu's Hide hides the island");
  termIcon()?.focus();
  termIcon()?.dispatchEvent(new KeyboardEvent("keydown", { key: "ContextMenu", code: "ContextMenu", bubbles: true, cancelable: true }));
  const cm2 = await waitFor(() => menuOf("Terminal · 2 open"), 2000);
  out.stripMenuHidden = { items: itemsOf(cm2), at: rectOf(cm2), icon: rectOf(termIcon()) };
  check(cm2 && JSON.stringify(itemsOf(cm2).map((i) => [i.label, i.kbd])) === JSON.stringify([["Show", "Ctrl+`"], ["Close all", ""]]),
    `the context menu key opens it; hidden it has Show with its key (${JSON.stringify(out.stripMenuHidden)})`);
  check(cm2 && cm2.getBoundingClientRect().right <= (termIcon()?.getBoundingClientRect().left ?? 0) + 1, `from the keyboard it opens left of the button (${JSON.stringify(out.stripMenuHidden)})`);
  itemIn(cm2, "Show")?.click();
  check(await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 3000), "the menu's Show shows the island");

  // 7. the drag handle: the 1px line left of the panel (HT-38), a vertical separator; between 360px of island and 400px of conversation;
  // a double click gives 45% back; ← and → move it 5%
  const handle = q<HTMLElement>(".chat-side > .term-handle");
  if (!handle) { errors.push("no drag handle on the island's left edge"); return done(); }
  const hr = handle.getBoundingClientRect(), ir = (q(".chat > .chat-side > .chat-side-in") ?? handle).getBoundingClientRect(), cr = q(".chat > .chat-main")!.getBoundingClientRect();
  out.handle = { w: r1(hr.width), l: r1(hr.left), r: r1(hr.right), islandL: r1(ir.left), talkR: r1(cr.right), cursor: getComputedStyle(handle).cursor, label: handle.getAttribute("aria-label"), now: handle.getAttribute("aria-valuenow") };
  check(handle.getAttribute("role") === "separator" && handle.getAttribute("aria-orientation") === "vertical" && getComputedStyle(handle).cursor === "col-resize"
    && Math.abs(hr.width - 1) <= 0.5 && Math.abs(hr.left - cr.right) <= 0.5 && Math.abs(hr.right - ir.left) <= 0.5, `the handle is the 1px line between the conversation and the panel, a vertical separator (${JSON.stringify(out.handle)})`);
  const drag = async (dx: number) => {
    const r = handle.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    handle.dispatchEvent(pe("pointerdown", x, y));
    for (let i = 1; i <= 4; i++) { handle.dispatchEvent(pe("pointermove", x + (dx * i) / 4, y)); await nextFrame(); }
    handle.dispatchEvent(pe("pointerup", x + dx, y));
    await sleep(150);
    return sizes();
  };
  const start = sizes();
  const grown = await drag(-80);
  check(Math.abs(grown.island - start.island - 80) <= 2 && Math.abs(start.talk - grown.talk - 80) <= 2, `dragging the edge left 80px widens the island 80px (${JSON.stringify({ start, grown })})`);
  check(Math.abs(Number(localStorage.getItem(CHAT_SHARE)) - shareNow()) < 0.2, `the width is kept when the pointer lets go (${localStorage.getItem(CHAT_SHARE)})`);
  colsOk("the island dragged 80px wider");
  const widest = await drag(-5000);
  // GA-302: the conversation at its 400px is narrower than a column may be: each fills it, with the same space either side
  const atWidest = { cols: cols(), fit: colFit() };
  colsOk("the island at its widest");
  const narrow = await drag(5000);
  // and with the island at its 360px the conversation has room beside its columns: the same on their left and right
  const atNarrow = { cols: cols(), fit: colFit() };
  colsOk("the island at its narrowest");
  check(atNarrow.cols.length > 0 && atNarrow.cols.every((x) => x.left >= 20), `with the island at 360px the columns have room on their left and right (${JSON.stringify(atNarrow)})`);
  out.drag = { start, grown, widest, narrow, atWidest, atNarrow };
  check(Math.abs(widest.talk - 400) <= 1.5, `dragging far left leaves the conversation 400px (${JSON.stringify(widest)})`);
  check(Math.abs(narrow.island - 360) <= 1.5, `dragging far right stops at 360px of island (${JSON.stringify(narrow)})`);
  check(Math.abs(widest.strip - STRIP_W) <= 0.5 && Math.abs(narrow.strip - STRIP_W) <= 0.5, `the strip keeps its ${STRIP_W}px while dragging`);
  handle.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true }));
  await sleep(200);
  out.doubleClick = { ...sizes(), kept: localStorage.getItem(CHAT_SHARE), now: handle.getAttribute("aria-valuenow") };
  check(Math.abs(shareNow() - 45) < 0.6 && localStorage.getItem(CHAT_SHARE) === "45" && handle.getAttribute("aria-valuenow") === "45", `a double click gives 45% back (${JSON.stringify(out.doubleClick)})`);
  handle.focus();
  keyOn(handle, "ArrowLeft");
  await sleep(150);
  check(Math.abs(shareNow() - 50) < 0.6 && handle.getAttribute("aria-valuenow") === "50", `← widens it 5% (${r1(shareNow())})`);
  keyOn(handle, "ArrowRight");
  await sleep(150);
  check(Math.abs(shareNow() - 45) < 0.6, `→ narrows it 5% (${r1(shareNow())})`);
  colsOk("back at 45% from the keys");
  await sleep(200);
  check(Math.abs(term.cols - (out.opened as { cols: number }).cols) <= 2, `back at 45% the terminal has the columns it opened with (${term.cols}, ${(out.opened as { cols: number }).cols})`);

  // 8. tabs per chat: chat B shows none of A's (no island, no strip), and its own terminal only; Earlier chats
  // none; back in A (also from another page) its tabs, the shown one and its width are there, and sleep 600 still runs
  const tabsA = tabIds(), shownA = shownTab(), shareA = r1(shareNow());
  const backInA = (where: string) => {
    const ok = island()?.contains(term.element ?? null) && same2(tabIds(), tabsA) && shownTab() === shownA && Math.abs(shareNow() - shareA) < 0.6 && iconState()?.n === String(tabsA.length);
    check(ok, `${where}: back in chat A its tabs, the shown terminal and the width are there (${tabIds().join(", ")} shown ${shownTab()}, ${r1(shareNow())}%, ${JSON.stringify(iconState())})`);
  };
  const nothingOpen = (where: string) => check(!island() && !strip() && chat()?.className === "chat" && !q(".chat-side .term-tab"),
    `${where} shows none of chat A's tabs: no island, no strip (${chat()?.className}, ${tabIds().join(", ")})`);
  await toChat(B);
  await waitFor(() => (location.hash === B && q(".chat-msg") ? true : null), 5000);
  await sleep(300);
  nothingOpen("chat B");
  check(centred(), `chat B's conversation is centred (${JSON.stringify(cols())})`);
  const stillA = (await terminalList()).filter((s) => tabsA.includes(s.id) && !s.ended);
  check(stillA.length === tabsA.length && stillA.find((s) => s.id === id1)?.busy === "sleep", `chat A's terminals keep running while chat B shows (${JSON.stringify(stillA.map((s) => [s.name, s.busy]))})`);
  const idB = await pick("chat-site");
  const vB = idB ? await viewInIsland(idB) : null;
  out.chatB = { tabs: tabIds(), icon: iconState() };
  check(vB && same2(tabIds(), [idB]) && iconState()?.n === "1", `a terminal opened in chat B is its only tab (${JSON.stringify(out.chatB)})`);
  // B is an earlier chat, there to read: its crumb goes to Earlier chats
  check(q(".chat-read-only") && !q(".composer-box"), "chat B is there to read, also with a terminal beside it");
  q<HTMLAnchorElement>('.topbar .crumbs a[href="#/chats"]')?.click();
  await waitFor(() => (location.hash === "#/chats" && q(".chat-archive") ? true : null), 5000);
  await sleep(300);
  nothingOpen("Earlier chats");
  // GA-302: a terminal opened in Earlier chats shows in its own side island; its search and its list stay centred
  // in their island, one under the other, and closing it (no program runs) leaves no island and no strip
  const idArc = await pick("chat-site");
  const vArc = idArc ? await viewInIsland(idArc) : null;
  await sleep(300);
  const arcHead = () => rectOf(q(".chat > .chat-archive > .archive-head .chat-col")), arcList = () => rectOf(q(".chat > .chat-archive > .chat-scroll .chat-col"));
  out.archiveSide = { cls: chat()?.className, tabs: tabIds(), cols: cols(), fit: colFit(), head: arcHead(), list: arcList(), rows: document.querySelectorAll(".chat-archive .archive-row").length };
  check(vArc && chat()?.className === "chat has-side has-strip" && same2(tabIds(), [idArc]) && q(".chat > .chat-archive"),
    `a terminal opened in Earlier chats shows in its own side island (${JSON.stringify(out.archiveSide)})`);
  colsOk("Earlier chats with its island");
  // one under the other: their middles apart by at most half the list's scrollbar (the list is centred in the room left of it)
  const aH = arcHead(), aL = arcList(), arcScroll = q<HTMLElement>(".chat > .chat-archive > .chat-scroll");
  const arcBar = arcScroll ? arcScroll.offsetWidth - arcScroll.clientWidth : 0;
  (out.archiveSide as Record<string, unknown>).scrollbar = arcBar;
  check(aH && aL && Math.abs((aH.l + aH.r) / 2 - (aL.l + aL.r) / 2) <= arcBar / 2 + 1 && document.querySelectorAll(".chat-archive .archive-row").length > 0,
    `Earlier chats' search and its list are centred the same way, one under the other (${JSON.stringify(out.archiveSide)})`);
  // the island narrowed 15% with → on its edge: Earlier chats' island now has room beside its columns, on both sides the
  // same; ← three times gives the width back
  const arcEdge = q<HTMLElement>(".chat > .chat-side > .term-handle"), arcShare = r1(shareNow());
  if (arcEdge) { arcEdge.focus(); for (let i = 0; i < 3; i++) { keyOn(arcEdge, "ArrowRight"); await sleep(150); } }
  out.archiveRoom = { share: r1(shareNow()), talk: r1(wd(q(".chat > .chat-main"))), cols: cols(), fit: colFit() };
  colsOk("Earlier chats with its island narrowed");
  check(arcEdge && shareNow() < arcShare - 5 && cols().every((x) => x.left >= 20), `with its island narrowed Earlier chats' columns have room on their left and right (${JSON.stringify(out.archiveRoom)})`);
  if (arcEdge) { for (let i = 0; i < 3; i++) { keyOn(arcEdge, "ArrowLeft"); await sleep(150); } }
  check(Math.abs(shareNow() - arcShare) < 0.6, `← three times gives the island its width back (${r1(shareNow())}, ${arcShare})`);
  (document.activeElement as HTMLElement | null)?.blur();
  if (idArc) tabOf(idArc)?.querySelector<HTMLButtonElement>(".x")?.click();
  check(await waitFor(() => (!island() && !strip() && chat()?.className === "chat" ? true : null), 5000), `closing Earlier chats' terminal hides its island and its strip (${chat()?.className})`);
  colsOk("Earlier chats after its terminal closed");
  await toChat(A);
  check(await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 5000), "back in chat A the view is in the island again");
  await sleep(300);
  backInA("from chat B and Earlier chats");
  check(!tabIds().includes(idB ?? "-"), "chat B's terminal isn't among chat A's tabs");
  check((await terminalList()).find((s) => s.id === id1)?.busy === "sleep", "back in chat A sleep 600 still runs");
  window.location.hash = "#/tasks";
  await sleep(700);
  check(!island() && !strip() && (await terminalList()).filter((s) => tabsA.includes(s.id) && !s.ended).length === tabsA.length, "on another page the chat's terminals keep running");
  check(q(`.side [aria-label="Terminal"] a[data-term="${CSS.escape(id1)}"]`), "and the sidebar lists them");
  await toChat(A);
  check(await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 5000), "back on the Chat page the view is in chat A's island");
  await sleep(200);
  // GA-298 QA: Open a file… was asked once in this chat (Alt+2 above); back on the Chat page nothing opens by itself
  await sleep(500);
  out.backOpened = { picker: q(".ed-picker")?.getAttribute("aria-label") ?? null, goTo: !!q(".ed-goto-pal") };
  check(!q(".ed-picker") && !q(".ed-goto-pal"), `back on the Chat page from another page, Open a file… doesn't open again by itself (${JSON.stringify(out.backOpened)})`);
  if (q(".ed-picker")) { window.dispatchEvent(new MouseEvent("mousedown")); await sleep(200); }
  backInA("from another page");
  // chat B's own terminal: back there it shows, and × closes it (no program runs): its island and strip go
  await toChat(B);
  await waitFor(() => (idB && tabOf(idB) ? true : null), 5000);
  check(idB && same2(tabIds(), [idB]) && iconState()?.n === "1", `back in chat B its own terminal shows (${tabIds().join(", ")})`);
  if (idB) tabOf(idB)?.querySelector<HTMLButtonElement>(".x")?.click();
  check(await waitFor(() => (!island() && !strip() && chat()?.className === "chat" ? true : null), 5000), `closing chat B's last tab hides its island, and the strip goes (${chat()?.className})`);
  await toChat(A);
  await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 5000);
  await sleep(200);
  backInA("after chat B closed its own");
  // HT-9: the main chat's own address shows the same chat with the same tabs.
  await toChat(`#/chat/${encodeURIComponent(chatA.id)}`);
  await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 5000);
  await sleep(200);
  backInA("at the main chat's own address");
  check(!q(".chat-read-only"), "the main chat at its own address can be written in");
  await toChat(A);
  await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 5000);

  // 9. Own page: the shown tab on its own page, #/terminal/<id>; its tab closes here, its shell keeps running. While another
  // place has a terminal of the island, the island offers Show here.
  if (id3 && tabIds().includes(id3)) {
    tabOf(id3)?.click();
    await waitFor(() => (shownTab() === id3 ? true : null), 2000);
    const ownName = (await terminalList()).find((s) => s.id === id3)?.name ?? "";
    check(q<HTMLButtonElement>('.chat-side button[aria-label="Own page"]')?.title === `Open ${ownName} on its own page`, `Own page's tooltip names the tab (${q<HTMLButtonElement>('.chat-side button[aria-label="Own page"]')?.title})`);
    const t3 = probeView(id3)?.term;
    q<HTMLButtonElement>('.chat-side button[aria-label="Own page"]')?.click();
    const onPage = await waitFor(() => (location.hash === `#/terminal/${encodeURIComponent(id3)}` && q(".term-page .term-place")?.contains(t3?.element ?? null) ? true : null), 5000);
    check(onPage, `Own page shows the terminal on #/terminal/<id> (${location.hash})`);
    await toChat(A);
    await waitFor(() => (island() ? true : null), 5000);
    await sleep(200);
    check(!tabIds().includes(id3) && same2(tabIds(), [id1]) && iconState()?.n === "1", `back in the chat its tab is gone (${tabIds().join(", ")}, ${JSON.stringify(iconState())})`);
    check((await terminalList()).find((s) => s.id === id3 && !s.ended), "and its shell still runs, on its own page");
  }
  const ownName1 = (await terminalList()).find((s) => s.id === id1)?.name ?? "";
  const box = document.createElement("div");
  box.style.cssText = "position:fixed;right:0;bottom:0;width:520px;height:240px;display:flex;flex-direction:column;z-index:100";
  document.body.appendChild(box);
  const root = createRoot(box);
  root.render(createElement(TerminalView, { id: id1, place: { kind: "page" } }));
  const away = await waitFor(() => (box.contains(term.element ?? null) ? q(".chat-side .term-away") : null), 3000);
  check(away && textOf(away) === `${ownName1} is on its own page.Show here`, `the island shows Show here while the page has it (${textOf(away)})`);
  if (away) buttonByText(away, "Show here")?.click();
  check(await waitFor(() => (island()?.contains(term.element ?? null) ? true : null), 3000), "Show here brings it back to the island");
  out.awayChat = textOf(box.querySelector(".term-away"));
  root.unmount();
  box.remove();

  // 10. narrow windows: the conversation keeps 400px while the island has its 360, and the strip stays
  if (app) {
    const at = async (w: number) => { app.style.width = `${w}px`; await sleep(300); const s = sizes(); return { w, ...s, cls: chat()?.className,
      stripR: r1(strip()?.getBoundingClientRect().right ?? 0),
      appR: r1(app.getBoundingClientRect().right), scroll: document.documentElement.scrollWidth - document.documentElement.clientWidth }; };
    const n1100 = await at(1100);
    check(n1100.cls === "chat has-side has-strip" && n1100.talk >= 399.5 && n1100.island >= 359.5 && Math.abs(n1100.strip - STRIP_W) <= 0.5
      && Math.abs(n1100.appR - n1100.stripR) <= 0.5, `1100px wide: the conversation keeps 400px, the island 360px, the strip stays at the edge (${JSON.stringify(n1100)})`);
    colsOk("1100px wide with the island");
    const n1000 = await at(1000);
    colsOk("1000px wide with the island");
    // GA-302: at 900 × 600 with the island (the sidebar open, the conversation narrower than its 400px there) the columns
    // fill the conversation, the text box in it in full and nothing scrolls the page sideways. The same drawn with GA-296's
    // rule back (the columns at the conversation's left) must be the same to the pixel: a column that fills its conversation
    // can't move, so whatever is too wide for it at this width (`wide`) was so before GA-302 too.
    app.style.height = "600px";
    const n900 = await at(900);
    const look900 = () => ({ cls: chat()?.className, cols: cols(), fit: colFit(), box: rectOf(q(".chat > .chat-main .composer-box")), talk: rectOf(q(".chat > .chat-main")),
      wide: sideways([".main", ".chat-main", ".chat-scroll", ".chat-col", ".composer-box", ".chat-msg"]) });
    const now900 = look900();
    const ga296 = document.createElement("style");
    ga296.textContent = ".chat.has-side .chat-col { margin-left: 0; }";
    document.head.appendChild(ga296);
    await sleep(200);
    const was900 = look900();
    ga296.remove();
    await sleep(200);
    const app900 = rectOf(app);
    out.at900x600 = { now: now900, withGA296: was900, app: app900, scroll: n900.scroll };
    check(now900.cols.length > 0 && now900.cols.every((x) => Math.abs(x.left) <= 1 && Math.abs(x.right) <= 1) && now900.fit.every((x) => Math.abs(x.w - x.want) <= 1),
      `at 900 × 600 with the island the columns fill the conversation (${JSON.stringify(out.at900x600)})`);
    // HT-9 QA: the text box's top aside. Its placeholder, "Ask the Chief. @ names a project", wraps here, and the empty box
    // stays 10px taller until the next restyle (here the style added), which then lays it out 10px shorter: not GA-302's question
    const laid = (l: ReturnType<typeof look900>) => JSON.stringify({ ...l, box: l.box && { l: l.box.l, r: l.box.r, b: l.box.b } });
    check(laid(now900) === laid(was900), `at 900 × 600 with the island the conversation is laid out as before GA-302, with GA-296's rule (${JSON.stringify(out.at900x600)})`);
    const { box: box900, talk: talk900 } = now900;
    check(box900 && talk900 && app900 && box900.l >= talk900.l - 0.5 && box900.r <= talk900.r + 0.5 && box900.t >= talk900.t - 0.5 && box900.b <= talk900.b + 0.5
      && talk900.b <= app900.b + 0.5 && n900.scroll <= 0 && !now900.wide.some((w) => w.startsWith("page ")),
    `at 900 × 600 with the island the text box is in the conversation in full, and the page doesn't scroll sideways (${JSON.stringify(out.at900x600)})`);
    app.style.height = "";
    out.narrow = { n1100, n1000, n900 };
    check([n1000, n900].every((n) => n.cls === "chat has-side has-strip" && Math.abs(n.strip - STRIP_W) <= 0.5 && Math.abs(n.appR - n.stripR) <= 0.5),
      `narrower still the island shows and the strip stays at the edge (${JSON.stringify(out.narrow)})`);
    q<HTMLButtonElement>('.chat-side button[aria-label="Hide"]')?.click();
    await waitFor(() => (!island() ? true : null), 2000);
    const h1000 = await at(1000);
    out.narrowHidden = h1000;
    check(h1000.cls === "chat has-strip" && h1000.talk >= 399.5 && Math.abs(h1000.strip - STRIP_W) <= 0.5, `1000px wide with the island hidden: the conversation has 400px, the strip stays (${JSON.stringify(h1000)})`);
    const h900 = await at(900);
    out.narrowHidden900 = h900;
    check(h900.talk >= 399.5 && Math.abs(h900.strip - STRIP_W) <= 0.5,
      `900px wide with the island hidden: the conversation keeps 400px, the strip stays (${JSON.stringify(h900)})`);
    termIcon()?.click();
    await waitFor(() => (island() ? true : null), 2000);
    await wide(true);
  }

  // 11. the largest text size, then light: the island and the strip fit, nothing scrolls sideways; in light the panel and
  // the conversation are bg's near-white and the selected pill light selected
  const looks = getAppearance();
  await wide(false);
  setAppearance({ ui: 16.5, chat: 20, docs: 20 }, false);
  await sleep(500);
  out.largest = { ...sizes(), cls: chat()?.className, scroll: document.documentElement.scrollWidth - document.documentElement.clientWidth };
  check(island() && wd(island()) >= 359.5 && wd(q(".chat > .chat-main")) >= 399.5 && Math.abs(wd(strip()) - STRIP_W) <= 0.5 && document.documentElement.scrollWidth <= document.documentElement.clientWidth,
    `at the largest text size the island, the conversation and the strip fit (${JSON.stringify(out.largest)})`);
  colsOk("at the largest text size with the island");
  setAppearance({ theme: "light" }, false);
  await sleep(300);
  out.light = { island: getComputedStyle(q(".chat-side-in")!).backgroundColor, pill: termIcon() ? getComputedStyle(termIcon()!).backgroundColor : null, talk: getComputedStyle(q(".chat > .chat-main")!).backgroundColor };
  check(JSON.stringify(out.light) === JSON.stringify({ island: ISLAND_LIGHT, pill: SELECTED_LIGHT, talk: ISLAND_LIGHT }), `in light the panel and the conversation are bg's near-white and the selected pill light selected (${JSON.stringify(out.light)})`);
  setAppearance(looks, false);
  await wide(true);

  // HT-9: a message sent in the main chat leaves the address and the tabs as they are, and makes no other chat. After the
  // narrow windows, as the fake's answer is one long word. prep_chats leaves the Chief paused, which turns the text box off:
  // active for this message, paused again after.
  await setAgentStatus(chatA.agentId, "active");
  const box0 = await waitFor(() => (q(".composer-box") && !q(".composer-box.disabled") ? composer() : null), 5000);
  const chatsBefore = (await listChatThreads(50)).length;
  if (box0) {
    typeIn(box0, "GA-296 side island");
    enter(box0);
    const sent = await waitFor(() => (userSaid("GA-296 side island") ? true : null), 8000);
    await sleep(400);
    out.sentInMain = { sent, hash: location.hash, chats: [chatsBefore, (await listChatThreads(50)).length], tabs: tabIds() };
    check(sent && location.hash === A && (await listChatThreads(50)).length === chatsBefore, `a message in the main chat stays there and makes no other chat (${JSON.stringify(out.sentInMain)})`);
    check(island() && same2(tabIds(), [id1]) && iconState()?.n === "1", `after a message in the main chat its terminal is still there (${JSON.stringify(out.sentInMain)}, ${JSON.stringify(iconState())})`);
  } else check(false, "no text box in the main chat");
  await setAgentStatus(chatA.agentId, "paused").catch(() => {});

  // 12. the width for the restart: 55%; Close all on the strip asks while sleep 600 runs (Cancel keeps them), then closes
  // every terminal of the chat: no island, no strip
  const edge = q<HTMLElement>(".chat-side > .term-handle");
  edge?.focus();
  for (let i = 0; i < 2; i++) { if (edge) keyOn(edge, "ArrowLeft"); await sleep(150); }
  out.kept = localStorage.getItem(CHAT_SHARE);
  check(localStorage.getItem(CHAT_SHARE) === "55", `← twice keeps 55% (${out.kept})`);
  // a fresh sleep in the first (the one from step 5 may have ended), then a second terminal, so Close all has two
  term.input("\x03", true);
  await sleep(300);
  termType(term, "sleep 600\r");
  for (let i = 0; i < 60; i++) { if ((await terminalList()).find((s) => s.id === id1)?.busy === "sleep") break; await sleep(100); }
  const mine = tabIds();
  backquote(true);
  const id5 = await waitFor(() => { const t = shownTab(); return t && !mine.includes(t) ? t : null; }, 10000);
  const all = tabIds();
  check(id5 && all.length === 2 && (await terminalList()).find((s) => s.id === id1)?.busy === "sleep", `two terminals before Close all, sleep 600 in one (${all.join(", ")})`);
  const ib2 = termIcon()!;
  const b2 = ib2.getBoundingClientRect();
  ib2.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: b2.left + 10, clientY: b2.top + 10, button: 2 }));
  const cm3 = await waitFor(() => menuOf(`Terminal · ${all.length} open`), 2000);
  itemIn(cm3, "Close all")?.click();
  const askAll = await waitFor(() => q('.ed-ask[aria-label="Close all terminals"]'), 2000);
  out.askAll = textOf(askAll?.querySelector("p"));
  check(askAll && new RegExp(`^sleep is still running in ${ownName1.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\. Close it and end sleep\\?$`).test(String(out.askAll)),
    `Close all asks today's question while sleep runs (${out.askAll})`);
  if (askAll) buttonByText(askAll, "Cancel")?.click();
  await sleep(400);
  check(same2(tabIds(), all) && (await terminalList()).filter((s) => all.includes(s.id) && !s.ended).length === all.length, "Cancel keeps them all running");
  const ib3 = termIcon()!;
  const b3 = ib3.getBoundingClientRect();
  ib3.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: b3.left + 10, clientY: b3.top + 10, button: 2 }));
  const cm4 = await waitFor(() => menuOf(`Terminal · ${all.length} open`), 2000);
  itemIn(cm4, "Close all")?.click();
  const askAll2 = await waitFor(() => q('.ed-ask[aria-label="Close all terminals"]'), 2000);
  if (askAll2) buttonByText(askAll2, "Close")?.click();
  check(await waitFor(() => (!island() && !strip() && chat()?.className === "chat" ? true : null), 5000), `Close all closes every terminal of the chat: no island, no strip (${chat()?.className})`);
  const left = (await terminalList()).filter((s) => all.includes(s.id));
  check(left.length === 0, `and ends them (${JSON.stringify(left.map((s) => s.name))})`);
  check(centred(), `and the conversation is centred again (${JSON.stringify(cols())})`);
  colsOk("after Close all");
  for (const s of await terminalList()) await Promise.race([terminalClose(s.id).catch(() => {}), sleep(3000)]);
  await wide(false);
  await sleep(1500); // WebKit writes localStorage to disk a moment later
  return done();
}

// ---------- Open in terminal under a Chief answer (GA-279) ----------
// GIZAI_SELFTEST_MODE=terminal:chat-run on route terminal (scripts/ui-test.sh: prep_chats' Chief, prep_chat_terminal's chat
// "How do I test GA-279?", /bin/sh as the shell, a scratch home folder with ~/Herd/doq-studio and resources/embed-test in it,
// ~/Herd/shop, ~/Herd/kade-portal and ~/Herd/invoice-api). Under each of the Chief's text messages that asks you to run a
// command, and only there (not under a tool call, a message that only mentions commands or files, plain text or yours): one
// quiet button per folder it names, in the order named and at most 3, right under the message and left-aligned with it;
// Open in terminal… for none. A click opens the chat's side island with a terminal in the folder (pwd prints it), with
// the focus, and nothing typed; a second click shows the same one while it waits; while a program runs in it a click starts
// a new tab there, which a click under the message that names a subfolder shows again; the second folder's button opens its
// own; Open in terminal… opens the picker titled "Open terminal in" under it, and a pick opens a terminal there. In the
// narrow conversation beside the panel the row of three buttons wraps.
// GA-298 QA: the row is under the whole answer now (its last part; one row per answer), so prep_chat_terminal puts a
// question of yours between the answers and each answer is checked by its row; the chat is long, so a message is scrolled
// into sight before it is read (only what is near sight is in the page, GA-190). Then GA-298's answer: its row Open KADE-1,
// KADE-2, KADE-3, and 1 more (GFW-1, in a menu), Open board, Open in Editor page.html:30 and Open in terminal, with their
// icons; nothing beside the chat before a click; and 1 more opens GFW-1 in a Card tab; Open in Editor opens page.html (at
// doq-studio's top: a file in a folder there is "Ignored by git" here, as the scratch home is in .devdata) in an
// Editor tab at line 30, marked (the band and its number), Ln 30, Col 1, Save off until a change, and Save writes it; Ctrl+W
// with a change asks first (Cancel keeps it); Open board opens the Board tab of the chat's project (Kade portal, from the
// cards the answers link) with the chat's cards marked and a click on one opens its Card tab; Alt+3 and Alt+2 show the
// Board and the Editor, Alt+3 on the Board hides the island; the strip counts Terminal, Editor 1, Board 1, Card 2; Own page
// with a change asks, Save and close saves and opens the Editor page at page.html, line 30. Dragging on the Board tab isn't
// done here (it is the Tasks page's Board and its drop rules: the board probe).
async function chatRunProbe() {
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });

  const folders = await editorFolders();
  const named = (name: string) => folders.find((f) => f.kind === "root" && f.name === name);
  const doq = named("doq-studio"), shop = named("shop"), kade = named("kade-portal");
  if (!doq || !shop || !kade) { errors.push(`no folders doq-studio, shop and kade-portal (${folders.map((f) => `${f.kind} ${f.name}`).join(", ")})`); return done(); }
  const thread = (await listChatThreads(50)).find((t) => t.title === "How do I test GA-279?");
  if (!thread) { errors.push("no chat How do I test GA-279?"); return done(); }
  window.location.hash = `#/chat/${thread.id}`;

  const texts = () => [...document.querySelectorAll<HTMLElement>(".chat-main .chat-group.agent .chat-msg.agent:not(.draft)")];
  /** The row of buttons of the answer a message is in (GA-298: one, under the whole answer). */
  const rowOf = (m: Element | null | undefined) => (m?.closest(".chat-body")?.querySelector<HTMLElement>(":scope > .msg-term") ?? null);
  const buttonsIn = (row: Element | null) => [...(row?.querySelectorAll<HTMLButtonElement>(".msg-term-row > button") ?? [])];
  const labelsOf = (row: Element | null) => buttonsIn(row).map((b) => textOf(b));
  const message = (start: string) => texts().find((m) => textOf(m).startsWith(start)) ?? null;
  /** A Chief text message by its start, scrolled into sight (from the top down while it isn't in the page). */
  const find = async (start: string) => {
    let m = message(start);
    const s = q<HTMLElement>(".chat-main .chat-scroll");
    for (let top = 0; !m && s && top <= s.scrollHeight; top += Math.max(200, Math.round(s.clientHeight / 2))) {
      s.scrollTop = top;
      await sleep(150);
      m = message(start);
    }
    if (!m) return null;
    m.scrollIntoView({ block: "center" });
    await sleep(200);
    return message(start);
  };
  /** The row of the answer a message starting so is in, in sight. */
  const rowNow = async (start: string) => rowOf(await find(start));
  const panel = () => q<HTMLElement>(".chat > .chat-side");
  const shownTab = () => q(".chat-side .term-tab[aria-selected=true]")?.getAttribute("data-term") ?? null;
  const tabIds = () => [...document.querySelectorAll(".chat-side .term-tab")].map((t) => t.getAttribute("data-term") ?? "");
  const r1 = (n: number) => Math.round(n * 10) / 10;
  const viewInPanel = (id: string) => waitFor(() => { const v = probeView(id); return v && v.renderer !== "none" && panel()?.contains(v.term.element ?? null) ? v : null; }, 10000);
  const pwdIn = async (term: Terminal, path: string) => {
    await waitFor(() => termLines(term).some((l) => l.trim()), 10000); // the prompt
    await sleep(300);
    termType(term, "pwd\r");
    return waitFor(() => (termLines(term).map((l) => l.trimEnd()).join("").includes(`pwd${path}`) ? path : null), 5000);
  };
  /** The chat's terminals seen so far (a hidden panel has no tabs in the page). */
  const seen: string[] = [];
  /** A click on a button under a message; the terminal shown then, once its view is in the panel: a new one once it started
   *  (a few seconds at most), else the one the panel shows. */
  const press = async (b: HTMLButtonElement | undefined) => {
    b?.click();
    const fresh = await waitFor(() => { const t = shownTab(); return t && panel() && !seen.includes(t) ? t : null; }, 4000);
    const id = fresh ?? (panel() ? shownTab() : null);
    if (!id) return null;
    const v = await viewInPanel(id);
    if (!v) return null;
    if (fresh) seen.push(fresh);
    return { id, term: v.term, isNew: !!fresh };
  };

  // 1. the rows, one under each answer (GA-298): under the Chief's answers that ask you to run a command, one button per
  //    folder named, in order; GA-298's answer has its cards, Open board and Open in Editor first
  if (!(await waitFor(() => texts()[0] ?? null, 8000))) { errors.push(`the chat's messages didn't show (${texts().length})`); return done(); }
  const open = (path: string) => `Open in terminal${path}`;
  const want: [string, string[] | null][] = [
    ["Before you test, i", [open(doq.path)]],
    [`In ${doq.path}/resou`.slice(0, 18), [open(doq.path)]],
    [`In ${doq.id}`.slice(0, 18), [open(doq.path)]],
    ["Run composer insta", ["Open in terminal…"]],
    [`In ${shop.path}: run`.slice(0, 18), [open(shop.path), open(doq.path)]],
    ["Run npm ci in ~/He", [open(doq.path), open(shop.path), open(kade.path)]],
    ["All done: GA-279 i", null],
    ["I moved", ["Open KADE-1", "Open KADE-2", "Open KADE-3", "and 1 more", "Open board", "Open in Editorpage.html:30", open(doq.path)]],
  ];
  const rows: [string, string[] | null][] = [];
  for (const [start, w] of want) {
    const m = await find(start);
    // the buttons once the folders (and GA-298's file) are known
    if (m && w) await waitFor(() => (labelsOf(rowOf(m)).length >= w.length ? true : null), 5000);
    rows.push([m ? start : `${start} (not found)`, rowOf(message(start)) ? labelsOf(rowOf(message(start))) : null]);
  }
  out.rows = rows;
  check(JSON.stringify(rows) === JSON.stringify(want), `the rows under the Chief's answers (${JSON.stringify(rows)}, want ${JSON.stringify(want)})`);
  check(!q(".chat-main .tool-card .msg-term") && !q(".chat-main .tool-card + .msg-term") && !q(".chat-main .chat-group.user .msg-term"),
    "no row under a tool call or under your messages");
  check([...document.querySelectorAll(".chat-main .chat-body")].every((b) => b.querySelectorAll(".msg-term").length <= 1), "one row at most in an answer");
  // the first answer (a text, a tool call, a text): its one row is its last part, under the second text
  const why = await find("Before you test");
  const firstRow = rowOf(why);
  const lastText = firstRow?.previousElementSibling ?? null;
  const underFirst = !!why?.nextElementSibling?.classList.contains("msg-term");
  out.firstAnswer = { rowAfter: textOf(lastText).slice(0, 18), underFirst };
  check(why && firstRow && lastText?.classList.contains("chat-msg") && textOf(lastText).startsWith("QA ran") && !underFirst,
    `the first answer's row is under the whole answer, after its last text (${JSON.stringify(out.firstAnswer)})`);
  if (!why || !firstRow || !lastText) return done();

  // 2. the button: quiet, the terminal icon, the folder in mono, its tooltip; right under the answer and left-aligned with it
  const b = buttonsIn(firstRow)[0]!;
  const mono = b.querySelector<HTMLElement>(".mono");
  const msgBox = lastText.getBoundingClientRect(), rowBox = firstRow.getBoundingClientRect(), icon = b.querySelector("svg")?.getBoundingClientRect();
  const firstText = lastText.querySelector("p")?.getBoundingClientRect();
  const monoFont = mono ? getComputedStyle(mono).fontFamily : "";
  out.button = { cls: b.className, title: b.title, mono: textOf(mono), font: monoFont, gap: r1(rowBox.top - msgBox.bottom),
    iconLeft: r1(icon?.left ?? 0), textLeft: r1(firstText?.left ?? 0), height: r1(b.getBoundingClientRect().height) };
  check(b.className === "btn ghost sm" && b.title === `Open a terminal in ${doq.path} beside the chat` && !!b.querySelector("svg.lucide-terminal"),
    `Open in terminal is a btn ghost sm with the terminal icon and its tooltip (${JSON.stringify(out.button)})`);
  check(textOf(mono) === doq.path && /Mono|monospace/.test(monoFont), `the folder in mono (${JSON.stringify(out.button)})`);
  check(Math.abs(rowBox.top - msgBox.bottom) <= 8, `the row is right under the answer (${JSON.stringify(out.button)})`);
  check(icon && firstText && Math.abs(icon.left - firstText.left) <= 12, `the button is left-aligned with the answer's text (${JSON.stringify(out.button)})`);

  // 3. a click: the chat's side island with a terminal in ~/Herd/doq-studio, with the focus; nothing typed into it
  check(!panel(), "no panel before the click");
  const t1 = await press(b);
  if (!t1) { errors.push(`the click opened no terminal: ${textOf(rowOf(message("Before you test"))?.querySelector(".msg-term-why"))}`); return done(); }
  check(t1.isNew && tabIds().length === 1, `a new tab (${tabIds().join(", ")})`);
  // GA-296: the strip shows the Terminal icon with its count, selected
  const stripIcon = q<HTMLButtonElement>('.chat > .chat-strip .strip-btn[data-kind="terminal"]');
  out.strip = { pressed: stripIcon?.getAttribute("aria-pressed"), n: textOf(stripIcon?.querySelector(".n")), title: stripIcon?.title };
  check(JSON.stringify(out.strip) === JSON.stringify({ pressed: "true", n: "1", title: "" }), `the strip shows Terminal, 1, selected (${JSON.stringify(out.strip)})`);
  check(await waitFor(() => (document.activeElement === t1.term.textarea ? true : null), 2000), "the terminal has the focus");
  check(textOf(q(".chat-term-where")) === doq.path, `the panel shows the folder (${textOf(q(".chat-term-where"))})`);
  await waitFor(() => termLines(t1.term).some((l) => l.trim()), 10000);
  await sleep(500);
  out.screenAtStart = termLines(t1.term).filter((l) => l.trim());
  check(!termLines(t1.term).join("\n").match(/artisan|npm/), `nothing typed or run in it (${JSON.stringify(out.screenAtStart)})`);
  out.pwd = await pwdIn(t1.term, doq.id);
  check(out.pwd, `pwd prints ${doq.id} (screen: ${JSON.stringify(termLines(t1.term, true).filter(Boolean).slice(-4))})`);

  // 4. a second click shows the same terminal while it waits for a command, also after Hide
  q<HTMLButtonElement>(".chat-side button[aria-label='Hide']")?.click();
  await waitFor(() => (!panel() ? true : null), 2000);
  out.hidden = !panel();
  (document.activeElement as HTMLElement | null)?.blur();
  const again = await press(buttonsIn(await rowNow("Before you test"))[0]);
  check(again && again.id === t1.id && !again.isNew && tabIds().length === 1, `a second click shows the same terminal (${again?.id}, ${tabIds().join(", ")}, hidden first: ${out.hidden})`);
  check(await waitFor(() => (document.activeElement === t1.term.textarea ? true : null), 2000), "with the focus");

  // 5. while a program runs in it, a click starts a new tab in that folder; the message that names a subfolder shows that one
  termType(t1.term, "sleep 30\r");
  // the backend notes the program that runs a moment later
  let busy: unknown = null;
  for (let i = 0; i < 50 && !busy; i++) { busy = (await terminalList()).find((s) => s.id === t1.id)?.busy ?? null; if (!busy) await sleep(100); }
  out.busy = busy;
  check(busy, `sleep 30 runs in it (${JSON.stringify(out.busy)})`);
  const t2 = await press(buttonsIn(await rowNow("Before you test"))[0]);
  check(t2 && t2.isNew && same2(tabIds(), [t1.id, t2.id]), `while a program runs, a click starts a new tab (${tabIds().join(", ")})`);
  if (!t2) return done();
  check(await pwdIn(t2.term, doq.id), `the new tab is in ${doq.id}`);
  const t3 = await press(buttonsIn(await rowNow(`In ${doq.path}/resou`.slice(0, 18)))[0]);
  check(t3 && t3.id === t2.id && !t3.isNew, `the message naming a subfolder shows the waiting terminal in ${doq.path} (${t3?.id}, ${tabIds().join(", ")})`);

  // 6. the second folder's button opens its own terminal
  const t4 = await press(buttonsIn(await rowNow(`In ${shop.path}: run`.slice(0, 18)))[0]);
  check(t4 && t4.isNew && textOf(q(".chat-term-where")) === shop.path, `${shop.path}'s button opens a terminal there (${textOf(q(".chat-term-where"))})`);
  if (t4) check(await pwdIn(t4.term, shop.id), `pwd prints ${shop.id}`);

  // 7. Open in terminal… opens the picker titled "Open terminal in" under it; a pick opens a terminal there
  const pickBtn = buttonsIn(await rowNow("Run composer insta"))[0];
  check(pickBtn?.className === "btn ghost sm" && !!pickBtn.querySelector("svg.lucide-terminal"), "Open in terminal… is a btn ghost sm with the terminal icon");
  pickBtn?.click();
  const picker = await waitFor(() => q('.ed-picker[aria-label="Open terminal in"]'), 3000);
  out.picker = { title: textOf(picker?.querySelector(".ed-picker-title")), top: r1(picker?.getBoundingClientRect().top ?? 0), button: r1(pickBtn?.getBoundingClientRect().bottom ?? 0) };
  check(picker && textOf(picker.querySelector(".ed-picker-title")) === "Open terminal in", `the picker is titled Open terminal in (${JSON.stringify(out.picker)})`);
  check(picker && pickBtn && picker.getBoundingClientRect().top >= pickBtn.getBoundingClientRect().bottom - 1, `the picker opens under the button (${JSON.stringify(out.picker)})`);
  const opt = await waitFor(() => [...(picker?.querySelectorAll<HTMLElement>(".opt") ?? [])].find((o) => textOf(o.querySelector(".label")) === "kade-portal"), 8000);
  const before = tabIds();
  opt?.click();
  const t5id = await waitFor(() => { const t = shownTab(); return t && !before.includes(t) ? t : null; }, 10000);
  check(t5id && !q(".ed-picker") && textOf(q(".chat-term-where")) === kade.path, `a pick opens a terminal in kade-portal and closes the picker (${textOf(q(".chat-term-where"))})`);

  // 8. beside the panel the conversation is narrow: the row of three buttons wraps, and none runs out of it
  await sleep(300);
  const threeRow = (await rowNow("Run npm ci in ~/He"))?.querySelector<HTMLElement>(".msg-term-row") ?? null;
  const boxes = buttonsIn(threeRow?.parentElement ?? null).map((x) => x.getBoundingClientRect());
  const rowRect = threeRow?.getBoundingClientRect();
  out.narrow = { conversation: r1(q(".chat > .chat-main")?.getBoundingClientRect().width ?? 0), row: r1(rowRect?.width ?? 0),
    tops: boxes.map((x) => r1(x.top)), rights: boxes.map((x) => r1(x.right)), wrap: threeRow ? getComputedStyle(threeRow).flexWrap : "" };
  check(threeRow && getComputedStyle(threeRow).flexWrap === "wrap", `the row wraps (${JSON.stringify(out.narrow)})`);
  check(boxes.length === 3 && new Set(boxes.map((x) => Math.round(x.top))).size > 1, `three buttons on more than one line beside the panel (${JSON.stringify(out.narrow)})`);
  check(rowRect && boxes.every((x) => x.right <= rowRect.right + 1), `no button runs out of the row (${JSON.stringify(out.narrow)})`);

  // 9. GA-298's answer: its row, and what each button opens beside the chat (a part of its own: what it throws is an error)
  try { await answerButtons(); } catch (e) { errors.push(`GA-298's part stopped: ${String(e)}`); }

  for (const s of await terminalList()) await Promise.race([terminalClose(s.id).catch(() => {}), sleep(3000)]);
  return done();

  async function answerButtons() {
    const strip = () => [...document.querySelectorAll<HTMLButtonElement>(".chat > .chat-strip .strip-btn")]
      .map((x) => `${x.dataset.kind} ${textOf(x.querySelector(".n"))}${x.getAttribute("aria-pressed") === "true" ? " shown" : ""}`);
    const shownSide = () => q(".chat-side [data-tab][aria-selected=true]")?.getAttribute("data-tab") ?? null;
    const iconOf = (x: Element) => [...(x.querySelector("svg")?.classList ?? [])].filter((c) => c.startsWith("lucide-")).join(" ");
    const ICONS = ["square-kanban", "square-kanban", "square-kanban", "chevron-down", "columns-3", "file-code", "terminal"];
    const FILE = "page.html";
    const line30 = async () => (await editorRead(doq!.id, FILE).catch(() => null))?.text?.split("\n")[29] ?? null;
    const askOf = () => { const a = q('.ed-ask[role="alertdialog"]'); return a ? { text: textOf(a.querySelector("p")), buttons: [...a.querySelectorAll<HTMLButtonElement>("button")] } : null; };

    // nothing opened by itself: only the terminals the clicks above opened
    out.stripBefore = strip();
    check(strip().every((x) => x.startsWith("terminal ")), `nothing beside the chat but the terminals before a click (${strip().join(", ")})`);
    const btns = buttonsIn(await rowNow("I moved"));
    out.answerRow = btns.map((x) => [textOf(x), iconOf(x), x.className]);
    check(btns.length === ICONS.length && btns.every((x, i) => !!x.querySelector(`svg.lucide-${ICONS[i]}`))
      && btns.every((x) => x.className === "btn ghost sm"), `GA-298's row: quiet buttons with their icons (${JSON.stringify(out.answerRow)})`);
    const eb = btns.find((x) => textOf(x).startsWith("Open in Editor"));
    check(textOf(eb?.querySelector(".mono")) === "page.html:30" && eb?.title === `${doq!.path}/${FILE}, line 30`, `Open in Editor: the file and line in mono, its title the whole path (${eb?.title})`);

    // and 1 more: a menu with the rest; its item opens the card in a Card tab
    btns.find((x) => textOf(x) === "and 1 more")?.click();
    const menu = await waitFor(() => q('[role=menu][aria-label="More cards"]'), 2000);
    const items = [...(menu?.querySelectorAll<HTMLButtonElement>("[role=menuitem]") ?? [])];
    out.moreMenu = items.map((x) => textOf(x));
    check(JSON.stringify(out.moreMenu) === JSON.stringify(["Open GFW-1"]), `and 1 more opens a menu with the rest (${JSON.stringify(out.moreMenu)})`);
    items[0]?.click();
    check(await waitFor(() => (panel() && shownSide() === "card:GFW-1" ? true : null), 3000), `Open GFW-1 opens its Card tab beside the chat (${shownSide()})`);

    // Open in Editor: the file in an Editor tab at line 30, marked; Save off until a change; Save writes it
    buttonsIn(await rowNow("I moved")).find((x) => textOf(x).startsWith("Open in Editor"))?.click();
    const content = await waitFor(() => q<HTMLElement>(".chat-side .chat-ed .cm-content"), 8000);
    const view = content ? EditorView.findFromDOM(content) : null;
    if (!content || !view) { errors.push(`Open in Editor opened no file (${shownSide()}: ${textOf(q(".chat-side .chat-ed"))})`); return; }
    await sleep(400);
    const edKey = `editor:${doq!.id}//${FILE}`;
    const band = q<HTMLElement>(".chat-side .cm-line.cm-marked");
    const ed = { tab: shownSide(), name: textOf(q(".chat-side [data-tab][aria-selected=true] .name")), path: textOf(q(".chat-side .chat-ed-bar .path")),
      marked: textOf(band), number: textOf(q(".chat-side .cm-lineNumbers .cm-marked-gutter")), status: textOf(q(".chat-side .chat-ed-status .item")),
      saveOff: !!q<HTMLButtonElement>(".chat-side .chat-ed-bar button")?.disabled, caret: view.state.doc.lineAt(view.state.selection.main.head).number,
      band: band ? getComputedStyle(band).backgroundColor : "" };
    out.editor = ed;
    check(JSON.stringify({ ...ed, band: undefined }) === JSON.stringify({ tab: edKey, name: "page.html", path: FILE, marked: "line 30", number: "30", status: "Ln 30, Col 1", saveOff: true, caret: 30 }),
      `the Editor tab: page.html at line 30, marked, Save off (${JSON.stringify(ed)})`);
    check(ed.band && ed.band !== "rgba(0, 0, 0, 0)" && ed.band !== "transparent", `the marked line has its band (${ed.band})`);
    check(JSON.stringify(strip().slice(-2)) === JSON.stringify(["editor 1 shown", "card 1"]), `the strip: Editor 1, shown, and Card 1 (${strip().join(", ")})`);
    const saveBtn = () => q<HTMLButtonElement>(".chat-side .chat-ed-bar button");
    view.dispatch({ changes: { from: view.state.doc.line(30).to, insert: " saved" } });
    check(await waitFor(() => (saveBtn() && !saveBtn()!.disabled ? true : null), 2000), "a change turns Save on");
    saveBtn()?.click();
    check(await waitFor(() => (saveBtn()?.disabled ? true : null), 5000), "Save saves it: Save is off again");
    const after = await line30();
    check(after === "line 30 saved", `the file on disk has the change (${JSON.stringify(after)})`);

    // Ctrl+W with a change asks first; Cancel keeps the tab and the change
    const v2 = EditorView.findFromDOM(q<HTMLElement>(".chat-side .chat-ed .cm-content")!)!;
    v2.dispatch({ changes: { from: v2.state.doc.line(30).to, insert: " again" } });
    await sleep(150);
    q(".chat-side .chat-ed .cm-content")!.dispatchEvent(new KeyboardEvent("keydown", { key: "w", code: "KeyW", ctrlKey: !isMac(), metaKey: isMac(), bubbles: true, cancelable: true }));
    const ask = await waitFor(askOf, 2000);
    out.ask = ask ? { text: ask.text, buttons: ask.buttons.map((x) => textOf(x)) } : null;
    check(JSON.stringify(out.ask) === JSON.stringify({ text: "page.html has changes that aren't saved.", buttons: ["Save and close", "Close without saving", "Cancel"] }),
      `Ctrl+W with a change asks first (${JSON.stringify(out.ask)})`);
    ask?.buttons.find((x) => textOf(x) === "Cancel")?.click();
    await sleep(200);
    check(!askOf() && shownSide() === edKey, `Cancel keeps the tab (${shownSide()})`);

    // Open board: the Board tab of the chat's project (the cards the answers link: Kade portal), the chat's cards marked
    buttonsIn(await rowNow("I moved")).find((x) => textOf(x) === "Open board")?.click();
    const board = await waitFor(() => q(".chat-side .chat-board .board.compact .card"), 8000);
    const boardTab = q('.chat-side [data-tab="board:board"]');
    const marked = [...document.querySelectorAll<HTMLElement>(".chat-side .card.compact.marked")];
    const k1 = marked.find((c) => c.dataset.card === "KADE-1");
    const dot = document.body.appendChild(document.createElement("span"));
    dot.style.color = "var(--accent)";
    const accent = getComputedStyle(dot).color;
    dot.remove();
    // HT-26: the head picks the project (the select's chosen one here) and counts the open cards, and Open the board
    const headParts = [...(q(".chat-side .chat-board-head")?.children ?? [])]
      .map((c) => (c.classList.contains("board-pick-box") ? textOf(c.querySelector("select")?.selectedOptions[0] ?? null) : textOf(c)));
    const bd = { shown: shownSide(), name: textOf(boardTab?.querySelector(".name")), title: boardTab?.getAttribute("title"), head: headParts.join("|"),
      marked: marked.map((c) => c.dataset.card).sort(), k1: k1 ? [k1.getAttribute("aria-label"), !!k1.querySelector("svg.lucide-messages-square")] : null,
      // the 1.5px accent border: WebKit draws it as a whole device pixel at 1x; its colour the accent
      border: k1 ? [getComputedStyle(k1).borderTopWidth, getComputedStyle(k1).borderTopColor, accent] : null };
    out.board = bd;
    check(board && JSON.stringify(bd) === JSON.stringify({ shown: "board:board", name: "Kade portal", title: "Board of Kade portal", head: "Kade portal|the chat's project|4 cards open|In this chat|Open the board",
      marked: ["KADE-1", "KADE-2", "KADE-3"], k1: ["KADE-1, in this chat", true], border: bd.border }), `the Board tab: Kade portal, its cards, the chat's marked (${JSON.stringify(bd)})`);
    check(bd.border && ["1px", "1.5px", "2px"].includes(bd.border[0]!) && bd.border[1] === bd.border[2], `a marked card's border is the accent (${JSON.stringify(bd.border)})`);
    k1?.click();
    check(await waitFor(() => (shownSide() === "card:KADE-1" ? true : null), 3000), `a click on a card opens it in a Card tab (${shownSide()})`);

    // Alt+3 shows the Board, Alt+3 on the Board hides the island, Alt+2 shows the Editor tab; the strip counts each kind
    (document.activeElement as HTMLElement | null)?.blur();
    const alt = (n: number) => window.dispatchEvent(new KeyboardEvent("keydown", { key: String(n), code: `Digit${n}`, altKey: true, cancelable: true }));
    alt(3); await sleep(250);
    const k3 = shownSide();
    alt(3); await sleep(250);
    const hid = !panel();
    alt(2); await sleep(400);
    const k2 = shownSide();
    out.keys = { alt3: k3, alt3Again: hid ? "hidden" : shownSide(), alt2: k2, strip: strip() };
    check(k3 === "board:board" && hid && k2 === edKey, `Alt+3 shows the Board and hides it, Alt+2 shows the Editor (${JSON.stringify(out.keys)})`);
    check(JSON.stringify(strip().slice(-3)) === JSON.stringify(["editor 1 shown", "board 1", "card 2"]) && strip()[0]!.startsWith("terminal "),
      `the strip: Terminal, Editor 1, Board 1, Card 2 (${strip().join(", ")})`);

    // Own page with a change asks; Save and close saves it and opens the Editor page at page.html, line 30
    q<HTMLButtonElement>(".chat-side button[aria-label='Own page']")?.click();
    const ask2 = await waitFor(askOf, 2000);
    check(ask2?.text === "page.html has changes that aren't saved.", `Own page with a change asks first (${ask2?.text})`);
    ask2?.buttons.find((x) => textOf(x) === "Save and close")?.click();
    const went = await waitFor(() => (location.hash.startsWith("#/editor") ? location.hash : null), 5000);
    const at = await waitFor(() => [...document.querySelectorAll(".ed-status .item")].map((x) => textOf(x)).find((x) => x.startsWith("Ln ")) ?? null, 8000);
    const own = { hash: !!went, at, line30: await line30(), tab: textOf(q(".ed-tab[aria-selected=true]")) };
    out.ownPage = own;
    check(own.hash && own.at === "Ln 30, Col 1" && own.line30 === "line 30 saved again" && own.tab.includes("page.html"),
      `Save and close saved it, and Own page opened the Editor page at page.html, line 30 (${JSON.stringify(own)})`);
  }
}
const same2 =(a: unknown[], b: unknown[]) => a.length === b.length && a.every((x, i) => x === b[i]);

// GIZAI_SELFTEST_MODE=terminal:chat-cards-a, then terminal:chat-cards-b (a restart on the same WebKit storage), on route
// terminal (GA-297 QA; scripts/ui-test.sh: prep_chats' Chief and prep_chat_cards' chat "Check KADE-1 and GFW-2", a question
// the Chief started about KADE-1 and GFW-2). (a) Opening the chat opens the side island with KADE-1 and GFW-2 as Card tabs
// (square-kanban, the id, its id and title as the tooltip), KADE-1 shown; the strip's Card icon with 2, selected, "Card, 2 open
// (Alt+4)". KADE-1's tab: the head (id, project), the title; Column, Hold (Needs your decision, the reason's end, Read in
// comments, then Clear hold with its title, not clicked), Assignee, Labels; the description folded after 4 lines with Show more and Show less; the criteria "2 of 5", the
// first 3 and Show all 5; the latest 2 of 4 comments and Show all 4; the 2 runs, newest first; a foot with Comment and Move to
// and no Run or Continue (held, no active agent). GA-314: Read in comments leaves the chat for KADE-1's page, on its Comments
// tab with the comment that holds the reason (its third) in sight; back in the chat both Card tabs are still open. GFW-2's tab
// (Review): the pull request and QA's verdict before the fields, QA passed, Run 1, the hand-over; no Run or Continue. GA-314
// QA: GFW-2 put on a hold whose reason is in none of its comments: Read in comments opens its page at the top of its comments
// (card-thread, the focus on the Comments tab), its tab still open after; Clear hold takes the hold off, the row goes. Comment posts from the tab, and Move to moves KADE-1 to Testing; the tab follows both. In the chat a card
// chip's hover card says "Click to open beside the chat" (a project's "Click to open"); a click opens KADE-3 in a Card tab at
// the end, without leaving the chat, a click on KADE-1's shows its tab; Ctrl+click opens KADE-3's page. Alt+4 hides and shows
// the cards; Ctrl+W closes the shown Card tab; Own page opens GFW-2's page and closes its tab here. On KADE-1's page its
// comment's chip says "Click to open" and opens KADE-3's page. Every tab closed, the chat opened again opens none.
// (b) After the restart the chat opens with nothing beside it.
async function chatCardsProbe(phase: "a" | "b") {
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });

  const thread = (await listChatThreads(50)).find((t) => t.title === "Check KADE-1 and GFW-2");
  if (!thread) { errors.push("no chat Check KADE-1 and GFW-2"); return done(); }
  const chatHash = `#/chat/${thread.id}`;
  const tasks = await listTasks();
  const idOf = (identifier: string) => tasks.find((t) => t.identifier === identifier)?.id ?? "";
  const island = () => q<HTMLElement>(".chat > .chat-side");
  const tabKeys = () => [...document.querySelectorAll(".chat-side .card-tab, .chat-side .term-tab")].map((t) => t.getAttribute("data-tab") ?? `terminal:${t.getAttribute("data-term")}`);
  const shown = () => q(".chat-side .card-tab[aria-selected=true]")?.getAttribute("data-tab") ?? null;
  const cardBtn = () => q<HTMLButtonElement>('.chat > .chat-strip .strip-btn[data-kind="card"]');
  const strip = () => { const b = cardBtn(); return b ? { pressed: b.getAttribute("aria-pressed"), n: textOf(b.querySelector(".n")), title: b.title } : null; };
  const body = () => q<HTMLElement>(".chat-side .chat-card-body");
  const sec = (label: string) => q<HTMLElement>(`.chat-side section[aria-label="${label}"]`);
  const prop = (label: string) => [...document.querySelectorAll(".chat-side .chat-card-props > div")].find((d) => textOf(d.querySelector("dt")) === label)?.querySelector("dd") ?? null;
  const footButtons = () => [...document.querySelectorAll<HTMLButtonElement>(".chat-side .chat-card-foot button")].map((b) => textOf(b));
  const linkIn = (root: Element | null, text: string) => [...(root?.querySelectorAll<HTMLButtonElement>("button.link") ?? [])].find((b) => textOf(b) === text) ?? null;
  /** Text without the icons (a StatusIcon has its name as an svg <title>). */
  const plain = (el: Element | null | undefined) => { if (!el) return ""; const c = el.cloneNode(true) as Element; c.querySelectorAll("svg").forEach((x) => x.remove()); return (c.textContent ?? "").trim(); };
  /** The lines of text that show inside the element (a folded one hides the rest). */
  const visibleLines = (el: Element | null | undefined) => {
    if (!el) return 0;
    const box = el.getBoundingClientRect(), tops = new Set<number>();
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const r = document.createRange();
      r.selectNodeContents(n);
      for (const x of r.getClientRects()) if (x.height > 0 && x.top >= box.top - 1 && x.bottom <= box.bottom + 1) tops.add(Math.round(x.top));
    }
    return tops.size;
  };
  const boxOf = (el: Element | null) => { const b = el?.getBoundingClientRect(); return b ? [Math.round(b.top), Math.round(b.bottom)] : null; };
  /** GA-314: the element on a card's page is in sight: whole, inside the window and inside every box around it that scrolls
   *  or clips. */
  const inSightOnPage = (el: Element | null) => {
    if (!el) return false;
    const b = el.getBoundingClientRect();
    if (b.height <= 0 || b.top < -0.5 || b.bottom > window.innerHeight + 0.5) return false;
    for (let p = el.parentElement; p; p = p.parentElement) {
      if (!/(auto|scroll|hidden|clip)/.test(getComputedStyle(p).overflowY)) continue;
      const a = p.getBoundingClientRect();
      if (b.top < a.top - 0.5 || b.bottom > a.bottom + 0.5) return false;
    }
    return true;
  };
  const goChat = async () => {
    window.location.hash = chatHash;
    return waitFor(() => (location.hash === chatHash && q(".chat-main .chat-msg.agent") ? true : null), 8000);
  };

  if (phase === "b") {
    // after a restart: the chat's cards opened once already, so nothing opens now
    if (!(await goChat())) { errors.push("the chat didn't open"); return done(); }
    await sleep(1500);
    out.b = { island: !!island(), strip: strip(), kept: localStorage.getItem("gizai.chat.sideOpened") };
    check(!island() && !cardBtn(), `after a restart the chat opens with nothing beside it (${JSON.stringify(out.b)})`);
    check((localStorage.getItem("gizai.chat.sideOpened") ?? "").includes(thread.id), `the chat is kept in gizai.chat.sideOpened (${JSON.stringify(out.b)})`);
    return done();
  }

  // 1. opening the chat: KADE-1 and GFW-2 as Card tabs, KADE-1 shown; the strip's Card icon, 2, selected
  if (!(await goChat())) { errors.push("the chat didn't open"); return done(); }
  const opened = await waitFor(() => (tabKeys().length === 2 && body() ? true : null), 8000);
  out.opened = { tabs: tabKeys(), shown: shown(), strip: strip() };
  check(opened && same2(tabKeys(), ["card:KADE-1", "card:GFW-2"]) && shown() === "card:KADE-1", `the chat opens KADE-1 and GFW-2 as Card tabs, KADE-1 shown (${JSON.stringify(out.opened)})`);
  check(JSON.stringify(strip()) === JSON.stringify({ pressed: "true", n: "2", title: "" }), `the strip shows Card, 2, selected (${JSON.stringify(out.opened)})`);
  // GA-300: the Card icon's tooltip is drawn (Islands/Tooltip), with its key
  const cardTip = await stripTip(cardBtn());
  check(cardTip === "Card, 2 open|Alt+4|6|0|described", `the Card icon's tooltip says Card, 2 open and Alt+4 (${cardTip})`);
  const tab1 = q<HTMLElement>('.chat-side .card-tab[data-tab="card:KADE-1"]');
  await waitFor(() => (tab1?.title.includes(":") ? true : null), 3000);
  out.tab = { text: textOf(tab1?.querySelector(".name")), title: tab1?.title, icon: !!tab1?.querySelector("svg.lucide-square-kanban") };
  check(JSON.stringify(out.tab) === JSON.stringify({ text: "KADE-1", title: "KADE-1: Export invoices as CSV from the portal", icon: true }), `the tab: square-kanban, the id, its id and title as the tooltip (${JSON.stringify(out.tab)})`);

  // 2. KADE-1's fields
  await waitFor(() => (prop("Column") && sec("Runs")?.querySelector(".chat-card-run") ? true : null), 6000);
  out.head = { id: textOf(q(".chat-side .chat-card-head .id")), project: textOf(q(".chat-side .chat-card-head .proj")), title: textOf(q(".chat-side .chat-card-title")) };
  check(JSON.stringify(out.head) === JSON.stringify({ id: "KADE-1", project: "Kade portal", title: "Export invoices as CSV from the portal" }), `the head and title (${JSON.stringify(out.head)})`);
  check(!q('.chat-side section[aria-label="Pull request"]') && !sec("QA's verdict"), "no pull request or verdict on a card that isn't in Review");
  out.props = [...document.querySelectorAll(".chat-side .chat-card-props dt")].map((d) => textOf(d));
  // HT-26: Ran on and Time (its runs' CLI and model, their time and tokens) after Assignee
  check(same2(out.props as string[], ["Column", "Hold", "Assignee", "Ran on", "Time", "Labels"]), `the fields Column, Hold, Assignee, Ran on, Time, Labels (${JSON.stringify(out.props)})`);
  const hold = prop("Hold");
  out.fields = { column: plain(prop("Column")), badge: textOf(hold?.querySelector(".badge")), reason: textOf(hold?.querySelector(".reason")),
    readIn: !!linkIn(hold, "Read in comments"), assignee: textOf(prop("Assignee")), labels: prop("Labels")?.querySelectorAll(".label-pill").length ?? 0 };
  check(plain(prop("Column")) === "In progress", `Column In progress (${JSON.stringify(out.fields)})`);
  check(textOf(hold?.querySelector(".badge.needs")) === "Needs your decision", `Hold: Needs your decision (${JSON.stringify(out.fields)})`);
  const reason = textOf(hold?.querySelector(".reason"));
  check(reason.startsWith("…") && reason.endsWith("the Exact Online import file?") && reason.length <= 61, `the reason's end, 60 characters (${JSON.stringify(out.fields)})`);
  check(linkIn(hold, "Read in comments"), "Read in comments");
  // GA-314: Clear hold under the reason, after Read in comments, with its title; not clicked here, so KADE-1 stays held for
  // the checks below (GFW-2's part clicks it on a hold of its own)
  const holdParts = (dd: Element | null) => [...(dd?.children ?? [])].map((c) => (c.classList.contains("badge") ? "badge" : c.classList.contains("reason") ? "reason" : textOf(c)));
  const clearIn = (dd: Element | null) => [...(dd?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => textOf(b) === "Clear hold") ?? null;
  const clearK1 = clearIn(hold);
  out.clearHold = { cls: clearK1?.className, title: clearK1?.title, disabled: clearK1?.disabled, parts: holdParts(hold) };
  check(clearK1 && clearK1.className === "btn sm" && clearK1.title === "Takes the hold off, so its column's agents can start it" && !clearK1.disabled
    && same2(holdParts(hold), ["badge", "reason", "Read in comments", "Clear hold"]), `Clear hold in KADE-1's Hold row, after Read in comments, with its title (${JSON.stringify(out.clearHold)})`);
  check(textOf(prop("Assignee")).endsWith("Jeffrey") && !!prop("Assignee")?.querySelector(".avatar"), `Assignee Jeffrey (${JSON.stringify(out.fields)})`);
  check(out.fields && (out.fields as { labels: number }).labels === 2, `two labels (${JSON.stringify(out.fields)})`);

  // the description folds after 4 lines (Show more, Show less)
  const desc = sec("Description");
  const fold = desc?.querySelector<HTMLElement>(".fold");
  out.description = { lines: visibleLines(fold), height: Math.round(fold?.getBoundingClientRect().height ?? 0), more: !!linkIn(desc, "Show more") };
  check(fold && visibleLines(fold) === 4 && linkIn(desc, "Show more"), `the description folds after 4 lines with Show more (${JSON.stringify(out.description)})`);
  linkIn(desc, "Show more")?.click();
  await sleep(150);
  const openLines = visibleLines(fold);
  check(openLines >= 8 && linkIn(desc, "Show less"), `Show more unfolds it (${openLines} lines)`);
  linkIn(desc, "Show less")?.click();
  await sleep(150);
  check(visibleLines(fold) === 4 && linkIn(desc, "Show more"), `Show less folds it again (${visibleLines(fold)} lines)`);

  // the criteria: 2 of 5, the first 3, Show all 5
  const crit = sec("Acceptance criteria");
  const items = () => crit?.querySelectorAll(".chat-card-criteria li").length ?? 0;
  out.criteria = { count: textOf(crit?.querySelector("h3 .n")), items: items(), done: crit?.querySelectorAll(".chat-card-criteria li.done").length, all: !!linkIn(crit, "Show all 5") };
  check(JSON.stringify(out.criteria) === JSON.stringify({ count: "2 of 5", items: 3, done: 2, all: true }), `the criteria: 2 of 5, the first 3, Show all 5 (${JSON.stringify(out.criteria)})`);
  linkIn(crit, "Show all 5")?.click();
  await sleep(100);
  check(items() === 5 && linkIn(crit, "Show less"), `Show all 5 shows all (${items()})`);

  // the comments: the latest 2 of 4, oldest first, Show all 4; the runs newest first
  const com = sec("Comments");
  const comments = () => [...(com?.querySelectorAll(".chat-card-comment") ?? [])].map((c) => textOf(c.querySelector(".body .fold")).slice(0, 14));
  out.comments = { count: textOf(com?.querySelector("h3 .n")), shown: comments(), all: !!linkIn(com, "Show all 4") };
  check(JSON.stringify(out.comments) === JSON.stringify({ count: "4", shown: ["Second comment", "Third comment,"], all: true }), `the latest 2 of 4 comments and Show all 4 (${JSON.stringify(out.comments)})`);
  const runsSec = sec("Runs");
  out.runs = { count: textOf(runsSec?.querySelector("h3 .n")), lines: [...(runsSec?.querySelectorAll(".chat-card-run") ?? [])].map((r) => [textOf(r.querySelector(".n")), textOf(r.querySelector(".agent")), textOf(r.querySelector(".badge"))]) };
  const runLines = (out.runs as { lines: string[][] }).lines;
  check(textOf(runsSec?.querySelector("h3 .n")) === "2" && runLines.length === 2 && runLines[0]?.[0] === "Run 2" && runLines[1]?.[0] === "Run 1" && runLines[0]?.[1] === "QA Agent"
    && runLines[1]?.[2] === "QA failed", `the runs, newest first (${JSON.stringify(out.runs)})`);
  out.foot = footButtons();
  check(same2(footButtons(), ["Comment", "Move to"]), `the foot: Comment and Move to, no Run or Continue on a held card no agent can go on with (${JSON.stringify(out.foot)})`);

  // GA-314: Read in comments leaves the chat for KADE-1's page, on its Comments tab with its third comment (the one with
  // the reason) in sight; back in the chat both Card tabs are still open, KADE-1 shown
  const k1Comments = await listComments(idOf("KADE-1"));
  const thirdId = k1Comments.find((c) => c.bodyMd.startsWith("Third comment"))?.id ?? "";
  linkIn(prop("Hold"), "Read in comments")?.click();
  const k1Page = await waitFor(() => (location.hash === `#/task/${idOf("KADE-1")}` && document.getElementById(`comment-${thirdId}`) ? true : null), 6000);
  await sleep(800);
  const third = document.getElementById(`comment-${thirdId}`);
  const commentsTab = () => [...document.querySelectorAll<HTMLElement>(".tabs [role=tab]")].find((t) => textOf(t).startsWith("Comments")) ?? null;
  out.readIn = { hash: location.hash, third: !!thirdId && !!third, text: textOf(third).slice(0, 22), box: boxOf(third), window: window.innerHeight,
    commentsTab: commentsTab()?.getAttribute("aria-selected"), inSight: inSightOnPage(third) };
  check(k1Page && textOf(third).includes("Third comment, from QA") && commentsTab()?.getAttribute("aria-selected") === "true",
    `Read in comments opens KADE-1's page on its Comments tab (${JSON.stringify(out.readIn)})`);
  check(inSightOnPage(third), `and its third comment, the one with the reason, is in sight (${JSON.stringify(out.readIn)})`);
  if (!(await goChat())) { errors.push("the chat didn't open again after Read in comments"); return done(); }
  await waitFor(() => (tabKeys().length === 2 && shown() && prop("Column") ? true : null), 6000);
  out.readInBack = { tabs: tabKeys(), shown: shown() };
  check(same2(tabKeys(), ["card:KADE-1", "card:GFW-2"]) && shown() === "card:KADE-1", `back in the chat KADE-1's Card tab is still open and shown (${JSON.stringify(out.readInBack)})`);

  // 3. GFW-2 in Review: the pull request and QA's verdict first; no Run or Continue
  q<HTMLElement>('.chat-side .card-tab[data-tab="card:GFW-2"]')?.click();
  await waitFor(() => (textOf(q(".chat-side .chat-card-head .id")) === "GFW-2" && sec("QA's verdict") && prop("Column") ? true : null), 6000);
  const kids = [...(body()?.children ?? [])].map((c) => c.getAttribute("aria-label") ?? [...c.classList].find((k) => k.startsWith("chat-card")) ?? c.className);
  const pr = q<HTMLElement>('.chat-side section[aria-label="Pull request"]');
  const verdict = sec("QA's verdict");
  out.review = { order: kids, pr: textOf(pr?.querySelector("a")), verdict: { icon: !!verdict?.querySelector("svg.lucide-circle-check"), badge: textOf(verdict?.querySelector(".badge")),
    line: textOf(verdict?.querySelector(".right")), handover: textOf(verdict?.querySelector(".handover")) }, foot: footButtons() };
  check(same2(kids.slice(0, 5), ["chat-card-head", "chat-card-title", "Pull request", "QA's verdict", "chat-card-props"]), `in Review the pull request and QA's verdict come first (${JSON.stringify(out.review)})`);
  check(textOf(pr?.querySelector("a")) === "#231", `the pull request #231 (${JSON.stringify(out.review)})`);
  check(verdict?.querySelector("svg.lucide-circle-check") && textOf(verdict?.querySelector(".badge")) === "QA passed" && textOf(verdict?.querySelector(".right")).startsWith("Run 1 · ")
    && textOf(verdict?.querySelector(".handover")).startsWith("QA passed: the slider"), `QA's verdict: QA passed, Run 1, the hand-over (${JSON.stringify(out.review)})`);
  // HT-26: in Review the foot has Send back and Merge
  check(same2(footButtons(), ["Comment", "Send back", "Move to", "Merge"]), `no Run or Continue in Review, but Send back and Merge (${JSON.stringify(out.review)})`);

  // 3b. GA-314 QA: GFW-2 put on a hold whose reason is in none of its comments. Read in comments opens its page on the
  // Comments tab at the top of its comments (the tabs row, card-thread, the focus on Comments); back in the chat its tab is
  // still open. Then Clear hold, clicked: the Hold row goes without a reload and the database agrees.
  const g2Reason = "GFW-2 waits for the client's answer on the price slider's design before its pull request can be merged.";
  await updateTask(idOf("GFW-2"), { hold: "blocked", holdReason: g2Reason });
  const g2Held = await waitFor(() => (textOf(prop("Hold")?.querySelector(".badge")) === "Blocked" && linkIn(prop("Hold"), "Read in comments") ? true : null), 6000);
  out.g2Hold = { badge: textOf(prop("Hold")?.querySelector(".badge")), reason: textOf(prop("Hold")?.querySelector(".reason")), parts: holdParts(prop("Hold")),
    title: clearIn(prop("Hold"))?.title };
  check(g2Held && same2(holdParts(prop("Hold")), ["badge", "reason", "Read in comments", "Clear hold"]) && clearIn(prop("Hold"))?.title === "Takes the hold off, so its column's agents can start it",
    `GFW-2 put on hold shows its Hold row with Read in comments and Clear hold, without a reload (${JSON.stringify(out.g2Hold)})`);
  linkIn(prop("Hold"), "Read in comments")?.click();
  const g2Page = await waitFor(() => (location.hash === `#/task/${idOf("GFW-2")}` && document.getElementById("card-thread") ? true : null), 6000);
  await sleep(800);
  const g2Thread = document.getElementById("card-thread");
  const active = document.activeElement as HTMLElement | null;
  out.g2ReadIn = { hash: location.hash, thread: !!g2Thread, box: boxOf(g2Thread), window: window.innerHeight, inSight: inSightOnPage(g2Thread),
    commentsTab: commentsTab()?.getAttribute("aria-selected"), focus: active ? `${active.getAttribute("role")}:${textOf(active)}` : null };
  check(g2Page && g2Thread?.getAttribute("role") === "tablist" && commentsTab()?.getAttribute("aria-selected") === "true",
    `with the reason in no comment, Read in comments opens GFW-2's page on its Comments tab (${JSON.stringify(out.g2ReadIn)})`);
  check(inSightOnPage(g2Thread), `at the top of its comments, in sight (${JSON.stringify(out.g2ReadIn)})`);
  check(active === commentsTab(), `with the focus on the Comments tab (${JSON.stringify(out.g2ReadIn)})`);
  if (!(await goChat())) { errors.push("the chat didn't open again after GFW-2's Read in comments"); return done(); }
  await waitFor(() => (tabKeys().length === 2 && shown() === "card:GFW-2" && prop("Hold") ? true : null), 6000);
  out.g2Back = { tabs: tabKeys(), shown: shown() };
  check(same2(tabKeys(), ["card:KADE-1", "card:GFW-2"]) && shown() === "card:GFW-2", `back in the chat GFW-2's Card tab is still open and shown (${JSON.stringify(out.g2Back)})`);
  const g2Clear = clearIn(prop("Hold"));
  g2Clear?.click();
  const cleared = await waitFor(() => (!prop("Hold") ? true : null), 6000);
  const g2Db = await getTask(idOf("GFW-2"));
  out.g2Clear = { found: !!g2Clear, rowGone: !!cleared, props: [...document.querySelectorAll(".chat-side .chat-card-props dt")].map((d) => textOf(d)), db: g2Db.hold ?? null,
    alert: textOf(q('.chat-side [role="alert"]')), foot: footButtons() };
  check(g2Clear && cleared && !g2Db.hold && !q('.chat-side [role="alert"]'), `Clear hold takes GFW-2's hold off: the Hold row goes without a reload, the database agrees (${JSON.stringify(out.g2Clear)})`);
  check(same2(footButtons(), ["Comment", "Send back", "Move to", "Merge"]), `GFW-2's foot is as before, in Review (${JSON.stringify(out.g2Clear)})`);

  // 4. Comment from the tab (KADE-1): the box, no formatting bar; it posts, and the tab shows it
  q<HTMLElement>('.chat-side .card-tab[data-tab="card:KADE-1"]')?.click();
  await waitFor(() => (textOf(q(".chat-side .chat-card-head .id")) === "KADE-1" && prop("Column") ? true : null), 6000);
  [...document.querySelectorAll<HTMLButtonElement>(".chat-side .chat-card-foot button")].find((b) => textOf(b) === "Comment")?.click();
  const box = await waitFor(() => q<HTMLElement>(".chat-side .chat-card-foot.writing .cm-content"), 3000);
  out.composer = { box: !!box, toolbar: !!q(".chat-side .chat-card-foot.writing .md-toolbar, .chat-side .chat-card-foot.writing [role=toolbar]"),
    buttons: [...document.querySelectorAll(".chat-side .chat-card-foot.writing .row button")].map((b) => textOf(b)) };
  check(box && same2((out.composer as { buttons: string[] }).buttons, ["Comment", "Cancel"]) && !(out.composer as { toolbar: boolean }).toolbar, `Comment opens the box with Comment and Cancel, no formatting bar (${JSON.stringify(out.composer)})`);
  if (box) {
    box.focus();
    await sleep(100);
    document.execCommand("insertText", false, "Posted from the Card tab beside the chat.");
    await sleep(150);
    [...document.querySelectorAll<HTMLButtonElement>(".chat-side .chat-card-foot.writing .row button")].find((b) => textOf(b) === "Comment")?.click();
    const posted = await waitFor(() => (textOf(sec("Comments")?.querySelector("h3 .n")) === "5" && textOf(sec("Comments")).includes("Posted from the Card tab") ? true : null), 6000);
    out.posted = { count: textOf(sec("Comments")?.querySelector("h3 .n")), box: !!q(".chat-side .chat-card-foot.writing"), foot: footButtons() };
    check(posted && !q(".chat-side .chat-card-foot.writing"), `the comment posts, shows under Comments and the box closes (${JSON.stringify(out.posted)})`);
  }

  // 5. Move to: the board's columns with In progress checked; Testing moves it, and the tab follows
  q<HTMLButtonElement>('.chat-side .chat-card-foot button[aria-label="Move to"]')?.click();
  const opts = await waitFor(() => { const o = [...document.querySelectorAll<HTMLElement>("[role=menuitemradio]")]; return o.length ? o : null; }, 3000);
  out.moveTo = { columns: (opts ?? []).map((o) => plain(o)), checked: (opts ?? []).filter((o) => o.getAttribute("aria-checked") === "true").map((o) => plain(o)) };
  check(same2((out.moveTo as { columns: string[] }).columns, ["Backlog", "To do", "In progress", "Testing", "Review", "Deploy", "Done"]) && same2((out.moveTo as { checked: string[] }).checked, ["In progress"]),
    `Move to lists the columns, In progress checked (${JSON.stringify(out.moveTo)})`);
  opts?.find((o) => plain(o) === "Testing")?.click();
  const moved = await waitFor(() => (plain(prop("Column")) === "Testing" ? true : null), 6000);
  out.moved = { column: plain(prop("Column")), db: (await getTask(idOf("KADE-1"))).stateName };
  check(moved && (out.moved as { db: string }).db === "Testing", `Move to Testing moves the card, and the tab follows (${JSON.stringify(out.moved)})`);

  // 6. chips in the chat: the hover card's last line; a click opens KADE-3 beside the chat; KADE-1's shows its tab
  const chip = (key: string) => q<HTMLAnchorElement>(`.chat-main .chat-msg.agent a.item-chip[href="${key}"]`);
  const foot = async (el: HTMLElement | null) => {
    el?.focus();
    const t = await waitFor(() => textOf(q(".chip-card .chip-card-foot")) || null, 3000);
    el?.blur();
    await waitFor(() => (!q(".chip-card") ? true : null), 2000);
    return t;
  };
  out.hover = { task: await foot(chip("hersir:task/KADE-3")), project: await foot(chip("hersir:project/KADE")) };
  check(JSON.stringify(out.hover) === JSON.stringify({ task: "Click to open beside the chat", project: "Click to open" }), `the hover cards' last lines on the Chat page (${JSON.stringify(out.hover)})`);
  chip("hersir:task/KADE-3")?.click();
  const k3 = await waitFor(() => (shown() === "card:KADE-3" ? true : null), 3000);
  out.chipClick = { hash: location.hash, tabs: tabKeys(), shown: shown(), strip: strip() };
  check(k3 && location.hash === chatHash && same2(tabKeys(), ["card:KADE-1", "card:GFW-2", "card:KADE-3"]), `a click on KADE-3's chip opens it in a Card tab at the end, in the chat (${JSON.stringify(out.chipClick)})`);
  check(strip()?.n === "3", `the strip counts 3 (${JSON.stringify(out.chipClick)})`);
  chip("hersir:task/KADE-1")?.click();
  await waitFor(() => (shown() === "card:KADE-1" ? true : null), 3000);
  check(shown() === "card:KADE-1" && tabKeys().length === 3, `a click on KADE-1's chip shows its tab, no second one (${tabKeys().join(", ")}, ${shown()})`);

  // 7. Alt+4 hides the island while a card shows, and shows it again; the strip stays
  const alt4 = () => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: isMac() ? "¢" : "4", code: "Digit4", altKey: true, bubbles: true, cancelable: true }));
  (document.activeElement as HTMLElement | null)?.blur();
  alt4();
  const hidden = await waitFor(() => (!island() ? true : null), 2000);
  out.alt4 = { hidden: !!hidden, strip: strip() };
  check(hidden && strip()?.pressed === "false", `Alt+4 hides the cards, the strip stays (${JSON.stringify(out.alt4)})`);
  alt4();
  const back = await waitFor(() => (island() && shown() === "card:KADE-1" ? true : null), 2000);
  check(back && strip()?.pressed === "true", `Alt+4 shows them again on KADE-1 (${shown()}, ${JSON.stringify(strip())})`);

  // 8. Ctrl+W on the shown Card tab closes it (KADE-3 shown first)
  q<HTMLElement>('.chat-side .card-tab[data-tab="card:KADE-3"]')?.click();
  await waitFor(() => (shown() === "card:KADE-3" ? true : null), 2000);
  const kTab = q<HTMLElement>('.chat-side .card-tab[data-tab="card:KADE-3"]');
  kTab?.focus();
  kTab?.dispatchEvent(new KeyboardEvent("keydown", { key: "w", code: "KeyW", ctrlKey: !isMac(), metaKey: isMac(), bubbles: true, cancelable: true }));
  const closedW = await waitFor(() => (!tabKeys().includes("card:KADE-3") ? true : null), 2000);
  check(closedW && same2(tabKeys(), ["card:KADE-1", "card:GFW-2"]), `Ctrl+W closes the shown Card tab (${tabKeys().join(", ")})`);

  // 9. Ctrl+click on a chip opens the card's page
  const ctrlClick = (el: HTMLElement | null) => el?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ctrlKey: !isMac(), metaKey: isMac() }));
  ctrlClick(chip("hersir:task/KADE-3"));
  const k3page = await waitFor(() => (location.hash === `#/task/${idOf("KADE-3")}` ? true : null), 4000);
  out.ctrlClick = { hash: location.hash };
  check(k3page, `Ctrl+click on KADE-3's chip opens its page (${location.hash})`);
  check(!tabKeys().includes("card:KADE-3"), "and opens no tab");

  // 10. a chip outside the Chat page (KADE-1's comment on its page) says Click to open and opens the page
  window.location.hash = `#/task/${idOf("KADE-1")}`;
  const pageChip = await waitFor(() => q<HTMLAnchorElement>('.comment a.item-chip[href="hersir:task/KADE-3"]'), 6000);
  out.pageChip = { found: !!pageChip, foot: await foot(pageChip) };
  check(pageChip && (out.pageChip as { foot: string }).foot === "Click to open", `a chip on the card's page says Click to open (${JSON.stringify(out.pageChip)})`);
  pageChip?.click();
  const leftTo = await waitFor(() => (location.hash === `#/task/${idOf("KADE-3")}` ? true : null), 4000);
  check(leftTo, `and a click opens KADE-3's page (${location.hash})`);

  // 11. back in the chat its tabs are as they were; Own page opens GFW-2's page and closes its tab here
  if (!(await goChat())) { errors.push("the chat didn't open again"); return done(); }
  await waitFor(() => (tabKeys().length === 2 ? true : null), 4000);
  out.backAgain = { tabs: tabKeys(), shown: shown() };
  check(same2(tabKeys(), ["card:KADE-1", "card:GFW-2"]), `back in the chat its Card tabs are still open (${JSON.stringify(out.backAgain)})`);
  q<HTMLElement>('.chat-side .card-tab[data-tab="card:GFW-2"]')?.click();
  await waitFor(() => (shown() === "card:GFW-2" ? true : null), 2000);
  const own = q<HTMLButtonElement>('.chat-side button[aria-label="Own page"]');
  out.own = { title: own?.title, disabled: own?.disabled };
  check(own && !own.disabled && own.title === "Open GFW-2 on its own page", `Own page for a card (${JSON.stringify(out.own)})`);
  own?.click();
  const ownPage = await waitFor(() => (location.hash === `#/task/${idOf("GFW-2")}` ? true : null), 4000);
  check(ownPage, `Own page opens GFW-2's page (${location.hash})`);
  if (!(await goChat())) { errors.push("the chat didn't open again"); return done(); }
  await waitFor(() => (tabKeys().length ? true : null), 3000);
  check(same2(tabKeys(), ["card:KADE-1"]), `GFW-2's tab closed here (${tabKeys().join(", ")})`);

  // 12. the last tab closed: no island, no strip; opening the chat again opens nothing (once per chat)
  q<HTMLButtonElement>('.chat-side .card-tab[data-tab="card:KADE-1"] button.x')?.click();
  await waitFor(() => (!island() && !cardBtn() ? true : null), 2000);
  check(!island() && !cardBtn(), "the last Card tab closed: no island, no strip");
  window.location.hash = "#/chat";
  await sleep(500);
  if (!(await goChat())) { errors.push("the chat didn't open again"); return done(); }
  await sleep(1500);
  out.again = { island: !!island(), strip: strip(), kept: (localStorage.getItem("gizai.chat.sideOpened") ?? "").includes(thread.id) };
  check(!island() && !cardBtn(), `opened again, the chat opens no cards (${JSON.stringify(out.again)})`);
  check((out.again as { kept: boolean }).kept, "the chat is kept in gizai.chat.sideOpened");
  return done();
}

// GIZAI_SELFTEST_MODE=steps:<step>;<step>… (scripts/shot-cage.sh, scripts/tour-capture.sh), run after
// the start route opens. A step is one of:
//  - "#/route": goes there;
//  - "theme:dark" or "theme:light": Settings → Appearance's theme, for this start only (not kept);
//  - "wait:<ms>": waits that long;
//  - "term:<command>": types the command and Enter in the newest terminal (the tour's Terminals scene);
//  - "scroll:<selector>": scrolls just far enough to show the element and the 150px under it, so what opens under it
//    shows too and the page doesn't jump when that is shorter (the tour's Review scene: the card's Runs tab, low on the
//    page at the tour's screen size);
//  - "hover:<selector>" or "focus:<selector>" (GA-287): rests the pointer on the element (its first line, 8px in), or
//    gives it the keyboard focus, so what shows on hover or focus (an @ chip's hover card) is in the shot;
//  - "<name>=<selector>" or "<name>@<ms>=<selector>" (GA-148, the product tour): a named click. It waits for the element,
//    scrolls it into view when it isn't, notes its box (in the screen's pixels) and clicks it; with GIZAI_TOUR_DIR set
//    (scripts/tour-capture.sh) it takes a still before the click and one <ms> after it (1500 by default), and at the end
//    writes the steps with their stills and boxes to steps.json next to them;
//  - "see:<selector>" or "see@<ms>:<selector>" (HT-160, the Teams steps): waits until the element shows (10 s, or <ms>),
//    an error in the report when it doesn't; no click and no still;
//  - "type:<selector>|<text>" (HT-160): types the text into that input, textarea or select as a person would (React's
//    onChange sees it), then leaves it (its onBlur runs); an error in the report when there is none. A text of
//    "{text:<selector>}" is what that element shows, "{last:<selector>}" the part of it after its last dash (the last
//    group of a recovery code, which Settings → Hersir Cloud asks for before Cloud Backup is on);
//  - any other step clicks that CSS selector, 1.2 s after the step before.
// A selector may end in :text(<words>): the first element it matches whose text has those words. With a named click, a
// see: or a type: among the steps, they are reported at the end (steps.json in GIZAI_TOUR_DIR), with their errors.
const STEP_NAME = /^([a-z0-9][a-z0-9-]*)(?:@(\d+))?=(.+)$/;
const STEP_SEE = /^see(?:@(\d+))?:(.+)$/;

type TourStep = { name: string; selector: string; before: string; after: string; box: { x: number; y: number; width: number; height: number } };

function findStep(selector: string): HTMLElement | null {
  const m = /^(.*):text\((.+)\)$/.exec(selector);
  const css = m ? m[1] || "*" : selector;
  const words = m?.[2].trim();
  let all: HTMLElement[];
  try { all = [...document.querySelectorAll<HTMLElement>(css)]; } catch { return null; }
  return all.find((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && (!words || (el.textContent ?? "").includes(words));
  }) ?? null;
}

const settled = async (ms: number) => { await sleep(ms); await nextFrame(); await nextFrame(); };

export async function runSteps(steps: string[], api: { still: (name: string) => Promise<void>; report: (json: unknown) => Promise<void> }) {
  const tour: TourStep[] = [];
  const errors: string[] = [];
  const dpr = window.devicePixelRatio || 1;
  const px = (v: number) => Math.round(v * dpr);
  let named = false;
  for (const step of steps) {
    if (step.startsWith("theme:")) {
      const theme = step.slice(6);
      if (theme === "dark" || theme === "light") setAppearance({ theme }, false);
      continue;
    }
    if (step.startsWith("wait:")) { await sleep(Number(step.slice(5)) || 0); continue; }
    // GA-281 QA: the panic hook's self-test command (refused outside a self-test run, where the refusal is the step's error)
    if (step === "selftest-panic") { await selftestPanic().catch((e) => errors.push(`${step}: ${e}`)); continue; }
    if (step.startsWith("term:")) {
      let last = (await terminalList()).at(-1);
      for (let i = 0; i < 50 && !last; i++) { await sleep(100); last = (await terminalList()).at(-1); }
      if (last) await terminalInput(last.id, `${step.slice(5)}\r`).catch((e) => errors.push(`${step}: ${e}`));
      else errors.push(`${step}: no terminal is open`);
      continue;
    }
    if (step.startsWith("hover:") || step.startsWith("focus:")) {
      const el = await waitFor(() => findStep(step.slice(6)), 10000);
      if (!el) { errors.push(`${step}: nothing to rest on`); continue; }
      el.scrollIntoView({ block: "nearest", inline: "nearest" });
      await settled(300);
      if (step.startsWith("focus:")) { el.focus(); continue; }
      const r = el.getBoundingClientRect();
      const at = { bubbles: true, clientX: r.left + Math.min(8, r.width / 2), clientY: r.top + r.height / 2 };
      el.dispatchEvent(new MouseEvent("mouseover", { ...at, relatedTarget: document.body }));
      el.dispatchEvent(new MouseEvent("mousemove", at));
      continue;
    }
    const see = STEP_SEE.exec(step);
    if (see) {
      named = true;
      const [, ms = "10000", selector] = see;
      if (!(await waitFor(() => findStep(selector), Number(ms)))) errors.push(`${step}: not shown within ${ms} ms`);
      continue;
    }
    if (step.startsWith("type:")) {
      named = true;
      const bar = step.indexOf("|");
      const selector = step.slice(5, bar < 0 ? undefined : bar);
      let text = bar < 0 ? "" : step.slice(bar + 1);
      const from = /^\{(text|last):(.+)\}$/.exec(text);
      if (from) {
        const src = await waitFor(() => findStep(from[2]), 10000);
        if (!src) { errors.push(`${step}: nothing shows ${from[2]}`); continue; }
        text = (src.textContent ?? "").trim();
        if (from[1] === "last") text = text.split("-").pop() ?? "";
      }
      const el = (await waitFor(() => findStep(selector), 10000)) as (HTMLInputElement & { blur?: () => void }) | null;
      if (!el) { errors.push(`${step}: nothing to type in`); continue; }
      el.scrollIntoView({ block: "nearest", inline: "nearest" });
      el.focus();
      // the prototype's setter, past React's own on the element, so React sees a change
      const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value")?.set;
      if (setter) setter.call(el, text); else el.value = text;
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      await settled(100);
      el.blur?.();
      await settled(300);
      continue;
    }
    if (step.startsWith("scroll:")) {
      const el = await waitFor(() => findStep(step.slice(7)), 10000);
      if (el) { el.style.scrollMarginBottom = "150px"; el.scrollIntoView({ block: "nearest", inline: "nearest" }); el.style.scrollMarginBottom = ""; await settled(400); }
      else errors.push(`${step}: nothing to scroll to`);
      continue;
    }
    const m = STEP_NAME.exec(step);
    if (!m) {
      await sleep(1200);
      if (step.startsWith("#/")) window.location.hash = step;
      else { const el = document.querySelector(step) as HTMLElement | null; el?.scrollIntoView({ block: "start" }); el?.click(); }
      continue;
    }
    named = true;
    const [, name, after = "1500", selector] = m;
    const el = await waitFor(() => findStep(selector), 10000);
    if (!el) { errors.push(`${name}: nothing to click at ${selector}`); continue; }
    const r0 = el.getBoundingClientRect();
    if (r0.top < 0 || r0.left < 0 || r0.bottom > window.innerHeight || r0.right > window.innerWidth) el.scrollIntoView({ block: "center", inline: "nearest" });
    await settled(700);
    const r = el.getBoundingClientRect();
    const box = { x: px(r.left), y: px(r.top), width: px(r.width), height: px(r.height) };
    const shot = async (still: string) => { try { await api.still(still); } catch (e) { errors.push(`${still}: ${e}`); } };
    await shot(`${name}-before`);
    el.click();
    await settled(Number(after));
    await shot(`${name}-after`);
    tour.push({ name, selector, before: `${name}-before.png`, after: `${name}-after.png`, box });
  }
  if (named) {
    const theme = document.documentElement.dataset.theme === "light" ? "light" : "dark";
    await api.report({ viewport: { width: px(window.innerWidth), height: px(window.innerHeight), scale: dpr }, theme, steps: tour, errors }).catch(() => {});
  }
}

// GIZAI_SELFTEST_MODE=terminal:picker on route terminal (GA-146 QA; scripts/ui-test.sh gives GFW-1, GFW-2, KADE-1 and
// KADE-123 worktrees, with titles of one line, two lines and more, beside a project's linked folder and a folder in ~/Herd,
// in a scratch home folder). The folder picker as New terminal opens it (the Terminal page's button and the sidebar's +) and
// as the Editor's (the Editor page's Open a folder and the sidebar's +), at the default sizes, the largest and compact:
// 480px wide inside the window; a card's title on at most two lines, cut off after the second, in a row as tall as it and
// never shorter than a project's; no row over another; every card title starting at one place; the glyph and the identifier
// on the title's first line; the tooltip starting with the full title; project and folder rows one row high with the path
// on the right; ↑, ↓ and Escape; and the Editor's picker opening a folder (Enter) and a card's worktree (a click).

/** The cards scripts/ui-test.sh gives worktrees, and how many lines each title shows at the default sizes (KADE-1's is cut). */
const PICKER_LINES: Record<string, number> = { "GFW-1": 1, "GFW-2": 2, "KADE-1": 2, "KADE-123": 1 };
const PICKER_CUT = new Set(["KADE-1"]);

async function pickerProbe() {
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });
  const r1 = (n: number) => Math.round(n * 10) / 10;
  const rect = (el: Element | null | undefined) => el?.getBoundingClientRect() ?? new DOMRect();
  const titles = new Map((await listTasks({ openOnly: false })).map((t) => [t.identifier, t.title]));
  const folders = await editorFolders();
  out.folders = folders.map((f) => `${f.kind} ${f.name}`);
  const site = folders.find((f) => f.kind === "root" && f.name === "picker-site");
  const kade = folders.find((f) => f.kind === "card" && f.name === "KADE-1");
  check(site && kade && folders.some((f) => f.kind === "project") && Object.keys(PICKER_LINES).every((n) => folders.some((f) => f.kind === "card" && f.name === n)),
    `the folders are a project's, picker-site in ~/Herd and the cards ${Object.keys(PICKER_LINES).join(", ")} (${(out.folders as string[]).join(", ")})`);

  /** Opens a picker with `click` and waits until its cards show their titles and it has found its place. */
  const open = async (click: (() => void) | undefined, label: string) => {
    if (!click) return null;
    click();
    const p = await waitFor(() => {
      const el = q<HTMLElement>(`.ed-picker[aria-label="${label}"]`);
      const cards = el ? [...el.querySelectorAll<HTMLElement>('.opt[data-kind="card"]')] : [];
      return cards.length >= 4 && cards.every((c) => c.querySelector(".label")?.textContent) ? el : null;
    }, 8000);
    await nextFrame(); await sleep(100);
    return p;
  };
  const close = async (picker: HTMLElement, at: string) => {
    picker.querySelector("input")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    check(await waitFor(() => (!picker.isConnected ? true : null), 2000), `${at}: Escape closes the picker`);
  };

  /** Everything about where the open picker's rows are; `exact` checks the line counts at the default sizes too. */
  const measure = (picker: HTMLElement, at: string, exact: boolean) => {
    const box = rect(picker);
    const want = Math.min(480, window.innerWidth - 16);
    check(Math.abs(box.width - want) < 0.6 && box.left >= 7.5 && box.right <= window.innerWidth - 7.5 && box.top >= 7.5 && box.bottom <= window.innerHeight - 7.5,
      `${at}: the picker is ${want}px wide, inside the window (${r1(box.left)}, ${r1(box.top)} to ${r1(box.right)}, ${r1(box.bottom)} in ${window.innerWidth} × ${window.innerHeight})`);
    const rows = [...picker.querySelectorAll<HTMLElement>(".ed-picker-list .opt")];
    const cards = rows.filter((r) => r.dataset.kind === "card");
    const others = rows.filter((r) => r.dataset.kind !== "card");
    const plain = rect(others[0]).height;
    const seen: Record<string, unknown> = { box: [r1(box.left), r1(box.top), r1(box.width)], row: r1(plain) };
    // project and folder rows: one row high, the name and the path on one line, the path on the right ending in an ellipsis
    check(others.length >= 2 && others.every((r) => Math.abs(rect(r).height - plain) < 0.6), `${at}: project and folder rows are one row high (${others.map((r) => r1(rect(r).height)).join(", ")})`);
    for (const r of others) {
      const where = r.querySelector<HTMLElement>(".where"), label = r.querySelector<HTMLElement>(".label");
      const cs = where ? getComputedStyle(where) : null;
      const mid = (el: Element | null) => (rect(el).top + rect(el).bottom) / 2;
      check(where && label && cs?.whiteSpace === "nowrap" && cs.textOverflow === "ellipsis" && rect(where).right <= rect(r).right + 0.5
          && Math.abs(mid(where) - mid(r)) < 1 && Math.abs(mid(label) - mid(r)) < 1 && rect(label).right <= rect(where).left + 0.5,
        `${at}: ${label?.textContent}'s row has its name and, on the right, its path on one line (${where?.textContent})`);
    }
    const lefts: number[] = [];
    for (const r of cards) {
      const id = r.querySelector<HTMLElement>(".card-id"), label = r.querySelector<HTMLElement>(".label"), st = r.querySelector<HTMLElement>(".st");
      const name = id?.textContent ?? "";
      if (!label || !id || !st) { errors.push(`${at}: ${name} has no glyph, identifier or title`); continue; }
      const ls = getComputedStyle(label);
      const lh = ls.lineHeight.endsWith("px") ? parseFloat(ls.lineHeight) : 1.45 * parseFloat(ls.fontSize);
      const lb = rect(label), rb = rect(r);
      const lines = Math.round(lb.height / lh);
      const cut = label.scrollHeight > label.clientHeight + 1;
      seen[name] = { lines, cut, row: r1(rb.height), id: r1(rect(id).width) };
      check(lines >= 1 && lines <= 2 && (!cut || (lines === 2 && ls.getPropertyValue("-webkit-line-clamp") === "2" && ls.overflow === "hidden")),
        `${at}: ${name}'s title shows on ${lines} lines${cut ? ", cut" : ""}: at most two, a longer one cut off after the second`);
      if (exact && name in PICKER_LINES) check(lines === PICKER_LINES[name] && cut === PICKER_CUT.has(name), `${at}: ${name}'s title shows on ${lines} lines${cut ? ", cut" : ""}, not ${PICKER_LINES[name]}${PICKER_CUT.has(name) ? ", cut" : ""}`);
      check(lb.top >= rb.top - 0.5 && lb.bottom <= rb.bottom + 0.5 && rb.height >= plain - 0.5,
        `${at}: ${name}'s row (${r1(rb.top)} to ${r1(rb.bottom)}) holds its title (${r1(lb.top)} to ${r1(lb.bottom)}) and is at least a row high (${r1(plain)})`);
      if (lines === 1) check(Math.abs(rb.height - plain) < 0.6, `${at}: ${name}'s one-line row is a row high (${r1(rb.height)}, not ${r1(plain)})`);
      if (lines === 2) check(rb.height > plain + lh / 2, `${at}: ${name}'s two-line row is taller than a row (${r1(rb.height)})`);
      // the glyph, the identifier and how it stands sit on the title's first line
      const first = lb.top + lh / 2;
      for (const [what, el] of [["glyph", st], ["identifier", id], ["stand", r.querySelector(".stand")]] as const) {
        if (!el) continue;
        const c = (rect(el).top + rect(el).bottom) / 2;
        check(Math.abs(c - first) < 1.5, `${at}: ${name}'s ${what} sits on the title's first line (its middle at ${r1(c)}, the line's at ${r1(first)})`);
      }
      check(r.title.includes("\n") && r.title.split("\n")[0] === titles.get(name), `${at}: ${name}'s tooltip starts with its full title (${JSON.stringify(r.title)})`);
      lefts.push(lb.left);
    }
    check(cards.length >= 4 && lefts.every((x) => Math.abs(x - lefts[0]!) < 0.6), `${at}: every card title starts at one place (${lefts.map(r1).join(", ")})`);
    // no row over another
    const ordered = rows.map((r) => rect(r)).sort((a, b) => a.top - b.top);
    for (let k = 1; k < ordered.length; k++) check(ordered[k - 1]!.bottom <= ordered[k]!.top + 0.5, `${at}: row ${k} (down to ${r1(ordered[k - 1]!.bottom)}) runs over row ${k + 1} (from ${r1(ordered[k]!.top)})`);
    out[at] = seen;
  };
  /** ↓ and ↑ choose the next row and the one before. */
  const keys = async (picker: HTMLElement, at: string) => {
    const input = picker.querySelector<HTMLInputElement>("input");
    const chosen = () => [...picker.querySelectorAll(".ed-picker-list .opt")].findIndex((o) => o.getAttribute("aria-selected") === "true");
    const got = [chosen()];
    for (const key of ["ArrowDown", "ArrowDown", "ArrowUp"]) {
      input?.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
      await sleep(50);
      got.push(chosen());
    }
    check(got.join() === "0,1,2,1", `${at}: ↓ and ↑ choose the next row and the one before (${got.join(", ")})`);
  };

  // 1. New terminal: the Terminal page's button, at the default sizes, the largest and compact; then the sidebar's +
  window.location.hash = "#/terminal";
  const newBtn = await waitFor(() => q<HTMLButtonElement>(".term-new"));
  const sizes: [string, Partial<Parameters<typeof setAppearance>[0]>, boolean][] = [
    ["New terminal", {}, true], ["New terminal, the largest text", { ui: 16.5 }, false], ["New terminal, compact", { ui: 13.5, density: "compact" }, false]];
  for (const [at, look, exact] of sizes) {
    setAppearance(look, false);
    await nextFrame();
    const picker = await open(newBtn ? () => newBtn.click() : undefined, "New terminal in");
    if (!picker) { errors.push(`${at}: the Terminal page's New terminal didn't open the picker with the cards`); continue; }
    measure(picker, at, exact);
    if (exact) await keys(picker, at);
    await close(picker, at);
  }
  setAppearance({ ui: 13.5, density: "comfortable" }, false);
  await nextFrame();
  const sideTerm = q<HTMLButtonElement>('.side .nav-section[aria-label="Terminal"] .nav-label button[aria-label="New terminal"]');
  const sidePicker = await open(sideTerm ? () => sideTerm.click() : undefined, "New terminal in");
  if (!sidePicker) errors.push("the sidebar's + on Terminal didn't open the picker with the cards");
  else { measure(sidePicker, "New terminal from the sidebar", true); await close(sidePicker, "New terminal from the sidebar"); }

  // 2. the Editor's own picker: the Editor page's Open a folder (Enter opens picker-site), then the sidebar's + (a click on
  // KADE-1 opens its worktree)
  window.location.hash = "#/editor";
  // the Terminal page has an .ed-empty with a primary button too, until the Editor page takes its place
  const openBtn = await waitFor(() => [...document.querySelectorAll<HTMLButtonElement>(".ed-page .ed-empty .btn.primary")].find((b) => b.textContent === "Open a folder"));
  const edPicker = await open(openBtn ? () => openBtn.click() : undefined, "Open a folder");
  if (!edPicker) errors.push(`the Editor page's Open a folder didn't open the picker with the cards (${window.location.hash}, the button ${openBtn ? "there" : "missing"}, pickers: ${[...document.querySelectorAll(".ed-picker")].map((x) => x.getAttribute("aria-label")).join(", ")}, page: ${textOf(q(".main")).slice(0, 120)})`);
  else {
    measure(edPicker, "Open a folder", true);
    await keys(edPicker, "Open a folder");
    const input = edPicker.querySelector<HTMLInputElement>("input");
    if (input) typeInto(input, "picker-site");
    await sleep(100);
    input?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    out.openedSite = await waitFor(() => (site && window.location.hash === `#/editor/${encodeURIComponent(site.id)}` ? window.location.hash : null), 5000);
    check(out.openedSite && !edPicker.isConnected, `Enter in the Editor's picker opens picker-site and closes it (${window.location.hash})`);
  }
  const sideEd = await waitFor(() => q<HTMLButtonElement>('.side .nav-section[aria-label="Editor"] .nav-label button[aria-label="Open a folder"]'));
  const sideEdPicker = await open(sideEd ? () => sideEd.click() : undefined, "Open a folder");
  if (!sideEdPicker) errors.push("the sidebar's + on Editor didn't open the picker with the cards");
  else {
    measure(sideEdPicker, "Open a folder from the sidebar", true);
    [...sideEdPicker.querySelectorAll<HTMLElement>('.opt[data-kind="card"]')].find((o) => o.querySelector(".card-id")?.textContent === "KADE-1")?.click();
    out.openedCard = await waitFor(() => (kade && window.location.hash === `#/editor/${encodeURIComponent(kade.id)}` ? window.location.hash : null), 5000);
    check(out.openedCard && !sideEdPicker.isConnected, `a click on KADE-1 in the Editor's picker opens its worktree (${window.location.hash})`);
  }
  return done();
}

// GIZAI_SELFTEST_MODE=terminal:rows on route terminal (GA-151 QA; scripts/ui-test.sh runs it after the picker's run, on the
// same data: GFW-1 (a long title, 12 new files in its own repository), GFW-2 (a long title, pinned to you: by hand), KADE-1
// (the longest title) and KADE-123 (titled "Fix") have worktrees, beside a project's linked folder and picker-site in
// ~/Herd). With none open, the Editor section's Open a folder row and its + open the picker. Then the six open, at the
// default sizes, the largest and compact: every row as tall as the sidebar's other rows and none over another; a card's
// identifier whole on one line with its title right after it, on one line, a long one ending in an ellipsis and a short
// one whole; how it stands ("12 changed", "by hand", "updating", and "3 behind" on a folder row) whole on the right; a card
// row's tooltip starting with its full title, a by-hand row's and the folder rows' as before; the folded heading's
// "1 behind" and the right-click menu.

/** The cards' worktrees in the rows' run, whether each title is cut at the default sizes and what each row says. */
const ROWS_CUT: Record<string, boolean> = { "GFW-1": true, "GFW-2": true, "KADE-1": true, "KADE-123": false };
const ROWS_SAY: Record<string, string> = { "GFW-1": "12 changed", "GFW-2": "by hand", "KADE-1": "updating", "KADE-123": "" };

async function editorRowsProbe() {
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });
  const r1 = (n: number) => Math.round(n * 10) / 10;
  const rect = (el: Element | null | undefined) => el?.getBoundingClientRect() ?? new DOMRect();
  const mid = (el: Element | null | undefined) => (rect(el).top + rect(el).bottom) / 2;
  const px = (v: string) => parseFloat(v) || 0;
  const tasks = new Map((await listTasks({ openOnly: false })).map((t) => [t.identifier, t]));
  const folders = await editorFolders();
  out.folders = folders.map((f) => `${f.kind} ${f.name}`);
  const cards = Object.keys(ROWS_CUT).map((n) => folders.find((f) => f.kind === "card" && f.name === n));
  const site = folders.find((f) => f.kind === "root" && f.name === "picker-site");
  const project = folders.find((f) => f.kind === "project");
  if (!site || !project || cards.some((c) => !c)) {
    errors.push(`the folders are a project's, picker-site and the cards ${Object.keys(ROWS_CUT).join(", ")} (${(out.folders as string[]).join(", ")})`);
    return done();
  }
  check(tasks.get("GFW-2")?.byHand && !tasks.get("KADE-1")?.byHand && tasks.get("KADE-123")?.title === "Fix", "GFW-2 is pinned to you, KADE-1 isn't, KADE-123 is titled Fix");
  const fakeMain = (more: Partial<FolderMain>): FolderMain => ({ mainLabel: "origin/main", fetchedAt: Date.now() - 120_000, fetchError: null, branch: "main",
    onDefault: true, behind: 0, ahead: 0, uncommitted: 0, canUpdate: false, updateSays: "", updating: false, ...more });
  // KADE-1 updating, picker-site 3 behind (the page tells the sidebar so, as Update and a fetch do)
  const tell = () => {
    tellMain(cards[2]!.id, fakeMain({ branch: "gizai/kade-1-picker", onDefault: false, updating: true, updateSays: "run npm ci" }));
    tellMain(site.id, fakeMain({ behind: 3, canUpdate: true, updateSays: "move main 3 commits" }));
    tellMain(project.id, fakeMain({}));
  };

  window.location.hash = "#/terminal";
  const section = await waitFor(() => q<HTMLElement>('.side .nav-section[aria-label="Editor"]'));
  // a plain row of the sidebar to compare with: the Terminal section's New terminal (no terminal is open)
  const plainRow = await waitFor(() => q<HTMLElement>('.side .nav-section[aria-label="Terminal"] .nav-list > .nav-item'));
  if (!section || !plainRow) { errors.push("the sidebar has no Editor section or no Terminal row"); return done(); }
  const caret = () => section.querySelector<HTMLButtonElement>(".nav-label button[aria-expanded]");
  if (caret()?.getAttribute("aria-expanded") === "false") { caret()?.click(); await nextFrame(); }

  // 1. none open: the Open a folder row, one row high; it and + open the picker, Escape closes it
  // every folder kept open, those of earlier runs on the same WebKit storage too (~/Herd/panel-site, GA-137)
  for (const id of openedOf(localStorage.getItem(OPENED_KEY))) forgetFolder(id);
  const openRow = await waitFor(() => { const b = section.querySelector<HTMLButtonElement>(".nav-list > button.nav-item"); return b && textOf(b) === "Open a folder" ? b : null; });
  check(openRow && Math.abs(rect(openRow).height - rect(plainRow).height) < 0.6, `with none open the Editor has its Open a folder row, a row high (${r1(rect(openRow).height)}, not ${r1(rect(plainRow).height)})`);
  for (const [what, el] of [["the Open a folder row", openRow], ["+", section.querySelector<HTMLButtonElement>('.nav-label button[aria-label="Open a folder"]')]] as const) {
    el?.click();
    const p = await waitFor(() => q<HTMLElement>('.ed-picker[aria-label="Open a folder"]'));
    check(p, `${what} opens the folder picker`);
    p?.querySelector("input")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    check(await waitFor(() => (!q(".ed-picker") ? true : null), 2000), `Escape closes the picker ${what} opened`);
  }

  // 2. all six open, KADE-1 on top
  for (const f of [project, site, ...cards.slice().reverse()]) rememberFolder(f!.id);
  const rowOf = (name: string) => [...section.querySelectorAll<HTMLElement>(".nav-list > a.nav-item")]
    .find((a) => textOf(a.querySelector(".card-id") ?? a.querySelector("span")) === name) ?? null;
  const says = (name: string) => textOf(rowOf(name)?.querySelector(".meta"));
  // wait for the folders' git (GFW-1's 12 changed) and the first editorMain answers, then tell
  check(await waitFor(() => section.querySelectorAll(".nav-list > a.nav-item").length === 6 && says("GFW-1") === "12 changed" && says("GFW-2") === "by hand"
    && cards.every((f) => rowOf(f!.name)?.querySelector(".faint")) ? true : null, 10000),
    `the six rows show, GFW-1 says 12 changed and GFW-2 by hand (${[...section.querySelectorAll(".nav-list > a.nav-item")].map((a) => `${textOf(a)}`).join(" | ")})`);
  await sleep(1000);
  tell();
  check(await waitFor(() => says("KADE-1") === "updating" && says("picker-site") === "3 behind" ? true : null, 3000),
    `told, KADE-1 says updating and picker-site 3 behind (${says("KADE-1")}, ${says("picker-site")})`);

  /** Where the Editor rows are and what they show; `exact` checks which titles are cut at the default sizes. */
  const measure = (at: string, exact: boolean) => {
    const rows = [...section.querySelectorAll<HTMLElement>(".nav-list > a.nav-item")];
    const plain = rect(plainRow).height;
    const seen: Record<string, unknown> = { row: r1(plain) };
    check(rows.length === 6 && rows.every((r) => Math.abs(rect(r).height - plain) < 0.6),
      `${at}: every Editor row is as tall as the sidebar's other rows (${r1(plain)}): ${rows.map((r) => r1(rect(r).height)).join(", ")}`);
    const ordered = rows.map((r) => rect(r)).sort((a, b) => a.top - b.top);
    for (let k = 1; k < ordered.length; k++) check(ordered[k - 1]!.bottom <= ordered[k]!.top + 0.5, `${at}: row ${k} (down to ${r1(ordered[k - 1]!.bottom)}) runs over row ${k + 1} (from ${r1(ordered[k]!.top)})`);
    for (const f of cards) {
      const name = f!.name, r = rowOf(name), task = tasks.get(name);
      const id = r?.querySelector<HTMLElement>(".card-id"), title = r?.querySelector<HTMLElement>(".faint"), meta = r?.querySelector<HTMLElement>(".meta");
      if (!r || !id || !title || !task) { errors.push(`${at}: ${name}'s row has no identifier or title`); continue; }
      const rb = rect(r), ib = rect(id), tb = rect(title), rs = getComputedStyle(r), ts = getComputedStyle(title), is = getComputedStyle(id);
      const cut = title.scrollWidth > title.clientWidth + 0.5;
      seen[name] = { id: r1(ib.width), title: r1(tb.width), cut, says: textOf(meta) };
      // the identifier: whole, on one line, never shrunk
      check(textOf(id) === name && is.whiteSpace === "nowrap" && is.flexShrink === "0" && id.scrollWidth <= id.clientWidth + 0.5 && ib.height < 1.9 * px(is.fontSize),
        `${at}: ${name}'s identifier shows whole on one line (${r1(ib.width)} × ${r1(ib.height)}, needs ${id.scrollWidth} wide)`);
      // the title: right after it, on one line, ending in an ellipsis when it doesn't fit
      check(Math.abs(tb.left - ib.right - px(rs.columnGap)) < 1, `${at}: ${name}'s title starts right after its identifier (${r1(ib.right)} to ${r1(tb.left)}, the gap ${rs.columnGap})`);
      check(textOf(title) === task.title && ts.whiteSpace === "nowrap" && ts.textOverflow === "ellipsis" && ts.overflowX === "hidden" && tb.height < 1.9 * px(ts.fontSize),
        `${at}: ${name}'s title is on one line, ending in an ellipsis when cut (${ts.whiteSpace}, ${ts.textOverflow}, ${ts.overflowX}, ${r1(tb.height)} high)`);
      if (exact) check(cut === ROWS_CUT[name], `${at}: ${name}'s title is ${cut ? "" : "not "}cut, not as expected (${title.scrollWidth} in ${title.clientWidth})`);
      if (task.title === "Fix") check(!cut, `${at}: ${name}'s short title shows whole (${title.scrollWidth} in ${title.clientWidth})`);
      // how it stands: whole, on one line, on the right, the title not running under it
      check(textOf(meta) === ROWS_SAY[name], `${at}: ${name}'s row says ${JSON.stringify(textOf(meta))}, not ${JSON.stringify(ROWS_SAY[name])}`);
      if (meta) {
        const mb = rect(meta), stand = meta.querySelector<HTMLElement>(".stand");
        check(meta.scrollWidth <= meta.clientWidth + 0.5 && (!stand || stand.scrollWidth <= stand.clientWidth + 0.5) && mb.height < 1.9 * px(getComputedStyle(meta).fontSize)
            && Math.abs(mb.right - (rb.right - px(rs.paddingRight))) < 1 && tb.right <= mb.left + 0.5,
          `${at}: ${name}'s ${textOf(meta)} shows whole on the right (${r1(mb.left)} to ${r1(mb.right)}, the row to ${r1(rb.right)}, the title to ${r1(tb.right)})`);
      } else check(tb.right <= rb.right - px(rs.paddingRight) + 0.5, `${at}: ${name}'s title stays inside its row`);
      for (const [what, el] of [["identifier", id], ["title", title], ["standing", meta]] as const) {
        if (el) check(Math.abs(mid(el) - mid(r)) < 1.5 && rect(el).top >= rb.top - 0.5 && rect(el).bottom <= rb.bottom + 0.5, `${at}: ${name}'s ${what} sits in the middle of its row (${r1(mid(el))}, the row's ${r1(mid(r))})`);
      }
      // the tooltip: the full title first; a by-hand row's as before
      const tip = r.title;
      if (task.byHand) check(tip === `${name} ${task.title}. Pinned to you: agents leave it alone`, `${at}: ${name}'s by-hand tooltip is as before (${JSON.stringify(tip)})`);
      else check(tip.split("\n").length === 2 && tip.split("\n")[0] === task.title && tip.split("\n")[1]!.startsWith(f!.path), `${at}: ${name}'s tooltip is its full title, then its path and how it stands (${JSON.stringify(tip)})`);
    }
    // the folder rows: their name and how they stand, their tooltip as before
    for (const f of [site, project]) {
      const r = rowOf(f.name);
      check(r && !r.querySelector(".card-id") && !r.title.includes("\n") && r.title.startsWith(f.path), `${at}: ${f.name}'s row and tooltip are a folder's, as before (${JSON.stringify(r?.title)})`);
    }
    const sm = rowOf("picker-site")?.querySelector<HTMLElement>(".meta");
    check(sm && textOf(sm) === "3 behind" && sm.scrollWidth <= sm.clientWidth + 0.5, `${at}: picker-site says 3 behind, whole (${textOf(sm)})`);
    out[at] = seen;
  };

  const looks: [string, Partial<Parameters<typeof setAppearance>[0]>, boolean][] = [
    ["default sizes", {}, true], ["the largest text", { ui: 16.5, chat: 20, docs: 20 }, false], ["compact", { density: "compact" }, false],
    ["the largest text, compact", { ui: 16.5, chat: 20, docs: 20, density: "compact" }, false]];
  for (const [at, look, exact] of looks) {
    setAppearance({ ui: 13.5, chat: 16, docs: 15, density: "comfortable", ...look }, false);
    tell();
    await nextFrame(); await sleep(150);
    measure(at, exact);
  }
  setAppearance({ ui: 13.5, chat: 16, docs: 15, density: "comfortable" }, false);
  await nextFrame();

  // 3. folded, the heading says 1 behind; unfolded, the rows come back
  caret()?.click();
  const tag = await waitFor(() => section.querySelector<HTMLElement>(".fold-tag"), 2000);
  check(textOf(tag) === "1 behind" && section.querySelectorAll("a.nav-item").length === 0, `folded, the Editor heading says 1 behind and hides its rows (${textOf(tag)})`);
  caret()?.click();
  check(await waitFor(() => section.querySelectorAll(".nav-list > a.nav-item").length === 6 && !section.querySelector(".fold-tag") ? true : null, 2000), "unfolded, the six rows are back");

  // 4. a right click on a card's row: Copy path, Remove from the list, Open card; Escape closes it
  const kade = rowOf("KADE-1");
  const kb = rect(kade);
  kade?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: kb.left + 40, clientY: kb.top + kb.height / 2 }));
  const menu = await waitFor(() => q<HTMLElement>('.pop[role="menu"][aria-label="Folder"]'), 2000);
  const items = [...(menu?.querySelectorAll("button.opt") ?? [])].map((b) => textOf(b));
  out.menu = items;
  check(["Copy path", "Remove from the list", "Open card"].every((x) => items.includes(x)), `a right click on KADE-1's row has Copy path, Remove from the list and Open card (${items.join(", ")})`);
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  check(await waitFor(() => (!q('.pop[role="menu"]') ? true : null), 2000), "Escape closes the right-click menu");
  return done();
}

// GIZAI_SELFTEST_MODE=terminal:order-a and terminal:order-b on route terminal (GA-157 QA; scripts/ui-test.sh runs them after
// the rows' run, on the same data with order-g, order-h and order-i in ~/Herd too, and on the same WebKit storage, so b is a
// restart of a). a: with none open, eight folders picked in turn from the sidebar's + each join the Editor list at the
// bottom; a click on each row opens its Editor page and marks it, every row staying where it was; a listed folder picked
// again stays put; a ninth: the one opened longest ago (KADE-1, not the top row, opened again) leaves, the others keep their
// order and the new one is last. b: after the restart the same list in the same order, with each folder's time; a click
// on a row leaves every row where it was, and Remove from the list takes only that row off.

/** The folders a picks in turn, and the list it leaves for b. */
const ORDER_PICKED = ["picker-site", "KADE-1", "kade-portal", "GFW-1", "GFW-2", "KADE-123", "order-g", "order-h"];
const ORDER_KEPT = ["picker-site", "kade-portal", "GFW-1", "GFW-2", "KADE-123", "order-g", "order-h", "order-i"];

async function editorOrderProbe(part: "a" | "b") {
  const errors: string[] = [];
  const out: Record<string, unknown> = {};
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });
  const folders = await editorFolders();
  const byName = new Map(folders.map((f) => [f.name, f]));
  const missing = [...ORDER_KEPT, "KADE-1"].filter((n) => !byName.has(n));
  if (missing.length) { errors.push(`no folder ${missing.join(", ")} (${folders.map((f) => `${f.kind} ${f.name}`).join(", ")})`); return done(); }
  const idOf = (name: string) => byName.get(name)!.id;

  window.location.hash = "#/terminal";
  const section = await waitFor(() => q<HTMLElement>('.side .nav-section[aria-label="Editor"]'));
  if (!section) { errors.push("the sidebar has no Editor section"); return done(); }
  const caret = section.querySelector<HTMLButtonElement>(".nav-label button[aria-expanded]");
  if (caret?.getAttribute("aria-expanded") === "false") { caret.click(); await nextFrame(); }
  const rowEls = () => [...section.querySelectorAll<HTMLAnchorElement>(".nav-list > a.nav-item")];
  const nameOfRow = (a: Element) => textOf(a.querySelector(".card-id") ?? a.querySelector("span"));
  const rowOf = (name: string) => rowEls().find((a) => nameOfRow(a) === name) ?? null;
  const shown = () => rowEls().map(nameOfRow);
  const kept = () => openedOf(localStorage.getItem(OPENED_KEY)).map((id) => folders.find((f) => f.id === id)?.name ?? id);
  const times = () => openedAtOf(localStorage.getItem(OPENED_AT_KEY));
  const same = (a: string[], b: string[]) => a.join(" | ") === b.join(" | ");
  /** Waits until the sidebar shows `want` in that order, and localStorage keeps it so. */
  const rowsAre = async (want: string[], ms = 3000) => !!(await waitFor(() => (same(shown(), want) && same(kept(), want) ? true : null), ms));
  const now = () => `the rows ${shown().join(", ")}; kept ${kept().join(", ")}`;
  /** Waits until `name`'s Editor page is open, its row the only one marked, and its time the latest kept. */
  const opened = async (name: string, before: Record<string, number>) => {
    const id = idOf(name), last = Math.max(0, ...Object.values(before));
    return !!(await waitFor(() => window.location.hash === `#/editor/${encodeURIComponent(id)}`
      && same(rowEls().filter((a) => a.classList.contains("on")).map(nameOfRow), [name]) && (times()[id] ?? 0) > last ? true : null, 5000));
  };
  /** Opens `name` from the folder picker of the sidebar's +. */
  const pick = async (name: string) => {
    const before = times();
    section.querySelector<HTMLButtonElement>('.nav-label button[aria-label="Open a folder"]')?.click();
    const f = byName.get(name)!;
    const opt = await waitFor(() => [...document.querySelectorAll<HTMLElement>('.ed-picker[aria-label="Open a folder"] .ed-picker-list .opt')]
      .find((o) => o.title.split("\n").at(-1) === f.path), 8000);
    if (!opt) { errors.push(`the sidebar's + opens no picker with ${name} (${f.path})`); return false; }
    opt.click();
    const ok = await opened(name, before);
    check(ok && !q(".ed-picker"), `${name} picked from the sidebar's + opens its Editor page, marked in the list, the picker closed (${window.location.hash})`);
    return ok;
  };
  /** Opens `name` with a click on its row in the sidebar's Editor list. */
  const click = async (name: string) => {
    const before = times();
    const r = rowOf(name);
    if (!r) { errors.push(`no row for ${name} (${now()})`); return false; }
    r.click();
    const ok = await opened(name, before);
    check(ok, `a click on ${name}'s row opens its Editor page and marks only that row (${window.location.hash}, marked: ${rowEls().filter((a) => a.classList.contains("on")).map(nameOfRow).join(", ")})`);
    return ok;
  };

  if (part === "a") {
    // every folder kept open, those of earlier runs on the same WebKit storage too
    for (const id of openedOf(localStorage.getItem(OPENED_KEY))) forgetFolder(id);
    check(await waitFor(() => (rowEls().length === 0 ? true : null), 2000), `the list starts empty (${now()})`);
    // 1. eight picked in turn, each joining at the bottom
    for (let i = 0; i < ORDER_PICKED.length; i++) {
      if (!(await pick(ORDER_PICKED[i]!))) return done();
      check(await rowsAre(ORDER_PICKED.slice(0, i + 1)), `${ORDER_PICKED[i]}, picked for the first time, joins the list at the bottom (${now()})`);
    }
    out.picked = shown();
    // 2. a click on each row in turn, top to bottom: no row moves
    for (const name of ORDER_PICKED) {
      await click(name);
      check(await rowsAre(ORDER_PICKED), `after a click on ${name}'s row every row is where it was (${now()})`);
    }
    // 3. the top row again, and GFW-1 from the picker: still no row moves; KADE-1 is now the one opened longest ago
    await click("picker-site");
    check(await rowsAre(ORDER_PICKED), `after a second click on picker-site's row every row is where it was (${now()})`);
    await pick("GFW-1");
    check(await rowsAre(ORDER_PICKED), `GFW-1, already listed, picked again stays where it is, every row too (${now()})`);
    // 4. a ninth: KADE-1 leaves, the others keep their order, order-i is last
    await pick("order-i");
    check(await rowsAre(ORDER_KEPT), `with 8 listed, order-i joins at the bottom and KADE-1, opened longest ago, leaves; the others keep their order (${now()})`);
    check(same(Object.keys(times()).sort(), ORDER_KEPT.map(idOf).sort()), `a time is kept for each listed folder and no other (${Object.keys(times()).join(", ")})`);
    out.kept = shown();
    // a moment for WebKit to write localStorage down before the app quits
    await sleep(1500);
    return done();
  }

  // b. after the restart: the same list in the same order, each with its time
  check(await rowsAre(ORDER_KEPT, 8000), `after the restart the list is as it was, in the same order (${now()}, not ${ORDER_KEPT.join(", ")})`);
  check(same(Object.keys(times()).sort(), ORDER_KEPT.map(idOf).sort()), `after the restart each listed folder still has its time (${Object.keys(times()).join(", ")})`);
  out.restarted = shown();
  await click("GFW-2");
  check(await rowsAre(ORDER_KEPT), `after the restart a click on GFW-2's row leaves every row where it was (${now()})`);
  // Remove from the list, from KADE-123's right-click menu: only its row leaves
  const k = rowOf("KADE-123");
  const kb = k?.getBoundingClientRect() ?? new DOMRect();
  k?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: kb.left + 40, clientY: kb.top + kb.height / 2 }));
  const remove = await waitFor(() => [...document.querySelectorAll<HTMLButtonElement>('.pop[role="menu"][aria-label="Folder"] button.opt')].find((b) => textOf(b) === "Remove from the list"), 2000);
  check(remove, "KADE-123's right-click menu has Remove from the list");
  remove?.click();
  const left = ORDER_KEPT.filter((n) => n !== "KADE-123");
  check(await rowsAre(left), `Remove from the list takes KADE-123's row off, the others where they were (${now()})`);
  check(!(idOf("KADE-123") in times()), "Remove from the list drops KADE-123's time too");
  out.removed = shown();
  // leave the list empty for later runs on this WebKit storage
  for (const id of openedOf(localStorage.getItem(OPENED_KEY))) forgetFolder(id);
  await sleep(500);
  return done();
}

// ---- GA-188: the benchmark harness's probe (docs/research/performance.md §7; scripts/perf.sh) ----

/** One scenario's result: its numbers (flat, each a number: scripts/perf.sh takes the median of each over its runs), when
 *  the page began (`timeOrigin`, ms since 1970: perf.sh measures from its launch to it), the windows it measured in (ms
 *  since 1970: perf.sh takes the processes' CPU in each from its samples) and what else it saw. */
export type PerfResult = {
  scenario: string; ok: boolean; errors: string[]; timeOrigin: number; numbers: Record<string, number>;
  windows: Record<string, [number, number]>; detail: Record<string, unknown>;
};
type PerfIds = Record<string, string | undefined>;

const ms = (n: number | undefined) => (n === undefined ? -1 : Math.round(n));
const kib = (bytes: number) => Math.round(bytes / 102.4) / 10;
/** Waits until `drawn` is true, then one more frame: the time it was on screen. */
async function shown(drawn: () => boolean, timeout: number) {
  const ok = await waitFor(() => (drawn() ? true : null), timeout);
  if (ok) await nextFrame();
  return !!ok;
}
/** Scrolls the box `at` finds (again each frame: React may draw it anew) by `step` px a frame for `time` ms, back and
 *  forth between its ends: frames a second and the longest frame. */
const scrolling = (at: () => HTMLElement | null, time: number, step = 60) => {
  let dir = step;
  return perfFrames(time, () => {
    const box = at();
    if (!box) return;
    if (dir > 0 && box.scrollTop + box.clientHeight >= box.scrollHeight - 1) dir = -step;
    else if (dir < 0 && box.scrollTop <= 0) dir = step;
    box.scrollTop += dir;
  });
};
/** The calls and events from `from` until now, as numbers named `<name>_…`. */
function counted(o: PerfResult, name: string, from: number, to = performance.now()) {
  const c = perfCount(from, to);
  o.windows[name] = [Math.round(o.timeOrigin + from), Math.round(o.timeOrigin + to)];
  o.numbers[`${name}_calls`] = c.calls;
  o.numbers[`${name}_kb`] = kib(c.bytes);
  o.numbers[`${name}_events`] = c.heard;
  o.detail[name] = { calls: c.commands, events: c.events };
  return c;
}

/** A stream's messages heard between `from` and `to`, and the stream events in them. Since GA-191 a run's and a chat's
 *  events come in batches (`run-events`, `chat-events`), before it one message each (`run-event`, `chat-event`), so
 *  both names count and a result from before GA-191 compares. */
function streamed(from: number, to: number, ...names: string[]) {
  let messages = 0, events = 0;
  for (const h of perfHeard) if (h.at >= from && h.at < to && names.includes(h.event)) { messages += 1; events += h.items; }
  return { messages, events };
}

/** Before a scenario opens its page: the start's own work done (the sidebar drawn, then a second). */
async function perfSettle() {
  await waitFor(() => (perfFirst.sidebar !== undefined ? true : null), 20000);
  await sleep(1000);
}

/** `start` (the default route, the chat since HT-35): when the page's file came and its first script ran, app_info
 *  answered, the sidebar and the chat were drawn (ms since the page began); the calls and bytes of the first 5 s; the first calls in order. */
async function perfStart(o: PerfResult) {
  const nav = performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined;
  if (!(await shown(() => perfFirst.chat !== undefined, 20000))) o.errors.push("the chat was not drawn");
  const wait = 5000 - performance.now();
  if (wait > 0) await sleep(wait);
  const info = perfCalls.find((c) => c.cmd === "app_info");
  Object.assign(o.numbers, {
    response_start_ms: ms(nav?.responseStart), dom_content_loaded_ms: ms(nav?.domContentLoadedEventEnd),
    app_info_ms: info ? ms(info.at + info.ms) : -1, sidebar_ms: ms(perfFirst.sidebar), chat_ms: ms(perfFirst.chat),
  });
  const c = counted(o, "first_5s", 0, 5000);
  o.numbers.first_5s_listens = c.commands.find((x) => x.cmd === "listen")?.calls ?? 0;
  o.detail.first_calls = perfCalls.slice(0, 40).map((x) => `${x.cmd} @${ms(x.at)}`);
  if (!info) o.errors.push("the counter did not see app_info");
}

/** Waits until the whole board is drawn and has stayed so for `steady` ms (false after `timeout` ms). A start on #/board
 *  shows the default route's page (the chat since HT-35) until app_info has sent the app to #/board; a board may also be
 *  drawn twice, with no board between the two while its cards load. */
async function boardSteady(timeout: number, steady = 500) {
  const end = performance.now() + timeout;
  let since: number | null = null;
  while (performance.now() < end) {
    if (!boardDrawn()) since = null;
    else if (since === null) since = performance.now();
    else if (performance.now() - since >= steady) return true;
    await nextFrame();
  }
  return false;
}

/** `board` (#/board, 500 cards): all columns drawn (ms since the page began); 3 s of scrolling in each column; the first
 *  To do card dragged into In progress: ms until it is drawn there, and the calls in the 2 s after the drop. */
async function perfBoard(o: PerfResult) {
  if (!location.hash.startsWith("#/board")) location.hash = "#/board";
  if (!(await shown(() => perfFirst.board !== undefined, 20000))) throw new Error("the board's columns were not all drawn");
  o.numbers.columns_drawn_ms = ms(perfFirst.board);
  // the columns are read only once the board stays on the page (boardSteady), and each again by its name
  if (!(await boardSteady(20000))) throw new Error("the board did not stay on the page for 500 ms within 20 s");
  const per: { column: string; fps: number; longestFrameMs: number }[] = [];
  const skipped: string[] = [];
  const scrolled = performance.now();
  const names = [...document.querySelectorAll<HTMLElement>(".board .col:not(.rail)")].map((c) => c.dataset.col ?? "");
  o.detail.open_columns = names;
  for (const name of names) {
    const body = () => document.querySelector<HTMLElement>(`.board .col[data-col="${CSS.escape(name)}"] .col-body`);
    const b = await waitFor(body, 2000);
    if (!b) o.errors.push(`the ${name} column left the page before it was scrolled`);
    if (!b || b.scrollHeight <= b.clientHeight + 1) {
      skipped.push(b ? `${name}: ${b.querySelectorAll(".card").length} cards in ${b.scrollHeight} of ${b.clientHeight} px` : `${name}: gone`);
      continue;
    }
    b.scrollTop = 0;
    await nextFrame();
    const f = await scrolling(body, 3000);
    const after = body();
    if (after) after.scrollTop = 0;
    per.push({ column: name, fps: f.fps, longestFrameMs: f.longestFrameMs });
  }
  o.detail.columns = per;
  if (skipped.length) o.detail.not_scrolled = skipped;
  o.windows.scroll = [Math.round(o.timeOrigin + scrolled), Math.round(o.timeOrigin + performance.now())];
  o.numbers.scroll_fps = per.length ? Math.min(...per.map((p) => p.fps)) : -1;
  o.numbers.scroll_longest_frame_ms = per.length ? Math.max(...per.map((p) => p.longestFrameMs)) : -1;
  if (!per.length) o.errors.push(`no board column was scrolled (${names.length} open: ${skipped.join("; ") || "none found"})`);
  await sleep(500);
  // the drag, the way a mouse does it (dragProbe), without asking the backend anything itself
  const card = document.querySelector<HTMLElement>('[data-col="To do"] .card');
  const target = document.querySelector<HTMLElement>('[data-col="In progress"] .col-body');
  if (!card || !target) throw new Error("no To do card or no In progress column");
  const id = card.dataset.card ?? "";
  const r = card.getBoundingClientRect(), cr = target.getBoundingClientRect();
  const x0 = r.left + r.width / 2, y0 = r.top + r.height / 2, x1 = cr.left + cr.width / 2, y1 = cr.top + 40;
  card.dispatchEvent(pe("pointerdown", x0, y0));
  for (let i = 1; i <= 40; i++) { document.dispatchEvent(pe("pointermove", x0 + ((x1 - x0) * i) / 40, y0 + ((y1 - y0) * i) / 40)); await nextFrame(); }
  for (let i = 0; i < 10; i++) { document.dispatchEvent(pe("pointermove", x1, y1 + i)); await nextFrame(); }
  const drop = performance.now();
  document.dispatchEvent(pe("pointerup", x1, y1 + 10));
  const moved = await shown(() => !!document.querySelector(`[data-col="In progress"] [data-card="${id}"]`) && !document.querySelector(`[data-col="To do"] [data-card="${id}"]`), 5000);
  o.numbers.drag_drawn_ms = moved ? ms(performance.now() - drop) : -1;
  if (!moved) o.errors.push(`the dragged card ${id} was not drawn in In progress`);
  await sleep(Math.max(0, drop + 2000 - performance.now()));
  counted(o, "drag", drop);
}

/** `chat` (the 1,000-message chat): its first screen (ms from opening it); scrolling to its top (fps, longest frame, ms);
 *  50 characters typed in the text box, one a frame (longest frame). */
async function perfChat(o: PerfResult, ids: PerfIds) {
  if (!ids.chat) throw new Error("no chat id (prep_perf's chat=)");
  await perfSettle();
  const t0 = performance.now();
  location.hash = `#/chat/${encodeURIComponent(ids.chat)}`;
  if (!(await shown(() => !!document.querySelector(".chat-scroll .chat-row"), 20000))) throw new Error("the chat drew no messages");
  o.numbers.first_screen_ms = ms(performance.now() - t0);
  o.numbers.rows_in_page = document.querySelectorAll(".chat-scroll .chat-row").length;
  await sleep(500);
  const box = q(".chat-scroll")!;
  const t1 = performance.now();
  const top = () => box.scrollTop <= 0 && !!box.querySelector('.chat-row[data-index="0"]');
  const f = await perfFrames(30000, () => { box.scrollTop -= 400; }, top);
  o.numbers.top_ms = top() ? ms(performance.now() - t1) : -1;
  o.numbers.scroll_fps = f.fps;
  o.numbers.scroll_longest_frame_ms = f.longestFrameMs;
  if (!top()) o.errors.push("scrolling did not reach the chat's first message within 30 s");
  const c = composer();
  if (!c) throw new Error("no text box");
  c.focus();
  const text = "Typed in the chat's text box, one character a frame".slice(0, 50).padEnd(50, ".");
  let typed = 0;
  const t = await perfFrames(10000, () => { if (typed < 50) document.execCommand("insertText", false, text[typed++]!); }, () => typed >= 50);
  await nextFrame();
  o.numbers.typing_fps = t.fps;
  o.numbers.typing_longest_frame_ms = t.longestFrameMs;
}

/** `memory` (#/memory, 300 notes): the tree drawn (ms); a search typed one character a frame (longest frame, and ms from
 *  the last key to the hits); #/memory/graph: the graph probe's load, frames a second while it lays out, settle and a
 *  frame's work. */
async function perfMemory(o: PerfResult) {
  await perfSettle();
  const t0 = performance.now();
  location.hash = "#/memory";
  if (!(await shown(() => !!document.querySelector(".mem-tree [role=treeitem]"), 20000))) throw new Error("the Memory tree was not drawn");
  o.numbers.tree_ms = ms(performance.now() - t0);
  await sleep(500);
  const input = q<HTMLInputElement>('input[aria-label="Search notes"]');
  if (!input) throw new Error("no Memory search");
  input.focus();
  const word = "Note 12";
  let typed = 0;
  const f = await perfFrames(10000, () => { if (typed < word.length) typeInto(input, word.slice(0, ++typed)); }, () => typed >= word.length);
  const last = performance.now();
  // "Searching…" until the search, 150 ms after the last key, has answered: then the hits, or no match
  const hits = await shown(() => { const box = q(".mem-results"); return !!box && !(box.textContent ?? "").includes("Searching…"); }, 5000);
  o.numbers.search_results_ms = hits ? ms(performance.now() - last) : -1;
  o.numbers.search_hits = document.querySelectorAll(".mem-results .mem-hit").length;
  o.numbers.search_fps = f.fps;
  o.numbers.search_longest_frame_ms = f.longestFrameMs;
  typeInto(input, "");
  await sleep(300);
  const t1 = performance.now();
  location.hash = "#/memory/graph";
  const notes = () => gdots(globalCanvas()).filter((d) => d.kind === "note").length;
  if (!(await waitFor(() => (notes() >= 250 ? true : null), 20000))) throw new Error(`the graph showed ${notes()} notes, not 300`);
  o.numbers.graph_load_ms = ms(performance.now() - t1);
  o.numbers.graph_notes = notes();
  const g = await perfFrames(1000);
  o.numbers.graph_fps = g.fps;
  o.numbers.graph_longest_frame_ms = g.longestFrameMs;
  o.numbers.graph_settle_ms = await settledIn(globalCanvas, 15000);
  o.numbers.graph_frame_ms = Math.round((graphProbe(globalCanvas())?.frameMs ?? -1) * 10) / 10;
}

/** `runlog` (KADE-1 and its run of 5,000 events): the run's events loaded and its whole log drawn (ms); 3 s of scrolling
 *  it; then Run with the fake streaming 50 events a second for 20 s: frames a second, the longest frame, and the calls and
 *  events while it is live. */
async function perfRunlog(o: PerfResult, ids: PerfIds) {
  if (!ids.card || !ids.run) throw new Error("no card or run id (prep_perf's card= and run=)");
  await perfSettle();
  location.hash = `#/task/${encodeURIComponent(ids.card)}`;
  const tab = await waitFor(() => [...document.querySelectorAll<HTMLButtonElement>(".tabs .tab")].find((b) => b.textContent?.startsWith("Runs")), 20000);
  if (!tab) throw new Error("no Runs tab on the card");
  tab.click();
  const row = await waitFor(() => document.getElementById(`run-${ids.run}`), 10000);
  const open = row?.querySelector<HTMLButtonElement>(".run-open");
  if (!row || !open) throw new Error("the 5,000-event run is not in the card's runs");
  const t0 = performance.now();
  open.click();
  const all = await waitFor(() => [...row.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.startsWith("Show the whole output")), 20000);
  if (!all) throw new Error("the run's events did not load");
  o.numbers.events_loaded_ms = ms(performance.now() - t0);
  o.detail.steps = all.textContent;
  const t1 = performance.now();
  all.click();
  if (!(await shown(() => !!row.querySelector(".run-stream [data-index]"), 20000))) throw new Error("the run's whole log was not drawn");
  o.numbers.log_drawn_ms = ms(performance.now() - t1);
  const stream = row.querySelector<HTMLElement>(".run-stream")!;
  o.numbers.log_rows_in_page = stream.querySelectorAll("[data-index]").length;
  const f = await scrolling(() => stream, 3000, 200);
  o.numbers.scroll_fps = f.fps;
  o.numbers.scroll_longest_frame_ms = f.longestFrameMs;
  all.click(); // Hide output: the live run's log is what is measured next
  await sleep(500);
  const run = await waitFor(() => [...document.querySelectorAll<HTMLButtonElement>(".run-card button")].find((b) => b.textContent?.trim() === "Run"), 10000);
  if (!run) throw new Error("no Run button");
  const clicked = performance.now();
  run.click();
  if (!(await waitFor(() => document.querySelector(".run-card.live"), 30000))) throw new Error("the run did not start");
  const from = performance.now();
  o.numbers.live_start_ms = ms(from - clicked);
  const l = await perfFrames(60000, undefined, () => !document.querySelector(".run-card.live"));
  const to = performance.now();
  o.numbers.live_s = Math.round((to - from) / 100) / 10;
  o.numbers.live_fps = l.fps;
  o.numbers.live_longest_frame_ms = l.longestFrameMs;
  const c = counted(o, "live", from, to);
  const r = streamed(from, to, "run-events", "run-event");
  o.numbers.live_run_events = r.messages;
  o.numbers.live_run_stream_events = r.events;
  o.numbers.live_rows_changed = c.events["rows-changed"]?.heard ?? 0;
  if (document.querySelector(".run-card.live")) o.errors.push("the run was still live after 60 s");
}

/** The cage's window never has the focus (it has no input devices), so Gizai takes it as not in use (lib/windowFocus.ts,
 *  `away`) and its git checks rest. `idle` and `editor` measure the window in use: from here on it says it has the
 *  focus, and it gets a focus event as when you come back to it. `had_focus` says whether it had it. */
function perfInUse(o: PerfResult) {
  o.numbers.had_focus = document.hasFocus() ? 1 : 0;
  document.hasFocus = () => true;
  window.dispatchEvent(new FocusEvent("focus"));
}

/** `idle` (#/board, nothing happening, the window in use): the calls, bytes and events of 60 s, from 2 s after the board
 *  was drawn. */
async function perfIdle(o: PerfResult) {
  if (!location.hash.startsWith("#/board")) location.hash = "#/board";
  if (!(await shown(() => perfFirst.board !== undefined, 20000))) o.errors.push("the board's columns were not all drawn");
  perfInUse(o);
  await sleep(2000);
  const from = performance.now();
  await sleep(60000);
  counted(o, "idle_60s", from);
}

/** `editor` (a git repository of 20,000 files, the window in use): its tree drawn (ms from opening the folder); the 5,000-line file opened
 *  (ms); the calls in a minute while it sits open. */
async function perfEditor(o: PerfResult, ids: PerfIds) {
  if (!ids.folder || ids.folder === "-") throw new Error("no Editor folder (prep_perf's folder=, made with --editor)");
  await perfSettle();
  perfInUse(o);
  // every run opens the file anew: the Editor reopens the tabs the run before left (WebKit's storage stays between runs)
  localStorage.removeItem(TABS_KEY);
  const t0 = performance.now();
  location.hash = `#/editor/${encodeURIComponent(ids.folder)}`;
  if (!(await shown(() => !!document.querySelector(".ed-tree [role=treeitem]"), 30000))) throw new Error("the Editor's tree was not drawn");
  o.numbers.tree_ms = ms(performance.now() - t0);
  o.numbers.tree_rows = document.querySelectorAll(".ed-tree [role=treeitem]").length;
  const file = ids.file ?? "big.ts";
  const row = await waitFor(() => document.querySelector<HTMLElement>(`.ed-tree [data-path="${CSS.escape(file)}"]`), 10000);
  if (!row) throw new Error(`${file} is not in the Editor's tree`);
  await sleep(500);
  const t1 = performance.now();
  row.click();
  const lines = () => { const c = document.querySelector<HTMLElement>(".cm-content"); return (c && EditorView.findFromDOM(c)?.state.doc.lines) || 0; };
  if (!(await shown(() => lines() >= 5000, 20000))) throw new Error(`${file} did not open with 5,000 lines (${lines()})`);
  o.numbers.file_ms = ms(performance.now() - t1);
  const from = performance.now();
  await sleep(60000);
  counted(o, "open_60s", from);
}

/** `lead` (the 1,000-message chat): a message the fake Team Lead answers with about 20 KB of Markdown in small pieces
 *  (FAKE_CHAT_STREAM): frames a second and the longest frame while it streams, and the calls and events meanwhile. */
async function perfLead(o: PerfResult, ids: PerfIds) {
  if (!ids.chat) throw new Error("no chat id (prep_perf's chat=)");
  await perfSettle();
  location.hash = `#/chat/${encodeURIComponent(ids.chat)}`;
  const c = await waitFor(() => { const box = composer(); return box && !document.querySelector(".composer-box .stop-btn") ? box : null; }, 20000);
  if (!c) throw new Error("no text box that sends");
  await sleep(1000);
  typeIn(c, "FAKE_CHAT_STREAM Please write out the whole plan.");
  await nextFrame();
  const sent = performance.now();
  enter(c);
  if (!(await waitFor(() => document.querySelector(".chat-working"), 20000))) throw new Error("the Chief did not start answering");
  const from = performance.now();
  o.numbers.answer_start_ms = ms(from - sent);
  const f = await perfFrames(120000, undefined, () => !document.querySelector(".chat-working"));
  const to = performance.now();
  o.numbers.stream_s = Math.round((to - from) / 100) / 10;
  o.numbers.stream_fps = f.fps;
  o.numbers.stream_longest_frame_ms = f.longestFrameMs;
  const n = counted(o, "stream", from, to);
  const t = streamed(from, to, "chat-events", "chat-event");
  o.numbers.stream_chat_events = t.messages;
  o.numbers.stream_chat_stream_events = t.events;
  o.numbers.stream_rows_changed = n.events["rows-changed"]?.heard ?? 0;
  if (document.querySelector(".chat-working")) o.errors.push("the answer was still streaming after 120 s");
}

const PERF_SCENARIOS: Record<string, (o: PerfResult, ids: PerfIds) => Promise<void>> = {
  start: perfStart, board: perfBoard, chat: perfChat, memory: perfMemory, runlog: perfRunlog, idle: perfIdle, editor: perfEditor, lead: perfLead,
};
export const PERF_SCENARIO_NAMES = Object.keys(PERF_SCENARIOS);

/** GIZAI_SELFTEST_MODE=perf:<scenario> [key=value …] (scripts/perf.sh, with prep_perf's ids): one scenario of the
 *  benchmark harness, measured with the counter (lib/perf.ts), which has seen every call since the page began. Also the
 *  calls, bytes and events of the whole run. */
export async function perfProbe(spec: string): Promise<PerfResult> {
  const [scenario = "", ...rest] = spec.trim().split(/\s+/);
  const ids: PerfIds = Object.fromEntries(rest.map((p) => [p.slice(0, p.indexOf("=")), p.slice(p.indexOf("=") + 1)]));
  const o: PerfResult = { scenario, ok: false, errors: [], timeOrigin: performance.timeOrigin, numbers: {}, windows: {}, detail: {} };
  if (!perfOn) o.errors.push("the counter is off: the backend's perf flag (window.__GIZAI_PERF__) was not set");
  const run = PERF_SCENARIOS[scenario];
  if (!run) o.errors.push(`no scenario "${scenario}" (${PERF_SCENARIO_NAMES.join(", ")})`);
  else {
    try { await run(o, ids); } catch (e) { o.errors.push(String(e)); }
  }
  counted(o, "run", 0);
  o.numbers.run_s = Math.round(performance.now() / 100) / 10;
  o.ok = o.errors.length === 0;
  return o;
}

/** GA-222 (Linux): the paste guard's step (scripts/ui-test.sh, in a cage of its own, whose clipboard and primary selection
 *  start empty), in the agent form's Name field (its folder field, where Jefsev's paste crashed Gizai, went with HT-49). WebKit pastes through the backend
 *  (selftest_paste) the way Ctrl+V does ("Paste") and middle-click does ("PasteGlobalSelection"); after each paste Gizai
 *  still answers (appInfo) and the field holds what it should. With nothing copied the guard's count rises and the
 *  field is unchanged; text selected in it is replaced by nothing, WebKit's own paste of an empty clipboard, as before
 *  2.54.1 (the guard only turns GTK's count of -1 into 0). With a text on the clipboard the paste puts exactly that text
 *  in. The middle-click paste goes before anything is selected: a selection fills the primary selection. */
export async function pasteProbe() {
  // GA-304 QA: the same mode on route chat, in a cage of its own, is the Chief Chat's text box (chatPasteProbe)
  if (location.hash.startsWith("#/chat")) return chatPasteProbe();
  const steps: Record<string, unknown>[] = [];
  await goTo("#/team", ".topbar .actions");
  buttonByText(document, "Add agent")?.click();
  // HT-49: the agent form has no folders any more; its Name is a plain text field as well
  const field = await waitFor(() => q<HTMLInputElement>(".drawer input#a-name"), 6000);
  if (!field) return { ok: false, error: "no Name field in the agent form", steps };
  const answers = async () => { try { return !!(await appInfo()).version; } catch { return false; } };
  const paste = async (name: string, command: "Paste" | "PasteGlobalSelection", o: { value: string; select?: boolean; clipboard?: string; want: string; guarded: boolean }) => {
    typeInto(field, o.value);
    await sleep(150);
    field.focus();
    if (o.select) field.setSelectionRange(0, field.value.length); else field.setSelectionRange(field.value.length, field.value.length);
    const step: Record<string, unknown> = { name, command, focused: document.activeElement === field, selected: field.value.slice(field.selectionStart ?? 0, field.selectionEnd ?? 0) };
    try {
      const before = await selftestPaste(command, o.clipboard);
      let count = before;
      // the paste happens a moment after the command returns: the count rises, or the text lands
      const landed = await until(async () => {
        count = await selftestPaste(null);
        return o.guarded ? count > before : field.value === o.want;
      }, 50);
      await sleep(300); // anything the paste does after that, it does by now
      count = await selftestPaste(null);
      Object.assign(step, { before, after: count, landed, rose: count > before });
    } catch (e) {
      step.error = String(e);
    }
    Object.assign(step, { value: field.value, answers: await answers() });
    step.ok = !step.error && step.focused === true && step.answers === true && step.value === o.want && step.rose === o.guarded
      && (!o.select || step.selected === o.value);
    steps.push(step);
  };
  await paste("empty clipboard", "Paste", { value: "", want: "", guarded: true });
  await paste("empty primary selection", "PasteGlobalSelection", { value: "", want: "", guarded: true });
  await paste("empty clipboard, text in the field", "Paste", { value: "keep me", want: "keep me", guarded: true });
  // control: text selected and no paste, so what the next step finds is the paste's doing (GA-222's criterion 4, as
  // changed: the selected text goes, as WebKit did before 2.54.1; keeping it would change how pasting works)
  typeInto(field, "keep me");
  await sleep(150);
  field.focus();
  field.setSelectionRange(0, field.value.length);
  await sleep(800);
  steps.push({ name: "text selected, no paste", value: field.value, ok: field.value === "keep me" });
  await paste("empty clipboard, text selected", "Paste", { value: "keep me", select: true, want: "", guarded: true });
  await paste("a text on the clipboard", "Paste", { value: "", clipboard: "GA-222 text", want: "GA-222 text", guarded: false });
  return { ok: steps.length === 6 && steps.every((s) => s.ok), steps };
}

/** GA-304 QA (Linux): GIZAI_SELFTEST_MODE=paste on route chat (scripts/ui-test.sh, on prep_chats' data, in a cage of its own
 *  whose clipboard starts empty): pasting in the Chief Chat's text box through WebKit's own paste (selftest_paste "Paste",
 *  the way Ctrl+V, Shift+Insert and the right-click menu's Paste do), so the paste event, its clipboard data and
 *  paste_clipboard_image (the clipboard plugin's Rust API) are the real ones. The calls to paste_clipboard_image and what
 *  they returned are read from Tauri's IPC (it goes through fetch here). The Chief of prep_chats is paused: Resume first.
 *  (a) Nothing copied, text selected: the composer takes the paste (CodeMirror's own paste of no text would delete the
 *  selection), asks paste_clipboard_image once and it says null: no chip, no banner, the text and its selection unchanged,
 *  the paste guard's count rises (GA-222) and Hersir still answers. (b) The same in an empty box. (c) "GA-304 text" on the
 *  clipboard: the paste puts it in place of the selection, no chip, paste_clipboard_image isn't asked. (d) An image the page
 *  puts on the clipboard (navigator.clipboard.write): the window has no right to, so this only says whether it could; when
 *  it can, the paste adds one chip pasted-image-<date>_<time>.png, Pasted from the clipboard. (e) The Chief paused: the box
 *  is off and a paste adds nothing. A cage has no data-control protocol, so nothing outside Hersir can put an image there. */
async function chatPasteProbe() {
  const steps: Record<string, unknown>[] = [];
  const calls: { status: number; body: string }[] = [];
  const realFetch = window.fetch;
  window.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = decodeURIComponent(typeof input === "string" ? input : input instanceof URL ? input.href : input.url);
    const res = await realFetch(input, init);
    if (/\/paste_clipboard_image$/.test(url)) calls.push({ status: res.status, body: await res.clone().text() });
    return res;
  }) as typeof window.fetch;
  try {
    await waitFor(() => q(".chat-composer"), 8000);
    (await waitFor(() => q<HTMLButtonElement>(".chat-composer .chat-banner .btn"), 6000))?.click();
    const content = await waitFor(() => (q(".composer-box:not(.disabled)") ? composer() : null), 8000);
    const view = content ? EditorView.findFromDOM(content) : null;
    if (!content || !view) return { ok: false, error: "no composer to type in (the Chief not resumed?)", steps, calls };
    const answers = async () => { try { return !!(await appInfo()).version; } catch { return false; } };
    const chips = () => [...document.querySelectorAll(".composer-box .files li .fname")].map((f) => [f.querySelector("b")?.textContent ?? "", f.querySelector(":scope > span")?.textContent ?? ""]);
    const banner = () => q(".chat-composer .chat-banner.warn")?.textContent ?? null;
    const TEXT = "Look at this screenshot please";
    const paste = async (name: string, o: { text: string; from: number; to: number; clipboard?: string; want: string; wantSel: [number, number];
      guarded: boolean; asks: number; chips?: number }) => {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: o.text }, selection: { anchor: o.from, head: o.to } });
      view.focus();
      await sleep(200);
      const asked = calls.length;
      // the text's own element has the focus (CodeMirror's hasFocus also asks for the window's, which a cage may not give)
      const step: Record<string, unknown> = { name, focused: content.contains(document.activeElement), selected: view.state.sliceDoc(o.from, o.to) };
      try {
        const before = await selftestPaste("Paste", o.clipboard);
        let count = before;
        const landed = await until(async () => {
          count = await selftestPaste(null);
          return o.guarded ? count > before : view.state.doc.toString() === o.want;
        }, 50);
        // paste_clipboard_image reads the clipboard off the main thread: its answer, and anything after it, are in by now
        await until(() => calls.length >= asked + o.asks, 30);
        await sleep(1000);
        count = await selftestPaste(null);
        Object.assign(step, { before, after: count, landed, rose: count > before });
      } catch (e) {
        step.error = String(e);
      }
      const sel = view.state.selection.main;
      Object.assign(step, { value: view.state.doc.toString(), selection: [sel.from, sel.to], chips: chips(), banner: banner(),
        asked: calls.slice(asked), answers: await answers() });
      const got = calls.slice(asked);
      step.ok = !step.error && step.focused === true && step.answers === true && step.value === o.want && step.rose === o.guarded
        && step.selected === o.text.slice(o.from, o.to) && sel.from === o.wantSel[0] && sel.to === o.wantSel[1]
        && got.length === o.asks && (o.chips ?? 0) === chips().length && step.banner === null
        && (o.asks === 0 || o.chips || (got[0].status === 200 && got[0].body === "null"));
      steps.push(step);
    };
    // (a), (b): nothing copied
    await paste("empty clipboard, text selected", { text: TEXT, from: 8, to: 23, want: TEXT, wantSel: [8, 23], guarded: true, asks: 1 });
    await paste("empty clipboard, empty box", { text: "", from: 0, to: 0, want: "", wantSel: [0, 0], guarded: true, asks: 1 });
    // (c): a text on the clipboard
    await paste("a text on the clipboard, text selected", { text: TEXT, from: 8, to: 23, clipboard: "GA-304 text", want: "Look at GA-304 text please",
      wantSel: [19, 19], guarded: false, asks: 0 });
    // (d): an image the page puts on the clipboard, when WebKit lets it
    const png = await new Promise<Blob | null>((r) => {
      const c = document.createElement("canvas");
      c.width = 3; c.height = 2;
      const g = c.getContext("2d");
      if (g) { g.fillStyle = "#3366ff"; g.fillRect(0, 0, 3, 2); }
      c.toBlob(r, "image/png");
    });
    let wrote = "no PNG made";
    if (png) {
      try {
        await Promise.race([navigator.clipboard.write([new ClipboardItem({ "image/png": png })]), sleep(3000).then(() => { throw new Error("no answer in 3 s"); })]);
        wrote = "yes";
      } catch (e) {
        wrote = String(e);
      }
    }
    const image: Record<string, unknown> = { name: "an image the page put on the clipboard", wrote };
    if (wrote === "yes") {
      const asked = calls.length;
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: TEXT }, selection: { anchor: 8, head: 23 } });
      view.focus();
      await sleep(200);
      await selftestPaste("Paste");
      await until(() => calls.length > asked && chips().length > 0, 50);
      await sleep(500);
      const sel = view.state.selection.main;
      Object.assign(image, { value: view.state.doc.toString(), selection: [sel.from, sel.to], chips: chips(), banner: banner(), asked: calls.slice(asked) });
      const c = chips();
      image.ok = c.length === 1 && /^pasted-image-\d{4}-\d\d-\d\d_\d\d-\d\d-\d\d\.png$/.test(c[0][0]) && c[0][1] === "Pasted from the clipboard"
        && image.value === TEXT && sel.from === 8 && sel.to === 23 && banner() === null;
      // the chip's X takes it off again
      (q<HTMLButtonElement>(`.composer-box .files li button[aria-label="Remove ${c[0]?.[0]}"]`))?.click();
      await sleep(300);
      image.removed = chips().length === 0;
    }
    steps.push(image);
    // (e): the Chief paused
    let lead: string | null = null;
    for (const t of await listTeams()) lead ??= (await teamById(t.id)).members.find((m) => m.roleKey === "lead")?.actorId ?? null;
    if (lead) await setAgentStatus(lead, "paused");
    const off = await waitFor(() => q(".composer-box.disabled"), 6000);
    const asked = calls.length;
    const was = view.state.doc.toString();
    await selftestPaste("Paste", "GA-304 paused");
    await sleep(1500);
    steps.push({ name: "the Chief paused", lead, off: !!off, value: view.state.doc.toString(), was, chips: chips(), asked: calls.slice(asked), answers: await answers(),
      ok: !!lead && !!off && view.state.doc.toString() === was && chips().length === 0 && calls.length === asked && await answers() });
    // (d) counts only when the page could put an image on the clipboard
    const ok = steps.every((s) => s.ok !== false) && steps.filter((s) => s.ok === true).length === (wrote === "yes" ? 5 : 4);
    return { ok, imageOnClipboard: wrote, steps, calls };
  } finally {
    window.fetch = realFetch;
  }
}

/** GIZAI_SELFTEST_MODE=templates:<folder> on route team (GA-227 QA; scripts/ui-test.sh, on the demo data). <folder> holds
 *  "Mobile team.gizai-team.json" (extra commands, an MCP server that isn't set up, a Codex agent, an agent name the Software
 *  team takes, new labels, settings out of range and text that looks private) and bad.json (format 2, refused); Export
 *  writes its files there too. The file dialogs are answered here: Tauri's IPC goes through fetch, so plugin:dialog|open and
 *  plugin:dialog|save get the path the step sets (null: Cancel) and no window opens; every other call goes through. Steps:
 *  the top bar; New team with Empty; Export without warnings; Software team, renamed; a template file and its check; Export
 *  with warnings (Cancel, Escape, Export anyway); a bad file; then the Software team exported and made again from its file. */
async function templatesProbe(dir: string) {
  const asked: { cmd: string; options: Record<string, unknown> }[] = [];
  let answer: string | null = null;
  const realFetch = window.fetch;
  window.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = decodeURIComponent(typeof input === "string" ? input : input instanceof URL ? input.href : input.url);
    const cmd = /plugin:dialog\|(open|save)$/.exec(url)?.[1];
    if (!cmd) return realFetch(input, init);
    let options: Record<string, unknown> = {};
    try { options = (JSON.parse(String(init?.body ?? "{}")) as { options?: Record<string, unknown> }).options ?? {}; } catch { /* not JSON */ }
    asked.push({ cmd, options });
    return new Response(JSON.stringify(answer), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } });
  }) as typeof window.fetch;
  try {
    return await templatesSteps(dir, { asked, answer: (path) => { answer = path; } });
  } finally {
    window.fetch = realFetch;
  }
}

/** HT-21: the note a template file with permission modes or allowed commands gets, once (`TOOL_RULES_LEFT_OUT` in
 *  crates/gizai-core/src/templates.rs, word for word). */
const TOOL_RULES_LEFT_OUT = "Hersir has no tool rules of its own: the template's permission modes and allowed commands are left out. Set them in your CLI.";

async function templatesSteps(dir: string, dialog: { asked: { cmd: string; options: Record<string, unknown> }[]; answer: (path: string | null) => void }) {
  const out: Record<string, unknown> = {};
  const fail = (step: string) => ({ ok: false, failed_at: step, ...out });
  const drawer = () => q('[role=dialog][aria-label="New team"]');
  const nameField = () => q<HTMLInputElement>("#tm-name");
  const createBtn = () => [...(drawer()?.querySelectorAll<HTMLButtonElement>(".drawer-foot button.primary") ?? [])][0];
  const radio = (label: string) => [...document.querySelectorAll(".tt-start")].find((l) => textOf(l.querySelector(".tt-name")) === label)
    ?.querySelector<HTMLInputElement>("input");
  const shownName = () => q<HTMLSelectElement>('.topbar select[aria-label="Team"]')?.selectedOptions[0]?.textContent ?? "";
  const exportBtn = () => buttonByText(q(".topbar .actions") ?? document, "Export template");
  const rowsShown = () => [...document.querySelectorAll(".tt-table tbody tr")].map((tr) => cellsOf(tr));
  const planRows = (p: TemplatePlan) => p.columns.map((c) => [c.name, kindWord(c.kind), c.auto ? "Auto" : "Manual", c.next ?? "None", c.agents.length ? c.agents.join(", ") : "None"]);
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const toast = (text: string) => waitFor(() => (textOf(q(".toast[role=status]")) === text ? true : null), 6000).then((v) => !!v);
  const lastAsk = (after: number) => waitFor(() => (dialog.asked.length > after ? dialog.asked[dialog.asked.length - 1] : null), 4000);
  const openDrawer = async () => {
    buttonByText(q(".topbar .actions") ?? document, "New team")?.click();
    return !!(await waitFor(() => (drawer() && nameField() ? true : null), 4000));
  };
  const checkShown = () => waitFor(() => (rowsShown().length ? true : null), 8000).then((v) => !!v);
  /** Create team, then the new team: made, the drawer closed, and the Team page showing it. */
  const create = async () => {
    const before = (await listTeams()).map((t) => t.id);
    const btn = createBtn();
    const on = !!btn && !btn.disabled;
    btn?.click();
    let made: { id: string; name: string } | undefined;
    await until(async () => !!(made = (await listTeams()).find((t) => !before.includes(t.id))), 80);
    const closed = !!(await waitFor(() => (!drawer() ? true : null), 5000));
    const shown = !!made && !!(await waitFor(() => (shownName() === made!.name ? true : null), 5000));
    return { on, closed, id: made?.id ?? "", name: made?.name ?? "", shown, picked: !!made && localStorage.getItem("gizai-team") === made.id };
  };
  const agentsOf = (t: Team) => t.members.filter((m) => m.kind === "agent");
  /** A team's columns and agents, names aside: each column's name, kind, Auto, next column and its agents' roles; each agent's
   *  role, model, effort and cards at once (HT-21: no permission mode and no allowed commands). */
  const shape = (t: Team) => {
    const role = new Map(t.members.map((m) => [m.actorId, m.roleKey]));
    const name = new Map(t.states.map((s) => [s.id, s.name]));
    return {
      columns: boardOrder(t.states).map((s) => [s.name, s.category, !!s.auto, s.nextStateId ? name.get(s.nextStateId) ?? "?" : null, (s.agentIds ?? []).map((a) => role.get(a))]),
      agents: agentsOf(t).map((m) => [m.roleKey, m.model ?? null, m.effort ?? null, m.maxRuns ?? 1])
        .sort((a, b) => (String(a[0]) < String(b[0]) ? -1 : 1)),
    };
  };

  // 1. The top bar: Export template right before New team.
  if (!(await waitFor(() => q(".topbar .actions"), 6000))) return fail("no top bar");
  const actions = textsOf(".topbar .actions button");
  out.top_bar = actions;

  // 2. New team with Empty: the name has focus, Empty is picked, the subtitle is the old one; it makes the seven usual
  //    columns and no agents, and opens the team.
  if (!(await openDrawer())) return fail("New team opened no drawer");
  const d = drawer()!;
  const empty: Record<string, unknown> = {
    focus: document.activeElement === nameField(), subtitle: textOf(q(".drawer-head p", d)),
    group: !!q('[role=radiogroup][aria-label="Start from"]', d), starts: textsOf(".tt-start .tt-name", d), notes: textsOf(".tt-start .tt-note", d),
    empty_on: radio("Empty")?.checked === true, off_without_name: createBtn()?.disabled === true, no_check: !q(".tt-table"),
  };
  typeInto(nameField()!, "Empty probe team");
  await sleep(150);
  const madeEmpty = await create();
  const emptyTeam = madeEmpty.id ? await teamById(madeEmpty.id) : null;
  empty.made = { ...madeEmpty, columns: emptyTeam ? boardOrder(emptyTeam.states).map((s) => [s.name, s.category, !!s.auto]) : null,
    agents: emptyTeam ? agentsOf(emptyTeam).length : null };
  out.empty = empty;
  if (!madeEmpty.id) return fail("Empty made no team");

  // 3. Export without warnings, on the empty team: straight to the save dialog with <team name>.hersir-team.json (GA-249), the file
  //    is written and the toast says so.
  const noWarnings = await checkTeamExport(madeEmpty.id);
  const emptyPath = `${dir}/Empty probe team.hersir-team.json`;
  dialog.answer(emptyPath);
  let n = dialog.asked.length;
  exportBtn()?.click();
  const plainAsk = await lastAsk(n);
  const plainQuestion = !!q("[role=alertdialog]");
  const plainToast = await toast("Saved Empty probe team.hersir-team.json");
  let plainFile: unknown;
  try { const p = await previewTeamTemplate({ path: emptyPath }); plainFile = { columns: p.columns.map((c) => c.name), agents: p.agents.length }; } catch (e) { plainFile = String(e); }
  out.export_plain = { warnings: noWarnings.length, asked: plainAsk?.cmd, default_path: plainAsk?.options.defaultPath, filters: plainAsk?.options.filters,
    question: plainQuestion, toast: plainToast, file: plainFile };

  // 4. Software team: the check shows its seven columns and five agents (no paused line, no extra commands); the name is
  //    filled in and can be changed; Create team makes it under the new name and opens it.
  const swPlan = await previewTeamTemplate({ builtin: "software" });
  if (!(await openDrawer())) return fail("New team opened no drawer (Software team)");
  const swDescription = textOf([...document.querySelectorAll(".tt-start")].find((l) => textOf(l.querySelector(".tt-name")) === "Software team")?.querySelector(".tt-note"));
  radio("Software team")?.click();
  const swShown = await checkShown();
  const software: Record<string, unknown> = {
    shown: swShown, description: swDescription, name: nameField()?.value, plan_name: swPlan.teamName, plan_columns: swPlan.columns.length,
    plan_agents: swPlan.agents.length, first_role: swPlan.agents[0]?.role, rows_match: same(rowsShown(), planRows(swPlan)), rows: rowsShown().length,
    cards: textsOf(".tt-agent .h b"), heading: (drawer()?.textContent ?? "").includes("Commands beyond"), paused_line: !!q(".tt-paused"),
    props: textsOf(".tt-agent:first-child .tt-props dd"), subtitle: textOf(q(".drawer-head p", drawer()!)), on: createBtn()?.disabled === false,
  };
  typeInto(nameField()!, "Probe software team");
  await sleep(150);
  const madeSw = await create();
  const swTeam = madeSw.id ? await teamById(madeSw.id) : null;
  software.made = { ...madeSw, agents: swTeam ? agentsOf(swTeam).map((m) => [m.name, m.roleKey, m.status]) : null,
    columns: swTeam ? boardOrder(swTeam.states).map((s) => s.name) : null };
  out.software = software;
  if (!madeSw.id || !swTeam) return fail("Software team made no team");

  // 5. A template file: the open dialog asks for .json; the check shows its columns, agents, CLIs, missing servers, added
  //    labels and every note (HT-21: no permission modes and no extra commands: a template's are left out, with a note), with
  //    the paused line above the agents. Create team makes it with its agents paused.
  const good = `${dir}/Mobile team.gizai-team.json`;
  const filePlan = await previewTeamTemplate({ path: good });
  if (!(await openDrawer())) return fail("New team opened no drawer (file)");
  dialog.answer(good);
  n = dialog.asked.length;
  radio("A template file…")?.click();
  const openAsk = await lastAsk(n);
  const fileShown = await checkShown();
  const paused = q(".tt-paused"), list = q(".tt-agents");
  const cards = [...document.querySelectorAll(".tt-agent")];
  const agentsOk = filePlan.agents.map((a, i) => {
    const c = cards[i];
    return {
      name: textOf(c?.querySelector(".h b")) === a.name,
      file_name: a.fileName === a.name || textsOf(".h .faint", c ?? document).includes(`${a.fileName} in the file`),
      props: same(textsOf(".tt-props dd", c ?? document), [roleLabel(a.role), a.cliName, a.model ?? "The CLI's default", a.effort ?? "The CLI's default"]),
      // HT-21: no commands beyond a role's usual ones: a role has none
      extra: !c?.querySelector(".tt-extra"),
      missing: same(textsOf(".tt-missing", c ?? document), a.missingServers.map((s) => `Uses MCP server ${s}: add it to your CLI, for example with claude mcp add.`)),
    };
  });
  const file: Record<string, unknown> = {
    asked: openAsk?.cmd, filters: openAsk?.options.filters, multiple: openAsk?.options.multiple, directory: openAsk?.options.directory,
    shown: fileShown, picked: textOf(q(".tt-start.on .tt-note")), name: nameField()?.value, plan_name: filePlan.teamName,
    rows_match: same(rowsShown(), planRows(filePlan)), agents: agentsOk,
    paused_line: textOf(paused) === PAUSED_LINE, paused_above: !!paused && !!list && !!(paused.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING),
    labels: textOf(q(".tt-labels")), plan_labels: filePlan.labelsAdded,
    notes: textsOf(".tt-notes li"), plan_notes: filePlan.notes,
    // what the file brings, so the check above had something to show
    plan_has: { missing: filePlan.agents.some((a) => a.missingServers.length > 0),
      renamed: filePlan.agents.some((a) => a.fileName !== a.name), codex: filePlan.agents.some((a) => a.cliName === "Codex") || filePlan.notes.some((x) => x.includes("Codex")),
      notes: filePlan.notes.length, paused: filePlan.agents.every((a) => !a.active) },
  };
  const madeFile = await create();
  const fileTeam = madeFile.id ? await teamById(madeFile.id) : null;
  file.made = { ...madeFile, agents: fileTeam ? agentsOf(fileTeam).map((m) => [m.name, m.status]) : null,
    columns: fileTeam ? boardOrder(fileTeam.states).map((s) => s.name) : null };
  out.file = file;
  if (!madeFile.id) return fail("the template file made no team");

  // 6. Export with warnings, on the team from the file: the question lists each warning; Cancel and Escape save nothing;
  //    Export anyway goes on to the save dialog, and the file is written.
  const expected = await checkTeamExport(madeFile.id);
  n = dialog.asked.length;
  exportBtn()?.click();
  let dlg = await waitFor(() => q("[role=alertdialog]"), 4000);
  const items = textsOf(".tt-warn-list li", dlg ?? document);
  const warn: Record<string, unknown> = {
    expected: expected.length, shown: !!dlg, title: textOf(q("h2", dlg ?? document)), items,
    each: items.length === expected.length && expected.every((w, i) => items[i]?.includes(w.excerpt) && items[i]?.includes(w.agent ?? "the team")),
    buttons: textsOf("button", dlg ?? document), focus_cancel: textOf(document.activeElement) === "Cancel",
  };
  buttonByText(dlg ?? document, "Cancel")?.click();
  await sleep(600);
  warn.cancel = { closed: !q("[role=alertdialog]"), saved_nothing: dialog.asked.length === n, focus_back: document.activeElement === exportBtn() };
  exportBtn()?.click();
  dlg = await waitFor(() => q("[role=alertdialog]"), 4000);
  keyOn((document.activeElement as HTMLElement | null) ?? (dlg as HTMLElement | null) ?? document.body, "Escape");
  await sleep(600);
  warn.escape = { shown: !!dlg, closed: !q("[role=alertdialog]"), saved_nothing: dialog.asked.length === n };
  const warnPath = `${dir}/Mobile team export.hersir-team.json`;
  dialog.answer(warnPath);
  exportBtn()?.click();
  dlg = await waitFor(() => q("[role=alertdialog]"), 4000);
  buttonByText(dlg ?? document, "Export anyway")?.click();
  const anywayAsk = await lastAsk(n);
  const anywayToast = await toast("Saved Mobile team export.hersir-team.json");
  let anywayFile: unknown;
  try { anywayFile = (await previewTeamTemplate({ path: warnPath })).agents.length; } catch (e) { anywayFile = String(e); }
  warn.anyway = { asked: anywayAsk?.cmd, default_path: anywayAsk?.options.defaultPath, toast: anywayToast, file_agents: anywayFile, closed: !q("[role=alertdialog]") };
  out.export_warnings = warn;

  // 7. A bad file: the drawer shows the refusal and Create team stays off, a name typed or not; Cancel in the file dialog
  //    keeps the file; Escape asks before the drawer closes, and no team is made.
  const bad = `${dir}/bad.json`;
  let refusal = "";
  try { await previewTeamTemplate({ path: bad }); } catch (e) { refusal = String(e); }
  const teamsBefore = (await listTeams()).length;
  if (!(await openDrawer())) return fail("New team opened no drawer (bad file)");
  dialog.answer(bad);
  radio("A template file…")?.click();
  const badBanner = await waitFor(() => textOf(q(".error-banner", drawer() ?? document)) || null, 8000);
  const badOut: Record<string, unknown> = { refusal, banner: badBanner, off: createBtn()?.disabled === true, no_check: !q(".tt-table"), name: nameField()?.value };
  typeInto(nameField()!, "Bad probe team");
  await sleep(150);
  badOut.off_with_name = createBtn()?.disabled === true;
  dialog.answer(null);
  n = dialog.asked.length;
  buttonByText(drawer() ?? document, "Choose another file…")?.click();
  badOut.cancel_asked = !!(await lastAsk(n));
  await sleep(300);
  badOut.cancel_keeps = textOf(q(".tt-start.on .tt-note")) === "bad.json" && radio("A template file…")?.checked === true && createBtn()?.disabled === true;
  keyOn(nameField() ?? document.body, "Escape");
  const discard = await waitFor(() => buttonByText(drawer() ?? document, "Discard"), 3000);
  badOut.escape_asks = !!discard;
  discard?.click();
  badOut.closed = !!(await waitFor(() => (!drawer() ? true : null), 3000));
  badOut.no_team = (await listTeams()).length === teamsBefore;
  out.bad_file = badOut;

  // 8. The Software team exported and made again from its file: the same columns and agents, names aside.
  pickTeam(madeSw.id);
  const swOpen = !!(await waitFor(() => (shownName() === "Probe software team" ? true : null), 5000));
  const swWarnings = await checkTeamExport(madeSw.id);
  const swPath = `${dir}/Probe software team.hersir-team.json`;
  dialog.answer(swPath);
  n = dialog.asked.length;
  exportBtn()?.click();
  if (swWarnings.length) buttonByText((await waitFor(() => q("[role=alertdialog]"), 4000)) ?? document, "Export anyway")?.click();
  const swAsk = await lastAsk(n);
  const swToast = await toast("Saved Probe software team.hersir-team.json");
  const round: Record<string, unknown> = { opened: swOpen, warnings: swWarnings.map((w) => `${w.agent ?? "the team"} ${w.field} ${w.kind}`), default_path: swAsk?.options.defaultPath, toast: swToast };
  if (!(await openDrawer())) return fail("New team opened no drawer (round trip)");
  // each drawer starts at Empty, so a click on A template file… opens the dialog (answered with the exported file)
  round.starts_empty = radio("Empty")?.checked === true;
  radio("A template file…")?.click();
  round.shown = await checkShown();
  typeInto(nameField()!, "Round trip team");
  await sleep(150);
  const madeRound = await create();
  const roundTeam = madeRound.id ? await teamById(madeRound.id) : null;
  const swAfter = await teamById(madeSw.id);
  round.made = madeRound;
  round.original = shape(swAfter);
  round.copy = roundTeam ? shape(roundTeam) : null;
  round.same = !!roundTeam && same(shape(swAfter), shape(roundTeam));
  round.names = roundTeam ? agentsOf(roundTeam).map((m) => m.name) : null;
  out.round_trip = round;

  const e = out.empty as { focus: boolean; subtitle: string; group: boolean; starts: string[]; notes: string[]; empty_on: boolean; off_without_name: boolean; no_check: boolean;
    made: { on: boolean; closed: boolean; shown: boolean; picked: boolean; name: string; columns: unknown; agents: number | null } };
  const ep = out.export_plain as { warnings: number; question: boolean; asked?: string; default_path?: unknown; filters?: unknown; toast: boolean; file: { columns: string[]; agents: number } | string };
  const sw = software as { shown: boolean; description: string; name?: string; plan_name: string; plan_columns: number; plan_agents: number; first_role?: string; rows_match: boolean;
    rows: number; cards: string[]; props: string[]; heading: boolean; paused_line: boolean; on: boolean; made: { on: boolean; closed: boolean; shown: boolean; name: string; agents: unknown[][] | null; columns: string[] | null } };
  const f = file as { asked?: string; filters?: { extensions?: string[] }[]; multiple?: boolean; directory?: boolean; shown: boolean; picked: string; name?: string; plan_name: string;
    rows_match: boolean; agents: Record<string, boolean>[]; paused_line: boolean; paused_above: boolean;
    labels: string; plan_labels: string[]; notes: string[]; plan_notes: string[]; plan_has: Record<string, boolean | number>;
    made: { on: boolean; closed: boolean; shown: boolean; name: string; agents: string[][] | null } };
  const w = warn as { expected: number; shown: boolean; title: string; each: boolean; buttons: string[]; focus_cancel: boolean; cancel: Record<string, boolean>;
    escape: Record<string, boolean>; anyway: { asked?: string; default_path?: unknown; toast: boolean; file_agents: unknown; closed: boolean } };
  const b = badOut as { refusal: string; banner: string | null; off: boolean; no_check: boolean; off_with_name: boolean; cancel_asked: boolean; cancel_keeps: boolean;
    escape_asks: boolean; closed: boolean; no_team: boolean };
  const r = round as { opened: boolean; default_path?: unknown; toast: boolean; starts_empty: boolean; shown: boolean; made: { on: boolean; shown: boolean; name: string }; same: boolean };
  const usual = [["Backlog", "backlog", false], ["To do", "ready", true], ["In progress", "in_progress", true], ["Testing", "testing", true],
    ["Review", "review", false], ["Deploy", "deploy", false], ["Done", "done", false]];
  const checks: Record<string, boolean> = {
    top_bar: actions.indexOf("Export template") >= 0 && actions.indexOf("Export template") === actions.indexOf("New team") - 1,
    empty_drawer: e.focus && e.group && e.empty_on && e.off_without_name && e.no_check && e.starts[0] === "Empty" && e.starts.includes("Software team")
      && e.starts[e.starts.length - 1] === "A template file…" && e.notes[0] === "The seven usual columns, no agents."
      && e.subtitle === "A new team gets the seven usual columns and no agents. Move a project to it in the project's form.",
    empty_made: e.made.on && e.made.closed && e.made.shown && e.made.picked && e.made.name === "Empty probe team" && same(e.made.columns, usual) && e.made.agents === 0,
    export_plain: ep.warnings === 0 && !ep.question && ep.asked === "save" && ep.default_path === "Empty probe team.hersir-team.json" && ep.toast
      && typeof ep.file === "object" && same(ep.file.columns, usual.map((u) => u[0])) && ep.file.agents === 0,
    software_check: sw.shown && sw.description === "The five agents a new install gets, and the seven usual columns." && sw.name === sw.plan_name
      && sw.plan_name.startsWith("Software team") && sw.plan_columns === 7 && sw.plan_agents === 5 && sw.rows === 7 && sw.rows_match && sw.cards.length === 5
      && !sw.heading && !sw.paused_line && sw.on,
    // GA-254: the first agent, the lead, reads Role Chief, not its key lead
    software_chief: sw.first_role === "lead" && sw.props[0] === "Chief",
    software_made: sw.made.on && sw.made.closed && sw.made.shown && sw.made.name === "Probe software team" && sw.made.agents?.length === 5
      && !!sw.made.agents?.every((a) => a[2] === "active") && sw.made.columns?.length === 7,
    file_dialog: f.asked === "open" && same(f.filters?.[0]?.extensions, ["json"]) && f.multiple === false && f.directory === false,
    file_check: f.shown && f.picked === "Mobile team.gizai-team.json" && f.name === f.plan_name && f.rows_match && f.agents.length > 0
      && f.agents.every((a) => Object.values(a).every(Boolean)) && f.paused_line && f.paused_above,
    // HT-21: the file's permission modes and allowed commands are left out, with one note (three of its agents have them)
    file_tool_rules_note: f.plan_notes.filter((n) => n === TOOL_RULES_LEFT_OUT).length === 1 && f.notes.includes(TOOL_RULES_LEFT_OUT),
    file_labels_notes: f.plan_labels.length > 0 && f.labels === `Labels added: ${f.plan_labels.join(", ")}` && f.plan_notes.length > 0 && same(f.notes, f.plan_notes),
    file_brings_all: !!f.plan_has.missing && !!f.plan_has.renamed && !!f.plan_has.codex && Number(f.plan_has.notes) >= 2 && !!f.plan_has.paused,
    file_made: f.made.on && f.made.closed && f.made.shown && f.made.name === f.plan_name && !!f.made.agents?.length && f.made.agents.every((a) => a[1] !== "active"),
    export_question: w.expected > 0 && w.shown && w.title === "This may share private details" && w.each && same(w.buttons, ["Cancel", "Export anyway"]) && w.focus_cancel,
    export_cancel: Object.values(w.cancel).every(Boolean) && Object.values(w.escape).every(Boolean),
    export_anyway: w.anyway.asked === "save" && w.anyway.default_path === `${f.made.name}.hersir-team.json` && w.anyway.toast && typeof w.anyway.file_agents === "number" && w.anyway.closed,
    bad_file: !!b.refusal && b.banner === b.refusal && b.off && b.no_check && b.off_with_name,
    bad_file_keyboard: b.cancel_asked && b.cancel_keeps && b.escape_asks && b.closed && b.no_team,
    round_trip: r.opened && r.default_path === "Probe software team.hersir-team.json" && r.toast && r.starts_empty && r.shown && r.made.on && r.made.shown
      && r.made.name === "Round trip team" && r.same,
  };
  const failed = Object.entries(checks).filter(([, v]) => !v).map(([k]) => k);
  return { ok: failed.length === 0, failed, ...out };
}

/** HT-60: in a conversation (`root`: its scroller `scroll`, its text box and Stop under `composer`), a message the fake
 *  answers after 3 s with about 20 KB in small pieces (FAKE_CHAT_SLOW, FAKE_CHAT_STREAM). Once the answer is well taller than
 *  the view, a scroll up of yours (the wheel, then the scroll bar's place) while it streams: after a wait, what you read is
 *  where you put it, more of the answer has come below it, and Jump to the latest shows; a click on it brings the end, the
 *  button goes, and the chat follows the answer again. */
async function scrollUpWhileStreamingProbe(root: string, scroll: string, composerSel: string) {
  const out: Record<string, unknown> = {};
  const s = q<HTMLElement>(`${root} ${scroll}`);
  const box = q(`${root} ${composerSel} .cm-content`);
  if (!s || !box) return { ok: false, error: `no conversation or text box in ${root}` };
  const stop = () => q(`${root} ${composerSel} .stop-btn`);
  const jump = () => q<HTMLButtonElement>(`${root} .btn.jump-latest`);
  const below = () => s.scrollHeight - s.scrollTop - s.clientHeight;
  typeIn(box, "FAKE_CHAT_SLOW FAKE_CHAT_STREAM Please write out the whole plan.");
  await sleep(50);
  enter(box);
  // it streams, and the answer is well taller than the view; the chat follows it until you scroll
  const tall = !!(await waitFor(() => (stop() && s.scrollHeight - s.clientHeight > s.clientHeight + 1500 ? true : null), 20000));
  const followed = tall && below() < FOLLOW_NEAR;
  out.streaming = { tall, followed, below: Math.round(below()), no_jump_yet: !jump() };
  if (!tall) return { ok: false, failed_at: "the answer did not stream taller than the view", ...out };
  // your scroll up: the wheel's event comes first, then the view moves up by more than a screen
  s.dispatchEvent(new WheelEvent("wheel", { deltaY: -600, bubbles: true, cancelable: true }));
  s.scrollTop = Math.max(0, s.scrollTop - (s.clientHeight + 400));
  const box0 = s.getBoundingClientRect();
  const atTop = () => document.elementFromPoint(box0.left + box0.width / 2, box0.top + 24);
  await nextFrame();
  const read = atTop();
  const readY = read?.getBoundingClientRect().top;
  const heightThen = s.scrollHeight;
  await sleep(1500);
  const holds = !!read && read.isConnected && Math.abs((read.getBoundingClientRect().top ?? 0) - (readY ?? 0)) <= 4 && below() > s.clientHeight;
  const grew = s.scrollHeight > heightThen;
  const shows = !!jump() && jump()!.title === "Jump to the latest" && jump()!.getAttribute("aria-label") === "Jump to the latest";
  out.scrolled_up = { holds, more_came_below: grew, jump_shows: shows, still_streaming: !!stop(), below: Math.round(below()),
    moved: read ? Math.round((read.getBoundingClientRect().top ?? 0) - (readY ?? 0)) : null };
  // Jump to the latest: to the end, the button goes, and it follows the answer again while it streams
  jump()?.click();
  const atEnd = !!(await waitFor(() => (below() < 2 && !jump() ? true : null), 2000));
  const samples: number[] = [];
  for (let i = 0; i < 4 && stop(); i++) { await sleep(200); samples.push(Math.round(below())); }
  const follows = samples.every((b) => b < FOLLOW_NEAR) && !jump();
  out.jumped = { at_end: atEnd, follows, samples };
  const done = !!(await waitFor(() => (!stop() ? true : null), 30000));
  out.done = done;
  const ok = followed && holds && grew && shows && atEnd && follows && done;
  return { ok, ...out };
}

/** HT-48, against prep_coordinators' data (route chat, MODE=coordinators): the Coordinators on screen. (1) In the main chat KADE's
 * Coordinator's answer has a head, KADE's colour dot and "KADE Coordinator", and no tool rows; the Chief's answer before it has
 * no head. (2) The side panel's Projects tab: Kade portal's block has the line "Coordinator idle" with Open. (3) A message to
 * the Chief, who hands a request on to KADE (fake-tool-calls.json): while KADE's Coordinator works on it, the Projects tab's
 * line reads "Coordinator working on: FAKE_CHAT_SLOW Check the KADE board" without a reload, and the main chat shows no
 * "KADE Coordinator is working…" line at any time (HT-55); its answer comes into the main chat by itself, with its head and
 * no tool rows, and the line is idle again. (4) A click on that head opens the tab "KADE Coordinator": its thread's messages
 * (the hand-overs, its answers) and its tool rows. (5) A message written there that hangs (FAKE_CHAT_HANG) shows Stop and,
 * in its own conversation, the line under its answer with what it does and for how long (HT-61: "Writing · 2 s"), and the main
 * chat no working line; Stop ends its turn. (6) A message written there gets its answer in the tab, and nothing new in the
 * main chat. HT-60: (7) in the main chat and (8) in KADE Coordinator's tab, a scroll up while a long answer streams holds, and
 * Jump to the latest brings the end back (scrollUpWhileStreamingProbe). HT-71: (9) the tab has the Chief chat's text box, its
 * pill and one scroll bar (coordinatorBoxProbe), and so has Kade portal's Coordinator tab (projectCoordinatorProbe). */
export async function coordinatorsProbe() {
  const out: Record<string, unknown> = {};
  const heads = () => [...document.querySelectorAll<HTMLElement>(".chat-main .coord-head")];
  const coordGroups = () => [...document.querySelectorAll<HTMLElement>(".chat-main .chat-group.coordinator")];
  const toolRowsInCoordGroups = () => coordGroups().reduce((n, g) => n + g.querySelectorAll(".tool-card").length, 0);
  // a working line's own words, without Hersir's mark (an svg whose title is "Hersir", hidden from screen readers); since HT-61
  // in a span of their own (StepWords: "Thinking · 12 s")
  const ownWords = (e: Element) => (e.querySelector(".chat-working-words")?.textContent
    ?? [...e.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent ?? "").join("")).trim();
  // HT-61: the line under an answer says what it does and for how long
  const stepLine = /^(Starting Claude Code|Thinking|Writing|Running .+|Compacting the conversation|Waiting for your OK below|The API is busy, trying again) · \d+ (s|min)\b/;
  // HT-55: a Coordinator's working line in the main chat, by its class or its words ("The Chief is answering" isn't one)
  const workingLines = () => [...document.querySelectorAll(".chat-main .coord-working, .chat-main .chat-working")].map(ownWords)
    .filter((l) => l.includes("Coordinator"));
  const mainSaysWorking = () => workingLines().length > 0 || textOf(q(".chat-main")).includes("Coordinator is working");
  const kadeBlock = () => q('.pj-block[aria-label="Kade portal"]');
  const kadeLine = () => textOf(kadeBlock()?.querySelector(".pj-coord .what"));
  const mainMsgs = () => document.querySelectorAll(".chat-main .chat-msg").length;
  const fail = (step: string) => ({ ok: false, failed_at: step, ...out, page: textOf(q(".main")).slice(0, 400) });
  if (!(await waitFor(() => (heads().length === 1 ? true : null), 10000))) return fail("the main chat shows no Coordinator's answer with a head");

  // 1. the head over KADE's Coordinator's answer; the Chief's answer has none
  const head = heads()[0]!;
  const dot = head.querySelector(".coord-dot");
  const dotColor = await waitFor(() => (dot && getComputedStyle(dot).backgroundColor === "rgb(232, 197, 71)" ? true : null), 5000);
  const chief = [...document.querySelectorAll(".chat-main .chat-group.agent:not(.coordinator)")];
  out.head = { text: textOf(head), dot: dot ? getComputedStyle(dot).backgroundColor : null, chief_groups: chief.length,
    chief_heads: chief.filter((g) => g.querySelector(".coord-head")).length, tool_rows: toolRowsInCoordGroups() };
  const headOk = textOf(head) === "KADE Coordinator" && !!dotColor && chief.length >= 1 && chief.every((g) => !g.querySelector(".coord-head"))
    && toolRowsInCoordGroups() === 0;

  // 2. the Projects tab: KADE's Coordinator's line, idle, with Open
  openProjectsTab();
  const idle = !!(await waitFor(() => (kadeLine() === "Coordinator idle" ? true : null), 8000));
  const open = kadeBlock()?.querySelector<HTMLButtonElement>('.pj-coord button[aria-label="Open KADE Coordinator"]') ?? null;
  out.projects = { idle, line: kadeLine(), open: textOf(open) };
  const projectsOk = idle && textOf(open) === "Open";

  // 3. the Chief hands a request on to KADE: the Projects tab's line, live, and (HT-55) no working line in the main chat,
  // looked for all the time it works, until its answer comes in by itself
  const box = q(".chat-main .composer-box .cm-content");
  if (!box) return fail("no text box in the main chat");
  typeIn(box, "Hand the board check to KADE");
  enter(box);
  let sawLine = false, sawMainLine = false;
  const lineText = "Coordinator working on: FAKE_CHAT_SLOW Check the KADE board";
  await waitFor(() => {
    sawMainLine ||= mainSaysWorking();
    sawLine ||= kadeLine() === lineText;
    return sawLine ? true : null;
  }, 20000);
  out.working = { saw_line: sawLine, saw_main_line: sawMainLine, lines: workingLines(), line: kadeLine() };
  const answered = !!(await waitFor(() => {
    sawMainLine ||= mainSaysWorking();
    return heads().length === 2 && kadeLine() === "Coordinator idle" ? true : null;
  }, 20000));
  await sleep(300);
  sawMainLine ||= mainSaysWorking();
  out.answered = { answered, saw_main_line: sawMainLine, heads: heads().length, lines: workingLines(), line: kadeLine(),
    tool_rows: toolRowsInCoordGroups(), last_head: textOf(heads()[1]) };
  const workingOk = sawLine && !sawMainLine && answered && toolRowsInCoordGroups() === 0 && textOf(heads()[1]) === "KADE Coordinator";

  // 4. a click on the head opens the tab "KADE Coordinator" with its thread's messages and tool rows
  heads()[heads().length - 1]?.click();
  const tabName = () => textOf(q('.coordinator-tab[aria-selected="true"] .name'));
  const conv = () => q(".coord-chat");
  const opened = !!(await waitFor(() => (tabName() === "KADE Coordinator" && textOf(conv()).includes("Check the KADE board")
    && textOf(conv()).includes("KADE has three open cards.") && (conv()?.querySelectorAll(".tool-card").length ?? 0) >= 2 ? true : null), 8000));
  out.tab = { opened, name: tabName(), tool_rows: conv()?.querySelectorAll(".tool-card").length ?? 0, text: textOf(conv()).slice(0, 300) };

  // 5. a message there that hangs: Stop and its own working line show in its conversation, the main chat has no working line;
  // Stop ends its turn
  const before = mainMsgs();
  const ownBox = () => q(".coord-composer .cm-content");
  const stopBtn = () => q<HTMLButtonElement>(".coord-composer .stop-btn");
  const ownBox1 = ownBox();
  if (!ownBox1) return fail("no text box in the Coordinator's tab");
  typeIn(ownBox1, "FAKE_CHAT_HANG Wait for me");
  enter(ownBox1);
  const stopShown = !!(await waitFor(() => (stopBtn() && textOf(stopBtn()) === "Stop" ? true : null), 10000));
  const ownLines = () => [...document.querySelectorAll(".coord-chat .chat-working")].map(ownWords);
  const ownLine = !!(await waitFor(() => (ownLines().some((l) => stepLine.test(l)) ? true : null), 5000));
  const noMainLine = !mainSaysWorking();
  out.stop = { stop_shown: stopShown, own_line: ownLine, own_lines: ownLines(), no_main_line: noMainLine };
  stopBtn()?.click();
  const stopped = !!(await waitFor(() => (!stopBtn() && !q(".coord-chat .chat-working") ? true : null), 15000));
  out.stop = { ...(out.stop as object), stopped };
  const stopOk = stopShown && ownLine && noMainLine && stopped;

  // 6. a message there gets its answer in the tab, and nothing new in the main chat
  const answers = () => conv()?.querySelectorAll(".chat-msg.agent:not(.draft)").length ?? 0;
  const had = answers();
  const ownBox2 = ownBox();
  if (ownBox2) { typeIn(ownBox2, "Hello KADE"); enter(ownBox2); }
  const sent = !!(await waitFor(() => (textOf(conv()).includes("Hello KADE") ? true : null), 5000));
  const reply = !!(await waitFor(() => (answers() > had && !stopBtn() && !q(".coord-chat .chat-working") ? true : null), 20000));
  await sleep(800);
  out.reply = { sent, reply, answers: answers(), main_before: before, main_after: mainMsgs(), heads: heads().length };
  const replyOk = sent && reply && mainMsgs() === before && heads().length === 2;

  // 7, 8. HT-60: a scroll up while the answer streams, in the main chat and in the Coordinator's conversation
  const mainFollow = await scrollUpWhileStreamingProbe(".chat-main", ".chat-scroll", ".composer-box");
  const coordFollow = await scrollUpWhileStreamingProbe(".coord-chat", ".coord-scroll", ".coord-composer");
  out.scroll_up = { main: mainFollow, coordinator: coordFollow };

  // HT-71: its tab in the side panel has the Chief chat's text box, and one scroll bar
  await waitFor(() => q(".chat-side-in .coord-chat .coord-composer .composer-box .cm-scroller .cm-placeholder"), 5000);
  const sideBox = await coordinatorBoxProbe(".chat-side-in .coord-chat", "KADE Coordinator");
  out.side_box = sideBox;

  // 9. HT-80: Kade portal's page, opened from the Projects page, is on its Coordinator tab, with the same conversation
  const projectPage = await projectCoordinatorProbe();
  out.project_page = projectPage;

  const checks = { head: headOk, projects: projectsOk, working: workingOk, tab: opened, stop: stopOk, reply: replyOk,
    main_scroll_up: mainFollow.ok, coordinator_scroll_up: coordFollow.ok, side_box: sideBox.ok, project_page: projectPage.ok };
  const failed = Object.entries(checks).filter(([, v]) => !v).map(([k]) => k);
  return { ok: failed.length === 0, failed, ...out };
}

/** HT-71: a Coordinator's conversation in `scope` (the side panel's tab, or a project's Coordinator tab) has the Chief chat's
 * text box: + (Add files or link an item) and Send in the box's bottom row, the placeholder "Write to <name>" and no scroll
 * bar in the box, and under it the @ hint on the left and (HT-97) its pill (`data-who` its name) on the right, small
 * (pillsUnderBox). A click on the pill opens its popover upward from that row, its right edge on the row's and no wider
 * than the row, so the narrow side panel doesn't cut it off; Esc closes it. Only its conversation scrolls: one scroll bar,
 * in `scope` and around it. */
async function coordinatorBoxProbe(scope: string, name: string) {
  const root = q(scope);
  const composer = root?.querySelector(".coord-composer") ?? null;
  const box = composer?.querySelector(".composer-box.composer-tall") ?? null;
  const row = box?.querySelector(".composer-actions") ?? null;
  const foot = composer?.querySelector(".composer-foot") ?? null;
  const plus = row?.querySelector<HTMLButtonElement>(".composer-plus") ?? null;
  const send = row?.querySelector<HTMLButtonElement>(".composer-send") ?? null;
  const pill = foot?.querySelector(`.composer-pills .runs-on-pill[data-who="${name}"]`) ?? null;
  const pillBtn = pill?.querySelector<HTMLButtonElement>(".runs-on-pill-btn") ?? null;
  const hints = [...(composer?.querySelectorAll(".composer-foot .composer-hint > span") ?? [])].map((h) => textOf(h));
  const placeholder = textOf(box?.querySelector(".cm-placeholder") ?? null);
  const editorScroll = box?.querySelector<HTMLElement>(".cm-scroller") ?? null;
  const boxBar = editorScroll ? editorScroll.offsetWidth - editorScroll.clientWidth : null;
  // what scrolls with a bar: in the conversation (the text box's own scroller has none, above) and around it, up to the page
  const scrolls = (e: Element) => {
    const y = getComputedStyle(e).overflowY;
    return (y === "auto" || y === "scroll") && e.scrollHeight > e.clientHeight + 1 && (e as HTMLElement).offsetWidth - e.clientWidth > 0;
  };
  const inside = root ? [...root.querySelectorAll("*")].filter((e) => !e.classList.contains("cm-scroller") && scrolls(e)) : [];
  const around: Element[] = [];
  for (let e = root?.parentElement ?? null; e; e = e.parentElement) if (scrolls(e)) around.push(e);
  const scrollers = [...inside, ...around].map((e) => (typeof e.className === "string" ? e.className : e.tagName));
  const r = (e: Element | null) => (e ? e.getBoundingClientRect() : null);
  const pillR = r(pill), sendR = r(send), plusR = r(plus), boxR = r(box), hintR = r(composer?.querySelector(".composer-hint") ?? null);
  const under = pillsUnderBox(box, foot);
  const placed = !!pillR && !!sendR && !!plusR && !!boxR && !!hintR && under.ok && under.pills.join() === name && pillR.top >= boxR.bottom
    && plusR.right < sendR.left && sendR.bottom <= boxR.bottom && hintR.top >= boxR.bottom - 0.5;
  // its popover: upward from the row under the box, within the row (and so within the side panel), closed again with Esc
  let popover: Record<string, unknown> = { opened: false };
  if (pillBtn && foot) {
    pillBtn.click();
    const pop = await waitFor(() => pill?.querySelector<HTMLElement>(".runs-on-pop") ?? null, 3000);
    const popR = r(pop), footR = r(foot), panel = r(root);
    popover = { opened: !!pop, pop: popR && [round(popR.left), round(popR.right), round(popR.bottom)], foot: footR && [round(footR.left), round(footR.right), round(footR.top)],
      upward: !!popR && !!footR && popR.bottom <= footR.top + 0.5,
      in_row: !!popR && !!footR && Math.abs(popR.right - footR.right) <= 1 && popR.left >= footR.left - 0.5,
      in_scope: !!popR && !!panel && popR.left >= panel.left - 0.5 && popR.right <= panel.right + 0.5 && popR.top >= panel.top - 0.5 };
    pop?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    popover.closed = !!(await waitFor(() => (!pill?.querySelector(".runs-on-pop") ? true : null), 2000));
  }
  const popOk = popover.opened === true && popover.upward === true && popover.in_row === true && popover.in_scope === true && popover.closed === true;
  const out = {
    plus: plus?.getAttribute("aria-label") ?? null, send: send?.getAttribute("aria-label") ?? null, pill: textOf(pillBtn),
    pill_title: pillBtn?.title ?? null, hints, placeholder, box_bar: boxBar, scrollers, placed, under, popover,
  };
  const ok = out.plus === "Add files or link an item" && out.send === "Send" && !!pillBtn && out.pill_title === `What ${name} answers on. A change applies from the next message`
    && hints.length === 1 && hints[0] === "@ links a task, project, client or agent" && placeholder === `Write to ${name}` && boxBar === 0
    && inside.length === 1 && inside[0]!.classList.contains("coord-scroll") && around.length === 0 && placed && popOk;
  return { ok, ...out };
}

/** HT-80, the last step of coordinatorsProbe: a click on Kade portal on the Projects page opens its page (#/project/<id>) on
 * the Coordinator tab, the first of Coordinator, Overview and Time tracking. It shows KADE's Coordinator's conversation, the
 * side panel's (its earlier messages are there), and a message written there gets its answer there. The page doesn't scroll
 * on this tab, the conversation does, and its text box sits at the page's foot, at most 760 wide. Overview is
 * #/project/<id>/overview and Time tracking #/project/<id>/time; Back and Forward go between the three tabs. */
async function projectCoordinatorProbe() {
  const out: Record<string, unknown> = {};
  const fail = (step: string) => ({ ok: false, failed_at: step, ...out, page: textOf(q(".main")).slice(0, 400) });
  if (!(await goTo("#/projects", ".main > .page-island tbody tr", 8000))) return fail("the Projects page shows no projects");
  const row = [...document.querySelectorAll<HTMLElement>(".main > .page-island tbody tr")].find((r) => textOf(r).includes("Kade portal"));
  if (!row) return fail("no Kade portal on the Projects page");
  row.click();
  const id = await waitFor(() => /^#\/project\/([^/?]+)$/.exec(location.hash)?.[1] ?? null, 5000);
  if (!id) return fail("a click on Kade portal didn't open #/project/<id>");
  const at = (view?: string) => `#/project/${id}${view ? "/" + view : ""}`;
  const tabs = () => [...document.querySelectorAll(".project-head .island-tabs .tab")].map((t) => textOf(t));
  const tabOn = () => textOf(q('.project-head .island-tabs .tab[aria-selected="true"]'));
  const page = () => q(".main .content.project-coord");
  const conv = () => q(".main .content.project-coord .coord-chat");
  const shown = !!(await waitFor(() => (tabOn() === "Coordinator" && textOf(conv()).includes("Check the KADE board") ? true : null), 8000));
  out.opened = { hash: location.hash, tabs: tabs(), on: tabOn(), crumbs: textOf(q(".main .topbar .crumbs")),
    same_conversation: textOf(conv()).includes("Hello KADE") && textOf(conv()).includes("KADE has three open cards.") };
  const openedOk = shown && JSON.stringify(tabs()) === JSON.stringify(["Coordinator", "Overview", "Time tracking"])
    && (out.opened as { same_conversation: boolean }).same_conversation && textOf(q(".main .topbar .crumbs b")) === "Kade portal";

  // a message written there goes to KADE's Coordinator, and its answer shows there
  const answers = () => conv()?.querySelectorAll(".chat-msg.agent:not(.draft)").length ?? 0;
  const had = answers();
  // the text box loads with import() (it is shared with the chat's), so it may come a moment after the conversation
  const box = await waitFor(() => q<HTMLElement>(".main .content.project-coord .coord-composer .cm-content"), 5000);
  if (!box) return fail("no text box on the Coordinator tab");
  typeIn(box, "Hello from Kade portal's page");
  enter(box);
  const sent = !!(await waitFor(() => (textOf(conv()).includes("Hello from Kade portal's page") ? true : null), 5000));
  const reply = !!(await waitFor(() => (answers() > had && !q(".main .content.project-coord .stop-btn") && !q(".main .content.project-coord .chat-working") ? true : null), 20000));
  out.message = { sent, reply, answers: answers(), had };

  // only the conversation scrolls; its text box at the page's foot, at most 760 wide
  await sleep(300);
  const p = page(), scroll = q(".main .content.project-coord .coord-scroll"), composer = q(".main .content.project-coord .coord-composer");
  const boxEl = q(".main .content.project-coord .coord-composer .composer-box");
  const island = q(".main > .page-island");
  const r = (e: Element | null) => (e ? e.getBoundingClientRect() : null);
  out.layout = { page_overflow: p ? getComputedStyle(p).overflowY : null, page_scrolls: p ? p.scrollHeight > p.clientHeight + 1 : null,
    scroll_overflow: scroll ? getComputedStyle(scroll).overflowY : null, scroll_h: scroll?.clientHeight ?? null, content_h: scroll?.scrollHeight ?? null,
    composer_bottom: r(composer)?.bottom ?? null, page_bottom: r(p)?.bottom ?? null, island_bottom: r(island)?.bottom ?? null,
    box_w: r(boxEl)?.width ?? null, page_w: r(p)?.width ?? null };
  const l = out.layout as Record<string, number | string | boolean | null>;
  const layoutOk = l.page_overflow === "hidden" && l.page_scrolls === false && l.scroll_overflow === "auto"
    && typeof l.composer_bottom === "number" && typeof l.page_bottom === "number" && typeof l.island_bottom === "number"
    && Math.abs(l.composer_bottom - l.page_bottom) <= 1 && Math.abs(l.page_bottom - l.island_bottom) <= 1
    && typeof l.box_w === "number" && l.box_w > 0 && l.box_w <= 761;

  // each tab its address; Back and Forward go between them
  const click = (name: string) => [...document.querySelectorAll<HTMLElement>(".project-head .island-tabs .tab")].find((t) => textOf(t) === name)?.click();
  const reach = (hash: string, tab: string) => waitFor(() => (location.hash === hash && tabOn() === tab ? true : null), 4000);
  const steps: [string, boolean][] = [];
  click("Overview");
  steps.push(["overview", !!(await reach(at("overview"), "Overview")) && !!(await waitFor(() => (textOf(q(".main .entity-head h1")) === "Kade portal" ? true : null), 4000))]);
  click("Time tracking");
  steps.push(["time", !!(await reach(at("time"), "Time tracking"))]);
  history.back();
  steps.push(["back to overview", !!(await reach(at("overview"), "Overview"))]);
  history.back();
  steps.push(["back to coordinator", !!(await reach(at(), "Coordinator")) && !!(await waitFor(() => conv(), 4000))]);
  history.forward();
  steps.push(["forward to overview", !!(await reach(at("overview"), "Overview"))]);
  click("Coordinator");
  steps.push(["coordinator", !!(await reach(at(), "Coordinator"))]);
  out.tabs = Object.fromEntries(steps);
  const tabsOk = steps.every(([, ok]) => ok);

  // HT-71: the same text box here, and one scroll bar. Back from Overview the box's editor loads with import() again: it can
  // come a moment after the tab, with its placeholder
  await waitFor(() => q(".main .content.project-coord .coord-composer .composer-box .cm-scroller .cm-placeholder"), 5000);
  const projectBox = await coordinatorBoxProbe(".main .content.project-coord", "KADE Coordinator");
  out.box = projectBox;

  const checks = { opened: openedOk, message: sent && reply, layout: layoutOk, box: projectBox.ok, tabs: tabsOk };
  const failed = Object.entries(checks).filter(([, v]) => !v).map(([k]) => k);
  return { ok: failed.length === 0, failed, ...out };
}

/** HT-73, against prep_board_summary's data (route chat, MODE=board-summary): the summary of the boards Hersir posted in the
 * quiet main chat. (1) The Chief's line "What moved on the boards since HH:MM." and under it a block per project: Kade portal
 * first (7 rows), then Groene Fiets webshop (3). (2) Each head: the project's colour dot, its name and, quieter, its counts. (3)
 * Numbered rows with the id, the title, the agent's badge on a running card only, and a chip: the column for running and finished
 * cards, "Waits for you" and "On hold" for the others; Kade portal shows its first 6, then Show all 7, Groene Fiets webshop all
 * 3 and no Show all. (4) Each foot: the summary's time (not "then": it is new) and Open on the board. (5) In dark and in light:
 * the block's colours follow the theme, the waiting chip in --needs; a still of the screen in each (`tour_still`
 * board-summary-dark and board-summary-light, when the start has a folder for stills: GZ_SHOTS in scripts/smoke-cage.sh). (6)
 * Show all 7 shows the 7th row and Show fewer, which goes back to 6. (7) A row opens its card beside the chat, the chat
 * staying. (8) Open on the board opens the Board tab beside the chat. */
export async function boardSummaryProbe() {
  const out: Record<string, unknown> = {};
  const group = () => q(".chat-main .chat-group.summary");
  const blocks = () => [...document.querySelectorAll<HTMLElement>(".chat-main .chat-group.summary .summary-block")];
  const block = (name: string) => blocks().find((b) => b.getAttribute("aria-label") === `What moved in ${name}`) ?? null;
  const rowsOf = (b: Element | null) => [...(b?.querySelectorAll(".made-rows > li > .made-row") ?? [])].map((r) => ({
    n: textOf(r.querySelector(".made-n")), id: textOf(r.querySelector(".id")), title: textOf(r.querySelector(".made-title")),
    agent: r.querySelector(".avatar.agent")?.getAttribute("title") ?? null, chip: textOf(r.querySelector(".badge")),
    chipCls: r.querySelector(".badge")?.className ?? "" }));
  const allBtn = (b: Element | null) => b?.querySelector<HTMLButtonElement>(".made-foot .made-all") ?? null;
  const fail = (step: string) => ({ ok: false, failed_at: step, ...out, page: textOf(q(".chat-main")).slice(0, 600) });
  if (!(await waitFor(() => (blocks().length === 2 ? true : null), 15000))) return fail("the main chat shows no summary with two blocks");
  setAppearance({ theme: "dark" }, false);
  await nextFrame(); await nextFrame();

  // 1. the Chief's line, the blocks in their order
  const line = textOf(group()?.querySelector(".chat-body > :first-child"));
  const names = blocks().map((b) => textOf(b.querySelector(".made-head b")));
  out.line = { line, names };
  const lineOk = /^What moved on the boards since \d\d:\d\d\.$/.test(line) && JSON.stringify(names) === JSON.stringify(["Kade portal", "Groene Fiets webshop"]);

  // 2. the heads: the colour dot, the name, the counts
  const kade = block("Kade portal"), gfw = block("Groene Fiets webshop");
  const counts = (b: Element | null) => textOf(b?.querySelector(".made-head .made-counts"));
  const dot = (b: Element | null) => { const d = b?.querySelector(".made-head .summary-dot"); return d ? getComputedStyle(d).backgroundColor : null; };
  out.heads = { kade: counts(kade), gfw: counts(gfw), kade_dot: dot(kade), gfw_dot: dot(gfw) };
  const headsOk = counts(kade) === "2 running · 1 waits for you · 1 on hold · 3 finished" && counts(gfw) === "1 running · 1 waits for you · 1 finished"
    && dot(kade) === "rgb(232, 197, 71)" && dot(gfw) === "rgb(79, 193, 166)";

  // 3. the rows: numbered, the agent's badge on a running card only, the chips
  const kadeRows = rowsOf(kade), gfwRows = rowsOf(gfw);
  out.rows = { kade: kadeRows, gfw: gfwRows };
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const rowsOk = same(kadeRows.map((r) => r.n), ["1", "2", "3", "4", "5", "6"]) && same(gfwRows.map((r) => r.n), ["1", "2", "3"])
    && same(kadeRows.map((r) => r.id), ["KADE-1", "KADE-2", "KADE-5", "KADE-3", "KADE-6", "KADE-7"])
    && same(kadeRows.map((r) => r.chip), ["In progress", "Testing", "Waits for you", "On hold", "Deploy", "Done"])
    && same(kadeRows.map((r) => r.agent), ["Backend Agent", "QA Agent", null, null, null, null])
    && same(gfwRows.map((r) => r.id), ["GFW-1", "GFW-2", "GFW-4"]) && same(gfwRows.map((r) => r.chip), ["In progress", "Waits for you", "Done"])
    && same(gfwRows.map((r) => r.agent), ["Backend Agent", null, null])
    && kadeRows[0]?.title === "Export invoices as CSV from the portal"
    && /\bneeds\b/.test(kadeRows[2]?.chipCls ?? "") && /\bwarn\b/.test(kadeRows[3]?.chipCls ?? "");

  // 4. the feet: Show all 7 on Kade portal only, the time without "then", Open on the board
  const foot = (b: Element | null) => ({ all: textOf(allBtn(b)), at: textOf(b?.querySelector(".made-foot .made-at-once")),
    board: [...(b?.querySelectorAll(".made-foot button") ?? [])].map((e) => textOf(e)).includes("Open on the board") });
  out.feet = { kade: foot(kade), gfw: foot(gfw) };
  const feetOk = foot(kade).all === "Show all 7" && allBtn(kade)?.getAttribute("aria-expanded") === "false" && !allBtn(gfw)
    && /^\d\d:\d\d$/.test(foot(kade).at) && /^\d\d:\d\d$/.test(foot(gfw).at) && foot(kade).board && foot(gfw).board;

  // 5. dark and light: the block's colours follow the theme, the waiting chip in --needs; a still of each
  const scroller = q<HTMLElement>(".chat-main .chat-scroll");
  const colours = () => {
    const b = kade!, chip = b.querySelector(".made-row .badge.needs");
    const root = getComputedStyle(document.documentElement);
    const probe = document.createElement("span");
    probe.style.color = root.getPropertyValue("--needs").trim();
    document.body.append(probe);
    const needs = getComputedStyle(probe).color;
    probe.remove();
    return { theme: document.documentElement.dataset.theme ?? null, background: getComputedStyle(b).backgroundColor, text: getComputedStyle(b).color,
      title: getComputedStyle(b.querySelector(".made-title")!).color, chip: chip ? getComputedStyle(chip).color : null, needs };
  };
  const stills: Record<string, string> = {};
  const still = async (theme: "dark" | "light") => {
    setAppearance({ theme }, false);
    group()?.scrollIntoView({ block: "start" });
    await nextFrame(); await nextFrame(); await sleep(500);
    const c = colours();
    const top = Math.round(group()?.getBoundingClientRect().top ?? -1), view = scroller?.getBoundingClientRect();
    try { await tourStill(`board-summary-${theme}`); stills[theme] = "taken"; } catch (e) { stills[theme] = String(e); }
    return { ...c, top, shown: !!view && top >= Math.round(view.top) - 1 };
  };
  const dark = await still("dark");
  const light = await still("light");
  setAppearance({ theme: "dark" }, false);
  await nextFrame();
  out.themes = { dark, light, stills };
  const themeOk = (t: typeof dark, name: string) => t.theme === name && t.shown && !!t.chip && t.chip === t.needs && t.text !== t.background;
  const themesOk = themeOk(dark, "dark") && themeOk(light, "light") && dark.background !== light.background && dark.title !== light.title;

  // 6. Show all 7, then Show fewer
  allBtn(kade)?.click();
  const opened = !!(await waitFor(() => (rowsOf(block("Kade portal")).length === 7 && textOf(allBtn(block("Kade portal"))) === "Show fewer" ? true : null), 3000));
  const seventh = rowsOf(block("Kade portal"))[6];
  const expanded = allBtn(block("Kade portal"))?.getAttribute("aria-expanded");
  allBtn(block("Kade portal"))?.click();
  const closed = !!(await waitFor(() => (rowsOf(block("Kade portal")).length === 6 && textOf(allBtn(block("Kade portal"))) === "Show all 7" ? true : null), 3000));
  out.show_all = { opened, seventh, expanded, closed };
  const showAllOk = opened && seventh?.n === "7" && seventh.id === "KADE-8" && seventh.chip === "Done" && expanded === "true" && closed;

  // 7. a row opens its card beside the chat, the chat staying
  const hash = window.location.hash;
  const waitingRow = [...(block("Kade portal")?.querySelectorAll<HTMLButtonElement>(".made-row") ?? [])].find((r) => textOf(r.querySelector(".id")) === "KADE-5");
  waitingRow?.click();
  const cardOpened = !!(await waitFor(() => (q('.chat-side .card-tab[aria-selected=true][data-tab="card:KADE-5"]') ? true : null), 5000));
  out.row = { title: waitingRow?.title, opened: cardOpened, hash: window.location.hash };
  const rowOk = waitingRow?.title === "Open KADE-5 beside the chat" && cardOpened && window.location.hash === hash && !!group();

  // 8. Open on the board opens the Board tab beside the chat
  const boardBtn = [...(block("Groene Fiets webshop")?.querySelectorAll<HTMLButtonElement>(".made-foot button") ?? [])].find((e) => textOf(e) === "Open on the board");
  boardBtn?.click();
  const boardOpened = !!(await waitFor(() => (q('.chat-side [data-tab="board:board"][aria-selected=true]') ? true : null), 5000));
  out.board = { opened: boardOpened, hash: window.location.hash };
  const boardOk = boardOpened && window.location.hash === hash;

  const checks = { line: lineOk, heads: headsOk, rows: rowsOk, feet: feetOk, themes: themesOk, show_all: showAllOk, row: rowOk, board: boardOk };
  const failed = Object.entries(checks).filter(([, v]) => !v).map(([k]) => k);
  return { ok: failed.length === 0, failed, ...out };
}

/** HT-84: the cards to review, against prep_review_block's SHOP-1 (#88, mergeable) and SHOP-2 (#91, conflicts) in Review,
 *  their pull requests from its fake gh: one block at the end of the main chat, "Ready for review" with "2 cards", a row
 *  per card with its title, #number and GitHub's icon, the identifier and "branch → base", QA passed, the lines and files;
 *  SHOP-2's "Conflicts" in the failed colour and its Merge off with why, SHOP-1's Merge on; the pill counts 2 and steps to
 *  the block once ("1 of 1"). In dark and in light the block follows the theme, and a still of each goes to GZ_SHOTS
 *  (review-block-dark.png, review-block-light.png). */
export async function reviewBlockProbe() {
  const out: Record<string, unknown> = {};
  const block = () => q<HTMLElement>(".chat-main .waiting-for-you .wf-reviews");
  const rowEls = () => [...(block()?.querySelectorAll<HTMLElement>(".wf-review-row") ?? [])];
  const rowOf = (id: string) => rowEls().find((r) => textOf(r.querySelector(".pr-sub .id")) === id) ?? null;
  const fail = (step: string) => ({ ok: false, failed_at: step, ...out, page: textOf(q(".chat-main")).slice(0, 600) });
  // the rows are read from gh: wait until SHOP-2's conflicts show
  if (!(await waitFor(() => (rowEls().length === 2 && rowOf("SHOP-2")?.querySelector(".pr-conflicts") ? true : null), 20000))) {
    out.rows_seen = rowEls().map((r) => textOf(r));
    return fail("the main chat shows no block of 2 cards to review with SHOP-2's conflicts");
  }
  setAppearance({ theme: "dark" }, false);
  await nextFrame(); await nextFrame();
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

  // 1. one block, its head
  const blocks = document.querySelectorAll(".chat-main .waiting-for-you .wf-reviews").length;
  const head = block()?.querySelector(".wf-head b");
  const label = block()?.getAttribute("aria-label") ?? null, count = textOf(head?.querySelector(".wf-head-count"));
  out.head = { blocks, label, text: textOf(head), count };
  const headOk = blocks === 1 && label === "Ready for review" && textOf(head).startsWith("Ready for review") && count === "2 cards";

  // 2. the rows: title, #number with GitHub's icon, identifier, branch → base, QA passed, lines and files
  const read = (r: HTMLElement | null) => ({
    title: textOf(r?.querySelector(".pr-title")), num: textOf(r?.querySelector(".pr-num")), icon: !!r?.querySelector(".pr-num svg"),
    numTitle: r?.querySelector(".pr-num")?.getAttribute("title") ?? null, branch: textOf(r?.querySelector(".pr-branch")),
    standing: [...(r?.querySelectorAll(".pr-standing") ?? [])].map((e) => textOf(e)), files: textOf(r?.querySelector(".pr-files")),
    diffstat: textOf(r?.querySelector(".diffstat")), buttons: [...(r?.querySelectorAll(".pr-end button") ?? [])].map((b) => textOf(b)) });
  const one = read(rowOf("SHOP-1")), two = read(rowOf("SHOP-2"));
  out.rows = { order: rowEls().map((r) => textOf(r.querySelector(".pr-sub .id"))), one, two };
  // both reached Review in the same second or so: which one is older isn't pinned here (the vitest tests pin the order)
  const rowsOk = same([...(out.rows as { order: string[] }).order].sort(), ["SHOP-1", "SHOP-2"])
    && one.title === "Checkout: pay with iDEAL" && one.num === "#88" && one.icon && one.numTitle === "Open pull request #88 on GitHub"
    && one.branch === "hersir/shop-1-ideal → main" && same(one.standing, ["QA passed"]) && one.files === "9 files" && /214/.test(one.diffstat) && /37/.test(one.diffstat)
    && two.title === "Order mails in Dutch and English" && two.num === "#91" && two.icon && two.branch === "hersir/shop-2-order-mails → main"
    && same(two.standing, ["QA passed", "Conflicts"]) && two.files === "4 files"
    && same(one.buttons, ["Send back", "Merge"]) && same(two.buttons, ["Send back", "Merge"]);

  // 3. Merge: on for SHOP-1, off for SHOP-2 with why
  const merge = (r: HTMLElement | null) => [...(r?.querySelectorAll<HTMLButtonElement>(".pr-end button") ?? [])].find((b) => textOf(b) === "Merge") ?? null;
  const m1 = merge(rowOf("SHOP-1")), m2 = merge(rowOf("SHOP-2"));
  out.merge = { one: { disabled: m1?.disabled ?? null, primary: !!m1?.classList.contains("primary") },
    two: { disabled: m2?.disabled ?? null, title: m2?.getAttribute("title") ?? null, wrap: m2?.closest(".wf-merge")?.getAttribute("title") ?? null } };
  const why = "It has conflicts with its base: send it back, or fix them first";
  const mergeOk = m1?.disabled === false && !!m1?.classList.contains("primary") && m2?.disabled === true
    && m2.getAttribute("title") === why && m2.closest(".wf-merge")?.getAttribute("title") === why;

  // 4. the pill counts each card and steps to the block once
  const pill = { count: textOf(q(".waiting-pill .wf-count")), step: textOf(q(".waiting-pill .wf-step")),
    next: q<HTMLButtonElement>('.waiting-pill button[aria-label="Next"]')?.disabled ?? null };
  out.pill = pill;
  const pillOk = pill.count === "2 waiting for you" && pill.step === "1 of 1" && pill.next === true;

  // 5. dark and light: the block's colours follow the theme, Conflicts in --danger; a still of each
  const scroller = q<HTMLElement>(".chat-main .chat-scroll");
  const resolved = (name: string) => {
    const probe = document.createElement("span");
    probe.style.color = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    document.body.append(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  };
  const colours = () => {
    const b = block()!, conflicts = rowOf("SHOP-2")?.querySelector(".pr-conflicts");
    return { theme: document.documentElement.dataset.theme ?? null, background: getComputedStyle(b).backgroundColor, text: getComputedStyle(b).color,
      title: getComputedStyle(rowOf("SHOP-1")!.querySelector(".pr-title")!).color, conflicts: conflicts ? getComputedStyle(conflicts).color : null,
      danger: resolved("--danger") };
  };
  const stills: Record<string, string> = {};
  const still = async (theme: "dark" | "light") => {
    setAppearance({ theme }, false);
    block()?.scrollIntoView({ block: "start" });
    await nextFrame(); await nextFrame(); await sleep(500);
    const c = colours();
    const top = Math.round(block()?.getBoundingClientRect().top ?? -1), view = scroller?.getBoundingClientRect();
    try { await tourStill(`review-block-${theme}`); stills[theme] = "taken"; } catch (e) { stills[theme] = String(e); }
    return { ...c, top, shown: !!view && top >= Math.round(view.top) - 1 };
  };
  const dark = await still("dark");
  const light = await still("light");
  setAppearance({ theme: "dark" }, false);
  await nextFrame();
  out.themes = { dark, light, stills };
  const themeOk = (t: typeof dark, name: string) => t.theme === name && t.shown && !!t.conflicts && t.conflicts === t.danger && t.text !== t.background;
  const themesOk = themeOk(dark, "dark") && themeOk(light, "light") && dark.title !== light.title;

  const checks = { head: headOk, rows: rowsOk, merge: mergeOk, pill: pillOk, themes: themesOk };
  const failed = Object.entries(checks).filter(([, v]) => !v).map(([k]) => k);
  return { ok: failed.length === 0, failed, ...out };
}

/** HT-112, against prep_batch's data (route board/project/<Shop>, MODE=batch): the batch Checkout of SHOP-1, SHOP-2 and
 *  SHOP-3 on Shop's board, SHOP-1 merged into the feature branch. (1) In Review the batch's cards sit together under its name,
 *  in its order, at the place of its first card there: SHOP-5, then the group of SHOP-1, SHOP-2 and SHOP-3, then SHOP-4 (the
 *  board's order is SHOP-5, SHOP-3, SHOP-4, SHOP-1, SHOP-2). The group is labelled "Batch Checkout: 1 of 3 merged into the
 *  feature branch"; its head is the name and the state in words after a dot in In progress's colour. (2) Each of the three
 *  names the batch first in its quiet line; SHOP-4 and SHOP-5, in no batch, have no such mark. (3) In dark and in light the
 *  head follows the theme; a still of each goes to GZ_SHOTS (batch-dark.png, batch-light.png). (4) The check of SHOP-2's
 *  pull request (check_pull_request; prep_batch's fake gh says it is merged into the feature branch) makes the state "2 of 3
 *  merged into the feature branch" while the page stays; (5) SHOP-3's makes Hersir's QA card "Batch: Checkout" in Testing,
 *  under the batch's name there without the mark, and the state "With QA" in both lanes with Testing's dot; a still of it
 *  (batch-qa-dark.png). (6) No text on the page or in the board's tooltips says Inbox, New task or New chat. */
export async function batchProbe() {
  const out: Record<string, unknown> = {};
  const NAME = "Checkout";
  const lane = (col: string) => q(`.board [data-col="${col}"] .col-body`);
  const group = (col: string) => lane(col)?.querySelector<HTMLElement>(`.batch-group[data-batch="${NAME}"]`) ?? null;
  const idsIn = (root: Element | null | undefined) => [...(root?.querySelectorAll(".card") ?? [])].map((c) => c.getAttribute("data-card"));
  // a lane's rows: a batch's group as "Checkout: SHOP-1 SHOP-2 SHOP-3", a card in no batch as its identifier
  const rows = (col: string) => [...(lane(col)?.children ?? [])].flatMap((el) => el.classList.contains("batch-group")
    ? [`${el.getAttribute("data-batch")}: ${idsIn(el).join(" ")}`] : el.classList.contains("card") ? [el.getAttribute("data-card")] : []);
  const dotColour = (el: Element | null | undefined) => (el ? getComputedStyle(el).backgroundColor : null);
  const colDot = (col: string) => dotColour(q(`.board [data-col="${col}"] .col-head .col-dot`));
  const head = (col: string) => {
    const g = group(col);
    return { label: g?.getAttribute("aria-label") ?? null, role: g?.getAttribute("role") ?? null, name: textOf(g?.querySelector(".batch-head .batch-name")),
      state: textOf(g?.querySelector(".batch-head .batch-state")), dot: dotColour(g?.querySelector(".batch-head .batch-state .col-dot")) };
  };
  const card = (id: string) => q(`.board .card[data-card="${id}"]`);
  // the batch's name, when it is the first thing in the card's quiet line
  const mark = (id: string) => { const first = card(id)?.querySelector(".quiet > :first-child"); return first?.classList.contains("batch") ? textOf(first) : null; };
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const REVIEW = ["SHOP-5", `${NAME}: SHOP-1 SHOP-2 SHOP-3`, "SHOP-4"];
  const fail = (step: string) => ({ ok: false, failed_at: step, ...out, page: textOf(q(".board")).slice(0, 600) });
  if (!(await waitFor(() => (idsIn(group("Review")).length === 3 ? true : null), 15000))) {
    out.review = rows("Review");
    return fail("Review shows no group of the batch's 3 cards");
  }
  setAppearance({ theme: "dark" }, false);
  await nextFrame(); await nextFrame();

  // 1. the group in Review: in the batch's order, at its first card's place, under its name and state
  const first = head("Review");
  out.review = { rows: rows("Review"), head: first, in_progress_dot: colDot("In progress") };
  const groupOk = same(rows("Review"), REVIEW) && first.role === "group" && first.label === `Batch ${NAME}: 1 of 3 merged into the feature branch`
    && first.name === NAME && first.state === "1 of 3 merged into the feature branch" && !!first.dot && first.dot === colDot("In progress");

  // 2. the batch's name on its cards, not on the others
  const marks = Object.fromEntries(["SHOP-1", "SHOP-2", "SHOP-3", "SHOP-4", "SHOP-5"].map((id) => [id, mark(id)]));
  const tip = card("SHOP-1")?.querySelector(".quiet .batch")?.getAttribute("title") ?? null;
  out.marks = { marks, tip };
  const marksOk = same(marks, { "SHOP-1": NAME, "SHOP-2": NAME, "SHOP-3": NAME, "SHOP-4": null, "SHOP-5": null }) && tip === `In the batch ${NAME}`
    && !card("SHOP-4")?.querySelector(".batch") && !card("SHOP-5")?.querySelector(".batch");

  // 3. dark and light: the head follows the theme; a still of each
  const stills: Record<string, string> = {};
  const still = async (theme: "dark" | "light", name: string) => {
    setAppearance({ theme }, false);
    group("Review")?.scrollIntoView({ block: "nearest", inline: "nearest" });
    await nextFrame(); await nextFrame(); await sleep(400);
    const g = group("Review"), col = lane("Review")?.closest(".col");
    const seen = { theme: document.documentElement.dataset.theme ?? null, name: g ? getComputedStyle(g.querySelector(".batch-name")!).color : null,
      state: g ? getComputedStyle(g.querySelector(".batch-state")!).color : null, lane: col ? getComputedStyle(col).backgroundColor : null };
    try { await tourStill(`${name}-${theme}`); stills[`${name}-${theme}`] = "taken"; } catch (e) { stills[`${name}-${theme}`] = String(e); }
    return seen;
  };
  const dark = await still("dark", "batch");
  const light = await still("light", "batch");
  setAppearance({ theme: "dark" }, false);
  await nextFrame(); await nextFrame();
  out.themes = { dark, light };
  const themesOk = dark.theme === "dark" && light.theme === "light" && !!dark.name && dark.name !== light.name && !!dark.lane && dark.lane !== light.lane;

  // 4. SHOP-2 merged into the feature branch: 2 of 3, on the page as it is
  const tasks = await listTasks();
  const idOf = (ident: string) => tasks.find((t) => t.identifier === ident)?.id ?? "";
  const check = async (ident: string) => { try { await checkPullRequest(idOf(ident)); return "checked"; } catch (e) { return String(e); } };
  const two = await check("SHOP-2");
  const twoSeen = await waitFor(() => (head("Review").state === "2 of 3 merged into the feature branch" ? head("Review") : null), 8000);
  out.merge_two = { check: two, head: twoSeen ?? head("Review"), rows: rows("Review") };
  const twoOk = !!twoSeen && twoSeen.label === `Batch ${NAME}: 2 of 3 merged into the feature branch` && twoSeen.dot === colDot("In progress")
    && same(rows("Review"), REVIEW);

  // 5. SHOP-3 merged too: Hersir's QA card in Testing, under the batch's name without the mark, and With QA in both lanes
  const three = await check("SHOP-3");
  const qaSeen = await waitFor(() => (idsIn(group("Testing")).length === 1 && head("Review").state === "With QA" && head("Testing").state === "With QA" ? true : null), 8000);
  const qaId = idsIn(group("Testing"))[0] ?? "";
  const qa = { id: qaId, title: textOf(card(qaId)?.querySelector(".title")), mark: !!card(qaId)?.querySelector(".batch") };
  const testing = head("Testing"), review = head("Review");
  out.merge_three = { check: three, qa, testing, review, testing_rows: rows("Testing"), review_rows: rows("Review"), testing_dot: colDot("Testing") };
  const qaOk = !!qaSeen && qa.title === `Batch: ${NAME}` && !qa.mark && testing.label === `Batch ${NAME}: With QA` && testing.name === NAME
    && review.label === `Batch ${NAME}: With QA` && !!review.dot && review.dot === colDot("Testing") && testing.dot === colDot("Testing")
    && same(rows("Review"), REVIEW);
  if (qaSeen) {
    const withQa = await still("dark", "batch-qa");
    out.themes = { dark, light, with_qa: withQa, stills };
  } else {
    out.themes = { dark, light, stills };
  }

  // 6. no Inbox, New task or New chat on the page or in the board's tooltips and labels
  const said = [q<HTMLElement>(".main")?.innerText ?? "", ...[...document.querySelectorAll(".board [title], .board [aria-label]")]
    .flatMap((e) => [e.getAttribute("title") ?? "", e.getAttribute("aria-label") ?? ""])].join("\n");
  const words = ["Inbox", "New task", "New chat"].filter((w) => said.includes(w));
  out.words = words;
  const wordsOk = words.length === 0;

  const checks = { group: groupOk, marks: marksOk, themes: themesOk, merge_two: twoOk, with_qa: qaOk, words: wordsOk };
  const failed = Object.entries(checks).filter(([, v]) => !v).map(([k]) => k);
  return { ok: failed.length === 0, failed, ...out };
}

// HT-106 QA: GIZAI_SELFTEST_MODE=acp-chat on route chat (prep_acp_chat's data): the Chief's line is "my-agent", an Other that
// speaks ACP (the fake, crates/gizai-agents/tests/fake-acp.cjs), and "aider" is an Other that reads plain text.
// 1. The Chief's trigger under the text box (HT-123: one trigger, "Chief · M …") shows my-agent's letter, M.
// 2. A message is answered on the fake ACP CLI: "Sure, on it.", then Hersir's get_overview with no question shown, then
//    "Here is the overview.".
// 3. The trigger's panel, its Chief row: Claude Code and my-agent are choices; aider is greyed with its own reason, "reads
//    plain text only: the chat needs a CLI that streams its answer and takes Hersir's tools", in its title, and a click on it
//    says that under the row and saves nothing; my-agent, which lists no models, has a text box for the model. Esc closes it.
// 4. Settings → Coding CLIs: the Other CLIs with their letters and forms ("Speaks ACP: chat and cards", "Reads plain text: cards
//    only") and my-agent's can't lines; no Gemini, Inbox, New task or New chat.
// 5. Settings → Defaults: the Chief and the Coordinators are offered my-agent (on it now), not aider; the agents both.
export async function acpChatProbe() {
  const out: Record<string, unknown> = {};
  const errors: string[] = [];
  const check = (ok: unknown, what: string) => { if (!ok) errors.push(what); };
  const done = () => ({ ok: errors.length === 0, errors, ...out });
  const PLAIN = "reads plain text only: the chat needs a CLI that streams its answer and takes Hersir's tools";
  const pill = () => q('.chat-main .runs-on-trigger[data-who="chief"]');
  const pop = () => q('.runs-on-trigger[data-who="chief"] .runs-on-panel');
  const chiefRow = () => pop()?.querySelector<HTMLTableRowElement>('tr.rop-row[data-who="Chief"]') ?? null;
  const chatText = () => textOf(q(".chat-main"));

  // 1. the trigger
  const letter = await waitFor(() => textOf(pill()?.querySelector(".sb-cli")) || null, 20000);
  out.pill = { letter, who: textOf(pill()?.querySelector(".runs-on-trigger-who")), label: pill()?.querySelector("button")?.getAttribute("aria-label") ?? null };
  check(letter === "M", "the Chief's trigger shows my-agent's letter M");
  check(textOf(pill()?.querySelector(".runs-on-trigger-who")) === "Chief ·", "the trigger starts with Chief ·");

  // 2. an answer on the fake ACP CLI
  const box = await waitFor(() => composer(), 10000);
  if (!box) { errors.push("no text box in the chat"); return done(); }
  typeIn(box, "Hello from the UI test");
  enter(box);
  const answered = !!(await waitFor(() => (chatText().includes("Here is the overview.") ? true : null), 60000));
  await waitFor(() => (!document.querySelector(".composer-box .stop-btn") ? true : null), 15000);
  out.answer = { answered, first: chatText().includes("Sure, on it."), asks: document.querySelectorAll(".chat-main .ask-block, .chat-main .perm-ask").length,
    tail: chatText().slice(-300) };
  check(answered, "the Chief answered on the fake ACP CLI with Here is the overview.");
  check(chatText().includes("Sure, on it."), "the answer's first message, Sure, on it., shows");
  check(!/Not signed in|didn't start|was not allowed/.test(chatText()), "the answer has no error");

  // 3. the panel's Chief row
  await sleep(500);
  pill()?.querySelector<HTMLButtonElement>("button")?.click();
  if (!(await waitFor(pop, 5000))) { errors.push("a click on the trigger opened no panel"); return done(); }
  const railOf = () => [...(chiefRow()?.querySelectorAll<HTMLButtonElement>(".rop-row-clis button") ?? [])];
  const rail = railOf().map((b) => ({ title: b.title, letter: textOf(b), off: b.getAttribute("aria-disabled") === "true", disabled: b.disabled,
    on: b.getAttribute("aria-pressed") === "true" }));
  out.rail = rail;
  check(rail.some((r) => r.title === "Claude Code" && r.letter === "C" && !r.off), "Claude Code is a choice");
  check(rail.some((r) => r.title === "my-agent" && r.letter === "M" && !r.off && r.on), "my-agent, which speaks ACP, is a choice, and the Chief's");
  check(rail.some((r) => r.title === `aider: ${PLAIN}` && r.letter === "A" && r.off && !r.disabled), "aider is greyed with its own reason");
  const modelBox = await waitFor(() => chiefRow()?.querySelector<HTMLInputElement>('input[aria-label="Chief: model"]') ?? null, 3000);
  out.model_box = { shown: !!modelBox, placeholder: modelBox?.placeholder ?? null, select: !!chiefRow()?.querySelector("select") };
  check(modelBox && !chiefRow()?.querySelector('select[aria-label="Chief: model"]'), "my-agent lists no models: its row has a text box for the model");
  railOf().find((b) => b.title.startsWith("aider"))?.click();
  const why = await waitFor(() => textOf(pop()?.querySelector(".rop-row-why")) || null, 3000);
  out.greyed = { why, still_on: railOf().find((b) => b.title === "my-agent")?.getAttribute("aria-pressed") ?? null };
  check(why === `aider: ${PLAIN}`, "a click on aider says why under the Chief's row");
  check(railOf().find((b) => b.title === "my-agent")?.getAttribute("aria-pressed") === "true", "a click on aider saves nothing: my-agent stays the Chief's");
  const k = (el: Element | null, key: string) => el?.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  k(document.activeElement ?? pop(), "Escape");
  if (pop()) k(pop(), "Escape");
  check(await waitFor(() => (!pop() ? true : null), 3000), "Esc closes the panel");

  // 4. Settings → Coding CLIs
  window.location.hash = "#/settings/clis";
  const others = await waitFor(() => q('.cli-list section.cli-group[aria-label="Other CLIs"]'), 15000);
  const rowOf = (name: string) => [...(others?.querySelectorAll("li") ?? [])].find((li) => textOf(li.querySelector(".cl-title b")) === name);
  await waitFor(() => (rowOf("my-agent") ? true : null), 10000);
  const mine = textOf(rowOf("my-agent")), aider = textOf(rowOf("aider"));
  out.settings = { mine, aider, letters: [...(others?.querySelectorAll(".cl-title .sb-cli") ?? [])].map(textOf) };
  check(mine.includes("Speaks ACP: chat and cards"), "my-agent's row says it speaks ACP");
  check(mine.includes("A message you send while my-agent answers waits in the queue.") && mine.includes("my-agent doesn't report your plan's limits to Hersir."),
    "my-agent's row has its can't lines");
  check(aider.includes("Reads plain text: cards only") && !/can't|doesn't/.test(aider), "aider's row says it reads plain text, and no can't lines");
  check(!/\b(Gemini|Inbox|New task|New chat)\b/.test(textOf(q(".cli-list"))), "Coding CLIs names no Gemini, Inbox, New task or New chat");

  // 5. Settings → Defaults
  window.location.hash = "#/settings/defaults";
  const optionsOf = (label: string) => [...(q<HTMLSelectElement>(`select[aria-label="${label}"]`)?.options ?? [])].map((o) => ({ text: o.text.trim(), on: o.selected }));
  await waitFor(() => (optionsOf("The Chief: runs on").length > 1 ? true : null), 15000);
  const chief = optionsOf("The Chief: runs on"), coords = optionsOf("Coordinators: runs on"), agents = optionsOf("Agents: runs on");
  out.defaults = { chief, coords, agents: agents.map((o) => o.text) };
  check(chief.some((o) => o.text === "my-agent (Other)" && o.on), "the Chief is on my-agent in Defaults");
  check(coords.some((o) => o.text === "my-agent (Other)") && ![...chief, ...coords].some((o) => o.text.startsWith("aider")),
    "the Chief and the Coordinators are offered my-agent, not aider");
  check(agents.some((o) => o.text === "aider (Other)") && agents.some((o) => o.text === "my-agent (Other)"), "the agents are offered both");
  return done();
}
