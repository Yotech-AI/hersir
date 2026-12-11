# The Inbox

Everything that needs you waits in one list: the Chief's questions, calls that wait for your OK, commands to run, held cards and cards to review.

## What waits there

Sidebar → Inbox, with a count of what waits. From the top:

1. **From the Chief:** what it asks you in your chat with it, labelled Question or Approval: a click opens the chat at it, × dismisses it ([The chat](chief.md#the-chat)). And chats with calls that wait for your OK ([Approve with one click](chief.md#approve-with-one-click)).
2. **Run this for me:** cards whose agent asks you to run commands for it, with the commands.
3. **Cards that need you:** cards on hold, and cards waiting for your review or deploy.

With nothing there, it says "Nothing needs you."

## Why a card is on hold

- **Blocked:** a start that couldn't work ([When agents start](board.md#when-agents-start)), or a push that failed ([Hersir pushes after every run](testing.md#hersir-pushes-after-every-run)).
- **Stalled:** a run that ended twice without its result line ([One nudge](board.md#one-nudge)), or three runs that ended without a result, for example ones that failed or hit a limit.
- **Needs a decision:** an agent asked a question, or QA sent the card back three times. When it can, the Chief looks at an agent's question before you and brings you only what it can't answer; otherwise the question comes straight to you ([Agents ask the Chief first](chief.md#agents-ask-the-chief-first)).
- **Waiting for your OK:** the Chief put the card in an Auto column, or changed it there, after it used a tool from outside Hersir ([docs/agent-tools.md](../agent-tools.md#safety-rules)).

Dragging a held card back to To do or In progress takes the hold off.

## Run this for me

An agent that needs a command it may not run (sudo, an install, a command its list refuses) asks you for it. It ends with `needs_decision` and names the commands in `run_for_me` on its result line:

```
HERSIR_RESULT: {"outcome":"needs_decision","summary":"…","issues":[],"run_for_me":["sudo pacman -S libayatana-appindicator"]}
```

Older result lines still work, also ones that start with `GIZAI_RESULT:`, the line's name before. "How this run works" and the role instructions tell agents how to ask.

An agent starts a command that needs a folder with a `cd` to its full path, and sends output it must read afterwards to a file in its worktree outside `.gizai-tmp`, because Hersir empties that folder when a run starts and when it ends.

1. The card goes on hold and waits at the top of your Inbox, under what comes from the Chief, and on its Run panel: each command exactly as written, with a copy button.
2. Run the commands in a terminal and press **Done, continue**.
3. The run continues with your note that the commands were run, also saved on the card, so the agent checks that they worked and carries on.

The commands still show when Hersir's push after that run failed.

## Notifications

Hersir sends a desktop notification when:

- a card goes on hold;
- a card waits for your review or deploy;
- the Chief asks you something in your chat with it (a question or an approval), or waits for your OK on a call it couldn't make after a tool from outside Hersir;
- the Chief answered while the Hersir window was hidden or in the background.

Each kind has a switch in Settings → Notifications, all on by default. Clicking a notification while it shows opens the card or the chat, where the desktop's notifications support it (Omarchy's do). Otherwise Open Hersir in the tray brings the window back ([The window and the tray](../settings.md#the-window-and-the-tray)).

## Read more

- [The Chief](chief.md): questions, approvals and the board check.
- [The board decides who works](board.md): how cards move, and when agents start.
- [docs/memory.md](../memory.md#agents-ask-the-chief-first-ga-70): how the Chief answers agents' questions, in full.
- [docs/agent-tools.md](../agent-tools.md#safety-rules): when the Chief's calls wait for your OK.
