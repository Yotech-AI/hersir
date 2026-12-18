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
