# HT-146's shell on a phone: screenshots

The web app as HT-146 builds it, at 375 × 812 (at 2×), dark and light, for the card's review. Taken in Playwright's own
headless Chromium with an iPhone-sized touch screen, from the PWA built with the browser tests' fixture (`npm run
build:web` with `HERSIR_WEB_FIXTURE`) against `web_host`: the fake Hersir Cloud and PC, whose Chief answers through the
fake Claude Code. PC has six earlier chats ("Earlier chat <word>") and one question that waits for you.

The design is in Figma, file Giz-AI, page `664:2` ([README](../README.md)).

| File | What it shows |
|---|---|
| `01-chat-shell-375-*.png` | The chat: ☰ and PC ⌄ in the top bar; under the text box the Places bar with Chat on its pill, Waiting for you with its count 1 and Board. Today's "1 waiting for you · 1 of 1" stays until card 8. |
| `02-c9-side-menu-375-*.png` | C9, the side menu: Search chats and cards, the four latest earlier chats, All earlier chats, and you at its foot (the fixture has no account, so the phone's name) with Settings and account. |
| `03-c8-earlier-chats-375-*.png` | C8, Earlier chats: Back, the search field and every earlier chat. |
| `04-c8-earlier-chats-search-375-*.png` | C8 filtered by "pairing". |
| `05-c10-switch-computer-375-*.png` | C10, Switch computer: Computers, PC with its success dot, On and a check, and Add a computer. |
| `06-waiting-placeholder-375-*.png` | Waiting for you, until card 8 builds it. |
| `07-board-placeholder-375-*.png` | The board, until card 9 builds it. |

## HT-147: sign-in, coming back and Sign out

At 375 × 812 (at 2×), dark and light, in Playwright's headless Chromium with a touch screen. The PWA was built with no
fixture against a Hersir Cloud on a closed local port (`HERSIR_WEB_CLOUD`), so no request left the computer; for A5 and
S2 the phone's IndexedDB was filled by hand: a device signed in as you@example.com and paired with PC and MacBook, with
no token (A5) or with one (S2). The frames are A1, A5, A6 and S2 on Figma page `664:2`.

| File | What it shows |
|---|---|
| `08-a1-sign-in-375-*.png` | A1: Hersir on your phone, its text, Continue with Google and Continue with email, and *Use the account your computer signs in with.* The install hint under it is card 10's. |
| `09-a5-sign-in-again-375-*.png` | A5: the sign-in ran out; PC and MacBook stay paired, each with *Paired with this phone*; the two ways in and *You signed in as you@example.com.* |
| `10-s2-sign-out-375-*.png` | S2 over today's Settings: Sign out of this phone?, what it forgets, Sign out in danger-fill and Cancel. |
| `11-a6-signed-out-375-*.png` | A6 after Sign out: You signed out, the computers it forgot, and the two ways in. |

## HT-149: the text box and sending

At 375 × 812 (at 2×), dark and light, in Playwright's headless Chromium with a touch screen, from the PWA built with the
browser tests' fixture against `web_host` (as HT-146's). The fake Claude Code picks what it does from words in the
message, so the second message ends in `FAKE_CHAT_HANG`: the fake writes "Thinking about " and goes on until Stop. The
frames are C1 to C3 and the part Composer on Figma page `664:2`.

| File | What it shows |
|---|---|
| `12-c1-chat-empty-375-*.png` | C1: Ask the Chief, *It works on PC and answers here.*, What needs me?, What's running now? and What changed today?, and the box with *Message the Chief*, + and a dim Send. |
| `13-c2-chat-writing-keyboard-375-*.png` | C2: writing with the keyboard up (the 522 px an 812-high screen leaves above a 290 px keyboard): Send is blue and the Places bar is hidden. The first answer's step is one line, *Looked at the overview ›*. |
| `14-c3-chat-answer-coming-in-375-*.png` | C3: the answer coming in; the status line *Writing · 4 s* with the live dot, and the square Stop in Send's place. |
| `15-sending-375-*.png` | The moment after Send: the message in its bubble with *Sending…* under it, before the computer has it. |
| `16-steps-open-375-*.png` | The step line opened: its tool card under it, the chevron turned down. |
| `17-plus-sheet-375-*.png` | + opens one sheet: Take a photo, Add photos and Add files. |

## HT-150: offline and the computer asleep

At 375 × 812 (at 2×), dark and light, in Playwright's headless Chromium with a touch screen, from the PWA built with the
browser tests' fixture against `web_host` (as HT-146's). The phone goes offline with the browser's offline mode; PC
"sleeps" as in `e2e/web/hosts-phone.spec.ts`: the phone's connection to the relay is closed and new ones are refused.
The time in C7 is when the fake Hersir Cloud last saw PC. The frames are C6 and C7 on Figma page `664:2`.

| File | What it shows |
|---|---|
| `18-c6-chat-offline-375-*.png` | C6: the chat stays under the band *No connection. What is here stays, and a new message waits on this phone.*, and a message written then has *Waits for the connection · Cancel* under it. It went by itself once the phone was online. |
| `19-c7-chat-computer-asleep-375-*.png` | C7: PC with the hollow ring in the top bar, the band *PC is asleep since 11:23. The Chief answers when it wakes.* with **Switch** (it opens Switch computer), and a message sent then with *Waits for PC*. It went once PC answered again (the phone asks every 30 s). |

## HT-151: blocks on a phone

At 375 × 812 (at 2×), dark and light, in Playwright's headless Chromium with a touch screen, from the PWA built with the
browser tests' fixture against `web_host` (as HT-146's). The Chief's question came from its own `ask_you` call (the fake
Claude Code's `fake-tool-calls.json`) and the permission question from `FAKE_ASK Bash`, both through PC as in a real chat.
No fake answer links a card, so in the harness's database the answer's words were changed to link KADE-1, KADE-1 was given
a pull request (`#12`, Review) and `gh` was a local stand-in that says its checks passed: nothing went to GitHub. The
fake's other replies and the `FAKE_ASK` line were reworded there as well. The frames are C4 and C5 on Figma page `664:2`.

| File | What it shows |
|---|---|
| `20-c4-chat-card-and-pull-request-375-*.png` | C4: under the answer, KADE-1's block (its id in mono, its column Review, its title, and *Not running* with the hollow ring: no agent works on it and QA hasn't given a verdict), then its pull request's block: #12, GitHub, its title and *Checks passed* with the success dot. |
| `21-c5-chat-chief-asks-and-permission-375-*.png` | C5: *The Chief asks* with the needs dot, its question, **Deploy now** and **Wait for QA** side by side without numbers, and *Type your own answer*; under it *The Chief asks to run a command*, `npm test` in mono, *On PC*, **Allow** and **Always allow** side by side and **Deny** under them. Above them the desktop's block of the card to review (card 8 builds Waiting for you). |
| `22-c5-chief-asks-answered-375-*.png` | The same question once answered: *You answered: Wait for QA*, no buttons and no dot. Allow had gone first, and the fake answered *Bash: allowed*. |
| `23-card-page-until-b2-375-*.png` | KADE-1's block tapped: the card's page (`#/task/KADE-1`) with Back, its id, title and column, until card 9 builds it. |

## HT-152: Waiting for you on a phone

At 375 × 812 (at 2×), dark and light, in Playwright's headless Chromium with a touch screen, from the PWA built with the
browser tests' fixture against `web_host` (`e2e/web/waiting-phone.spec.ts`). The things that wait are the Chief's
questions from `web_host`'s `POST /item` (*Shall I go on with …?*, with the ready answer **Yes**), so every row is *The
Chief asks* without a card; `web_host` makes no permission question or card in Review (their rows and blocks are tested in
`src/components/phone/PhoneWaiting.test.tsx`). The frames are W1 to W3 on Figma page `664:2`.

| File | What it shows |
|---|---|
| `24-w1-waiting-list-375-*.png` | W1: ☰ and *Waiting for you*, *3 things on PC*, and a row per thing with the needs dot, *The Chief asks*, *just now* on the right and its text, the newest at the bottom. The Places bar has Waiting current with its count, 3, and the needs dot. |
| `25-w2-waiting-one-open-375-*.png` | W2: the newest row tapped (`#/waiting/<id>`): Back and *The Chief asks* on top, no Places bar, and the question as the phone's block: *asked just now*, **Yes** and *Type your own answer*. |
| `26-w3-waiting-answered-375-*.png` | W3: **Yes** tapped: back on the list, which no longer has it (*2 things on PC*), the count is 2, and the line *Sent to the Chief: Yes.* PC's one chat got *Yes* as the answer. |

## HT-153: the board on a phone, read-only

At 375 × 812 (at 2×), dark and light, in Playwright's headless Chromium with a touch screen, from the PWA built with the
browser tests' fixture against `web_host` (`e2e/web/readonly-board-phone.spec.ts`). The cards are made by the fake Claude
Code in the one chat (*create task … in KADE*), so they sit in Backlog with no agent at work, no runs and no comments:
`web_host` starts no agent run. The live dot and *Frontend is working · 12 min*, the run rows and the comment rows are
tested in `src/components/phone/PhoneBoard.test.tsx`. The frames are B1 and B2 on Figma page `664:2`.

| File | What it shows |
|---|---|
| `27-b1-board-375-*.png` | B1: ☰ and *Kade portal* with ⌄ (the project picker), the columns as tabs with their counts (*Backlog 3* current, *To do*, *In progress*, *Testing* …), the Backlog cards as rows with the id in mono and the title, and *Read-only on the phone. Ask the Chief to move or change a card.* over the Places bar, with Board current. |
| `28-b2-card-page-375-*.png` | B2: a row tapped (`#/task/KADE-n`): Back and the card's id in mono, no Places bar; its title, Column *Backlog*, Agent *None*, Priority *None*; *Description*, *Runs* and *Comments*, each with its empty line; and at the foot the text box *Ask the Chief about KADE-n*. |

## HT-154: install and notifications

At 375 × 812 (at 2×), dark and light, in Playwright's headless Chromium with a touch screen and an iPhone's Safari user
agent (`navigator.standalone` false for A1 and I1, true for N1), from the PWAs the browser tests build against `web_host`
(`e2e/web/notifications.spec.ts`, which also takes them at 430 px into its results folder). The frames are I1, N1 and
A1 on Figma page `664:2`.

| File | What it shows |
|---|---|
| `29-a1-install-line-375-*.png` | A1 in Safari's tab on an iPhone: under *Use the account your computer signs in with.* the last line *On iPhone, add Hersir to your Home Screen first.* and the link **Show me how**. Android and a computer's browser don't have the line. |
| `30-i1-add-to-home-screen-375-*.png` | I1: **Show me how** tapped, a sheet from the bottom over A1 with its grabber, *Add Hersir to your Home Screen*, *On iPhone, notifications only come to Hersir on the Home Screen.*, the three steps with their icons (Share, square-plus, phone) and **Got it**. Nothing is stored yet. |
| `31-n1-notifications-375-*.png` | N1 (`#/settings/notifications`, from Settings' *Choose what PC sends this phone* once notifications are on): Back and *Notifications*, *Tell me on this phone when*, the four switches as PC has them for this phone (on, on, on, off) and *PC sends these. Each computer has its own switches.* |
