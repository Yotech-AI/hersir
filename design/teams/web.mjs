// HT-134: app.hersir.dev at a computer's width (HT-132's shell): a workspace's pages, invites and roles, the audit log,
// plan and seats, the account as it moves, and the read-only board and card. Each screen: { id, title, w, h, html }.
import { I, P, PROJ, MARK, app, topbar, nav, navProj, section, later, switcher, sideHead, sidebar, card, col, av, mem,
  dotw, ring, btn, code6, ask, acts, st, pri } from "./lib.mjs";

const W = 1390, H = 868;

// ---- the sidebar for a workspace (HT-132 F2), with its places drawn now ----
function wsSide(on, { ws = "Yotech", mark = "Y", role = "owner", projects = [PROJ.gfw, PROJ.kade] } = {}) {
  const admin = role === "owner" || role === "admin";
  const places = [
    nav("LayoutDashboard", "Overview", { on: on === "overview" }),
    nav("Users", "Members", { on: on === "members" }),
    ...(admin ? [nav("ScrollText", "Audit log", { on: on === "audit" })] : []),
    ...(role === "owner" ? [nav("CreditCard", "Plan and seats", { on: on === "plan" })] : []),
  ];
  return sidebar(sideHead(switcher(ws, mark)), [
    section("Work", [nav("ListTodo", "Tasks", { on: on === "tasks" })]),
    section("Projects", projects.map((p) => navProj(p, on === p.key))),
    section("Workspace", places),
  ], [nav("ChartColumn", "Usage", { end: later, dim: true }), nav("User", "Account"), nav("Settings", "Settings")]);
}

/** The switcher's menu (HT-132 F1) with Make a workspace. */
const switcherMenu = (current) => `<div class="pop" style="top:46px;left:112px;width:300px">
  <div class="pop-label">Your computers</div>
  <button class="opt">${I("Monitor")}<span class="two">PC<small>On · Windows</small></span></button>
  <button class="opt">${I("Laptop")}<span class="two">MacBook<small>Asleep since 08:12</small></span><span class="end"><span class="ring"></span></span></button>
  <div class="sep"></div>
  <div class="pop-label">Workspaces</div>
  <button class="opt${current === "Yotech" ? " on" : ""}"><span class="ws-mark">Y</span><span class="two">Yotech<small>2 projects shared · 5 members</small></span><span class="end"><span class="role">Owner</span>${current === "Yotech" ? I("Check", "icon tick") : ""}</span></button>
  <button class="opt"><span class="ws-mark">K</span><span class="two">Kade Logistics<small>1 project shared</small></span><span class="end"><span class="role">Viewer</span></span></button>
  <button class="opt">${I("Plus")}<span>Make a workspace</span></button>
  <div class="sep"></div>
  <button class="opt">${I("Plus")}<span>Add a computer</span></button>
</div>`;

// ---- Overview, the workspace's home ----
const working = `<div class="ws-sec"><h2>Working now <span class="faint">2 agents</span></h2><div class="ws-rows">
  <div class="ws-row"><span class="pulse"></span><div class="grow"><b>Frontend Agent for Ben Smit</b><span><span class="mono">GFW-7</span> Wishlist: share a list by link</span></div><div class="end">MacBook · 12 min</div></div>
  <div class="ws-row"><span class="pulse"></span><div class="grow"><b>Backend Agent for Ana Ruiz</b><span><span class="mono">KADE-1</span> Export invoices as CSV from the portal</span></div><div class="end">PC · 3 min</div></div>
</div></div>`;
const sharedRows = `<div class="ws-sec"><h2>Shared projects <span class="faint">2</span></h2><div class="ws-rows">
  <div class="ws-row"><span class="dot" style="width:8px;height:8px;border-radius:50%;background:${PROJ.gfw.color}"></span><div class="grow"><b>Groene Fiets webshop <span class="id">GFW</span></b><span>9 open cards · 2 in Review · shared from Ana Ruiz's PC</span></div><div class="end"><a class="link">Open board ${I("ChevronRight", "icon sm")}</a></div></div>
  <div class="ws-row"><span class="dot" style="width:8px;height:8px;border-radius:50%;background:${PROJ.kade.color}"></span><div class="grow"><b>Kade portal <span class="id">KADE</span></b><span>5 open cards · 1 in Review · shared from Sam Jansen's PC</span></div><div class="end"><a class="link">Open board ${I("ChevronRight", "icon sm")}</a></div></div>
</div></div>`;
const latest = `<div class="ws-sec"><h2>Latest on the boards <a class="link">All activity</a></h2><div class="ws-rows">
  <div class="ws-row">${av(P.ana)}<div class="grow"><b>Ana Ruiz moved <span class="mono">KADE-3</span> to Review</b><span>Filament table: remember column order per user</span></div><div class="end">14:02</div></div>
  <div class="ws-row">${av(P.ben)}<div class="grow"><b>Ben Smit took <span class="mono">GFW-7</span> on MacBook</b><span>Wishlist: share a list by link</span></div><div class="end">13:40</div></div>
  <div class="ws-row">${av(P.lotte)}<div class="grow"><b>Lotte de Vries made <span class="mono">GFW-9</span></b><span>Order mail: show the delivery window</span></div><div class="end">11:15</div></div>
</div></div>`;
const facepile = (ps) => `<span class="facepile">${ps.map((p) => av(p, "lg")).join("")}</span>`;

function overview({ over = "", role = "owner" } = {}) {
  const admin = role !== "member" && role !== "viewer";
  const page = topbar("<b>Overview</b>", admin ? btn("Invite", "primary", "UserPlus") : "") + `<div class="ws-page"><div class="ws-col wide">
    <h1>Yotech ${admin ? '<button class="link" style="font-size:12.5px;vertical-align:middle;margin-left:6px">Rename</button>' : ""}</h1>
    <p class="lead">Your team's shared projects. Agents run on each member's own computer.</p>
    ${working}${sharedRows}
    <div class="ws-sec"><h2>Members <a class="link">Members</a></h2><div class="ws-rows"><div class="ws-row">${facepile([P.sam, P.ana, P.ben, P.lotte])}<div class="grow"><b>Sam Jansen, Ana Ruiz, Ben Smit and Lotte de Vries</b><span>and 1 viewer · Hersir Team, 4 of 5 seats used</span></div></div></div></div>
    ${latest}
  </div></div>`;
  return app({ side: wsSide("overview", { role }), page, over });
}

function overviewNew(over = "") {
  const page = topbar("<b>Overview</b>", btn("Invite", "primary", "UserPlus")) + `<div class="ws-page"><div class="ws-col">
    <h1>Yotech <button class="link" style="font-size:12.5px;vertical-align:middle;margin-left:6px">Rename</button></h1>
    <p class="lead">You made Yotech and you're its owner. What's left before your team works on one board:</p>
    <ol class="ws-steps">
      <li><span class="num done">${I("Check", "icon sm")}</span><div class="body"><b>Make the workspace</b><span>Done. Only you are in it.</span></div></li>
      <li><span class="num">2</span><div class="body"><b>Pick a plan</b><span>Members need a seat: €10 a seat a month, billed yearly, or €12 monthly, at least 2 seats, without VAT. Viewers are free, up to 10.</span></div>${btn("Plan and seats", "sm")}</li>
      <li><span class="num">3</span><div class="body"><b>Invite people</b><span>By email, each with a role. They sign in with a Hersir Cloud account of their own.</span></div>${btn("Invite", "sm", "UserPlus")}</li>
      <li><span class="num">4</span><div class="body"><b>Share a project</b><span>In Hersir, on the computer the project is on: the project's page, Share with a workspace. Its board goes up; its code, logs and keys stay on that computer.</span></div></li>
    </ol>
    <div class="ws-sec"><h2>Shared projects <span class="faint">none yet</span></h2><p class="faint" style="margin:0">A project shows here once someone shares it from Hersir on their computer.</p></div>
  </div></div>`;
  return app({ side: wsSide("overview", { projects: [] }), page, over });
}

function overviewViewer() {
  const trk = { name: "Tracking app", key: "TRK", color: "var(--c-violet)" };
  const page = topbar("<b>Overview</b>") + `<div class="ws-page"><div class="ws-col wide">
    <h1>Kade Logistics</h1>
    <p class="lead">You're a viewer: you read its boards, cards and comments, and change nothing.</p>
    <div class="ws-sec"><h2>Working now <span class="faint">1 agent</span></h2><div class="ws-rows"><div class="ws-row"><span class="pulse"></span><div class="grow"><b>QA Agent for Joris Kok</b><span><span class="mono">TRK-14</span> Push a note when a parcel is late</span></div><div class="end">Laptop · 4 min</div></div></div></div>
    <div class="ws-sec"><h2>Shared projects <span class="faint">1</span></h2><div class="ws-rows"><div class="ws-row"><span class="dot" style="width:8px;height:8px;border-radius:50%;background:${trk.color}"></span><div class="grow"><b>Tracking app <span class="id">TRK</span></b><span>11 open cards · 3 in Review</span></div><div class="end"><a class="link">Open board ${I("ChevronRight", "icon sm")}</a></div></div></div></div>
    <div class="ws-sec"><h2>Members <a class="link">Members</a></h2><div class="ws-rows"><div class="ws-row">${facepile([{ ini: "JK", name: "Joris Kok" }, { ini: "MB", name: "Marloes Bakker" }, P.sam])}<div class="grow"><b>Joris Kok, Marloes Bakker</b><span>and 2 viewers, you among them</span></div></div></div></div>
  </div></div>`;
  return app({ side: wsSide("overview", { ws: "Kade Logistics", mark: "K", role: "viewer", projects: [trk] }), page });
}

const makeAsk = ask(`<h2>Make a workspace</h2>
  <p>Where your team shares projects: their boards, cards and comments. You're its owner.</p>
  <div class="fld"><label>Name</label><input class="input" value="Yotech"></div>
  <div class="note">${I("Info")}<span>Members join once it has a plan. You pick one after this, in Plan and seats.</span></div>
  ${acts(btn("Cancel", "ghost"), btn("Make workspace", "primary"))}`);

// ---- Members ----
const roleBtn = (r) => `<button class="role">${r}${I("ChevronDown")}</button>`;
const roleTag = (r) => `<span class="role">${r}</span>`;
const more = `<button class="btn ghost sm icon-only" aria-label="More">${I("Ellipsis")}</button>`;
function membersTable({ admin = true, onlyYou = false, menuFor = null } = {}) {
  const rows = [
    [P.sam, "Owner", P.sam.comps, P.sam.joined, true],
    [P.ana, "Admin", P.ana.comps, P.ana.joined],
    [P.ben, "Member", P.ben.comps, P.ben.joined],
    [P.lotte, "Member", '<span class="faint">None yet</span>', P.lotte.joined],
  ];
  const mrow = ([p, r, c, j, you]) => `<tr><td>${mem(p, p.email, you)}</td><td>${admin && !you ? roleBtn(r) : roleTag(r)}</td><td>${c}</td><td><span class="muted">${j}</span></td><td class="num">${admin || you ? more : ""}</td></tr>`;
  const viewer = `<tr><td>${mem({ name: "Marloes Bakker", ini: "MB" }, "marloes@kade.example")}</td><td>${admin ? roleBtn("Viewer") : roleTag("Viewer")}</td><td><span class="faint">None yet</span></td><td><span class="muted">12 Dec</span></td><td class="num">${admin ? more : ""}</td></tr>`;
  const invites = admin ? `<tr class="group"><td colspan="5">Invites <span class="n">2</span></td></tr>
    <tr><td><span class="mem"><span class="avatar lg">${I("Mail", "icon")}</span><span class="two"><b>cas@kade.example</b><span>Sent by Ana Ruiz on 18 Dec</span></span></span></td><td>${roleTag("Viewer")}</td><td>${dotw("", '<span class="muted">Waits, until 25 Dec</span>').replace('class="d "', 'class="d off"')}</td><td></td><td class="num">${btn("Withdraw", "sm ghost")}</td></tr>
    <tr><td><span class="mem"><span class="avatar lg">${I("Mail", "icon")}</span><span class="two"><b>joost@example.com</b><span>Sent by Sam Jansen on 8 Dec</span></span></span></td><td>${roleTag("Member")}</td><td>${ring('<span class="muted">Ran out on 15 Dec</span>')}</td><td></td><td class="num">${btn("Send again", "sm")}</td></tr>` : "";
  const body = onlyYou ? `<tr class="group"><td colspan="5">Members <span class="n">1</span></td></tr>${mrow(rows[0])}`
    : `<tr class="group"><td colspan="5">Members <span class="n">4</span></td></tr>${rows.map(mrow).join("")}<tr class="group"><td colspan="5">Viewers <span class="n">1</span></td></tr>${viewer}${invites}`;
  return `<div class="content"><table class="grid tall"><thead><tr><th style="width:38%">Name</th><th style="width:14%">Role</th><th style="width:20%">Computers</th><th style="width:12%">Joined</th><th class="num"></th></tr></thead><tbody>${body}</tbody></table>
    ${onlyYou ? `<div class="page-pad" style="padding:28px 24px;max-width:560px"><p class="muted" style="margin:0 0 12px">Only you so far. Invite the people you work with: each gets an email with a link, and signs in with a Hersir Cloud account of their own.</p>${btn("Invite", "primary", "UserPlus")}</div>` : ""}</div>
    <div class="tablefoot"><span>${onlyYou ? "1 of 5 seats used" : "4 of 5 seats used"} · ${onlyYou ? "0" : "1"} of 10 free viewers · Hersir Team, yearly</span>${admin ? "<a class=\"link\">Plan and seats</a>" : ""}</div>`;
}
const roleMenu = `<div class="pop" style="left:694px;top:286px;width:340px;text-align:left">
  <div class="pop-label">Role</div>
  <button class="opt"><span class="two">Owner<small>Everything, also the plan, the seats and deleting Yotech. There can be several.</small></span></button>
  <button class="opt"><span class="two">Admin<small>Invites people, changes roles, removes members, reads the audit log.</small></span></button>
  <button class="opt on"><span class="two">Member<small>Makes, moves and comments on cards, takes them on their computer, shares projects.</small></span><span class="end">${I("Check", "icon tick")}</span></button>
  <button class="opt"><span class="two">Viewer<small>Reads the boards, cards and comments. Free, up to 10.</small></span></button>
  <div class="sep"></div>
  <button class="opt" style="color:var(--danger)">${I("UserMinus")}<span>Remove from Yotech</span></button>
</div>`;
const membersTop = (admin = true) => topbar('<b>Members</b><span class="faint">5</span>', admin ? btn("Invite", "primary", "UserPlus") : "");
const members = (o = {}) => app({ side: wsSide("members", { role: o.admin === false ? "member" : "owner" }), page: membersTop(o.admin !== false) + membersTable(o), over: (o.menuFor ? roleMenu : "") + (o.over ?? "") });
function membersMemberView() {
  const page = membersTop(false) + membersTable({ admin: false }).replace('<div class="tablefoot">', '<div class="tablefoot"><span>Only owners and admins invite people and change roles: Sam Jansen and Ana Ruiz.</span><span style="margin-left:auto"></span>');
  return app({ side: wsSide("members", { role: "member" }), page });
}

// ---- invite ----
const emails = (list, bad = "") => `<div class="input" style="height:auto;min-height:38px;display:flex;flex-wrap:wrap;gap:6px;align-items:center;padding:6px 8px">${list.map((e) => `<span class="label-pill"${e === bad ? ' style="border-color:var(--danger);color:var(--danger)"' : ""}>${e}${I("X", "icon sm")}</span>`).join("")}<span class="faint" style="font-size:12.5px">Add an email</span></div>`;
const roleOpts = (on) => `<div class="role-opts">${[
  ["Member", "Makes, moves and comments on cards, and takes them on their own computer. Uses a seat."],
  ["Admin", "A member who also invites people, changes roles and reads the audit log. Uses a seat."],
  ["Viewer", "Reads the boards, cards and comments. Free, up to 10."],
].map(([r, t]) => `<div class="role-opt${r === on ? " on" : ""}"><span class="radio"></span><div><b>${r}</b><span>${t}</span></div></div>`).join("")}</div>`;
function invite({ list = ["cas@kade.example"], role = "Viewer", err = "", fieldErr = "", bad = "" } = {}) {
  const seats = role === "Viewer" ? "Viewers need no seat: 9 of 10 free viewers left." : `${list.length === 1 ? "Uses 1" : `Uses ${list.length}`} of the 1 seat left.`;
  return ask(`<h2>Invite people to Yotech</h2>
    <div class="fld"><label>Emails</label>${emails(list, bad)}${fieldErr ? `<span class="error">${fieldErr}</span>` : '<span class="hint">One or more. Each gets an email with a link that works once, for 7 days.</span>'}</div>
    <div class="fld"><span class="lab">Role</span>${roleOpts(role)}</div>
    ${err ? `<div class="error-line">${err}</div>` : `<div class="note">${I("Armchair")}<span>${seats}</span></div>`}
    <div class="note">${I("ScrollText")}<span>The email says that Yotech keeps an audit log of what its members do.</span></div>
    ${acts(btn("Cancel", "ghost"), err ? btn("Plan and seats", "") : "", `<button class="btn primary"${err || fieldErr ? " disabled" : ""}>Send ${list.length > 1 ? `${list.length} invites` : "invite"}</button>`)}`, "wide");
}

// ---- roles, remove and leave (with the code) ----
const badCode = '<span class="error">That code didn\'t work. Codes change every 30 seconds: type the one it shows now.</span>';
const roleCode = (bad = false) => ask(`<h2>Make Ben Smit an admin?</h2>
  <p>Admins invite people, change roles, remove members and read the audit log. Ben keeps the same seat.</p>
  <div class="fld"><label>Your authenticator's code</label>${code6(bad ? "481193" : "4811", bad)}${bad ? badCode : '<span class="hint">Changing a role asks for it, so a stolen sign-in alone can\'t.</span>'}</div>
  ${acts(btn("Cancel", "ghost"), `<button class="btn primary"${bad ? "" : " disabled"}>Change role</button>`)}`);
const removeAsk = (bad = false) => ask(`<h2>Remove Ben Smit from Yotech?</h2>
  <ul class="what"><li>Ben can't open Yotech's projects any more: not here, not on Ben's computers.</li>
  <li>Ben's MacBook deletes its copies of them at its next contact. Ben's branches and worktrees stay there.</li>
  <li>What is already on Ben's disk can't be pulled back.</li></ul>
  <div class="fld"><span class="lab">Ben's 3 cards</span><div class="role-opts">
    <div class="role-opt on"><span class="radio"></span><div><b>Give them to <button class="role" style="margin-left:4px">Ana Ruiz${I("ChevronDown")}</button></b><span>GFW-7, KADE-3 and KADE-6. Each waits for Ana's Take.</span></div></div>
    <div class="role-opt"><span class="radio"></span><div><b>Unassign them</b><span>They wait on the board for someone to take them.</span></div></div></div></div>
  <div class="fld"><label>Your authenticator's code</label>${code6(bad ? "730218" : "", bad)}${bad ? badCode : ""}</div>
  ${acts(btn("Cancel", "ghost"), `<button class="btn danger${bad ? "" : ""}">Remove Ben</button>`)}`, "wide");
const leaveAsk = ask(`<h2>Leave Yotech?</h2>
  <p>You can't open its projects any more. Your computers delete their copies of them; your branches and worktrees stay. Your own projects aren't touched, and your seat is free for someone else.</p>
  ${acts(btn("Cancel", "ghost"), btn("Leave Yotech", "danger"))}`);
const leaveLast = ask(`<h2>You're Yotech's only owner</h2>
  <p>Make another member an owner first, then leave. Or delete Yotech, at the end of Plan and seats.</p>
  ${acts(btn("Close", "ghost"), btn("Members", ""))}`);

// ---- the audit log ----
const auditRows = [
  ["18 Dec 14:02", P.ana, "PC", "removed a member", "Joost Visser", "81.204.12.7"],
  ["18 Dec 13:41", P.ben, "MacBook", "started a run", '<span class="mono">GFW-7</span> · Frontend Agent · Claude Code', "85.146.3.22"],
  ["18 Dec 13:40", P.ben, "MacBook", "took a card", '<span class="mono">GFW-7</span>', "85.146.3.22"],
  ["18 Dec 11:15", P.sam, "Chrome", "changed a role", "Ben Smit: Viewer to Member", "62.45.190.4"],
  ["18 Dec 10:02", P.ana, "PC", "shared a project", '<span class="mono">GFW</span>, from PC', "81.204.12.7"],
  ["17 Dec 17:30", P.sam, "Chrome", "sent an invite", "cas@kade.example · Viewer", "62.45.190.4"],
  ["17 Dec 16:12", P.lotte, "Safari", "accepted an invite", "Member", "31.21.77.150"],
  ["17 Dec 15:00", P.ben, "MacBook", "opened the workspace", "on MacBook", "85.146.3.22"],
  ["17 Dec 09:44", null, "", "a claim ran out", '<span class="mono">KADE-2</span> · Ana Ruiz on PC', ""],
  ["16 Dec 18:20", P.sam, "Chrome", "exported the audit log", "16 Nov to 16 Dec", "62.45.190.4"],
  ["16 Dec 12:01", P.ana, "PC", "deleted a comment", '<span class="mono">GFW-3</span>', "81.204.12.7"],
  ["15 Dec 09:00", P.sam, "Chrome", "changed the seats", "4 to 5", "62.45.190.4"],
];
const filterBtn = (t) => `<button class="btn ghost fold">${t}${I("ChevronDown")}</button>`;
function audit({ bad = false, empty = false, over = "" } = {}) {
  const rows = empty ? "" : auditRows.map(([at, p, comp, what, on, ip]) => `<tr><td><span class="muted">${at}</span></td><td>${p ? `<span class="who">${av(p, "sm")}${p.name}<span class="faint">· ${comp}</span></span>` : '<span class="faint">Hersir Cloud</span>'}</td><td>${what}</td><td>${on}</td><td><span class="mono faint">${ip}</span></td></tr>`).join("");
  const filters = empty ? [filterBtn("Last 7 days"), filterBtn("Ben Smit"), filterBtn("Comments deleted")] : [filterBtn("Last 30 days"), filterBtn("Everyone"), filterBtn("All events")];
  const page = topbar('<b>Audit log</b>', btn("Export CSV", "", "Download"), "board-top").replace('<div class="actions">', `${filters.join("")}<div class="actions" style="margin-left:auto">`)
    + (bad ? `<div class="error-banner">${I("ShieldAlert")}<span style="flex:1">Yotech's audit log changed after this browser saw it on 12 Dec: events before 12 Dec 18:00 aren't what they were. Tell YoTech at security@hersir.dev.</span>${btn("Copy the details", "sm", "Copy")}</div>` : "")
    + `<div class="content"><table class="grid"><thead><tr><th style="width:12%">When</th><th style="width:22%">Who</th><th style="width:18%">What</th><th>On</th><th style="width:12%">IP address</th></tr></thead><tbody>${rows}</tbody></table>
    ${empty ? '<div class="page-pad" style="padding:28px 24px"><p class="muted" style="margin:0">No events match. Try a longer time, or everyone.</p></div>' : ""}</div>
    <div class="tablefoot">${bad ? dotw("fail", "The check failed on 18 Dec 14:02") : empty ? "<span>0 events</span>" : dotw("ok", "4,812 events, checked up to 18 Dec 14:02")}<span>Kept a year. IP addresses are cleared after 30 days.</span></div>`;
  return app({ side: wsSide("audit"), page, over });
}
function auditNoAccess() {
  const page = topbar("<b>Audit log</b>") + `<div class="content host-only">${I("ScrollText")}<p>Only Yotech's owners and admins see its audit log. Ask Sam Jansen or Ana Ruiz for the events about you.</p></div>`;
  return app({ side: wsSide("audit", { role: "member" }).replace("</a></div></div><div class=\"side-foot\">", `</a>${nav("ScrollText", "Audit log", { on: true })}</div></div><div class="side-foot">`), page });
}
const exportAsk = (bad = false) => ask(`<h2>Export the audit log</h2>
  <p>A CSV of every event in the dates you pick. The export shows in the audit log too.</p>
  <div class="two-cols" style="margin-top:14px"><div class="fld" style="margin:0"><label>From</label><input class="input" value="16 Nov 2026"></div><div class="fld" style="margin:0"><label>To</label><input class="input" value="18 Dec 2026"></div></div>
  <p class="faint" style="margin-top:8px">4,812 events.</p>
  <div class="fld"><label>Your authenticator's code</label>${code6(bad ? "112358" : "", bad)}${bad ? badCode : '<span class="hint">An export asks for it, so a stolen sign-in alone can\'t take the log.</span>'}</div>
  ${acts(btn("Cancel", "ghost"), btn("Export CSV", "primary", "Download"))}`);

// ---- plan and seats ----
const planRow = (k, sub, end) => `<div class="ws-row"><div class="grow"><b>${k}</b><span>${sub}</span></div><div class="end">${end}</div></div>`;
function planPage(kind, over = "") {
  let body;
  if (kind === "none") body = `<h1>Plan and seats</h1><p class="lead">Members need a seat. Viewers are free, up to 10.</p>
    <div class="ws-sec"><h2>Hersir Team</h2><div class="ws-rows">
      ${planRow("How often", "Yearly is €10 a seat a month, €120 a seat a year. Monthly is €12 a seat a month.", '<div class="seg view-seg"><button aria-pressed="true">Yearly</button><button aria-pressed="false">Monthly</button></div>')}
      ${planRow("Seats", "At least 2. One for each owner, admin and member; you can add more later.", '<div class="stepper"><button>−</button><b>4</b><button>+</button></div>')}
      ${planRow("A seat includes", "Hersir Personal for that member: Cloud Backup, 25 GB a seat shared by the workspace, and Hersir on their other computers and phone.", "")}
      ${planRow("Total", "Without VAT. Stripe asks for your VAT number; a business in the EU outside Spain is reverse-charged.", '<b style="font-size:16px;color:var(--text)">€480 a year</b>')}
    </div>
    <div style="display:flex;align-items:center;gap:12px;margin-top:20px">${btn("Continue to payment", "primary")}<span class="faint" style="font-size:12.5px">Stripe's page opens; you come back here after.</span></div></div>`;
  else {
    const state = kind === "failed" ? dotw("fail", "Payment failed") : kind === "lapsed" ? ring("Ended") : dotw("ok", "Active");
    const banner = kind === "failed" ? `<div class="notice fail" style="margin-bottom:20px">${I("CircleAlert")}<div class="grow"><b>Stripe couldn't take the payment on 15 December</b><span>It tries again on 18, 21 and 25 December. If it still fails, Yotech's boards turn read-only for everyone.</span></div><div class="acts">${btn("Manage billing", "sm", "ExternalLink")}</div></div>`
      : kind === "lapsed" ? `<div class="notice" style="margin-bottom:20px">${I("Lock")}<div class="grow"><b>Yotech's plan ended on 25 December 2026</b><span>Its boards are read-only for everyone until 23 February 2027. Then its shared projects are deleted from Hersir Cloud; every member's copy and own projects stay.</span></div><div class="acts">${btn("Pick a plan", "primary sm")}</div></div>` : "";
    body = `<h1>Plan and seats</h1><p class="lead">Members need a seat. Viewers are free, up to 10.</p>${banner}
    <div class="ws-sec"><h2>Plan</h2><div class="ws-rows">
      ${planRow("Hersir Team, yearly", kind === "lapsed" ? "Ended on 25 December 2026." : "€10 a seat a month, billed yearly, without VAT. Renews on 15 December 2027.", state)}
      ${planRow("Seats", "5 seats, 4 used. Viewers: 1 of 10 free.", kind === "lapsed" ? "" : btn("Change seats", "sm"))}
      ${planRow("Billing", "Payment method, invoices, VAT number and cancelling are on Stripe's page; you come back here after.", btn("Manage billing", "sm", "ExternalLink"))}
    </div></div>
    <div class="ws-sec"><h2>Invoices <span class="faint">The latest three. Every invoice is on Stripe's page.</span></h2><div class="ws-rows">
      ${planRow("15 December 2026", "Hersir Team, 5 seats, a year · €600.00 · " + (kind === "failed" ? '<span style="color:var(--danger)">Not paid</span>' : "Paid"), '<a class="link" style="color:var(--accent)">Invoice ' + I("ExternalLink", "icon sm") + "</a>")}
      ${planRow("15 November 2026", "Hersir Team, 4 seats, a month · €48.00 · Paid", '<a class="link" style="color:var(--accent)">Invoice ' + I("ExternalLink", "icon sm") + "</a>")}
    </div></div>
    <div class="ws-sec"><h2>Delete Yotech</h2><div class="ws-rows">${planRow("Delete the workspace", "Ends the plan and deletes its shared projects from Hersir Cloud. Every member's own copy and projects stay on their computers.", btn("Delete Yotech", "danger sm"))}</div></div>`;
  }
  const page = topbar("<b>Plan and seats</b>") + `<div class="ws-page"><div class="ws-col">${body}</div></div>`;
  return app({ side: wsSide("plan"), page, over });
}
const seatsAsk = ask(`<h2>Change seats</h2>
  <div class="fld"><span class="lab">Seats</span><div style="display:flex;align-items:center;gap:12px"><div class="stepper"><button>−</button><b>6</b><button>+</button></div><span class="muted" style="font-size:12.5px">4 in use, so at least 4.</span></div></div>
  <p style="margin-top:14px">From today: 6 seats, €720 a year without VAT. Stripe charges the added seat for the rest of this year now, about €119.</p>
  ${acts(btn("Cancel", "ghost"), btn("Change seats", "primary"))}`);
const deleteAsk = ask(`<h2>Delete Yotech?</h2>
  <ul class="what"><li>Its plan ends and its 2 shared projects are deleted from Hersir Cloud.</li><li>Its 4 other members can't open them any more. Each member's own copy and own projects stay on their computers.</li><li>Its audit log is deleted after a year, as it would have been.</li></ul>
  <div class="fld"><label>Type Yotech to go on</label><input class="input" value="Yotech"></div>
  <div class="fld"><label>Your authenticator's code</label>${code6("")}</div>
  ${acts(btn("Cancel", "ghost"), btn("Delete Yotech", "danger"))}`, "wide");

// ---- the account, as it moves (the Settings window of HT-132's AC1 and PB2) ----
function settingsWin(on, body, saveBtn = "") {
  const it = (l) => `<a class="nav-item sw-item${l === on ? " on" : ""}"><span>${l}</span></a>`;
  return `<div class="sw-scrim"><div class="sw"><header class="sw-top"><h2>Settings</h2><button class="btn ghost icon-only">${I("X")}</button></header><div class="sw-split">
    <nav class="sw-side"><div class="sw-search">${I("Search")}<input class="input" placeholder="Search"></div>
      <div class="sw-group"><a class="nav-item sw-group-row open">${I("User")}<span>Account</span></a>${it("Account")}${it("Devices")}${it("Plan and billing")}</div>
      <div class="sw-group"><a class="nav-item sw-group-row open">${I("Settings")}<span>Settings</span></a>${it("Appearance")}${it("Notifications")}</div>
      <div class="sw-group"><a class="nav-item sw-group-row dim">${I("ChartColumn")}<span>Usage</span>${later}</a></div></nav>
    <section class="sw-main"><header class="sw-head"><h3 class="sw-title">${on}</h3><div class="actions">${saveBtn}</div></header><div class="sw-body"><div class="page settings-page"><div class="form settings-panel">${body}</div></div></div></section></div></div></div>`;
}
const fsec = (title, text, fields) => `<section class="form-section"><header><h3>${title}</h3>${text ? `<p>${text}</p>` : ""}</header><div class="fields">${fields}</div></section>`;
const field = (label, hint, control) => `<div class="field"><label>${label}</label>${control}${hint ? `<span class="hint">${hint}</span>` : ""}</div>`;
const linkOut = (t, danger = false) => `<a class="link" style="color:var(${danger ? "--danger" : "--accent"});font-size:13.5px">${t} ${I("ExternalLink", "icon sm")}</a>`;
function account() {
  const body = fsec("Profile", "Your Hersir Cloud account. Your computers sign in with it too.",
      field("Name", "", '<input class="input" value="Sam Jansen" style="max-width:260px">') + field("Email", "Signed in with Google.", '<input class="input" value="you@example.com" style="max-width:260px">'))
    + fsec("Workspaces", "The teams you're in. Each one's members, roles and plan are on its own pages.",
      field("Yotech", "Owner · your seat includes Hersir Personal.", btn("Open", "sm"))
      + field("Kade Logistics", "Viewer · free: viewers need no seat.", btn("Leave", "sm ghost")))
    + fsec("Sign-in and security", "These stay on cloud.hersir.dev: the app only links there.",
      field("Password", "", linkOut("Change on cloud.hersir.dev"))
      + field("Delete account", "Deletes your account, your backups and every pairing. Yotech goes too: you're its only owner.", linkOut("Delete on cloud.hersir.dev", true)));
  return app({ closed: `<button class="tool">${I("PanelLeft")}</button>${switcher("Yotech", "Y")}`, page: topbar(""), over: settingsWin("Account", body, btn("Save", "primary")) });
}
function planBilling() {
  const body = fsec("Plan", "",
      field("Hersir Personal", "Included in your seat in Yotech: Cloud Backup and Hersir on your other devices.", dotw("ok", "Through Yotech"))
      + field("Your own plan", "Hersir Personal, €48 a year, VAT included. Your seat in Yotech already covers it: cancel it on Stripe's page so you don't pay twice.", btn("Manage billing", "sm", "ExternalLink")))
    + fsec("Yotech", "The workspace's plan is on its own page, for its owners.", field("Hersir Team, yearly", "5 seats, 4 used. Renews on 15 December 2027.", btn("Plan and seats", "sm")))
    + fsec("Invoices", "The latest three. Every invoice is on Stripe's page.",
      field("2 December 2026", "Hersir Personal, a year · €48.00 · Paid", linkOut("Invoice")));
  return app({ closed: `<button class="tool">${I("PanelLeft")}</button>${switcher("Yotech", "Y")}`, page: topbar(""), over: settingsWin("Plan and billing", body) });
}

// ---- cloud.hersir.dev, in the app's look (HT-132 A2) ----
const cloudPage = (inner) => `<div class="inv"><div class="inv-top"><span class="side-mark">${MARK}</span>Hersir Cloud<span class="end">cloud.hersir.dev</span></div><div class="inv-col">${inner}</div></div>`;
const cloudMoved = cloudPage(`<h1>Your account is on app.hersir.dev now</h1>
  <p>Your plan, billing, devices and workspaces moved there. Your password, two-step sign-in and Delete account stay here.</p>
  <div class="acts">${btn("Open app.hersir.dev", "primary", "ExternalLink")}</div>
  <div class="rows"><div><span class="k">Password</span><a class="link" style="color:var(--accent)">Change password</a></div><div><span class="k">Two-step sign-in</span><a class="link" style="color:var(--accent)">Codes and recovery</a></div><div><span class="k">Delete account</span><a class="link" style="color:var(--danger)">Delete account</a></div></div>`);
const cloudDelete = cloudPage(`<h1>Delete your account?</h1>
  <p>This deletes your account, your Cloud Backup copies and every pairing. It can't be undone.</p>
  <div class="notice fail" style="margin-top:16px">${I("CircleAlert")}<div class="grow"><b>Yotech is deleted too</b><span>You're its only owner. Its 2 shared projects go from Hersir Cloud for its 4 other members. To keep it, make another member an owner first, on Yotech's Members page.</span></div></div>
  <div class="notice" style="margin-top:8px">${I("LogOut")}<div class="grow"><b>You leave Kade Logistics</b><span>Its owners keep it as it is.</span></div></div>
  <div class="rows" style="border:0"><div style="flex-direction:column;gap:6px;border:0"><label style="font-weight:600">Password</label><input class="input" type="password" value="••••••••••"></div><div style="flex-direction:column;gap:6px;border:0"><label style="font-weight:600">Your authenticator's code</label>${code6("")}</div></div>
  <div class="acts">${btn("Cancel", "ghost")}${btn("Delete account", "danger")}</div>`);

// ---- accept an invite (/invite#t=…), on the first-start frame ----
const invPage = (inner, who = "") => `<div class="inv"><div class="inv-top"><span class="side-mark">${MARK}</span>Hersir<span class="end">${who}</span></div><div class="inv-col">${inner}</div></div>`;
const yMark = '<span class="big-mark">Y</span>';
const accept = {
  out: invPage(`${yMark}<h1>Ana Ruiz invited you to Yotech</h1>
    <p>Yotech shares its projects' boards in Hersir. You'd join as a <b>member</b>: make, move and comment on cards, and take them on your own computer.</p>
    <p>Sign in or make an account with <b>cas@kade.example</b>, the address this invite went to. You sign in on cloud.hersir.dev and come back here.</p>
    <div class="acts">${btn("Continue with Google", "google")}${btn("Continue with email", "")}</div>
    <p class="small" style="margin-top:20px">The invite works once, until 25 December.</p>`),
  in: invPage(`${yMark}<h1>Join Yotech?</h1>
    <p>Ana Ruiz invited you as a member.</p>
    <div class="rows"><div><span class="k">You can</span><span>See its shared projects, make, move and comment on cards, and take them on your own computer, where your own agents run them.</span></div>
    <div><span class="k">Its owners see</span><span>Your name, your email, and the names of the computers you open Yotech on.</span></div>
    <div><span class="k">Its audit log keeps</span><span>What you do in Yotech, when, and from which computer, for a year. Not the text of cards or comments.</span></div></div>
    <div class="acts">${btn("Join Yotech", "primary")}${btn("Not now", "ghost")}</div>
    <p class="small" style="margin-top:20px">Signed in as cas@kade.example · <a class="link" style="color:var(--accent)">Not you?</a></p>`, "cas@kade.example"),
  joined: invPage(`${yMark}<h1>You're in Yotech</h1>
    <p>Its shared projects' boards are here, on app.hersir.dev. To work on its cards with your own agents, open Yotech in Hersir on your computer: Settings, Hersir Cloud, Workspaces.</p>
    <div class="acts">${btn("Open Yotech", "primary")}${btn("Get Hersir for your computer", "", "ExternalLink")}</div>`, "cas@kade.example"),
  ranOut: invPage(`${yMark}<h1>This invite ran out</h1>
    <p>Invites work for 7 days, and this one ended on 25 December. Ask Ana Ruiz for a new one.</p>
    <div class="acts">${btn("Open app.hersir.dev", "")}</div>`, "cas@kade.example"),
  used: invPage(`${yMark}<h1>This invite can't be used any more</h1>
    <p>It was used already, or Ana Ruiz withdrew it. If you joined, Yotech is in your switcher.</p>
    <div class="acts">${btn("Open app.hersir.dev", "")}</div>`, "cas@kade.example"),
  wrong: invPage(`${yMark}<h1>This invite is for another account</h1>
    <p>It went to <b>cas@kade.example</b>, and you're signed in as <b>you@example.com</b>. Sign in with the invite's address, or ask Ana Ruiz to invite you@example.com.</p>
    <div class="acts">${btn("Sign in as cas@kade.example", "primary")}${btn("Not now", "ghost")}</div>`, "you@example.com"),
  noSeat: invPage(`${yMark}<h1>Yotech has no free seat</h1>
    <p>Ana Ruiz invited you as a member, and every seat is taken. We told Ana; once there's a seat, this page lets you in. The invite holds until 25 December.</p>
    <div class="acts">${btn("Try again", "")}</div>`, "cas@kade.example"),
};

// ---- the read-only board and card (phase 2) ----
const live = (t) => `<span class="live-tag"><span class="pulse"></span>${t}</span>`;
const by = (p) => av(p, "sm");
function boardPage({ banner = "" } = {}) {
  const cols = [
    col("Backlog", "ring", 1, [], { rail: true }),
    col("To do", "ring", 3, [
      card({ id: "GFW-3", title: "Postcode and house number lookup on checkout", labels: ["frontend"] }),
      card({ id: "GFW-5", title: "Wishlist: save a bike for later", labels: ["frontend"], badge: by(P.lotte) }),
      card({ id: "GFW-9", title: "Order mail: show the delivery window", p: "low", labels: ["backend"] }),
    ]),
    col("In progress", "work", 2, [
      card({ id: "GFW-7", title: "Wishlist: share a list by link", p: "high", labels: ["frontend"], badge: by(P.ben), tail: live("Frontend for Ben") }),
      card({ id: "KADE-1", title: "Export invoices as CSV from the portal", p: "high", labels: ["backend"], badge: by(P.ana), tail: live("Backend for Ana") }),
    ]),
    col("Testing", "testing", 1, [card({ id: "KADE-2", title: "Rate limit the public tracking endpoint", labels: ["backend"], badge: by(P.ana) })]),
    col("Review", "review", 2, [
      card({ id: "GFW-2", title: "Product filters: price range slider", p: "low", labels: ["frontend"], badge: by(P.sam), tail: '<span class="pr">#41</span><span class="passed">QA passed</span>' }),
      card({ id: "KADE-3", title: "Filament table: remember column order per user", labels: ["frontend"], badge: by(P.ben), tail: '<span class="pr">#17</span><span class="passed">QA passed</span>' }),
    ]),
    col("Deploy", "deploy", 0, []),
    col("Done", "done", 4, [], { rail: true }),
  ];
  const top = `<div class="topbar board-top"><div class="crumbs"><b>Board</b></div><button class="proj-select"><span class="proj-name">All projects</span>${I("ChevronDown")}</button><div class="seg view-seg"><button aria-pressed="true">Board</button><button aria-pressed="false">List</button></div><div class="board-tools"><input class="input search-input" placeholder="Search ID or title"><button class="btn ghost fold">${I("ListFilter")}Filters</button><button class="btn ghost fold">${I("Users")}Everyone${I("ChevronDown")}</button></div></div>`;
  const foot = `<div style="display:flex;align-items:center;justify-content:center;gap:8px;height:48px;color:var(--text-3);font-size:12.5px">${I("Lock", "icon sm")}Read-only for now. Cards change on the computers that share them.</div>`;
  return app({ side: wsSide("tasks"), page: top + banner + `<div class="board-wrap"><div class="board">${cols.join("")}</div></div>` + foot });
}
function cardPage(tab = "comments") {
  const prop = (k, v) => `<div class="prop-row"><span class="k">${k}</span><span class="v">${v}</span></div>`;
  const tabs = `<div class="tabs"><button class="tab${tab === "comments" ? " on" : ""}" ${tab === "comments" ? 'aria-selected="true"' : ""}>${I("MessageSquare")}Comments<span class="n">2</span></button><button class="tab">${I("Activity")}Activity</button><button class="tab${tab === "runs" ? " on" : ""}" ${tab === "runs" ? 'aria-selected="true"' : ""}>${I("Play")}Runs<span class="n">2</span></button></div>`;
  const comments = `<div class="comment">${av(P.lotte, "lg")}<div class="body"><div class="by"><b>Lotte de Vries</b><span class="faint">9 Dec</span></div><div class="prose"><p>Share the link, not a copy of the list: people open it without an account.</p></div></div></div>
    <div class="comment"><span class="avatar lg agent">FE</span><div class="body"><div class="by"><b>Frontend Agent for Ben Smit</b><span class="faint">13:41</span></div><div class="prose"><p>Started on <code>hersir/gfw-7-share-wishlist</code>. The link opens a read-only list; the owner can turn it off.</p></div></div></div>`;
  const runs = `<div class="ws-rows" style="margin-top:4px">
    <div class="ws-row" style="align-items:flex-start;padding:12px 0"><span class="pulse" style="margin-top:6px"></span><div class="grow"><b>Frontend Agent for Ben Smit · working</b><span>MacBook · Claude Code, Opus 5.5 · since 13:41</span><span>Branch <span class="mono">hersir/gfw-7-share-wishlist</span></span></div><div class="end">12 min</div></div>
    <div class="ws-row" style="align-items:flex-start;padding:12px 0">${st("testing")}<div class="grow"><b>QA Agent for Ana Ruiz · QA failed</b><span>PC · Claude Code, Sonnet 5.5 · 17 Dec, 16:10 to 16:18</span><span style="color:var(--text)">The shared list shows prices without VAT for a visitor who isn't signed in. Sent back with the steps to see it.</span></div><div class="end">8 min</div></div>
    <div class="ws-row" style="align-items:flex-start;padding:12px 0">${st("review")}<div class="grow"><b>Frontend Agent for Ben Smit · ready for testing</b><span>MacBook · Claude Code, Opus 5.5 · 17 Dec, 14:02 to 15:31 · pull request <span class="mono">#44</span> · last commit <span class="mono">3f9c2e1</span></span><span style="color:var(--text)">A Share button on the wishlist makes a link that opens it read-only; turning sharing off ends the link.</span></div><div class="end">89 min</div></div>
  </div><p class="faint" style="font-size:12.5px;margin:10px 0 0">${I("Monitor", "icon sm")} Each run's log, diff and screenshots stay on the computer that ran it.</p>`;
  const page = `<div class="topbar"><div class="crumbs"><a>Tasks</a><span class="sep">/</span><a>Groene Fiets webshop</a><span class="sep">/</span><b class="mono">GFW-7</b></div><div class="actions"><button class="btn ghost sm">${I("Copy")}Copy ID</button></div></div>
  <div class="task-page"><div class="card-island"><div class="island-head"><div class="tabs task-tabs"><a class="tab on" aria-selected="true">${I("SquareKanban")}Card</a></div></div><div class="split"><div class="doc"><div class="doc-in">
    <div class="task-head">${st("in_progress")}${pri("high")}<span class="id">GFW-7</span><a class="proj"><span class="dot" style="width:8px;height:8px;border-radius:50%;background:${PROJ.gfw.color}"></span>Groene Fiets webshop</a></div>
    <div class="title-input" style="border:0;background:none;padding:0;font-size:22px;font-weight:700;margin:6px 0 10px">Wishlist: share a list by link</div>
    <p class="wrote">Written by Lotte de Vries on 9 Dec · changed by Ben Smit 2 h ago</p>
    <section class="block md-block"><div class="block-head"><h3>Description</h3></div><div class="prose"><p>A visitor who saved bikes can share the list with someone else. The link opens the list without an account.</p></div></section>
    <section class="block md-block"><div class="block-head"><h3>Acceptance criteria</h3><span class="faint">QA checks these one by one</span></div><div class="prose"><ul class="contains-task-list"><li class="task-list-item"><input type="checkbox" checked> The list has a Share button that copies a link</li><li class="task-list-item"><input type="checkbox"> The link shows the list read-only, with prices as a visitor sees them</li></ul></div></section>
    <section class="run-card"><div class="run-head"><span class="title">Agent run</span></div><div class="run-summary"><div class="claim"><span class="pulse"></span><div class="grow"><b style="font-weight:500">Frontend Agent for Ben Smit is working · 12 min</b><span>Taken by Ben Smit on MacBook · Claude Code, Opus 5.5</span></div></div>
    <p class="faint" style="font-size:12.5px;margin:10px 0 0;display:flex;gap:8px;align-items:center">${I("Monitor", "icon sm")}The run's log, the worktree and the editor are on Ben's MacBook.</p></div></section>
    ${tabs}${tab === "runs" ? runs : comments}
  </div></div>
  <aside class="props"><div class="props-head">Properties</div><div class="props-body">
    ${prop("Status", `${st("in_progress")}In progress`)}${prop("Priority", `${pri("high")}High`)}
    ${prop("Labels", '<span class="label-pill"><span class="dot" style="background:var(--c-blue)"></span>frontend</span>')}
    ${prop("Assignee", `<span class="who">${av(P.ben, "sm")}Ben Smit</span>`)}
    ${prop("Taken by", "Ben Smit on MacBook")}
    ${prop("Project", `<span class="dot" style="background:${PROJ.gfw.color}"></span>Groene Fiets webshop`)}
    ${prop("Branch", '<span class="mono" style="font-size:12px">hersir/gfw-7-share-wishlist</span>')}
    <div class="props-sep"></div>${prop("Created", "9 Dec 2026 by Lotte de Vries")}${prop("Updated", "2h ago")}
  </div></aside></div></div></div>`;
  return app({ side: wsSide("tasks"), page });
}
const lapsedBanner = `<div class="notice" style="margin:0 12px 10px">${I("Lock")}<div class="grow"><b>Yotech's plan ended</b><span>Its boards are read-only for everyone until 23 February 2027. Sam Jansen can pick a plan again.</span></div></div>`;

// ---- the screens ----
const s = (id, title, html, w = W, h = H) => ({ id, title, w, h, html });
export const WEB = [
  s("TW01", "TW01 Switcher: your computers, workspaces, Make a workspace", overview({ over: switcherMenu("Yotech") })),
  s("TW02", "TW02 Make a workspace", overviewNew(makeAsk)),
  s("TW03", "TW03 Overview, a new workspace", overviewNew()),
  s("TW04", "TW04 Overview, owner", overview()),
  s("TW05", "TW05 Overview, as a viewer", overviewViewer()),
  s("TW06", "TW06 Members, owner", members()),
  s("TW07", "TW07 Members, a role picked (roles)", members({ menuFor: P.ben })),
  s("TW08", "TW08 Members, as a member", membersMemberView()),
  s("TW09", "TW09 Members, only you", members({ onlyYou: true })),
  s("TW10", "TW10 Invite people", members({ over: invite() })),
  s("TW11", "TW11 Invite, no free seat", members({ over: invite({ list: ["cas@kade.example", "noor@kade.example"], role: "Member", err: "2 members need 2 seats, and 1 is left. Add a seat in Plan and seats, or invite them as viewers." }) })),
  s("TW12", "TW12 Invite, already in Yotech", members({ over: invite({ list: ["ben.smit@example.com"], role: "Member", fieldErr: "ben.smit@example.com is in Yotech already.", bad: "ben.smit@example.com" }) })),
  s("TW13", "TW13 Change a role, with the code", members({ over: roleCode() })),
  s("TW14", "TW14 Change a role, wrong code", members({ over: roleCode(true) })),
  s("TW15", "TW15 Remove a member, with the code", members({ over: removeAsk() })),
  s("TW16", "TW16 Remove a member, wrong code", members({ over: removeAsk(true) })),
  s("TW17", "TW17 Leave the workspace", members({ admin: false, over: leaveAsk })),
  s("TW18", "TW18 Leave, the only owner", members({ over: leaveLast })),
  s("TW19", "TW19 Audit log", audit()),
  s("TW20", "TW20 Audit log, the check failed", audit({ bad: true })),
  s("TW21", "TW21 Audit log, nothing matches", audit({ empty: true })),
  s("TW22", "TW22 Audit log, as a member", auditNoAccess()),
  s("TW23", "TW23 Export the audit log, with the code", audit({ over: exportAsk() })),
  s("TW24", "TW24 Export, wrong code", audit({ over: exportAsk(true) })),
  s("TW25", "TW25 Plan and seats, no plan", planPage("none")),
  s("TW26", "TW26 Plan and seats, active", planPage("active")),
  s("TW27", "TW27 Change seats", planPage("active", seatsAsk)),
  s("TW28", "TW28 Plan and seats, payment failed", planPage("failed")),
  s("TW29", "TW29 Plan and seats, ended: read-only", planPage("lapsed")),
  s("TW30", "TW30 Delete the workspace", planPage("active", deleteAsk)),
  s("TW31", "TW31 Accept an invite, signed out", accept.out),
  s("TW32", "TW32 Accept an invite, signed in", accept.in),
  s("TW33", "TW33 Accept an invite, joined", accept.joined),
  s("TW34", "TW34 Invite ran out", accept.ranOut),
  s("TW35", "TW35 Invite used or withdrawn", accept.used),
  s("TW36", "TW36 Invite for another account", accept.wrong),
  s("TW37", "TW37 Invite, no free seat", accept.noSeat),
  s("TW38", "TW38 Account, with workspaces", account()),
  s("TW39", "TW39 Plan and billing, a seat includes Personal", planBilling()),
  s("TW40", "TW40 cloud.hersir.dev: your account moved", cloudMoved),
  s("TW41", "TW41 cloud.hersir.dev: Delete account, with workspaces", cloudDelete),
  s("TW42", "TW42 Board, read-only, a workspace's projects", boardPage()),
  s("TW43", "TW43 Board, read-only after the plan ended", boardPage({ banner: lapsedBanner })),
  s("TW44", "TW44 A shared card, read-only", cardPage()),
  s("TW45", "TW45 A shared card, its runs' summaries", cardPage("runs")),
  s("TW46", "TW46 Members at 1280", members(), 1280, 800),
  s("TW47", "TW47 Audit log at 1280", audit(), 1280, 800),
];
