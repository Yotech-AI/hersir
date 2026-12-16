// HT-31 (Figma frame 23): the chat's text box at the bottom of the Tasks page, board and list. A message sent here goes to
// the main chat (mainChat, HT-6), once, as if written there; then the chat opens with its Board tab showing the project
// the page was on (all projects: the team's board), so the board stays in view while the Chief answers. Only with a
// Chief, and not in the web app, which has no side island.
// HT-78: the box is the Chief chat's own (chat/Composer.tsx): taller while empty, + with Add files and Link an item (a
// pasted image is added as a file), no scroll bar, the pill with what the Chief answers on (the main chat's line; a pick
// sets the Chief's, as in the chat) and Send at its foot, and under it only the @ hint. The files go with the message.
// What stays the board's own: its placeholder, the send that opens the chat, no Stop (the answer shows on the Chat page).
// What is typed and added here waits in the draft `board` (HT-85), one for every project's board and list, apart from the
// Chief chat's; a send that worked clears it. The box's code holds the Markdown editor, and with it CodeMirror: it loads
// with import() when the box is first drawn, so it stays out of the files a start loads (GA-190), as TasksPage is in it.
import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { chatAgent, mainChat, sendChat, setChiefRunsOn, threadRunsOn } from "../api";
import { loadChatClis } from "../lib/chatClis";
import { go } from "../router";
import { useData } from "../lib/useData";
import { openBoardOn } from "../lib/chatSide";
import { clearDraft } from "../lib/drafts";
import { useFileCheck } from "../lib/fileCheck";
import { CLAUDE_CODE } from "../lib/clis";
import { isWebApp } from "../lib/webApp";
import type { ChatCli, RunsOn } from "../types";
import type { EditorHandle } from "./MarkdownEditor";
import type { ComposerText, ComposerWords } from "./chat/Composer";

export const BOARD_ASK_PLACEHOLDER = "Ask the Chief about the board. @ names a project or a card";

/** HT-85: the board's draft, apart from the Chief chat's. */
export const BOARD_DRAFT = "board";

/** The box's words: the Chief chat's, with the board's placeholder; while the Chief is paused, that it can't answer. */
const boardWords = (chief: (on: string) => ComposerWords, name: string, paused: boolean): ComposerWords => {
  const placeholder = paused ? `${name} is paused, so it can't answer` : BOARD_ASK_PLACEHOLDER;
  return { ...chief(""), placeholder, phone: placeholder };
};

type Box = {
  Composer: typeof import("./chat/Composer").Composer;
  chiefWords: typeof import("./chat/Composer").chiefWords;
  RunsOnPill: typeof import("./chat/RunsOnPill").RunsOnPill;
};
let loaded: Box | null = null;
let loading: Promise<Box> | null = null;
const loadBox = () => (loading ??= Promise.all([import("./chat/Composer"), import("./chat/RunsOnPill")])
  .then(([c, p]) => (loaded = { Composer: c.Composer, chiefWords: c.chiefWords, RunsOnPill: p.RunsOnPill })));

/** The text box's code once it is in (null until then); `want` false loads nothing. */
function useBox(want: boolean): Box | null {
  const [box, setBox] = useState<Box | null>(() => loaded);
  useEffect(() => {
    if (!want || box) return;
    let on = true;
    loadBox().then((b) => { if (on) setBox(b); }, () => { loading = null; });
    return () => { on = false; };
  }, [want, box]);
  return box;
}

/** `projectId`: the project the page shows (null: all projects), which the chat's Board tab opens on. */
export function BoardAsk({ projectId }: { projectId: string | null }) {
  const { data } = useData(() => chatAgent().then((a) => ({ a })), [], { counts: false });
  const lead = data?.a ?? null;
  const web = isWebApp();
  // HT-96: the box shows only with a Chief and not in the web app; without it, none of the reads below are made
  const shown = !!lead && !web;
  // HT-65: the coding CLIs for the pill, asked once when the board opens, as the Chief chat does: they don't change
  // with a write, and asking can start the login shell
  const [clis, setClis] = useState<ChatCli[]>([]);
  useEffect(() => {
    if (!shown) return;
    let alive = true;
    loadChatClis().then((c) => alive && setClis(c)).catch(() => alive && setClis([]));
    return () => { alive = false; };
  }, [shown]);
  // the main chat's id never changes (HT-6): got once, outside the read that reloads
  const [mainId, setMainId] = useState<string | null>(null);
  useEffect(() => {
    if (!shown || mainId) return;
    let alive = true;
    mainChat().then((m) => alive && setMainId(m.id)).catch(() => {});
    return () => { alive = false; };
  }, [shown, mainId]);
  // HT-65: what the Chief answers on: the main chat's line (its own, else the Chief's). HT-96: read again only after a
  // write that can change it (the main chat's Runs on, the Chief's line, Settings → Defaults), as a Coordinator's is
  const line = useData(() => (mainId ? threadRunsOn(mainId).catch(() => null) : Promise.resolve(null)), [mainId], { counts: false });
  const box = useRef<ComposerText>(null);
  const editor = useRef<EditorHandle | null>(null);
  // a second Enter or click while the first is on its way sends nothing
  const sending = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fileNote, setFileNote] = useState<string | null>(null);
  const checkAdd = useFileCheck(setFileNote);
  // starts loading beside the Chief, not after it
  const Box = useBox(!web);
  if (!lead || web) return null;
  const paused = lead.status !== "active";
  const chiefLine: RunsOn = { cli: lead.adapter || CLAUDE_CODE, model: lead.model ?? null, effort: lead.effort ?? null };
  const runsOn = line.data ?? chiefLine;
  // a pick sets the Chief's line and clears the main chat's own, as the Chief chat's pill does: the Chat page shows it too
  const pickLine = async (r: RunsOn) => {
    await setChiefRunsOn(r);
    line.setData(r);
  };

  const send = async (typed?: string) => {
    const text = (typed ?? box.current?.text() ?? "").trim();
    const files = box.current?.files() ?? [];
    // HT-23: the picks of the pills for the projects it names, as the Chat page sends them
    const picks = box.current?.picks() ?? [];
    if ((!text && files.length === 0) || paused || sending.current) return;
    sending.current = true;
    setBusy(true);
    setError(null);
    try {
      const chat = mainId ?? (await mainChat()).id;
      const id = picks.length ? await sendChat(chat, text, null, files, undefined, picks) : await sendChat(chat, text, null, files);
      clearDraft(BOARD_DRAFT);
      setFileNote(null);
      openBoardOn(id, projectId);
      go({ page: "chat" });
    } catch (e) {
      sending.current = false;
      setBusy(false);
      setError(`Couldn't send it: ${String(e).replace(/^Error:\s*/, "")}`);
    }
  };
  return (
    <div className="board-ask">
      <div className="board-ask-col">
        {error && <div className="chat-banner bad" role="alert">{error}</div>}
        {fileNote && (
          <div className="chat-banner warn" role="alert"><span>{fileNote}</span>
            <button className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={() => setFileNote(null)}><X className="icon sm" /></button></div>
        )}
        {Box ? (
          <Box.Composer box={box} draftKey={BOARD_DRAFT} words={boardWords(Box.chiefWords, lead.name, paused)} onCheck={checkAdd} onNote={setFileNote}
            onSend={(md) => { void send(md); }} working={false} disabled={paused} busy={busy} editor={editor} autoFocus={false} picks
            picker={<Box.RunsOnPill who="" value={runsOn} clis={clis} onPick={pickLine} />} />
        ) : <div className="composer-box composer-tall board-ask-wait" aria-hidden="true" />}
      </div>
    </div>
  );
}
