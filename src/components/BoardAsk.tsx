// HT-31 (Figma frame 23): the chat's text box at the bottom of the Tasks page, board and list. A message sent here goes to
// the main chat (mainChat, HT-6), once, as if written there; then the chat opens with its Board tab showing the project
// the page was on (all projects: the team's board), so the board stays in view while the Chief answers. One box: + (links
// a project or a card, as @ does), the text, and Send. Enter sends, Shift+Enter makes a new line. Only with a Chief, and
// not in the web app, which has no side island.
import { useRef, useState } from "react";
import { ArrowUp, Plus } from "lucide-react";
import { chatAgent, mainChat, sendChat } from "../api";
import { go } from "../router";
import { useData } from "../lib/useData";
import { openBoardOn } from "../lib/chatSide";
import { isWebApp } from "../lib/webApp";
import { MarkdownEditor, type EditorHandle } from "./MarkdownEditor";

export const BOARD_ASK_PLACEHOLDER = "Ask the Chief about the board. @ names a project or a card";

/** `projectId`: the project the page shows (null: all projects), which the chat's Board tab opens on. */
export function BoardAsk({ projectId }: { projectId: string | null }) {
  const { data } = useData(() => chatAgent().then((a) => ({ a })), [], { counts: false });
  const lead = data?.a ?? null;
  const [value, setValue] = useState("");
  const editor = useRef<EditorHandle | null>(null);
  // a second Enter or click while the first is on its way sends nothing
  const sending = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!lead || isWebApp()) return null;
  const paused = lead.status !== "active";

  const send = async (typed?: string) => {
    const text = (typed ?? value).trim();
    if (!text || paused || sending.current) return;
    sending.current = true;
    setBusy(true);
    setError(null);
    try {
      const main = await mainChat();
      const id = await sendChat(main.id, text);
      openBoardOn(id, projectId);
      go({ page: "chat" });
    } catch (e) {
      sending.current = false;
      setBusy(false);
      setError(`Couldn't send it: ${String(e).replace(/^Error:\s*/, "")}`);
    }
  };
  // a click in the box around the text puts the cursor in the text
  const toText = (e: React.MouseEvent) => {
    if (paused || (e.target as Element).closest("button, .md-editor")) return;
    e.preventDefault();
    editor.current?.focus();
  };
  return (
    <div className="board-ask">
      <div className="board-ask-col">
        {error && <div className="chat-banner bad" role="alert">{error}</div>}
        <div className={`composer-box board-ask-box${paused ? " disabled" : ""}`} onMouseDown={toText}>
          <button type="button" className="btn ghost sm icon-only" disabled={paused || busy} aria-label="Link a project or a card"
            title="Link a project or a card (@)" onClick={() => editor.current?.startLink()}><Plus className="icon" /></button>
          <MarkdownEditor className="composer-editor" toolbar={false} value={value} onChange={setValue} onEnter={(md) => { void send(md); }}
            disabled={paused || busy} pickerUp handle={editor} ariaLabel="Message the Chief"
            placeholder={paused ? `${lead.name} is paused, so it can't answer` : BOARD_ASK_PLACEHOLDER} />
          <button type="button" className="btn primary sm icon-only" onClick={() => { void send(); }} disabled={paused || busy || !value.trim()}
            aria-label="Send" aria-busy={busy || undefined} title="Send (Enter)"><ArrowUp className="icon" /></button>
        </div>
      </div>
    </div>
  );
}
