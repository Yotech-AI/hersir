// HT-134: Teams on the phone, in HT-129's look (design/pwa-2/README.md, The look: hersir.dev's colours, Inter and Geist
// Mono, 1.5 px icons, 8 px dots, pill buttons): the members list, an invite's accept page, and the read-only board.
import { I, P, MARK } from "./lib.mjs";

// HT-129's colour table, dark and light (`live` and `live-soft` are the app's own).
export const PHONE_CSS = `
.ph { --page:#0f1114; --raised:#1a1e23; --raised-2:#23282e; --float:#23282e; --line:#ffffff1f; --text:#f5f5f2; --text-2:#b4bac0;
  --text-3:#8a9096; --accent:#2563eb; --accent-text:#93b4fb; --on-accent:#fff; --needs:#e0a352; --live:#2fd3c6; --success:#7cc8a4; --danger:#f08b80; }
.ph[data-theme="light"] { --page:#fff; --raised:#f7f7f1; --raised-2:#e9e7e1; --float:#fff; --line:#1316191a; --text:#131619; --text-2:#4d545b;
  --text-3:#6b7178; --accent-text:#2563eb; --needs:#9a5800; --live:#0b7d73; --success:#187a4b; --danger:#b42d29; }
.ph { display: flex; flex-direction: column; background: var(--page); color: var(--text); font-family: Inter, system-ui, sans-serif; font-size: 16px; line-height: 1.5; letter-spacing: -.008em; }
.ph .icon { width: 20px; height: 20px; stroke-width: 1.5; }
.ph .sbar { display: flex; justify-content: space-between; align-items: center; height: 44px; padding: 0 24px; font-weight: 600; font-size: 16px; }
.ph .sbar .bat { display: inline-flex; gap: 6px; align-items: center; }
.ph .sbar .bat i { display: inline-block; width: 24px; height: 11px; border: 1.5px solid var(--text); border-radius: 3px; }
.ph .bar { display: flex; align-items: center; height: 48px; padding: 0 12px; gap: 8px; }
.ph .bar .icon { width: 22px; height: 22px; }
.ph .bar .ttl { flex: 1; text-align: center; font-weight: 600; display: inline-flex; justify-content: center; align-items: center; gap: 4px; }
.ph .bar .ttl .icon { width: 18px; height: 18px; color: var(--text-3); }
.ph .bar .ph-side { width: 64px; display: inline-flex; color: var(--text); }
.ph .bar .ph-side.r { justify-content: flex-end; color: var(--accent-text); font-weight: 600; font-size: 16px; }
.ph .tabs-ph { display: flex; gap: 6px; padding: 6px 12px 8px; overflow: hidden; white-space: nowrap; }
.ph .tabs-ph span { padding: 6px 12px; border-radius: 999px; font-size: 14px; font-weight: 500; color: var(--text-2); }
.ph .tabs-ph span.on { background: var(--raised-2); color: var(--text); }
.ph .tabs-ph b { font-weight: 500; color: var(--text-3); margin-left: 4px; }
.ph .body { flex: 1; overflow: hidden; padding: 0 16px; }
.ph .row { padding: 12px 0; border-bottom: 1px solid var(--line); }
.ph .row .id { font-family: "Geist Mono", ui-monospace, monospace; font-size: 13px; color: var(--text-3); letter-spacing: .04em; }
.ph .row .t { font-size: 16px; }
.ph .row .m { display: flex; align-items: center; gap: 8px; font-size: 14px; color: var(--text-2); font-weight: 500; }
.ph .dt { width: 8px; height: 8px; border-radius: 50%; flex: none; }
.ph .dt.live { background: var(--live); } .ph .dt.ok { background: var(--success); } .ph .dt.off { border: 1.5px solid var(--text-3); width: 8px; height: 8px; box-sizing: border-box; }
.ph .grp { margin: 20px 0 8px; font-size: 14px; font-weight: 500; color: var(--text-2); }
.ph .box { background: var(--raised); border-radius: 16px; padding: 0 16px; }
.ph .box .row:last-child { border-bottom: 0; }
.ph .mrow { display: flex; align-items: center; gap: 12px; padding: 12px 0; border-bottom: 1px solid var(--line); }
.ph .mrow:last-child { border-bottom: 0; }
.ph .av { display: inline-grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: var(--raised-2); color: var(--text-2); font-size: 13px; font-weight: 600; flex: none; }
.ph .mrow .g { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.ph .mrow .g small { font-size: 14px; color: var(--text-2); font-weight: 500; }
.ph .chip { font-size: 13px; font-weight: 500; color: var(--text-2); border: 1px solid var(--line); border-radius: 999px; padding: 2px 10px; }
.ph .foot-line { padding: 10px 24px; text-align: center; font-size: 14px; color: var(--text-2); }
.ph .places { display: flex; justify-content: center; gap: 24px; height: 52px; align-items: center; }
.ph .places span { display: inline-grid; place-items: center; width: 72px; height: 40px; border-radius: 999px; color: var(--text); }
.ph .places span.on { background: var(--raised-2); }
.ph .places .icon { width: 22px; height: 22px; }
.ph .home { height: 34px; display: grid; place-items: center; } .ph .home i { width: 134px; height: 5px; border-radius: 3px; background: var(--text); }
.ph .hero { padding: 24px 24px 0; flex: 1; }
.ph .hero .mk { display: inline-grid; place-items: center; width: 48px; height: 48px; border-radius: 16px; background: var(--raised); font-weight: 700; font-size: 20px; color: var(--text-2); }
.ph .hero h1 { margin: 20px 0 8px; font-size: 28px; line-height: 1.18; font-weight: 600; letter-spacing: -.02em; }
.ph .hero p { margin: 0 0 12px; color: var(--text-2); font-size: 16px; }
.ph .hero .box { margin-top: 16px; }
.ph .hero .box .row { font-size: 14px; color: var(--text-2); }
.ph .hero .box .row b { display: block; color: var(--text); font-weight: 600; font-size: 14px; }
.ph .cta { padding: 0 16px 8px; display: grid; gap: 10px; }
.ph .pill { display: grid; place-items: center; height: 52px; border-radius: 999px; font-weight: 600; font-size: 16px; }
.ph .pill.p { background: var(--accent); color: var(--on-accent); } .ph .pill.s { background: var(--raised); color: var(--text); }
.ph .small { font-size: 14px; color: var(--text-3); text-align: center; padding: 6px 16px 0; }
.ph .logo { display: flex; align-items: center; gap: 8px; padding: 8px 24px 0; font-family: Geist, Inter, sans-serif; font-weight: 700; font-size: 20px; letter-spacing: -.03em; }
.ph .logo svg { width: 22px; height: 22px; color: #2563eb; }
`;

const ico = (n) => I(n, "icon");
const shell = (inner) => `<div class="ph" style="height:100%">${`<div class="sbar"><span>9:41</span><span class="bat">${ico("Signal")}<i></i></span></div>`}${inner}<div class="home"><i></i></div></div>`;
const phAv = (p) => `<span class="av">${p.ini}</span>`;

const members = shell(`<div class="bar"><span class="ph-side">${ico("ChevronLeft")}</span><span class="ttl">Members</span><span class="ph-side r">Invite</span></div>
<div class="body">
  <div class="grp">Yotech · 4 of 5 seats used</div>
  <div class="box">
    <div class="mrow">${phAv(P.sam)}<div class="g">Sam Jansen (you)<small>PC, MacBook</small></div><span class="chip">Owner</span></div>
    <div class="mrow">${phAv(P.ana)}<div class="g">Ana Ruiz<small>PC</small></div><span class="chip">Admin</span></div>
    <div class="mrow">${phAv(P.ben)}<div class="g">Ben Smit<small>MacBook</small></div><span class="chip">Member</span></div>
    <div class="mrow">${phAv(P.lotte)}<div class="g">Lotte de Vries<small>No computer yet</small></div><span class="chip">Member</span></div>
  </div>
  <div class="grp">Viewers · 1 of 10 free</div>
  <div class="box"><div class="mrow"><span class="av">MB</span><div class="g">Marloes Bakker<small>marloes@kade.example</small></div><span class="chip">Viewer</span></div></div>
  <div class="grp">Invites</div>
  <div class="box"><div class="mrow"><span class="av">${ico("Mail")}</span><div class="g">cas@kade.example<small style="display:flex;align-items:center;gap:6px"><span class="dt off"></span>Waits, until 25 Dec</small></div><span class="chip">Viewer</span></div></div>
</div>
<div class="places"><span>${ico("SquareKanban")}</span><span class="on">${ico("Users")}</span></div>`);

const accept = shell(`<div class="logo">${MARK}Hersir</div>
<div class="hero"><span class="mk">Y</span><h1>Join Yotech?</h1>
  <p>Ana Ruiz invited you as a member: make, move and comment on cards, and take them on your own computer.</p>
  <div class="box"><div class="row"><b>Its owners see</b>Your name, your email and the names of the computers you open Yotech on.</div>
  <div class="row"><b>Its audit log keeps</b>What you do in Yotech, when, and from which computer, for a year. Not the text of cards or comments.</div></div>
</div>
<div class="cta"><span class="pill p">Join Yotech</span><span class="pill s">Not now</span></div>
<div class="small">Signed in as cas@kade.example · <span style="color:var(--accent-text)">Not you?</span></div>`);

const board = shell(`<div class="bar"><span class="ph-side">${ico("Menu")}</span><span class="ttl">GFW ${ico("ChevronDown")}</span><span class="ph-side"></span></div>
<div class="tabs-ph"><span>To do<b>3</b></span><span class="on">In progress<b>2</b></span><span>Testing<b>1</b></span><span>Review<b>2</b></span></div>
<div class="body">
  <div class="row"><div class="id">GFW-7</div><div class="t">Wishlist: share a list by link</div><div class="m"><span class="dt live"></span>Frontend for Ben is working · 12 min</div></div>
  <div class="row"><div class="id">GFW-11</div><div class="t">Stock count on the product page</div><div class="m"><span class="av" style="width:20px;height:20px;font-size:9px">SJ</span>Sam Jansen · taken on PC</div></div>
</div>
<div class="foot-line">Read-only for now. Cards change on the computers that share them.</div>
<div class="places"><span class="on">${ico("SquareKanban")}</span><span>${ico("Users")}</span></div>`);

const signedOut = shell(`<div class="logo">${MARK}Hersir</div>
<div class="hero"><span class="mk">Y</span><h1>Ana Ruiz invited you to Yotech</h1>
  <p>Yotech shares its projects' boards in Hersir. Sign in or make an account with <b style="color:var(--text)">cas@kade.example</b>, the address this invite went to.</p>
  <p>You sign in on cloud.hersir.dev and come back here.</p></div>
<div class="cta"><span class="pill s" style="border:1px solid var(--line)">Continue with Google</span><span class="pill s">Continue with email</span></div>
<div class="small">The invite works once, until 25 December.</div>`);

const ph = (id, title, html) => ({ id, title, w: 375, h: 812, html: (theme) => html.replace('<div class="ph"', `<div class="ph" data-theme="${theme}"`) });
export const PHONE = [
  ph("TP01", "TP01 Phone: members", members),
  ph("TP02", "TP02 Phone: an invite, signed out", signedOut),
  ph("TP03", "TP03 Phone: accept an invite", accept),
  ph("TP04", "TP04 Phone: the board, read-only", board),
];
