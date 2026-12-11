// GA-345: what Hersir's view in Claude Desktop's chat gets from its tools (src-tauri/src/tools/apps.rs), word for word as
// the card's contract has it, so GA-349's card and Chief views build on these types.
//
// - `show {view, id?}` (the model's): `structuredContent` {view, id, data}.
// - `view_read {view, id?}` (the view's alone): {view, id, seq, data}; `seq` is board_changes' counter, read before the data.
// - `board_changes {since}` (the view's alone): {seq, cards, board, reload}, in `structuredContent` and as JSON text.
// - The view writes with the model's own tools, through the host: move_task, comment_on_task, start_agent_run,
//   stop_agent_run, ask_chief, chief_reply.
//
// No result passes 150,000 characters; a text cut for that ends with CUT.

/** How every text cut to keep a result small ends. */
export const CUT = "…(cut: read the rest in Hersir)";

export type ViewName = "board" | "card" | "chief";

/** A card's hold, or null. */
export type Hold = "needs_decision" | "blocked" | "stalled";

/** A label, with its colour as the board shows it (null: none). */
export type ViewLabel = { name: string; color: string | null };

/** A card on the board. `running`: an agent works on it now. `needs_you`: it is in the Inbox (on hold, or waiting for you
 *  in Review or Deploy). `project`: the project's name. */
export type BoardCard = {
  identifier: string; title: string; project: string | null; assignee: string | null; labels: ViewLabel[]; priority: number;
  hold: Hold | null; running: boolean; needs_you: boolean;
};

/** A column, in board order: its `kind` (waiting, work, testing, review, deploy, done, backlog; cancelled), how many cards
 *  it has (`total`) and the cards sent, in board order: at most 50 (20 in Backlog, Done and Cancelled), fewer on a big board. */
export type BoardColumn = { name: string; kind: string; total: number; cards: BoardCard[] };

/** The board of a project (`project`), or (null) every project on the first team's board. */
export type BoardData = { team: string; project: { key: string; name: string } | null; columns: BoardColumn[] };

/** A card's comment: the last 20, oldest first. `at`: UTC, like 2026-11-23T14:05:09Z. */
export type CardComment = { author: string; at: string; body_md: string };

/** A run on the card: the last 5, newest first. */
export type CardRun = {
  agent: string; status: string; outcome: string | null; started_at: string | null; ended_at: string | null; summary: string | null;
};

/** One card, as its page shows it. `live`: the run working on it now, with the last 200 lines of its output (when more
 *  were left out, a line CUT follows them), or null. */
export type CardData = {
  identifier: string; title: string; project: string | null; column: string; assignee: string | null; labels: ViewLabel[];
  priority: number; hold: Hold | null; hold_reason: string | null; description_md: string; acceptance_md: string | null;
  pr_url: string | null; comments: CardComment[]; runs: CardRun[]; live: { agent: string; output: string } | null;
};

/** A message in a chat with the Chief, as chief_reply gives it: yours, the Chief's or Hersir's note. */
export type ChiefMessage = { id: string; from: "you" | "Chief" | "Hersir"; time: string; text: string };

/** A chat with the Chief, as chief_reply gives it; `thread` null before the first message made the user's chat with the Chief.
 *  `draft`: what the Chief writes now, while it works. */
export type ChiefData = {
  thread: string | null; status: "working" | "waiting for you" | "answered"; messages: ChiefMessage[]; draft: string | null;
};

export type ViewData = { board: BoardData; card: CardData; chief: ChiefData };

/** show's and view_read's structuredContent. `id`: the project's key, the card's identifier or the chat's thread id; null
 *  for every project, or before the user's chat with the Chief is made. `seq`: view_read's only. */
export type ViewResult<V extends ViewName = ViewName> = { view: V; id: string | null; seq?: number; data: ViewData[V] };

/** board_changes' answer: `seq` the counter now (ask with it next), `cards` the identifiers of the cards that changed since,
 *  `board` true when columns, labels, agents, people, projects or teams changed, `reload` true when too much changed (or
 *  since is from before a restore): read the view again. */
export type Changes = { seq: number; cards: string[]; board: boolean; reload: boolean };

/** A view's result in a tool's structuredContent; null when it isn't one. */
export function viewOf(structured: unknown): ViewResult | null {
  const v = structured as Partial<ViewResult> | null | undefined;
  if (!v || typeof v !== "object" || (v.view !== "board" && v.view !== "card" && v.view !== "chief") || !v.data || typeof v.data !== "object") return null;
  return { view: v.view, id: typeof v.id === "string" ? v.id : null, seq: typeof v.seq === "number" ? v.seq : undefined, data: v.data } as ViewResult;
}

/** board_changes' answer in a tool's structuredContent; null when it isn't one. */
export function changesOf(structured: unknown): Changes | null {
  const c = structured as Partial<Changes> | null | undefined;
  if (!c || typeof c.seq !== "number" || !Array.isArray(c.cards)) return null;
  return { seq: c.seq, cards: c.cards, board: !!c.board, reload: !!c.reload };
}

// ---- GA-349: the card's and the Chief's views, and the answers of the tools the view writes with ----------------------

/** The card in a view's data; null when it isn't one. Lists and texts left out come as empty. */
export function cardOf(data: unknown): CardData | null {
  const c = data as Partial<CardData> | null | undefined;
  if (!c || typeof c !== "object" || typeof c.identifier !== "string") return null;
  return {
    identifier: c.identifier, title: String(c.title ?? ""), project: c.project ?? null, column: String(c.column ?? ""), assignee: c.assignee ?? null,
    labels: Array.isArray(c.labels) ? c.labels : [], priority: typeof c.priority === "number" ? c.priority : 0, hold: c.hold ?? null,
    hold_reason: c.hold_reason ?? null, description_md: String(c.description_md ?? ""), acceptance_md: c.acceptance_md ?? null, pr_url: c.pr_url ?? null,
    comments: Array.isArray(c.comments) ? c.comments : [], runs: Array.isArray(c.runs) ? c.runs : [], live: c.live ?? null,
  };
}

/** A chat with the Chief in a view's data, or in chief_reply's answer; null when it isn't one. */
export function chiefOf(data: unknown): ChiefData | null {
  const c = data as Partial<ChiefData> | null | undefined;
  if (!c || typeof c !== "object" || !Array.isArray(c.messages)) return null;
  const status = c.status === "working" || c.status === "waiting for you" ? c.status : "answered";
  return { thread: typeof c.thread === "string" ? c.thread : null, status, messages: c.messages, draft: typeof c.draft === "string" ? c.draft : null };
}

/** ask_chief's answer: the chat the message went to, and the message's id. */
export type Sent = { thread: string; message: string | null };

/** ask_chief's answer, from its JSON text; null when it isn't one. */
export function sentOf(value: unknown): Sent | null {
  const s = value as { thread?: unknown; message?: unknown } | null | undefined;
  if (!s || typeof s !== "object" || typeof s.thread !== "string") return null;
  return { thread: s.thread, message: typeof s.message === "string" ? s.message : null };
}

/** The JSON a tool answers with as its text (the model's tools have no structuredContent); undefined when it isn't JSON. */
export function jsonOf(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

/** A card's project key, from its identifier: GA-12 → GA. Null when it has none. */
export function keyOf(identifier: string): string | null {
  const m = /^(.+)-\d+$/.exec(identifier.trim());
  return m ? m[1] : null;
}

/** Whether board_changes' answer touches the view on show, so that it is read again: a card on show that changed; on a
 *  board, a changed card of its project (by its key, so a new card counts too) or one on it, or any card on the board of
 *  every project; the board's columns, labels or people (`board`); too much (`reload`). The Chief's thread isn't on the
 *  board: its view asks chief_reply. */
export function touches(c: Changes, view: ViewName, id: string | null, onBoard: (identifier: string) => boolean = () => false): boolean {
  if (c.reload || c.board) return true;
  if (view === "card") return id !== null && c.cards.some((x) => x.toUpperCase() === id.toUpperCase());
  if (view === "board") return id === null ? c.cards.length > 0 : c.cards.some((x) => keyOf(x)?.toUpperCase() === id.toUpperCase() || onBoard(x));
  return false;
}
