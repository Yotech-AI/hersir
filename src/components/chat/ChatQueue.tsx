// The messages queued in a chat while it answers (the Chief chat's and, HT-71, a Coordinator's conversation's): each with
// Edit and Remove, and once they wait (the answer before them stopped or failed, or a restart) Send now and Remove.
import { useState } from "react";
import { Pencil, X } from "lucide-react";
import { editQueuedChat, removeQueuedChat, sendChatQueue } from "../../api";
import type { QueuedMessage } from "../../types";
import { BusyButton } from "../BusyButton";
import type { ChatButtons } from "./Composer";
import { UserBubble } from "./ChatMessage";

/** A message queued while it answers: it goes when the answer is done, or waits for Send now. `readOnly`: in an earlier
 *  chat it can only be removed. */
function Queued({ q, waiting, readOnly, onError }: { q: QueuedMessage; waiting: boolean; readOnly: boolean; onError: (e: string) => void }) {
  const [edit, setEdit] = useState<string | null>(null);
  // With files, the text may be empty.
  const empty = (text: string) => !text.trim() && !q.files?.length;
  const save = () => {
    if (edit === null || empty(edit)) return;
    editQueuedChat(q.id, edit).then(() => setEdit(null)).catch((e) => onError(String(e)));
  };
  return (
    <div className="chat-msg user queued">
      {edit === null ? <UserBubble text={q.bodyMd} files={q.files} meta={q.meta} /> : (
        <div className="bubble editing">
          <textarea className="input" aria-label="Edit the queued message" value={edit} autoFocus rows={Math.min(8, edit.split("\n").length + 1)}
            onChange={(e) => setEdit(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); save(); } if (e.key === "Escape") setEdit(null); }} />
          <div className="q-edit"><button className="btn sm" onClick={() => setEdit(null)}>Cancel</button><button className="btn sm primary" onClick={save} disabled={empty(edit)}>Save</button></div>
        </div>
      )}
      <div className="q-meta">
        <span>{waiting ? "Waiting: the answer before it didn't finish" : "Queued: goes when this answer is done"}</span>
        {edit === null && !readOnly && <button className="btn ghost sm icon-only" aria-label="Edit" title="Edit" onClick={() => setEdit(q.bodyMd)}><Pencil className="icon sm" /></button>}
        <button className="btn ghost sm icon-only" aria-label="Remove" title="Remove" onClick={() => removeQueuedChat(q.id).catch((e) => onError(String(e)))}><X className="icon sm" /></button>
      </div>
    </div>
  );
}

/** The queue of the thread `threadId`, under its conversation; nothing when it is empty. `canSend` false: no Send now (an
 *  earlier chat). `pending`: Send now spins until its messages have gone. */
export function ChatQueue({ queue, threadId, working, readOnly = false, canSend = true, pending, onError }: {
  queue: QueuedMessage[]; threadId: string; working: boolean; readOnly?: boolean; canSend?: boolean; pending: ChatButtons;
  onError: (e: string) => void;
}) {
  if (queue.length === 0) return null;
  // The queue goes by itself when the answer is done; after a stopped or failed answer (or a restart) it waits.
  const waiting = queue.filter((q) => !working || q.held);
  const fail = (e: unknown) => onError(String(e));
  return (
    <div className="chat-queue" aria-label="Queued messages">
      {queue.map((q) => <Queued key={q.id} q={q} waiting={!working || q.held} readOnly={readOnly} onError={onError} />)}
      {waiting.length > 0 && (
        <div className="q-actions">
          {canSend && <BusyButton className="btn sm primary" pending={pending} name="send" busyLabel="Sending…" onClick={() => pending.act("send", () => sendChatQueue(threadId), fail)}
            title={working ? "They go when this answer is done" : "They go together, in the order written"}>Send now</BusyButton>}
          <button className="btn sm" disabled={!!pending.busy} onClick={() => Promise.all(waiting.map((q) => removeQueuedChat(q.id))).catch(fail)}>Remove</button>
        </div>
      )}
    </div>
  );
}
