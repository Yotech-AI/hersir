# Hersir brand (GA-230)

Hersir's mark, logo, favicon and app icon as SVG files, made by `gen-brand.mjs`, and the app's icons made from them by
`make-icons.mjs`. The mark and the logos are the direction Jefsev approved in Figma (GW-11): the file "Giz-AI", page
**Hersir: brand direction** ([open](https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI?node-id=184-2)).
`gen-brand.mjs` takes them over number for number (the component Hersir mark 198:258 and its 16 px cut 198:263, the
wordmark 187:38, the logos 187:39 and 187:50) and draws the files itself rather than keeping Figma's exports, so every
logo and copy comes from one place. They replace the old G (GA-52).

The app icon and the favicon are not drawn here. Since HT-133 they are the website's badge master, `hersir-badge.svg`
(GW-63), copied unchanged; every icon size places it in its platform's padding (see The master below).

Run `node design/brand/gen-brand.mjs` to write the SVGs again, with the app's copies (`src-tauri/icons/gizai.svg`,
`src/assets/gizai-logo.svg` and `src/assets/hersir-mark.svg`), then `node design/brand/make-icons.mjs` for
`src-tauri/icons` and the PWA's icons in `public/`. Run both, and `git status` stays clean. If the mark or a logo changes
in Figma, change its numbers in `gen-brand.mjs`.

## The master: the website's badge (GW-63)

The app icon, app.hersir.dev's icons and the favicon all come from one file, the badge master the website drew in GW-63
and Jefsev approved on 18 December 2026. hersir.dev's favicon is the same file, so the two can't drift apart.

| File | What it is | sha256 |
|---|---|---|
| `hersir-badge.svg` | The master, 1024 × 1024: the white badge with the blue longboat H. | `f77e03f70894465d70d9f081ddd93e9b8d4439386f1b888f55edb796d9edf615` |
| `hersir-badge-16.svg` | Its 16 px cut, 16 × 16, where the master's stems would blur. | `198d1950a55b8f1879935468fbace7d45e67ecc66dc18cb92a81cf393191eeaa` |

- **Where from**: the repository Yotech-AI/gizai-website, the folder `design/brand/`, at GW's commit `659a599`
  (`659a5997004723b672e6cc0f506784a5b8e4b997`, on GW-63's branch `hersir/gw-63-master-svg-for-hersir-s-new-badge-mark-a`,
  not merged into GW's `main` when they were copied). The README in that folder, at that commit, describes them; Figma
  shows them as the components Hersir badge and Hersir badge · 16 in the frame
  [Hersir · Badge: favicon and app icon (GW-63)](https://www.figma.com/design/Q2dp2xiv8MMm90Xwj3ToCI/Giz-AI?node-id=644-504).
- **They are copies, byte for byte: never edit them here.** The tests pin their sha256.
- **When the website's master changes**, copy both again from GW's `main`, then put the new commit and sums here and
  in the tests, and run `gen-brand.mjs` and `make-icons.mjs`:
  `gh api -H 'Accept: application/vnd.github.raw' 'repos/Yotech-AI/gizai-website/contents/design/brand/hersir-badge.svg?ref=main' > design/brand/hersir-badge.svg`,
  the same for `hersir-badge-16.svg`, and `sha256sum design/brand/hersir-badge*.svg`.

## The files

| File | What it is |
|---|---|
| `mark-*.svg` | The mark alone on its 24 px grid, 24 × 24. |
| `logo-horizontal-*.svg` | The mark (48 high) and the wordmark side by side, 162.32 × 48: Figma's Hersir logo · Horizontal. |
| `logo-stacked-*.svg` | The mark (88 high) over the wordmark, 113.69 × 133.82: Hersir logo · Stacked. |
| `hersir-badge.svg`, `hersir-badge-16.svg` | The website's badge master and its 16 px cut (GW-63): copies, never edited here (see The master above). |
| `favicon.svg` | The SVG favicon: `hersir-badge.svg` byte for byte, as hersir.dev's favicon is. `public/favicon.svg` is a copy. |
| `favicon-16.svg`, `-32.svg`, `-48.svg` | The favicon at 16 px, `hersir-badge-16.svg` byte for byte, and at 32 and 48 px, the master scaled. |
| `app-icon-1024.svg` | The app icon for Linux and Windows: the master, unchanged, as an 896 px badge in the 1024 canvas, the margin icon themes leave. `src-tauri/icons/gizai.svg` is the same file. |
| `app-icon-macos-1024.svg` | macOS: the master, unchanged, as an 824 px badge in the 1024 canvas (Apple's grid), with a soft shadow in the badge's shape. |
| `app-icon-16.svg`, `-32.svg` | The app icon at 16 px, `hersir-badge-16.svg` byte for byte, and at 32 px, the master scaled, filling its square. |
| `tray-template.svg` | The macOS menu bar's template image, 36 px for 18 pt: the mark in black on transparent, at 1.5 with its stems on whole pixels, 3 px wide and 19 apart. |
| `gen-brand.mjs` | Writes every SVG above but the two `hersir-badge` copies, and `src-tauri/icons/gizai.svg`, `src/assets/gizai-logo.svg` and `src/assets/hersir-mark.svg`. It draws no badge and no H for the icons: each holds the master's content, unchanged, in a group that only scales and moves it. |
| `make-icons.mjs` | Writes `src-tauri/icons`: renders with `npx tauri icon`, puts the 16 and 32 px images (`app-icon-16.svg` and `-32.svg`) into `32x32.png`, `icon.ico` and `icon.icns` (macOS's from its own icon, its parts in a fixed order), and makes `tray-template.png`. File names stay. Then the PWA's icons in `public/`, from the master: `icon-192.png` and `icon-512.png` (the master), `apple-touch-icon.png` (180 px, the master on a white square, no see-through pixel), `icon-maskable-512.png` (white to the edges, the master's H where the master has it, inside the safe zone) and `favicon.svg`. |
| `app-icon-preview.png` | The icon as it ships at 16, 32, 64, 128 and 512 px on dark and on white, and the maskable icon cut to a circle with its safe zone (HT-133). |

The mark and each logo come in four colours: `-on-dark` (the mark #f2a53a, the name #edebe6), `-on-light` (#9e5500 and
#16191c), `-white` and `-black` (one colour each, for prints, photos and colour). The backgrounds are transparent.

## What the design decides

- **The mark** is the longboat H (take B, the hull): the H of Hersir drawn as a longship. The stems are its stem and
  stern posts; the sheer and the keel leave them high (y 8 on the 24 grid) and sag between them (to 11.6 and 15.6) like
  a hull. Four strokes of one weight, 2 on the 24 grid, round caps, merged into one filled outline, so each stem's outer
  edge is one straight line from cap to cap (GA-239). The strokes it is merged from:
  `M6 3L6 21M18 3L18 21M6 8C6.8 10.8 8.2 11.6 12 11.6C15.8 11.6 17.2 10.8 18 8M6 8C6.4 13.6 8.2 15.6 12 15.6C15.8 15.6 17.6 13.6 18 8`.
  Its curves are cut short, the shape staying the same, and its left and right halves mirror number for number: each hull
  edge in 8 pieces from stem to middle, each quarter of a cap in 4. Chromium's software renderer draws long flat curves
  unevenly left and right, which tilted the top of the hole. Above about 340 px it can still differ on a few pixels of a row.
  Use it from 24 px up; under 24 px use Figma's 16 px cut, whose hull is filled so it stays an H with a boat in it. The
  app icon's 16 px size is the website's own cut, `hersir-badge-16.svg`.
- **The wordmark** reads Hersir: Schibsted Grotesk Bold, outlined, the r–s pair closed 6 % and the i–r pair 2.5 % so
  the eye runs through it as one word. Its H is the longboat H at the font's weight. Say it HER-seer.
- **Colour**: on dark and on light the longboat H is amber, Hersir colour's `brand/amber` (#f2a53a, 9.4:1 on the brand's
  dark page; #9e5500, 4.9:1 on its light page), and the name is text colour; white or black for one colour.
- **The gold and "needs you"** share the hue and keep apart by place and shape, as the old pink did. The brand gold goes
  on the logo (since HT-130 the app icon and the favicon are blue). Inside the app's window gold means only "needs you"
  (`needs`: Review, Deploy, holds, the Inbox count), so the app shows its logo in one colour (`text-2`), and the accent
  that buttons, links and focus use stays blue. Since HT-37 `needs` is Figma's softer gold in dark (#e0a352, hersir-slim); in light
  it is #995900, a hair yellower than #9e5500 (ΔE2000 2.7), so that On hold's red (`danger`, #b5372c) keeps 35° of hue
  from it. In progress and `warning`
  moved to a yellow for the same rule (`design/README.md`). The status glyph is a thin 16 px ring with a dot, beside its
  word; the mark is an H and never stands in a list or on a card.
- **Clear space**: half the mark's height on every side. **Smallest**: the horizontal logo 20 px high (the onboarding
  shows it 24 high, so its mark is on its own grid); the mark 24 px, under that the 16 px cut.
- **The icon** is the longboat H in blue on a white badge, the same in both themes: the website's badge master (GW-63),
  unchanged, since HT-133; HT-130 drew its own badge before. Jefsev asked for it on 18
  December 2026: "a white badge with the blue H from hersir.dev", so the app, the website and its favicon show one mark
  in one colour. The blue is #2563eb, the website's `--yt-blue`; the badge is #ffffff with a corner radius of 225 of 1024
  (22 %). The H is the website's Logo.astro mark, the same outline as `MARK` in `gen-brand.mjs`, its 24 grid at 696 of
  1024, centred across and 10 above centre so that its weight lands in the middle.
- **The badge's edge** is ink #131619 at 10 % (the website's `color/line-2`), 16 wide inside the badge (1 px at 64 px).
  It keeps the white badge apart from a white desktop or tab, and is a faint grey line on a dark one. The amber mark on
  the iron tile (GA-230) was the icon before.
- **The padding is the platform's**: Linux and Windows show the master at 896 of the 1024 canvas, the margin icon themes
  leave; macOS at 824, Apple's grid, with a soft shadow. The favicon and the PWA's `icon-192.png` and `icon-512.png` are
  the master as it is, filling its square. `apple-touch-icon.png` is the master on a white square, because iOS shows a
  see-through corner as black and rounds the corners itself. The maskable icon has no badge and no edge, the system cuts
  its shape: it is white to the edges, with the master's H where the master has it, inside the safe zone.
- **Small sizes**: in `src-tauri/icons`, the 16 px images in `icon.ico` and `icon.icns` are the master's 16 px cut, and
  `32x32.png` and the 32 px images are the master at 32, both filling their square as small icons do; every other size
  is the padded icon scaled.
- **The tray**: macOS's menu bar takes `tray-template.png` (black; macOS colours it for its look); Linux and Windows
  take `64x64.png`, the app icon.
- **Type**: Schibsted Grotesk for the wordmark and the website's headings; text stays Atkinson Hyperlegible Next, and
  labels and code Atkinson Hyperlegible Mono. The website's scale is Figma's text styles `Hersir/*` (frame 5 Type).

## In the Figma file

- The page **Hersir: brand direction** (184:2) holds the brand: the mark, the logo, the app icon and favicon, colour
  (the variables `Hersir colour`, the website's), type, line art and voice.
- The app's colours stay `design/tokens.json` (the variables `GizAi colour`, which still hold the old pink and amber
  until Jefsev has seen the change). The frame **Hersir · 8 App statuses: before and after (GA-230)** (236:384) on the
  same page shows the app's status glyphs, badges and the Inbox count with the old pink and amber and with the gold and
  yellow, in dark and light, with the numbers and the memory graph's new colours, for Jefsev's review.
- The frame **Hersir mark: before and after (GA-239)** (246:528) on the same page shows the four strokes and the one
  outline at 800 %, what a browser paints with each, and the logo, the favicon and the app icon at real size, in dark and
  light.
- The old brandbook (page Brandbook, GA-52) stays as it was.
