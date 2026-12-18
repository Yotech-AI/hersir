// HT-134: the parts every Teams frame is made of. Each frame is HTML with the desktop app's own classes and its own CSS
// (src/styles, read as it is), so a frame looks as the app draws it; only the few parts Teams adds are in TEAMS_CSS below,
// made of the app's tokens. `node design/teams/build.mjs` writes the frames; README.md says how they get into Figma.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
export const root = join(here, "..", "..");
const require = createRequire(join(root, "package.json"));
const React = require("react");
const { renderToStaticMarkup } = require("react-dom/server");
const Lucide = require("lucide-react");

/** The app's CSS in main.tsx's order (terminal.css left out: no terminal in these frames), fonts pointed at src/assets. */
export function appCss() {
  const files = ["fonts", "tokens", "components", "app", "changes", "screenshots", "docs", "appearance"];
  return files.map((f) => readFileSync(join(root, "src", "styles", `${f}.css`), "utf8")).join("\n")
    .replaceAll("url('../assets/", "url('../../../src/assets/") + themeAliases();
}

/** The same CSS with each font file in it as a data URI: Figma's html_to_figma fetches no files, and without the fonts
 *  it measures every text in a fallback and writes Inter. For the batches only; all.html links the files. */
export const inlineFonts = (css) =>
  css.replace(/url\('\.\.\/\.\.\/\.\.\/src\/assets\/fonts\/([\w.-]+\.woff2)'\)/g, (_, f) =>
    `url('data:font/woff2;base64,${readFileSync(join(root, "src", "assets", "fonts", f)).toString("base64")}')`);

/** tokens.css names some tokens after others (`--bg: var(--island)`) on :root, so a frame with data-theme="light" would
 *  inherit them as the dark values. Each themed frame declares them again, except those the light theme sets itself. */
function themeAliases() {
  const t = readFileSync(join(root, "src", "styles", "tokens.css"), "utf8");
  const block = (sel) => { const i = t.indexOf(sel); return t.slice(t.indexOf("{", i) + 1, t.indexOf("}", i)); };
  const decls = (b) => [...b.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]);
  const light = new Set(decls(block('[data-theme="light"]')).map(([k]) => k));
  const aliases = decls(block(":root, [data-theme=\"dark\"]")).filter(([k, v]) => v.includes("var(") && !light.has(k));
  return `\n[data-theme] { ${aliases.map(([k, v]) => `${k}: ${v};`).join(" ")} }\n`;
}

/** A lucide icon as the app renders it (lucide-react), by its PascalCase name. */
export function I(name, cls = "icon") {
  const C = Lucide[name];
  if (!C) throw new Error(`no lucide icon ${name}`);
  return renderToStaticMarkup(React.createElement(C, { className: cls }));
}

/** Hersir's mark, as the sidebar's head draws it (design/brand, one colour). */
export const MARK = readFileSync(join(root, "src", "assets", "hersir-mark.svg"), "utf8")
  .replace(/<\?xml[^>]*>/, "").replace(/<!--[\s\S]*?-->/g, "");

/** A card's status glyph (StatusIcon.tsx, the same paths). */
const GLYPH = {
  backlog: '<circle cx="8" cy="8" r="6.25" stroke="currentColor" stroke-width="1.6" stroke-dasharray="2.4 2.1"/>',
  ready: '<circle cx="8" cy="8" r="6.25" stroke="currentColor" stroke-width="1.6"/>',
  in_progress: '<circle cx="8" cy="8" r="6.25" stroke="currentColor" stroke-width="1.6"/><path d="M8 4.25a3.75 3.75 0 0 1 0 7.5z" fill="currentColor"/>',
  testing: '<circle cx="8" cy="8" r="6.25" stroke="currentColor" stroke-width="1.6"/><path d="M8 8V4.25a3.75 3.75 0 1 1-3.75 3.75z" fill="currentColor"/>',
  review: '<circle cx="8" cy="8" r="6.25" stroke="currentColor" stroke-width="1.6"/><circle cx="8" cy="8" r="2.4" fill="currentColor"/>',
  done: '<circle cx="8" cy="8" r="7" fill="currentColor"/><path d="m5.1 8.2 2 1.9 3.8-3.9" stroke="var(--bg)" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round"/>',
};
export const st = (cat) => `<svg class="st st-${cat}" viewBox="0 0 16 16" fill="none" role="img">${GLYPH[cat]}</svg>`;
export const pri = (p) => p === "urgent" ? '<span class="pri urgent">!</span>' : `<span class="pri ${p}"><i></i><i></i><i></i></span>`;

// ---- the people, workspaces and projects of every frame (made up; "you" is HT-129's and HT-132's Sam Jansen) ----
export const P = {
  sam: { name: "Sam Jansen", ini: "SJ", email: "you@example.com", role: "Owner", comps: "PC, MacBook", joined: "2 Dec" },
  ana: { name: "Ana Ruiz", ini: "AR", email: "ana.ruiz@example.com", role: "Admin", comps: "PC", joined: "3 Dec" },
  ben: { name: "Ben Smit", ini: "BS", email: "ben.smit@example.com", role: "Member", comps: "MacBook", joined: "3 Dec" },
  lotte: { name: "Lotte de Vries", ini: "LV", email: "lotte@example.com", role: "Member", comps: "", joined: "9 Dec" },
};
export const PROJ = {
  gfw: { name: "Groene Fiets webshop", key: "GFW", color: "var(--c-orange)" },
  kade: { name: "Kade portal", key: "KADE", color: "var(--c-pink)" },
  shop: { name: "Shop", key: "SHOP", color: "var(--c-blue)" },
};

// ---- what Teams adds to the app's CSS: the switcher's mark, the workspace pages' layout, a member's line, the code
// field. Only the app's tokens. ----
export const TEAMS_CSS = `
.frame { position: relative; overflow: hidden; transform: translateZ(0); background: var(--bg); color: var(--text);
  font-family: var(--font-sans); font-size: var(--fs); line-height: 1.45; flex: none; }
.frame #root, .frame .app { height: 100%; }
.frame .sw { height: min(85%, 100%); }
.frame .drawer { top: 0; right: 0; bottom: 0; }
/* For Figma only, the same look: the app places the top bar over .main's top from inside .page-island, which clips;
   html_to_figma clips it there too and drops it. In the frames it is the island's first line instead. And a table
   cell's max-width, which a browser leaves out, Figma keeps: it cut the rows' lines between the columns. */
.frame .main { padding-top: 0; }
.frame .page-island > .topbar { position: relative; left: 0; right: auto; flex: none; }
.frame .app.side-closed .page-island > .topbar { margin-left: calc(12px + var(--side-tools, 0px)); }
.frame .grid td { max-width: none; }
.select.sel { display: inline-flex; align-items: center; justify-content: space-between; gap: 8px; padding-right: 8px;
  background-image: none; }
.select.sel .icon { width: 16px; height: 16px; color: #8a8e98; flex: none; }
.cbox { display: inline-grid; place-items: center; width: 15px; height: 15px; border: 1px solid var(--text-3); border-radius: 3px;
  flex: none; }
.cbox.on { border-color: var(--accent); background: var(--accent); color: #fff; }
.cbox .icon { width: 11px; height: 11px; stroke-width: 3; }
.prose li.task-list-item .cbox { display: inline-grid; margin: 3px 7px 3px 4px; vertical-align: -3px; }

/* The switcher (HT-132 F1, F2): the HostChip with a chevron; a workspace has a letter in a square. */
.ws-switch { display: inline-flex; align-items: center; gap: 6px; height: var(--size-tool); padding: 0 6px 0 6px;
  border: 1px solid var(--line-2); border-radius: var(--radius); background: none; color: var(--text); font: inherit;
  font-size: var(--fs-sm); font-weight: 600; white-space: nowrap; }
.ws-switch > span:not(.ws-mark) { max-width: 84px; overflow: hidden; text-overflow: ellipsis; }
.ws-switch .icon { width: 14px; height: 14px; color: var(--text-2); }
.ws-mark { display: inline-grid; place-items: center; width: 16px; height: 16px; border: 1px solid var(--line-2);
  border-radius: var(--radius-s); font-size: 10px; font-weight: 700; color: var(--text-2); flex: none; }
.side-top .ws-switch { margin-left: auto; margin-right: 2px; }
.nav-item .later { margin-left: auto; font-size: var(--fs-xs); color: var(--text-3); }
.nav-item .nav-n { margin-left: auto; font-size: var(--fs-xs); color: var(--text-3); }
.nav-item.dim { color: var(--text-3); }
.pop .opt { height: auto; min-height: calc(30px + var(--ui-box, 0px)); }
.pop .opt .two { display: flex; flex-direction: column; min-width: 0; padding: 5px 0; line-height: 1.3; }
.pop .opt .two small { color: var(--text-3); font-size: var(--fs-xs); white-space: normal; }
.pop .opt .end { margin-left: auto; display: inline-flex; align-items: center; gap: 6px; }
.pop .opt.on { background: var(--hover); }
.pop .opt .tick { color: var(--accent); width: 14px; height: 14px; }
.ring { display: inline-block; width: 8px; height: 8px; border: 1.5px solid var(--text-3); border-radius: 50%; flex: none; }

/* A workspace's pages: the desktop's list pages (Projects, Clients), with a column of text for the narrow ones. */
.ws-page { flex: 1; overflow: auto; min-height: 0; }
.ws-col { max-width: 880px; margin: 0 auto; padding: 28px 32px 48px; }
.ws-col.wide { max-width: 1080px; }
.ws-col h1 { margin: 0 0 4px; font-size: 22px; font-weight: 650; letter-spacing: -.01em; }
.ws-col > p.lead { margin: 0 0 24px; color: var(--text-2); }
.ws-sec { margin-top: 28px; }
.ws-sec > h2 { display: flex; align-items: baseline; gap: 10px; margin: 0 0 10px; font-size: var(--fs); font-weight: 650; }
.ws-sec > h2 .faint, .ws-sec > h2 .link { font-weight: 400; font-size: var(--fs-sm); }
.ws-sec > h2 .link { margin-left: auto; }
.ws-rows { border-top: 1px solid var(--line); }
.ws-row { display: flex; align-items: center; gap: 12px; min-height: 52px; padding: 8px 0; border-bottom: 1px solid var(--line); }
.ws-row .grow { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.ws-row .grow b { font-weight: 600; }
.ws-row .grow span { color: var(--text-2); font-size: var(--fs-sm); }
.ws-row .end { display: inline-flex; align-items: center; gap: 10px; color: var(--text-2); font-size: var(--fs-sm); white-space: nowrap; }
.ws-stats { display: flex; gap: 32px; margin: 4px 0 0; }
.ws-stats div { display: flex; flex-direction: column; }
.ws-stats b { font-size: 20px; font-weight: 650; }
.ws-stats span { color: var(--text-3); font-size: var(--fs-sm); }
.ws-steps { counter-reset: s; margin: 0; padding: 0; list-style: none; border-top: 1px solid var(--line); }
.ws-steps li { display: flex; gap: 12px; align-items: flex-start; padding: 14px 0; border-bottom: 1px solid var(--line); }
.ws-steps .num { display: inline-grid; place-items: center; width: 22px; height: 22px; border-radius: 50%; background: var(--selected); color: var(--text-2); font-size: var(--fs-xs); font-weight: 700; flex: none; }
.ws-steps .num.done { background: var(--success-soft); color: var(--success); }
.ws-steps .body { flex: 1; display: flex; flex-direction: column; gap: 2px; }
.ws-steps .body span { color: var(--text-2); font-size: var(--fs-sm); }
.facepile { display: inline-flex; }
.facepile .avatar { margin-left: -5px; box-shadow: 0 0 0 2px var(--bg); }
.facepile .avatar:first-child { margin-left: 0; }

/* A member in a table or on a card: avatar, name, a second line. */
.mem { display: inline-flex; align-items: center; gap: 10px; min-width: 0; }
.mem .two { display: flex; flex-direction: column; line-height: 1.3; min-width: 0; }
.mem .two span { color: var(--text-3); font-size: var(--fs-xs); }
.mem .you { color: var(--text-3); font-weight: 400; }
.grid.tall td { height: 52px; }
.grid td .btn.sm { vertical-align: middle; }
.role { display: inline-flex; align-items: center; height: 22px; padding: 0 8px; border: 1px solid var(--line-2);
  border-radius: var(--radius-pill); font-size: var(--fs-xs); color: var(--text-2); white-space: nowrap; }
button.role { gap: 4px; background: none; font: inherit; font-size: var(--fs-xs); color: var(--text); cursor: pointer; }
button.role .icon { width: 12px; height: 12px; color: var(--text-3); }
.dotw { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
.dotw .d { width: 8px; height: 8px; border-radius: 50%; flex: none; }
.d.live { background: var(--live); } .d.needs { background: var(--needs); } .d.ok { background: var(--success); }
.d.fail { background: var(--danger); } .d.off { background: none; border: 1.5px solid var(--text-3); width: 8px; height: 8px; }
.dotw.live { color: var(--live); } .dotw.needs { color: var(--needs); } .dotw.ok { color: var(--success); } .dotw.fail { color: var(--danger); }

/* The authenticator's code (step-up, research 3.4): six boxes, as HT-129's A3. */
.code6 { display: flex; gap: 6px; }
.code6 span { display: inline-grid; place-items: center; width: 38px; height: 44px; border: 1px solid var(--line-2);
  border-radius: var(--radius); background: var(--raised); font-family: var(--font-mono); font-size: 18px; color: var(--text); }
.code6 span.on { border-color: var(--focus); box-shadow: 0 0 0 3px var(--accent-soft); }
.code6.bad span { border-color: var(--danger); }
.ask.wide { width: min(540px, 100%); }
.ask .fld { display: flex; flex-direction: column; gap: 6px; margin-top: 14px; }
.ask .fld > label, .ask .fld > .lab { font-size: var(--fs-sm); font-weight: 600; color: var(--text); }
.ask .fld .hint, .ask .fld .error { font-size: var(--fs-xs); }
.ask .fld .hint { color: var(--text-3); }
.grid.tall tr.group td { height: 34px; }
.prop-row .v .dot, .ws-row > .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; display: inline-block; }
.ask .fld .error { color: var(--danger); }
.ask ul.what { margin: 10px 0 0; padding: 0 0 0 18px; color: var(--text-2); font-size: var(--fs-sm); line-height: 1.5; }
.ask .note { display: flex; gap: 8px; align-items: flex-start; margin-top: 12px; color: var(--text-2); font-size: var(--fs-sm); }
.ask .note .icon { width: 15px; height: 15px; margin-top: 2px; flex: none; color: var(--text-3); }
.ask .error-line { margin-top: 10px; color: var(--danger); font-size: var(--fs-sm); }
.two-cols { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; margin-top: 14px; }
.two-cols h4 { display: flex; align-items: center; gap: 6px; margin: 0 0 4px; font-size: var(--fs-sm); font-weight: 600; }
.two-cols h4 .icon { width: 14px; height: 14px; color: var(--text-3); }
.two-cols p { margin: 0; }
.role-opt { display: flex; gap: 10px; align-items: flex-start; padding: 8px 10px; border: 1px solid var(--line-2); border-radius: var(--radius); }
.role-opt.on { border-color: var(--accent); background: var(--accent-soft); }
.role-opt .radio { width: 14px; height: 14px; margin-top: 3px; border: 1.5px solid var(--line-2); border-radius: 50%; flex: none; }
.role-opt.on .radio { border: 4px solid var(--accent); }
.role-opt b { display: block; font-size: var(--fs-sm); }
.role-opt span { color: var(--text-2); font-size: var(--fs-xs); }
.role-opts { display: grid; gap: 6px; }
.stepper { display: inline-flex; align-items: center; border: 1px solid var(--line-2); border-radius: var(--radius); height: 32px; }
.stepper button { width: 32px; height: 30px; border: 0; background: none; color: var(--text-2); }
.stepper b { min-width: 36px; text-align: center; font-weight: 600; }

/* The card's Take and Taken by (research 5.1): a line in the Agent run box. */
.claim { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
.claim .grow { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.claim .grow span { color: var(--text-2); font-size: var(--fs-sm); }
.btn.take { border-color: var(--needs); color: var(--needs); background: var(--needs-soft); }
.wrote { color: var(--text-3); font-size: var(--fs-sm); margin: -6px 0 18px; }
.card .who-tag { display: inline-flex; align-items: center; gap: 4px; font-size: var(--fs-xs); color: var(--text-3); }
.card .live-tag { display: inline-flex; align-items: center; gap: 5px; font-size: var(--fs-xs); color: var(--live); }
.card .take-tag { display: inline-flex; align-items: center; gap: 5px; font-size: var(--fs-xs); color: var(--needs); font-weight: 600; }
.card.waits { border-color: var(--needs); }
.card .avatar.sm { margin-left: 4px; }
.notice { display: flex; gap: 10px; align-items: flex-start; padding: 10px 12px; border: 1px solid var(--line-2); border-radius: var(--radius-l); background: var(--raised); }
.notice > .icon { width: 16px; height: 16px; margin-top: 2px; flex: none; color: var(--text-2); }
.notice .grow { flex: 1; display: flex; flex-direction: column; gap: 2px; }
.notice .grow span { color: var(--text-2); font-size: var(--fs-sm); }
.notice .acts { display: flex; gap: 6px; flex: none; align-self: center; }
.notice.fail { border-color: var(--danger); } .notice.fail > .icon { color: var(--danger); }
.side-line { display: flex; align-items: center; gap: 8px; margin: 0 8px 6px; padding: 6px 8px; border-radius: var(--radius);
  color: var(--text-2); font-size: var(--fs-xs); }
.side-line .icon { width: 14px; height: 14px; flex: none; }
.side-line.fail { color: var(--danger); }
.conflict { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin-top: 10px; }
.conflict > div { border: 1px solid var(--line); border-radius: var(--radius-l); padding: 10px 12px; background: var(--bg); }
.conflict h5 { margin: 0 0 6px; font-size: var(--fs-xs); font-weight: 600; color: var(--text-3); }
.conflict p { margin: 0 0 6px; font-size: var(--fs-sm); line-height: 1.5; }
.conflict ins { text-decoration: none; background: var(--diff-add-soft, var(--success-soft)); }
.conflict del { text-decoration: none; background: var(--danger-soft); }

/* The first-start frame (onboarding) for the invite's page, as HT-132's V1 to P3. */
.inv { display: flex; flex-direction: column; height: 100%; background: var(--bg); }
.inv-top { display: flex; align-items: center; gap: 8px; height: 56px; padding: 0 24px; font-weight: 700; }
.inv-top .side-mark { display: inline-flex; width: 20px; height: 20px; }
.inv-top .side-mark svg { width: 20px; height: 20px; }
.inv-top .end { margin-left: auto; font-weight: 400; color: var(--text-3); font-size: var(--fs-sm); }
.inv-col { width: 560px; margin: 72px auto 0; }
.inv-col h1 { margin: 16px 0 8px; font-size: 28px; font-weight: 650; letter-spacing: -.015em; line-height: 1.2; }
.inv-col p { margin: 0 0 12px; color: var(--text-2); }
.inv-col .acts { display: flex; gap: 8px; margin-top: 24px; }
.inv-col .acts .btn { height: 40px; padding: 0 18px; }
.inv-col .rows { margin-top: 20px; border-top: 1px solid var(--line); }
.inv-col .rows > div { display: flex; gap: 12px; padding: 10px 0; border-bottom: 1px solid var(--line); font-size: var(--fs-sm); }
.inv-col .rows .k { width: 140px; color: var(--text-3); flex: none; }
.inv-col .small { font-size: var(--fs-sm); color: var(--text-3); }
.inv-col .big-mark { display: inline-grid; place-items: center; width: 44px; height: 44px; border: 1px solid var(--line-2); border-radius: var(--radius-l); font-size: 20px; font-weight: 700; color: var(--text-2); }
.btn.google { background: var(--raised); border: 1px solid var(--line-2); color: var(--text); }
`;

// ---- small parts ----
export const av = (p, cls = "") => `<span class="avatar${cls ? " " + cls : ""}" title="${p.name}">${p.ini}</span>`;
export const mem = (p, line, you = false) =>
  `<span class="mem">${av(p, "lg")}<span class="two"><b>${p.name}${you ? ' <span class="you">(you)</span>' : ""}</b><span>${line ?? p.email}</span></span></span>`;
export const dotw = (kind, text) => `<span class="dotw ${kind}"><span class="d ${kind}"></span>${text}</span>`;
export const ring = (text) => `<span class="dotw"><span class="d off"></span>${text}</span>`;
export const btn = (label, cls = "", icon = "") => `<button type="button" class="btn${cls ? " " + cls : ""}">${icon ? I(icon) : ""}${label}</button>`;
export const code6 = (digits = "", bad = false) => {
  const cells = Array.from({ length: 6 }, (_, i) => `<span${i === digits.length && !bad ? ' class="on"' : ""}>${digits[i] ?? ""}</span>`);
  return `<div class="code6${bad ? " bad" : ""}">${cells.join("")}</div>`;
};
export const ask = (inner, cls = "") => `<div class="ask-scrim"><div class="ask${cls ? " " + cls : ""}" role="alertdialog">${inner}</div></div>`;
export const acts = (...b) => `<div class="ask-actions">${b.join("")}</div>`;

// ---- the frame ----
/** One frame: `w`×`h`, in `theme`, with an app inside. */
export const frame = (id, title, w, h, theme, inner) =>
  `<div class="frame" id="${id}-${theme}" data-name="${title} (${theme})" data-theme="${theme}" style="width:${w}px;height:${h}px">${drawn(inner)}</div>`;

/** Figma's import can't draw a form control the browser draws: a select's chevron (a background image placed on the
 *  right) lands on the left, and a ticked checkbox loses its tick. In the frames both are drawn as plain parts that look
 *  the same: .sel and .cbox in TEAMS_CSS. */
const drawn = (html) => html
  .replace(/<select class="input select"([^>]*)><option>([^<]*)<\/option><\/select>/g, (_, a, t) => `<span class="input select sel"${a}><span>${t}</span>${I("ChevronDown")}</span>`)
  .replace(/<input type="checkbox" checked>/g, `<span class="cbox on">${I("Check")}</span>`)
  .replace(/<input type="checkbox">/g, '<span class="cbox"></span>');

/** The web app's or the desktop's window: sidebar (or the closed sidebar's tools), the page, and what floats over it. */
export const app = ({ side, closed, page, over = "" }) =>
  `<div id="root"><div class="app${closed ? " side-closed" : ""}">${side ?? ""}${closed ? `<div class="side-tools">${closed}</div>` : ""}<main class="main"><div class="page-island">${page}</div></main>${over}</div></div>`;

export const topbar = (left, right = "", cls = "") =>
  `<div class="topbar${cls ? " " + cls : ""}"><div class="crumbs">${left}</div>${right ? `<div class="actions">${right}</div>` : ""}</div>`;

/** A sidebar row. */
export const nav = (icon, label, { on = false, href = "#", end = "", dim = false } = {}) =>
  `<a class="nav-item${on ? " on" : ""}${dim ? " dim" : ""}" href="${href}">${icon.startsWith("<") ? icon : I(icon)}<span>${label}</span>${end}</a>`;
export const navProj = (p, on = false, end = "") =>
  `<a class="nav-item${on ? " on" : ""}" href="#"><span class="dot" style="background:${p.color}"></span><span>${p.name}</span>${end}</a>`;
export const section = (label, rows, extra = "") => `<div class="nav-section"><div class="nav-label">${label}${extra}</div>${rows.join("")}</div>`;
export const later = '<span class="later">later</span>';

export const switcher = (label, mark) =>
  `<button type="button" class="ws-switch" aria-haspopup="menu">${mark ? `<span class="ws-mark">${mark}</span>` : I("Monitor")}<span>${label}</span>${I("ChevronDown")}</button>`;

export const sideHead = (sw) =>
  `<div class="side-top"><span class="side-name"><span class="side-mark" aria-hidden="true">${MARK}</span>Hersir</span>${sw ?? ""}<button type="button" class="tool" aria-label="Close sidebar">${I("PanelLeft")}</button></div>`;

export const sidebar = (head, sections, foot, footLine = "") =>
  `<aside class="side" id="sidebar"><div class="side-main">${head}${sections.join("")}</div><div class="side-foot">${footLine}<div class="side-foot-rows">${foot.join("")}</div></div></aside>`;

/** The board's card (Board.tsx's markup). */
export const card = ({ id, title, p = "medium", labels = [], badge = "", tail = "", cls = "", st: s }) =>
  `<div class="card${cls ? " " + cls : ""}" data-card="${id}"><div class="top">${s ? st(s) : ""}<span class="id">${id}</span>${pri(p)}${badge}</div><div class="title">${title}</div><div class="quiet">${labels.map((l) => `<span class="label-chip">${l}</span>`).join("")}${tail}</div></div>`;
export const col = (name, dot, n, cards, { auto = false, rail = false } = {}) => rail
  ? `<div class="col rail"><div class="col-head"><span class="col-dot ${dot}"></span><span class="name">${name}</span><span class="n">${n}</span></div></div>`
  : `<div class="col"><div class="col-head"><span class="col-dot ${dot}"></span><span class="name">${name}</span><span class="n">${n}</span>${auto ? '<span class="auto-tag">Auto</span>' : ""}</div><div class="col-body">${cards.length ? cards.join("") : '<div class="col-empty">No tasks</div>'}</div></div>`;
