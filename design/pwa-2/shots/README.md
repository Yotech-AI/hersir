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
