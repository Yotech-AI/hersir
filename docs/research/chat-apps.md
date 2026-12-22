# The Chief in Microsoft Teams, Slack, Google Chat and similar apps

Research for HT-181 by the R&D Agent, 22 December 2026. Research only: no code, design or card was made, and no
account, app, bot, token or message was made in any real workspace.

> **First version, committed early.** The table below is from what the agent knew before reading today's official
> documentation, so every platform fact in it is still **[I]**. The checked version, with links and dates, replaces it
> in a later commit of this run. What is marked [V] below was read in this repository today.

- **[V]** = verified: in this repository (file and line, on main at `d0007732`, schema 35), in Hersir Cloud's
  repository (project HC, `/home/jefsev/Herd/hersir-cloud` at `66fcaf7`, read only), or in a primary source listed
  under Sources with the date it was read. **[I]** = my judgement, or not confirmed.
- **Two different "Teams".** **Microsoft Teams** is Microsoft's chat app. **Hersir Teams** is Hersir's own feature
  (shared workspaces, `docs/teams.md`). This document always writes the full name.
- **Sending only** means the Chief sends a message to a person or channel you chose. **Two-way** means people (first
  of all you) also write to the Chief there and get its answer.

## 1. The short answer

Yes for all three, but not in the same way, and nowhere as a real user. In every one of them the Chief is an **app
with a bot identity**: it has a name and a picture you choose, and a label that says it is an app.

| | How the Chief appears | Direct message | Channel | Two-way | Needs a public address | Cost | What an admin must do |
|---|---|---|---|---|---|---|---|
| **Slack** | An app with its own name and picture, labelled APP [I] | Yes, to anyone in the workspace [I] | Yes: public, and private once invited [I] | Yes, with buttons [I] | **No** (Socket Mode: Hersir connects out) [I] | Free, also on a free workspace [I] | Allow the app, when the workspace restricts apps [I] |
| **Microsoft Teams** | A bot, labelled as an app [I] | Only after the app is installed for that person [I] | Yes, in teams where the app is installed [I] | Yes, with buttons, **only through a public address** [I] | **Yes** for two-way. No for sending only into one channel through a workflow's web address [I] | Free to run; needs a work or school tenant [I] | Allow a custom app and consent to its permissions [I] |
| **Google Chat** | A Chat app, labelled App [I] | Yes, in the app's own direct message with a person [I] | Yes, in spaces where the app is added [I] | Yes, with buttons [I] | **No** with Pub/Sub (Hersir connects out); no for sending only through a space's web address [I] | Free at this size; needs Google Workspace and a Google Cloud project [I] | Allow Chat apps; make or approve the Cloud project [I] |
| Telegram | A bot account | After the person presses Start | Yes, once added | Yes, with buttons | No | Free | Nothing |
| Discord | An app with a bot user | Limited | Yes, once added to a server | Yes, with buttons | No | Free | A server admin adds it |
| Mattermost | A bot account | Yes | Yes | Yes | No to connect; buttons need an address the server can reach | Free (own server) | Turn on bot accounts |
| Matrix | A normal user account | Yes | Yes | Yes, no buttons | No | Free | Nothing |
| WhatsApp | A business number | Only inside WhatsApp's rules for businesses | Limited | Yes | Yes | Paid per message | Business verification at Meta |
| Signal | No official bot | Unofficial only | Unofficial only | Unofficial only | No | Free | — |

All of the small table (Telegram to Signal) is [I] until the next commit.

**What works today, with no build (option 0)** [V for Hersir's side]: the Chief and the Coordinators run on your own
Claude Code setup, with your MCP servers (`docs/features/chief.md:21-30`, `src-tauri/src/chat.rs:2409-2428`). So a
chat app's MCP server or connector that you add to Claude Code is one of their tools at once. Such a message is sent
**as you**, not as the Chief [I, checked per server in the next commit]; nothing can wake the Chief when someone
writes back; and after that tool the rest of the answer waits for your Approve (`docs/agent-tools.md:135`).

## 2. The recommendation

To follow in the next commit: Slack first, in two steps (sending only, then two-way), with no Hersir Cloud in
between, and Microsoft Teams and Google Chat as places to send to through each one's own web address.

## 3. The cards it would take

To follow.

## 4. Product choices for Jefsev

To follow.

## 5. The details

To follow.

## 6. Sources

To follow.
