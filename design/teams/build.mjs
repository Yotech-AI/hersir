// HT-134: writes every Teams frame, dark and light, as self-contained HTML in design/teams/out/ (not committed):
//   out/all.html        every frame, to look at in a browser
//   out/batch-NN.html   at most 20 frames each, for Figma's html_to_figma with the selector `.frame`
// Run from the repository: `source scripts/env.sh && node design/teams/build.mjs` (it reads src/styles and lucide-react).
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { appCss, frame, inlineFonts, TEAMS_CSS } from "./lib.mjs";
import { WEB } from "./web.mjs";
import { DESKTOP } from "./desktop.mjs";
import { PHONE, PHONE_CSS } from "./phone.mjs";

const out = join(dirname(fileURLToPath(import.meta.url)), "out");
mkdirSync(out, { recursive: true });
const css = appCss() + TEAMS_CSS + PHONE_CSS;
const only = process.argv[2] ? new RegExp(process.argv[2]) : null;
const screens = [...WEB, ...DESKTOP, ...PHONE].filter((s) => !only || only.test(s.id));
const frames = screens.flatMap((s) => ["dark", "light"].map((t) => frame(s.id, s.title, s.w, s.h, t, typeof s.html === "function" ? s.html(t) : s.html)));
const doc = (body, styles = css) => `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Hersir Cloud Teams (HT-134)</title><style>${styles}
body { margin: 0; background: #2b2d31; } .sheet { display: flex; flex-wrap: wrap; gap: 80px; padding: 80px; align-items: flex-start; }</style></head>
<body><div class="sheet">${body}</div></body></html>`;
writeFileSync(join(out, "all.html"), doc(frames.join("\n")));
const withFonts = inlineFonts(css);
for (let i = 0; i * 20 < frames.length; i++) writeFileSync(join(out, `batch-${String(i + 1).padStart(2, "0")}.html`), doc(frames.slice(i * 20, i * 20 + 20).join("\n"), withFonts));
writeFileSync(join(out, "frames.json"), JSON.stringify(screens.map(({ id, title, w, h }) => ({ id, title, w, h })), null, 1));
console.log(`${screens.length} screens, ${frames.length} frames, ${Math.ceil(frames.length / 20)} batches`);
