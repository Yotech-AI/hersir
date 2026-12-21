// HT-134: Teams in the desktop app (today's desktop, as captured from its browser mode): Settings → Hersir Cloud →
// Workspaces, Open and Close on this computer, Share with a workspace, a shared project in the sidebar and on the board,
// a shared card with Take and "Taken by", the outbox's line, and the conflicts of research 3.3.
import { I, P, PROJ, app, topbar, nav, navProj, section, sideHead, sidebar, card, col, av, dotw, ring, btn, ask, acts,
  st, pri } from "./lib.mjs";

const W = 1390, H = 868;
const SHOP = PROJ.shop;

// ---- the desktop's sidebar, with a workspace's section under Projects ----
function deskSide(on, footLine = "") {
  const fold = (l) => `<span class="fold">${l}</span><button aria-label="Fold ${l}">${I("ChevronDown", "icon sm")}</button>`;
  return sidebar(sideHead(""), [
    section("Work", [nav("MessagesSquare", "Chat", { on: on === "chat" }), nav("ListTodo", "Tasks", { on: on === "tasks" }), nav("Building2", "Clients"), nav("FolderKanban", "Projects")]),
    section("Projects", [navProj(SHOP, on === "SHOP")], `<button aria-label="New project">${I("Plus", "icon sm")}</button>`),
    section("Yotech", [navProj(PROJ.gfw, on === "GFW"), navProj(PROJ.kade, on === "KADE")]),
    `<div class="nav-section"><div class="nav-label">${fold("Agents")}</div><div class="nav-list">${nav("Network", "Team")}</div></div>`,
    `<div class="nav-section"><div class="nav-label">${fold("Docs")}</div><div class="nav-list"><a class="nav-item"><span class="faint">No project has Docs on</span></a></div></div>`,
  ], [nav("ChartColumn", "Usage"), nav("Brain", "Memory"), nav("Users", "Users"), nav("Settings", "Settings")], footLine);
}
const outLine = {
  waits: `<div class="side-line">${I("CloudUpload")}2 changes wait to be sent</div>`,
  offline: `<div class="side-line">${I("CloudOff")}Offline: 3 changes wait to be sent</div>`,
  refused: `<div class="side-line fail"><span class="d fail" style="width:8px;height:8px;border-radius:50%;background:var(--danger)"></span>1 change not sent</div>`,
};

// ---- the Settings window (today's groups), at Hersir Cloud ----
function deskSettings(body) {
  const it = (l, on = false) => `<a class="nav-item sw-item${on ? " on" : ""}"><span>${l}</span></a>`;
  return `<div class="sw-scrim"><div class="sw"><header class="sw-top"><h2>Settings</h2><button class="btn ghost icon-only">${I("X")}</button></header><div class="sw-split">
    <nav class="sw-side"><div class="sw-search">${I("Search")}<input class="input" placeholder="Search"></div>
    <div class="sw-group"><a class="nav-item sw-group-row">${I("ChartColumn")}<span>Usage</span></a></div>
    <div class="sw-group"><a class="nav-item sw-group-row">${I("Users")}<span>Users</span></a></div>
    <div class="sw-group"><a class="nav-item sw-group-row open">${I("Settings")}<span>Settings</span></a>${["General", "Appearance", "Notifications", "Coding CLIs", "Defaults", "Runs", "Team", "GitHub and Bitbucket"].map((l) => it(l)).join("")}${it("Hersir Cloud", true)}</div></nav>
    <section class="sw-main"><header class="sw-head"><h3 class="sw-title">Hersir Cloud</h3><div class="actions">${btn("Save settings", "primary")}</div></header><div class="sw-body"><div class="page settings-page"><div class="form settings-panel">${body}</div></div></div></section></div></div></div>`;
}
const fsec = (title, text, fields, id = "") => `<section class="form-section"${id ? ` id="${id}"` : ""}><header><h3>${title}</h3>${text ? `<p>${text}</p>` : ""}</header><div class="fields">${fields}</div></section>`;
const field = (label, hint, control, wide = false, err = "") => `<div class="field${wide ? " wide" : ""}"><label>${label}</label>${control}${err ? `<span class="error">${err}</span>` : hint ? `<span class="hint">${hint}</span>` : ""}</div>`;
const WS_TEXT = "Share projects with a team. Members, roles and the plan are on app.hersir.dev.";
const wsRow = (name, role, what, button) => `<li><div class="bk-row"><span class="bk-when">${I("Users")}${name}</span><span class="bk-what muted"><span class="chip-id">${role}</span>${what}</span><span class="bk-do">${button}</span></div></li>`;
const wsList = (rows) => `<ul class="backup-list cloud-workspaces">${rows.join("")}</ul>`;
const openApp = `<div class="bk-actions">${btn("Open app.hersir.dev", "sm ghost", "ExternalLink")}</div>`;
const workspacesSection = (state = "list", extra = "") => {
  const list = {
    list: wsList([wsRow("Yotech", "Owner", " · open here · 1 project shared from here", btn("Close on this computer", "sm")), wsRow("Kade Logistics", "Viewer", "", btn("Open on this computer", "sm"))]),
    none: '<span class="faint">No workspaces yet. Make one on app.hersir.dev.</span>',
    out: '<span class="faint">Sign in to Hersir Cloud above to see your workspaces.</span>',
    looking: '<span class="faint">Looking for your workspaces…</span>',
    offline: '<span class="faint">Hersir Cloud can\'t be reached. Hersir tries again in 30 seconds.</span>',
  }[state];
  const hint = state === "list" ? "Open a workspace here to share this computer's projects with it and to take its cards." : "";
  return fsec("Workspaces", WS_TEXT, extra + field("Workspaces", hint, list + (state === "out" ? "" : openApp), true), "cloud-workspaces");
};
const outboxField = `<div class="field wide"><label>Waiting to be sent</label><ul class="backup-list cloud-outbox">
  <li><div class="bk-row"><span class="bk-when">GFW-12: moved to Review</span><span class="bk-what muted">Waits to be sent</span><span class="bk-do"></span></div></li>
  <li><div class="bk-row"><span class="bk-when">KADE-4: a comment</span><span class="bk-what" style="color:var(--danger)">Not sent: KADE-4 was moved to Done by Ben Smit. Your change is kept here.</span><span class="bk-do">${btn("Try again", "sm", "RotateCcw")}${btn("Drop", "sm ghost", "Trash2")}</span></div></li>
</ul><span class="hint">Changes wait here while Hersir Cloud can't be reached, and go in order.</span></div>`;
const cloudAccount = fsec("Hersir Cloud", "Encrypted backups of your data, off your computer. Restore them on a new one.",
  field("This computer's name", "Your other computers and Hersir Cloud show this name.", '<div class="cloud-code-row"><input class="input cloud-name-input" value="PC">' + btn("Save") + "</div>")
  + field("Account", "Hersir Team through Yotech.", `<div class="bk-actions"><span class="muted">you@example.com</span>${btn("Sign out", "sm ghost")}</div>`));
const settingsPage = (sectionHtml) => app({ side: deskSide("tasks"), page: topbar("<b>Board</b>"), over: deskSettings(cloudAccount + sectionHtml) });

/** A part of a screen on its own: the state of one component, on the window's surface. */
const part = (w, h, inner, pad = 24) => ({ w, h, html: `<div style="height:100%;padding:${pad}px;box-sizing:border-box;background:var(--bg)">${inner}</div>` });
const panelPart = (inner) => `<div class="form settings-panel" style="max-width:860px">${inner}</div>`;
const notice = (icon, b, t, actsHtml = "", cls = "") => `<div class="notice${cls ? " " + cls : ""}">${I(icon)}<div class="grow"><b>${b}</b>${t ? `<span>${t}</span>` : ""}</div>${actsHtml ? `<div class="acts">${actsHtml}</div>` : ""}</div>`;

// ---- open and close a workspace on this computer ----
const openWsAsk = ask(`<h2>Open Kade Logistics on this computer?</h2>
  <p>Hersir downloads its shared projects' boards: Tracking app, 112 cards. They show in the sidebar under Kade Logistics. You're a viewer, so you read them here and change nothing.</p>
  ${acts(btn("Cancel", "ghost"), btn("Open here", "primary"))}`);
const closeWsAsk = ask(`<h2>Close Yotech on this computer?</h2>
  <p>The copy of Groene Fiets webshop goes from this computer; your branches and worktrees stay. Kade portal is shared from here: it stays, and keeps sending its changes to Yotech.</p>
  ${acts(btn("Cancel", "ghost"), btn("Close here", "danger"))}`);

// ---- Share with a workspace (ShareProject.tsx, in its final look) ----
const projectPage = (shared = false) => `<div class="topbar"><div class="crumbs"><a>Projects</a><span class="sep">/</span><b>Shop</b></div></div>
  <div class="tabs task-tabs" style="padding:0 6px"><a class="tab on" aria-selected="true">${I("LayoutDashboard")}Overview</a><a class="tab">${I("Timer")}Time tracking</a></div>
  <div style="padding:24px 28px"><div style="display:flex;align-items:center;gap:14px"><span class="avatar xl" style="width:48px;height:48px;border-radius:10px;background:var(--c-blue);color:#10141f;font-size:16px">SH</span>
  <div style="flex:1"><div style="font-size:26px;font-weight:700">Shop</div><div class="muted" style="font-size:12.5px"><span class="mono">2026-003</span> · tasks SHOP-… · Yotech · active</div></div>
  <button class="link ask-chief">Ask the Chief for a card</button>${btn("Open tasks", "", "ListTodo")}${shared ? btn("Shared with Yotech", "", "Users") : btn("Share with a workspace", "", "Share2")}${btn("Edit", "", "Pencil")}</div></div>`;
const shareAsk = ({ err = "", busy = false, none = "" } = {}) => ask(`<h2>Share SHOP with a workspace</h2>
  <label class="field-inline"><span>Workspace</span>${none ? `<span class="faint">${none}</span>` : '<select class="input select" style="width:220px"><option>Yotech</option></select>'}</label>
  <p style="margin-top:10px">Its members see the board on app.hersir.dev and can open it in Hersir on their own computers. The project stays on this computer, which keeps the board in step.</p>
  <div class="two-cols"><div><h4>${I("CloudUpload")}Goes up</h4><p>The project's name and key, its columns, cards, comments, labels and short summaries of runs.</p></div>
  <div><h4>${I("Lock")}Stays here</h4><p>The code, the folder and its setup commands, run logs, chats, Memory, agents and every key.</p></div></div>
  <div class="note">${I("ShieldCheck")}<span>A comment or description that looks like it holds a secret stays here, and Hersir tells you.</span></div>
  ${err ? `<p class="error" style="color:var(--danger);margin-top:12px">${err}</p>` : ""}
  ${acts(btn("Cancel", "ghost"), busy ? `<button class="btn primary" disabled>${I("LoaderCircle", "icon spin")}Sharing… 64 of 128 cards</button>` : `<button class="btn primary"${none || err ? " disabled" : ""}>Share</button>`)}`, "bk-ask share-ask wide");
const stopAsk = ask(`<h2>Stop sharing SHOP with Yotech?</h2><p>It stays on this computer as it is. The workspace's members can't see it any more, and their copies go from their computers.</p>${acts(btn("Cancel", "ghost"), btn("Stop sharing", "danger"))}`);
const proj = (over = "", shared = false) => app({ side: deskSide("SHOP"), page: projectPage(shared), over });

// ---- Open a shared project on this computer (openSharedProject: the folder and the columns' agents) ----
const agentSel = (a) => `<select class="input select" style="width:210px;height:30px"><option>${a}</option></select>`;
const openProjAsk = ({ folderErr = "", key = false } = {}) => ask(`<h2>Open Groene Fiets webshop on this computer</h2>
  <p>To take its cards here, Hersir needs your clone of its repository and which of your agents work its columns.</p>
  ${key ? `<div style="margin-top:14px">${notice("CircleAlert", "You have a project GFW on this computer already", "Rename it to open Yotech's GFW here. The key is in the project's Edit.", btn("Rename mine", "sm"), "fail")}</div>` : ""}
  <div class="fld"><label>Folder</label><div style="display:flex;gap:8px"><input class="input mono" value="${folderErr ? "~/Herd/webshop" : "~/Herd/groene-fiets-webshop"}">${btn("Browse…", "", "FolderOpen")}</div>
  ${folderErr ? `<span class="error">${folderErr}</span>` : `<span class="hint">${dotw("ok", "A clone of github.com/groene-fiets/webshop, on main.")}</span>`}</div>
  <div class="fld"><span class="lab">Its columns here</span><div class="ws-rows">
    <div class="ws-row" style="min-height:44px"><div class="grow"><b>To do</b></div>${agentSel("Frontend Agent")}<label class="check"><input type="checkbox" checked>Starts cards by itself</label></div>
    <div class="ws-row" style="min-height:44px"><div class="grow"><b>Testing</b></div>${agentSel("QA Agent")}<label class="check"><input type="checkbox" checked>Starts cards by itself</label></div>
    <div class="ws-row" style="min-height:44px"><div class="grow"><b>Review</b></div>${agentSel("Nobody")}<label class="check" style="opacity:.45"><input type="checkbox">Starts cards by itself</label></div></div>
  <span class="hint">These are this computer's own: the workspace doesn't see them. Your agents start only the cards you take.</span></div>
  ${acts(btn("Cancel", "ghost"), `<button class="btn primary"${folderErr || key ? " disabled" : ""}>Open</button>`)}`, "wide");

// ---- the board of a shared project, on this computer ----
const live = (t) => `<span class="live-tag"><span class="pulse"></span>${t}</span>`;
const takeTag = '<span class="take-tag"><span class="d needs" style="width:7px;height:7px;border-radius:50%;background:var(--needs)"></span>Waits for your Take</span>';
function deskBoard({ footLine = outLine.waits, over = "", offlineCard = false } = {}) {
  const cols = [
    col("Backlog", "ring", 1, [], { rail: true }),
    col("To do", "ring", 3, [
      card({ id: "GFW-5", title: "Wishlist: save a bike for later", labels: ["frontend"], badge: av(P.sam, "sm"), tail: takeTag, cls: "waits" }),
      card({ id: "GFW-3", title: "Postcode and house number lookup on checkout", labels: ["frontend"] }),
      offlineCard ? card({ id: "GFW-?", title: "Checkout: remember the last delivery address", labels: ["frontend"], tail: '<span class="who-tag">' + I("CloudOff", "icon sm") + "Numbered once sent</span>" })
        : card({ id: "GFW-9", title: "Order mail: show the delivery window", p: "low", labels: ["backend"], badge: av(P.lotte, "sm") }),
    ], { auto: true }),
    col("In progress", "work", 2, [
      card({ id: "GFW-11", title: "Stock count on the product page", labels: ["frontend"], badge: av(P.sam, "sm"), tail: live("Frontend Agent") }),
      card({ id: "GFW-7", title: "Wishlist: share a list by link", p: "high", labels: ["frontend"], badge: av(P.ben, "sm"), tail: live("Frontend for Ben") }),
    ], { auto: true }),
    col("Testing", "testing", 1, [card({ id: "GFW-12", title: "Mollie webhook: retry failed payment updates", p: "urgent", labels: ["backend"], badge: av(P.ana, "sm"), tail: '<span class="who-tag">Taken by Ana on PC</span>' })], { auto: true }),
    col("Review", "review", 1, [card({ id: "GFW-2", title: "Product filters: price range slider", p: "low", labels: ["frontend"], badge: av(P.sam, "sm"), tail: '<span class="pr">#41</span><span class="passed">QA passed</span>' })]),
    col("Deploy", "deploy", 0, []),
    col("Done", "done", 4, [], { rail: true }),
  ];
  const top = `<div class="topbar board-top"><div class="crumbs"><b>Board</b></div><button class="proj-select"><span class="proj-name">Groene Fiets webshop</span>${I("ChevronDown")}</button><div class="seg view-seg"><button aria-pressed="true">Board</button><button aria-pressed="false">List</button></div><div class="board-tools"><input class="input search-input" placeholder="Search ID or title"><button class="btn ghost fold">${I("ListFilter")}Filters</button><button class="btn ghost fold">${I("Users")}Everyone${I("ChevronDown")}</button><button class="link ask-chief">Ask the Chief for a card</button></div></div>`;
  const ask = `<div class="board-ask"><div class="board-ask-col"><div class="composer-box composer-tall" style="min-height:100px"><div style="padding:12px 16px;color:var(--text-3)">Ask the Chief about the board. @ names a project or a card</div><div class="composer-input composer-actions" style="justify-content:space-between"><button class="btn ghost icon-only composer-plus">${I("Plus")}</button><button class="btn primary icon-only composer-send" disabled>${I("ArrowUp")}</button></div></div></div></div>`;
  return app({ side: deskSide("GFW", footLine), page: top + `<div class="board-wrap"><div class="board">${cols.join("")}</div></div>` + ask, over });
}
const outboxPop = `<div class="pop" style="left:12px;bottom:170px;top:auto;width:380px">
  <div class="pop-label">Waiting to be sent</div>
  <div style="padding:8px">${notice("CircleAlert", "Not sent: GFW-12 was moved to Done by Ben Smit", "Your move to Review is kept here.", "", "fail")}
  <div style="display:flex;gap:6px;justify-content:flex-end;margin-top:8px">${btn("Drop", "sm ghost", "Trash2")}${btn("Try again", "sm", "RotateCcw")}</div></div>
  <div class="sep"></div>
  <button class="opt"><span class="two">GFW-3: title changed<small>Waits to be sent</small></span></button>
</div>`;

// ---- a shared card on this computer: Take and Taken by ----
const runCard = (inner, actions = "") => `<section class="run-card"><div class="run-head"><span class="title">Agent run</span></div><div class="run-summary">${inner}</div>${actions ? `<div class="run-actions">${actions}</div>` : ""}</section>`;
const claim = (dot, b, line, end = "") => `<div class="claim">${dot}<div class="grow"><b style="font-weight:500">${b}</b>${line ? `<span>${line}</span>` : ""}</div>${end}</div>`;
const needsDot = '<span class="d needs" style="width:8px;height:8px;border-radius:50%;background:var(--needs)"></span>';
const RUN = {
  waits: runCard(claim(needsDot, "Assigned to you by Ana Ruiz", "Your agents start it on this computer: Frontend Agent, on To do."), `<span class="grow faint" style="font-size:12.5px">Nobody runs it before you take it.</span>${btn("Take", "take", "Hand")}`),
  mine: runCard(claim('<span class="pulse"></span>', "Frontend Agent is working · 4 min", "Taken by you on PC · Claude Code, Opus 5.5 · branch hersir/gfw-11-stock-count"), `${btn("Open log", "sm ghost", "ScrollText")}${btn("Stop", "sm", "Square")}`),
  ben: runCard(claim('<span class="pulse"></span>', "Frontend Agent for Ben Smit is working · 12 min", "Taken by Ben Smit on MacBook · Claude Code, Opus 5.5") + `<p class="faint" style="font-size:12.5px;margin:10px 0 0;display:flex;gap:8px;align-items:center">${I("Monitor", "icon sm")}The run's log, the worktree and the editor are on Ben's MacBook.</p>`),
  free: runCard(claim(ring("").replace('<span class="dotw">', '<span class="dotw" style="gap:0">'), "Nobody has taken it", "Take it, and your agents start it on this computer."), `<span class="grow faint" style="font-size:12.5px">Runs Frontend Agent, on To do</span>${btn("Take", "sm", "Hand")}`),
  refused: runCard(notice("CircleAlert", "Ana Ruiz took GFW-12 on PC a moment ago", "Your agents leave it. Ask Ana in a comment if you want it back.")),
  otherComp: runCard(claim(ring("").replace('<span class="dotw">', '<span class="dotw" style="gap:0">'), "Taken by you on MacBook", "Your agents on PC leave it. Release it on MacBook to take it here."), btn("Open on MacBook", "sm ghost", "Laptop")),
  viewer: runCard(claim(I("Eye", "icon"), "Taken by Joris Kok on Laptop", "You can only view Kade Logistics' projects.")),
  lapsed: runCard(notice("CircleAlert", "Your run on GFW-12 went on while you were offline, but Ben Smit took the card", "Its branch hersir/gfw-12-retry-webhooks is kept. Ben's agents work on GFW-12 now.", btn("Copy branch name", "sm", "Copy"), "fail")),
  offline: runCard(claim(I("CloudOff", "icon"), "Take works once Hersir Cloud can be reached", "A shared card needs its claim from Hersir Cloud first, so no two computers run it."), `<button class="btn take" disabled>${I("Hand")}Take</button>`),
};
const prop = (k, v) => `<div class="prop-row"><span class="k">${k}</span><span class="v">${v}</span></div>`;
const assigneePop = `<div class="pop" style="left:auto;right:16px;top:300px;width:300px">
  <div class="pop-label">Yotech's members</div>
  <button class="opt on">${av(P.sam, "sm")}<span class="two">Sam Jansen (you)<small>PC, MacBook</small></span><span class="end">${I("Check", "icon tick")}</span></button>
  <button class="opt">${av(P.ana, "sm")}<span class="two">Ana Ruiz<small>PC</small></span></button>
  <button class="opt">${av(P.ben, "sm")}<span class="two">Ben Smit<small>MacBook</small></span></button>
  <button class="opt">${av(P.lotte, "sm")}<span class="two">Lotte de Vries<small>No computer yet: can't take cards</small></span></button>
  <div class="sep"></div><button class="opt"><span class="faint">Unassigned</span></button>
  <div class="sep"></div><p class="faint" style="font-size:11.5px;margin:4px 8px 6px">A card you give someone waits for their Take.</p>
</div>`;
function deskCard({ id = "GFW-5", title = "Wishlist: save a bike for later", s = "ready", status = "To do", who = P.sam, taken = "", run = RUN.waits, footLine = "", over = "", desc = "", by = "Written by Lotte de Vries on 9 Dec · changed by Ana Ruiz 1 h ago", p = "medium", branch = "", comment = "" } = {}) {
  const page = `<div class="topbar"><div class="crumbs"><a>Tasks</a><span class="sep">/</span><a>Groene Fiets webshop</a><span class="sep">/</span><b class="mono">${id}</b></div><div class="actions"><button class="btn ghost sm">${I("MessagesSquare")}Ask the Chief about ${id}</button><button class="btn ghost sm">${I("Copy")}Copy ID</button></div></div>
  <div class="task-page"><div class="card-island"><div class="island-head"><div class="tabs task-tabs"><a class="tab on" aria-selected="true">${I("SquareKanban")}Card</a><a class="tab">${I("FileDiff")}Changes</a><a class="tab">${I("Images")}Screenshots<span class="n">None</span></a></div></div><div class="split"><div class="doc"><div class="doc-in">
    <div class="task-head">${st(s)}${pri(p)}<span class="id">${id}</span><a class="proj"><span class="dot" style="width:8px;height:8px;border-radius:50%;background:${PROJ.gfw.color}"></span>Groene Fiets webshop</a><span class="badge outline" style="margin-left:4px">${I("Users", "icon sm")}Yotech</span></div>
    <div class="title-input" style="border:0;background:none;padding:0;font-size:22px;font-weight:700;margin:6px 0 10px">${title}</div>
    <p class="wrote">${by}</p>
    ${desc || `<section class="block md-block"><div class="block-head"><h3>Description</h3><span class="right"><button class="btn ghost sm">${I("Pencil")}Edit</button></span></div><div class="prose"><p>A heart on each bike saves it to a list that stays on this device. The list page shows the saved bikes with their price and stock.</p></div></section>
    <section class="block md-block"><div class="block-head"><h3>Acceptance criteria</h3><span class="faint">QA checks these one by one</span><span class="right"><button class="btn ghost sm">${I("Pencil")}Edit</button></span></div><div class="prose"><ul class="contains-task-list"><li class="task-list-item"><input type="checkbox"> The heart saves and unsaves a bike</li><li class="task-list-item"><input type="checkbox"> The list survives a reload</li></ul></div></section>`}
    ${run}
    <div class="tabs"><button class="tab on" aria-selected="true">${I("MessageSquare")}Comments<span class="n">1</span></button><button class="tab">${I("Activity")}Activity</button><button class="tab">${I("Play")}Runs</button></div>
    ${comment || `<div class="comment">${av(P.ana, "lg")}<div class="body"><div class="by"><b>Ana Ruiz</b><span class="faint">1 h ago</span></div><div class="prose"><p>Sam, yours: you built the product page.</p></div></div></div>`}
  </div></div>
  <aside class="props"><div class="props-head">Properties</div><div class="props-body">
    ${prop("Status", `${st(s)}${status}`)}${prop("Priority", `${pri(p)}${p[0].toUpperCase() + p.slice(1)}`)}
    ${prop("Labels", '<span class="label-pill"><span class="dot" style="background:var(--c-blue)"></span>frontend</span>')}
    ${prop("Assignee", who ? `<span class="who">${av(who, "sm")}${who.name}${who === P.sam ? " (you)" : ""}</span>` : '<span class="none">Unassigned</span>')}
    ${prop("Taken by", taken || '<span class="none">Nobody yet</span>')}
    ${prop("Project", `<span class="dot" style="background:${PROJ.gfw.color}"></span>Groene Fiets webshop`)}
    ${prop("Workspace", "Yotech")}
    ${prop("Branch", branch ? `<span class="mono">${branch}</span>` : '<span class="none">Set when an agent starts</span>')}
    <div class="props-sep"></div>${prop("Created", "9 Dec 2026 by Lotte de Vries")}${prop("Updated", "1h ago")}
  </div></aside></div></div></div>`;
  return app({ side: deskSide("GFW", footLine), page, over });
}

// ---- Waiting for you in the chat: a card assigned to you ----
const waitingPart = part(820, 300, `<div style="max-width:760px;margin:0 auto">
  <div style="font-weight:600;font-size:13.5px;margin:6px 0 10px">Waiting for you</div>
  <div class="panel" style="padding:12px 14px;border-color:var(--line-2)">
    <div style="display:flex;align-items:center;gap:8px;font-weight:600;font-size:13px">${needsDot}Assigned to you <span class="faint" style="font-weight:400">2 cards in Yotech</span><span style="margin-left:auto"><button class="btn ghost sm">${I("EyeOff")}Hide for later</button></span></div>
    <div class="ws-rows" style="margin-top:8px">
      <div class="ws-row"><div class="grow"><b style="font-weight:500">Wishlist: save a bike for later</b><span><span class="mono">GFW-5</span> · from Ana Ruiz · To do · Frontend Agent starts it here</span></div>${btn("Take", "take sm", "Hand")}</div>
      <div class="ws-row" style="border-bottom:0"><div class="grow"><b style="font-weight:500">Track and trace: show the carrier's name</b><span><span class="mono">KADE-6</span> · from Ben Smit · To do · Backend Agent starts it here</span></div>${btn("Take", "take sm", "Hand")}</div>
    </div></div></div>`);

// ---- the conflicts of research 3.3 ----
const C = {
  desc: part(860, 420, `<section class="block md-block" style="max-width:800px"><div class="block-head"><h3>Description</h3></div>
    ${notice("GitMerge", "Ana Ruiz changed this description while you wrote", "Yours is kept below. Pick one; the other is in the card's Activity.", btn("Keep Ana's", "sm") + btn("Use mine", "sm primary"))}
    <div class="conflict"><div><h5>Ana's, saved 14:02</h5><p>A heart on each bike saves it to a list that stays on this device. <ins>Signed-in visitors keep it across devices.</ins></p></div>
    <div><h5>Yours</h5><p>A heart on each bike saves it to a list that stays on this device. <ins>The list page shows the saved bikes with their price and stock.</ins></p></div></div></section>`),
  deleted: part(860, 170, notice("Trash2", "GFW-12 was deleted by Ana Ruiz", "What you wrote is kept below, to copy. An owner or admin can restore the card.", btn("Copy my text", "sm", "Copy") + btn("Restore GFW-12", "sm"), "fail")),
  moves: part(860, 230, `<div class="tabs"><button class="tab">${I("MessageSquare")}Comments</button><button class="tab on" aria-selected="true">${I("Activity")}Activity</button></div>
    <div class="ws-rows">
      <div class="ws-row">${av(P.ana)}<div class="grow"><b style="font-weight:500">Ana Ruiz moved GFW-12 to Review</b><span>On PC · stands: it came last</span></div><div class="end">14:02:09</div></div>
      <div class="ws-row">${av(P.ben)}<div class="grow"><b style="font-weight:500">Ben Smit moved GFW-12 to Testing</b><span>On MacBook</span></div><div class="end">14:02:07</div></div></div>`),
  secret: part(860, 230, `<div class="panel" style="padding:12px 14px"><div class="prose" style="font-size:13.5px"><p>Use this key for the staging shop: <code>sk_live_51Hx…Qz8</code></p></div></div>
    <div style="margin-top:10px">${notice("ShieldAlert", "This comment looks like it holds a secret, so Hersir didn't share it", "Edit it, or keep it on this computer: then only you see it.", btn("Keep it here", "sm ghost") + btn("Edit", "sm", "Pencil"), "fail")}</div>`),
  removed: part(860, 160, notice("UserMinus", "You were removed from Yotech", "Its projects are gone from this computer; your branches and worktrees stay.", btn("OK", "sm"), "fail")),
  viewerNow: part(860, 160, notice("Eye", "You can only view Yotech's projects now", "Ana Ruiz made you a viewer. Your 2 waiting changes weren't sent: they are in Waiting to be sent, to copy.", btn("Waiting to be sent", "sm"))),
  audit: part(860, 160, notice("ShieldAlert", "Yotech's audit log changed after this computer saw it on 12 Dec", "Events before 12 Dec 18:00 aren't what they were. Tell YoTech at security@hersir.dev.", btn("Copy the details", "sm", "Copy"), "fail")),
};

const s = (id, title, html, w = W, h = H) => ({ id, title, w, h, html });
const p = (id, title, o) => ({ id, title, ...o });
export const DESKTOP = [
  s("TD01", "TD01 Settings → Hersir Cloud → Workspaces", settingsPage(workspacesSection("list") + fsec("Waiting to be sent", "", outboxField))),
  p("TD02", "TD02 Workspaces, signed out", part(900, 220, panelPart(workspacesSection("out")))),
  p("TD03", "TD03 Workspaces, none yet", part(900, 240, panelPart(workspacesSection("none")))),
  p("TD04", "TD04 Workspaces, looking", part(900, 240, panelPart(workspacesSection("looking")))),
  p("TD05", "TD05 Workspaces, Hersir Cloud can't be reached", part(900, 240, panelPart(workspacesSection("offline")))),
  p("TD06", "TD06 Workspaces, the audit log changed (owner, admin)", part(900, 380, panelPart(workspacesSection("list", `<div class="field wide">${notice("ShieldAlert", "Yotech's audit log changed after this computer saw it on 12 Dec", "Events before 12 Dec 18:00 aren't what they were. Tell YoTech at security@hersir.dev.", btn("Copy the details", "sm", "Copy"), "fail")}</div>`)))),
  s("TD07", "TD07 Open a workspace on this computer", settingsPage(workspacesSection("list")).replace(/<\/div><\/div><\/div><\/div>$/, "") + "", W, H),
  s("TD08", "TD08 Close a workspace on this computer", app({ side: deskSide("tasks"), page: topbar("<b>Board</b>"), over: deskSettings(cloudAccount + workspacesSection("list")) + closeWsAsk })),
  s("TD09", "TD09 Share with a workspace", proj(shareAsk())),
  s("TD10", "TD10 Share, sending the board", proj(shareAsk({ busy: true }))),
  s("TD11", "TD11 Share, the key is taken in the workspace", proj(shareAsk({ err: "Yotech has a project SHOP already. Change this project's key first (Edit), then share it." }))),
  s("TD12", "TD12 Share, no workspace to share with", proj(shareAsk({ none: "No workspaces yet. Make one on app.hersir.dev." }))),
  s("TD13", "TD13 Share, your role can't share", proj(shareAsk({ none: "Your role can't share projects in these workspaces." }))),
  s("TD14", "TD14 Shared: Stop sharing", proj(stopAsk, true)),
  s("TD15", "TD15 Open a shared project on this computer", deskBoard({ over: openProjAsk() })),
  s("TD16", "TD16 Open, the folder isn't its clone", deskBoard({ over: openProjAsk({ folderErr: "~/Herd/webshop is a clone of github.com/sam/webshop-old, not of github.com/groene-fiets/webshop." }) })),
  s("TD17", "TD17 Open, the key is taken on this computer", deskBoard({ over: openProjAsk({ key: true }) })),
  s("TD18", "TD18 A shared project in the sidebar and its board", deskBoard()),
  s("TD19", "TD19 A change not sent: Try again or Drop", deskBoard({ footLine: outLine.refused, over: outboxPop })),
  s("TD20", "TD20 Offline: changes wait, a card made offline", deskBoard({ footLine: outLine.offline, offlineCard: true })),
  s("TD21", "TD21 A shared card waits for your Take", deskCard()),
  s("TD22", "TD22 A shared card taken by Ben, working", deskCard({ id: "GFW-7", title: "Wishlist: share a list by link", s: "in_progress", status: "In progress", who: P.ben, taken: "Ben Smit on MacBook", run: RUN.ben, by: "Written by Lotte de Vries on 9 Dec · changed by Ben Smit 2 h ago", p: "high", branch: "hersir/gfw-7-share-wishlist",
    desc: `<section class="block md-block"><div class="block-head"><h3>Description</h3><span class="right"><button class="btn ghost sm">${I("Pencil")}Edit</button></span></div><div class="prose"><p>A visitor who saved bikes can share the list with someone else. The link opens the list without an account.</p></div></section>
    <section class="block md-block"><div class="block-head"><h3>Acceptance criteria</h3><span class="faint">QA checks these one by one</span><span class="right"><button class="btn ghost sm">${I("Pencil")}Edit</button></span></div><div class="prose"><ul class="contains-task-list"><li class="task-list-item"><input type="checkbox" checked> The list has a Share button that copies a link</li><li class="task-list-item"><input type="checkbox"> The link shows the list read-only, with prices as a visitor sees them</li></ul></div></section>`,
    comment: `<div class="comment">${av(P.lotte, "lg")}<div class="body"><div class="by"><b>Lotte de Vries</b><span class="faint">9 Dec</span></div><div class="prose"><p>Share the link, not a copy of the list: people open it without an account.</p></div></div></div>` })),
  s("TD23", "TD23 Assign a shared card: the members", deskCard({ over: assigneePop })),
  s("TD24", "TD24 Offline: Take waits", deskCard({ run: RUN.offline, footLine: outLine.offline })),
  p("TD25", "TD25 Agent run: taken by you, working here", part(820, 200, RUN.mine)),
  p("TD26", "TD26 Agent run: nobody has taken it", part(820, 200, RUN.free)),
  p("TD27", "TD27 Agent run: someone took it first", part(820, 170, RUN.refused)),
  p("TD28", "TD28 Agent run: taken by you on another computer", part(820, 200, RUN.otherComp)),
  p("TD29", "TD29 Agent run: as a viewer", part(820, 160, RUN.viewer)),
  p("TD30", "TD30 Waiting for you: cards assigned to you", waitingPart),
  p("TC01", "TC01 Conflict: two edits of the description", C.desc),
  p("TC02", "TC02 Conflict: the card was deleted while you wrote", C.deleted),
  p("TC03", "TC03 Conflict: two moves, the later stands", C.moves),
  p("TC04", "TC04 Conflict: your claim ran out while offline", part(860, 200, RUN.lapsed)),
  p("TC05", "TC05 A comment that looks like a secret", C.secret),
  p("TC06", "TC06 You were removed from the workspace", C.removed),
  p("TC07", "TC07 You became a viewer", C.viewerNow),
  p("TC08", "TC08 The audit log changed", C.audit),
];
// TD07 is Settings with Open's question over it.
DESKTOP[6] = s("TD07", "TD07 Open a workspace on this computer", app({ side: deskSide("tasks"), page: topbar("<b>Board</b>"), over: deskSettings(cloudAccount + workspacesSection("list")) + openWsAsk }));
