// HT-7: above the chat's text box, what the Chief asked that your next message answers (#/chat?item=<id>, where a notification
// goes), while it waits: what it is, the cards it is about and its ready answers.
import { useState } from "react";
import { X } from "lucide-react";
import { dismissItem } from "../../api";
import { askLabel } from "../../lib/chatLabels";
import type { ChatItem } from "../../types";

/** `onAnswer`: a ready answer was clicked, as the Chief wrote it. ×: it no longer waits for you, and stays in the chat. */
export function Answering({ item, disabled, onAnswer, onError }: { item: ChatItem; disabled: boolean; onAnswer: (text: string) => void; onError: (e: string) => void }) {
  const [busy, setBusy] = useState(false);
  // Chief questions: several picks or several questions are answered on the ask itself, not with one click here
  const oneClick = !item.questions || (item.questions.length === 1 && !item.questions[0]!.multiple);
  const dismiss = () => {
    setBusy(true);
    dismissItem(item.id).catch((e) => onError(String(e))).finally(() => setBusy(false));
  };
  return (
    <div className="chat-banner answering" role="group" aria-label="What you answer">
      <span className="badge needs" title="Your next message answers this">{askLabel(item)}</span>
      <span className="answering-what"><b>{item.title}</b>{item.tasks.map((t) => <span key={t} className="id">{t}</span>)}</span>
      <button type="button" className="btn ghost sm icon-only" aria-label={`Dismiss ${item.title}`} title="Dismiss: it no longer waits for you" disabled={busy} onClick={dismiss}><X className="icon sm" /></button>
      {item.answers.length > 0 && oneClick && (
        <span className="answering-ready">
          {item.answers.map((a) => <button key={a} type="button" className="btn sm" title="Sends this answer" disabled={disabled} onClick={() => onAnswer(a)}>{a}</button>)}
        </span>
      )}
    </div>
  );
}
