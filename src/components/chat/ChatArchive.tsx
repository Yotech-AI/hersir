// Earlier chats (#/chats, GA-46, HT-9): every chat but the one you write in, the newest activity first, and a search through
// their titles and the messages you and the Chief wrote. It takes the conversation's place, and a chat opened from it is there
// to read. The phone lists every chat here (no `main`). Nothing here hides or deletes a chat.
import { Fragment, useEffect, useState } from "react";
import { onRowsChanged, searchChatThreads } from "../../api";
import { href } from "../../router";
import { relTime } from "../../lib/format";
import { chatLabel, chatLabelTitle, chatWaits } from "../../lib/chatLabels";
import { highlight, hitAuthor, snippet } from "../../lib/chat";
import type { ChatHit, ChatStatus } from "../../types";

/** How long typing pauses before the search runs. */
const PAUSE_MS = 250;

/** The chats found for `query` (all of them for ""), asked again when a chat changes. `found.query`: the search they are for. */
function useFound(query: string) {
  const [found, setFound] = useState<{ query: string; hits: ChatHit[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    // A search that was overtaken by the next one is dropped when it answers.
    let alive = true;
    let un: (() => void) | undefined;
    const load = () => searchChatThreads(query).then((hits) => { if (alive) { setFound({ query, hits }); setError(null); } })
      .catch((e) => { if (alive) setError(String(e)); });
    load();
    onRowsChanged((table) => { if (alive && table.startsWith("chat")) load(); }).then((f) => (alive ? (un = f) : f())).catch(() => {});
    return () => { alive = false; un?.(); };
  }, [query]);
  return { found, error };
}

/** `text` with the matches of `query` highlighted. */
function Marked({ text, query }: { text: string; query: string }) {
  return <>{highlight(text, query).map((p, i) => (p.hit ? <mark key={i}>{p.text}</mark> : <Fragment key={i}>{p.text}</Fragment>))}</>;
}

/** `main`: the chat you write in, which isn't an earlier one; without it every chat is listed. */
export function ChatArchive({ live, main }: { live: ChatStatus[]; main?: string }) {
  const [text, setText] = useState("");
  const [query, setQuery] = useState("");
  useEffect(() => { const t = setTimeout(() => setQuery(text.trim()), PAUSE_MS); return () => clearTimeout(t); }, [text]);
  const { found, error } = useFound(query);
  const hits = (found?.hits ?? []).filter((h) => h.thread.id !== main);
  const q = found?.query ?? "";
  return (
    <section className="chat-main chat-archive" aria-label={main ? "Earlier chats" : "All chats"}>
      <div className="archive-head">
        <div className="chat-col">
          <input className="input archive-search" type="search" autoFocus aria-label={main ? "Search earlier chats" : "Search all chats"} placeholder="Search chat titles and messages"
            value={text} onChange={(e) => setText(e.target.value)} />
        </div>
      </div>
      <div className="chat-scroll">
        <div className="chat-col">
          {error && <div className="error-banner" role="alert">{error}</div>}
          {found && hits.length === 0 && (q
            ? <div className="empty"><b>No chats match “{q}”.</b><span>The search looks in chat titles and in your messages and the Chief's, not in tool calls or Hersir's notes.</span></div>
            : <div className="empty"><b>No earlier chats.</b><span>Chats from before your chat with the Chief show here.</span></div>)}
          {hits.length > 0 && (
            <div className="archive-list" role="list" aria-label={q ? "Chats found" : main ? "Earlier chats" : "All chats"}>
              {hits.map(({ thread: t, message: m }) => (
                <div key={t.id} role="listitem">
                  <a className="archive-row" href={href({ page: "chat", id: t.id })}>
                    <span className="top">
                      {live.some((l) => l.threadId === t.id) && <span className="pulse" />}
                      {chatLabel(t) && <span className={`badge ${chatWaits(t) ? "needs" : "outline"}`} title={chatLabelTitle(t)}>{chatLabel(t)}</span>}
                      <span className="title" title={t.title}><Marked text={t.title} query={q} /></span>
                      <span className="when" title={new Date(t.updatedAt).toLocaleString("en-GB")}>{relTime(t.updatedAt)}</span>
                    </span>
                    {m && <span className="snippet"><span className="who">{hitAuthor(m)}:</span> <Marked text={snippet(m.bodyMd ?? "", q)} query={q} /></span>}
                  </a>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
