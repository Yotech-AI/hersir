// The search (HT-28, Figma hersir-slim frame 26): Ctrl+K (Cmd+K on macOS) or the search icon in the chat's top bar opens it
// over the page. It looks through every message (yours and the Chief's, in the chat you write in and in earlier chats, also
// those the chat hasn't loaded), cards, pull requests and files on the host (src/api.ts search, HT-27), and through the
// projects, clients, Memory notes and actions it has here (lib/palette's searchItems), those under Everything only. Scopes
// as chips with their counts, and a project filter. Enter on a message shows it in its chat, marked (#/chat?at=<id>; an
// earlier chat opens read only at it); on a card or a pull request its card opens in a Card tab beside the chat.
import { useEffect, useMemo, useRef, useState } from "react";
import { listClients, listProjects, listTasks, memoryNotes, search } from "../api";
import { go } from "../router";
import { enterSays, hitSections, itemSections, markParts, moreThanShown, scopeChip, scopeLimit, SCOPES, searchedLine, searchItems,
  showMessageAgain, whenLabel,
  type PaletteItem, type Row, type Section } from "../lib/palette";
import { Building2, ChevronDown, FileText, FolderKanban, GitPullRequest, ListTodo, Paperclip, Search, SquarePen, SquareKanban, type LucideIcon } from "lucide-react";
import { folderOf, titleOf } from "../lib/memory";
import { chatNow, NO_CHAT, openCardTab, toTheChatYouWriteIn } from "../lib/chatSide";
import { isWebApp } from "../lib/webApp";
import type { Project, SearchMatch, SearchResults, SearchScope } from "../types";

const ICON: Record<PaletteItem["kind"], LucideIcon> = { task: ListTodo, project: FolderKanban, client: Building2, note: FileText, action: SquarePen };
const KIND: Record<PaletteItem["kind"], string> = { task: "Task", project: "Project", client: "Client", note: "Note", action: "Action" };
/** How long typing rests before the host is asked. */
const REST_MS = 120;

/** A snippet with its matches marked. */
function Marked({ text, ranges }: { text: string; ranges?: [number, number][] }) {
  return <>{markParts(text, ranges).map((p, i) => (p.mark ? <mark key={i}>{p.text}</mark> : <span key={i}>{p.text}</span>))}</>;
}

/** A pull request's state, as its badge says it. */
const PR_STATE: Record<string, { label: string; tone: string }> = {
  open: { label: "Open", tone: " ok" }, draft: { label: "Draft", tone: "" }, merged: { label: "Merged", tone: " info" }, closed: { label: "Closed", tone: "" },
};

/** One hit's row content. */
function HitRow({ hit }: { hit: SearchMatch }) {
  if (hit.kind === "message") {
    const who = hit.role === "user" ? "You" : hit.authorName || "Chief";
    return (
      <span className="pal-hit">
        <span className="pal-hit-head"><b>{who}</b><span className="faint">{whenLabel(hit.createdAt)}</span>
          {hit.earlier && <span className="faint pal-where">{hit.threadTitle ? `in ${hit.threadTitle}` : "in an earlier chat"}</span>}</span>
        <span className="pal-hit-line"><Marked text={hit.snippet} ranges={hit.ranges} /></span>
      </span>
    );
  }
  if (hit.kind === "card") {
    const titleMatches = hit.snippet === hit.title;
    return (
      <>
        <SquareKanban className="icon" />
        <span className="id">{hit.identifier}</span>
        <span className="pal-hit">
          <span className="pal-hit-line">{titleMatches ? <Marked text={hit.snippet} ranges={hit.ranges} /> : hit.title}</span>
          {!titleMatches && hit.snippet && <span className="pal-hit-line faint"><Marked text={hit.snippet} ranges={hit.ranges} /></span>}
        </span>
        <span className="badge">{hit.column}</span>
      </>
    );
  }
  if (hit.kind === "pull_request") {
    const state = hit.state ? PR_STATE[hit.state] ?? { label: hit.state, tone: "" } : null;
    return (
      <>
        <GitPullRequest className="icon" />
        <span className="id">{hit.number !== null ? `#${hit.number}` : hit.identifier}</span>
        <span className="pal-hit"><span className="pal-hit-line"><Marked text={hit.snippet || hit.title} ranges={hit.snippet ? hit.ranges : []} /></span></span>
        {state && <span className={`badge${state.tone}`}>{state.label}</span>}
      </>
    );
  }
  return (
    <>
      <Paperclip className="icon" />
      <span className="pal-hit"><span className="pal-hit-line"><Marked text={hit.snippet || hit.name} ranges={hit.snippet ? hit.ranges : []} /></span></span>
      <span className="faint pal-where">{hit.identifier ?? (hit.earlier ? "an earlier chat" : "the chat")}</span>
    </>
  );
}

/** Opens a card beside the chat, in a Card tab; the web app has no side panel, so there the card's own address. On a chat
 *  (the one you write in, or an earlier one you read) it opens beside it; from another page it goes to the chat you write in
 *  and opens there, once the Chat page shows that chat (lib/chatSide toTheChatYouWriteIn), not beside the chat shown last. */
function openCard(identifier: string) {
  if (isWebApp()) { go({ page: "task", id: identifier }); return; }
  const onChat = /^#\/?chat\b/.test(window.location.hash);
  // on the chat you write in while the page doesn't know it yet, it waits for it too
  if (!onChat || chatNow() === NO_CHAT) toTheChatYouWriteIn();
  if (!onChat) go({ page: "chat" });
  openCardTab(identifier);
}

/** A message in its chat: the chat you write in, or an earlier one (read only), opened at it and marked. */
function showMessage(id: string, threadId: string | null, earlier: boolean) {
  go(earlier && threadId ? { page: "chat", id: threadId, at: id } : { page: "chat", at: id });
  // the address may name it already (the same hit again): then it doesn't change, and the chat shows it again on this
  showMessageAgain(id);
}

export function CommandPalette({ open, onClose, onNewTask }: { open: boolean; onClose: () => void; onNewTask: () => void }) {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<PaletteItem[]>([]);
  const [projects, setProjects] = useState<Project[]>([]);
  const [scope, setScope] = useState<SearchScope>("all");
  const [project, setProject] = useState<string | null>(null);
  // how many hits one scope asks for: null for the host's 20, else as many as its chip counts (at most 200)
  const [limit, setLimit] = useState<number | null>(null);
  // what the host found for `for` (the query, scope and project it was asked with); kept while the next one is on its way
  const [found, setFound] = useState<{ for: string; results: SearchResults | null; error: string | null } | null>(null);
  const [sel, setSel] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    setQuery(""); setSel(0); setScope("all"); setProject(null); setLimit(null); setFound(null);
    input.current?.focus();
    // Memory notes (GA-68) by title, found by their folder too; a note that can't be listed leaves the rest.
    Promise.all([listTasks({ openOnly: false }), listProjects(), listClients(), memoryNotes().catch(() => [])]).then(([t, p, c, n]) => {
      setProjects(p);
      setItems([
        { kind: "action", id: "new-task", label: "New task", hint: "N" },
        { kind: "action", id: "chat", label: "Chat with the Chief", hint: "chat" },
        ...t.map((x) => ({ kind: "task" as const, id: x.id, label: x.title, hint: x.identifier })),
        ...p.map((x) => ({ kind: "project" as const, id: x.id, label: x.name, hint: `${x.number} ${x.key}` })),
        ...c.map((x) => ({ kind: "client" as const, id: x.id, label: x.name, hint: x.city ?? "" })),
        ...n.map((x) => ({ kind: "note" as const, id: x.id, label: titleOf(x.path), hint: folderOf(x.path) })),
      ]);
    }).catch(() => setItems([]));
  }, [open]);

  // The host is asked once typing rests; an answer to an older question is left out.
  const ask = scope === "all" ? null : limit;
  const asked = query.trim() ? JSON.stringify([query.trim(), scope, project, ask]) : "";
  useEffect(() => {
    if (!open || !asked) return;
    let live = true;
    const t = setTimeout(() => {
      (ask ? search(query.trim(), scope, project, ask) : search(query.trim(), scope, project)).then((results) => { if (live) setFound({ for: asked, results, error: null }); })
        .catch((e) => { if (live) setFound({ for: asked, results: null, error: String(e) }); });
    }, REST_MS);
    return () => { live = false; clearTimeout(t); };
  }, [open, asked]); // eslint-disable-line react-hooks/exhaustive-deps

  const sections: Section[] = useMemo(() => {
    if (!asked) {
      // nothing typed: the device's own items, as before (the first ones of each kind), under Everything only
      return scope === "all" && !project ? [{ title: "", rows: searchItems("", items).map((item) => ({ kind: "item" as const, item })) }] : [];
    }
    const hits = hitSections(found?.results, scope);
    const own = scope === "all" && !project ? itemSections(searchItems(query, items.filter((i) => i.kind !== "task"))) : [];
    return [...hits, ...own];
  }, [asked, found, scope, project, query, items]);
  const rows = useMemo(() => sections.flatMap((s) => s.rows), [sections]);
  const counts = found?.results?.counts ?? null;
  const searched = found?.results && typeof found.results.messagesSearched === "number" ? found.results.messagesSearched : null;
  const waiting = !!asked && found?.for !== asked;
  // In one scope the chip counts more hits than the host gave (a new query or project there): ask again for all of them.
  useEffect(() => {
    if (scope === "all" || !found?.results || found.for !== asked) return;
    const g = Array.isArray(found.results.groups) ? found.results.groups.find((x) => x && x.scope === scope) : undefined;
    const want = g && g.total > g.hits.length ? scopeLimit(g.total) : null;
    if (want && want > (limit ?? 0) && want > g!.hits.length) setLimit(want);
  }, [found]); // eslint-disable-line react-hooks/exhaustive-deps
  const notAll = asked && found?.for === asked && !found.error ? moreThanShown(found.results, scope) : null;

  useEffect(() => { setSel(0); }, [asked]);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(".pal-item.active")?.scrollIntoView?.({ block: "nearest" });
  }, [sel]);

  if (!open) return null;

  const choose = (row: Row | undefined) => {
    if (!row) return;
    if (row.kind === "more") { setLimit(scopeLimit(row.total)); setScope(row.scope); input.current?.focus(); return; }
    onClose();
    if (row.kind === "item") {
      const it = row.item;
      if (it.kind === "action" && it.id === "chat") go({ page: "chat" });
      else if (it.kind === "action") onNewTask();
      else if (it.kind === "note") go({ page: "memory", id: it.id });
      else go({ page: it.kind, id: it.id });
      return;
    }
    const h = row.hit;
    if (h.kind === "message") showMessage(h.id, h.threadId, h.earlier);
    else if (h.kind === "card" || h.kind === "pull_request") openCard(h.identifier);
    else if (h.messageId) showMessage(h.messageId, h.threadId, h.earlier);
    else if (h.identifier) openCard(h.identifier);
  };

  const pickScope = (s: SearchScope) => {
    setLimit(s === "all" ? null : scopeLimit(scopeChip(s, asked ? counts : null).count));
    setScope(s); setSel(0); input.current?.focus();
  };
  let index = -1;
  const projectName = projects.find((p) => p.id === project)?.name;

  return (
    <>
      <div className="pal-backdrop" onClick={onClose} />
      <div className="pal pal-search" role="dialog" aria-label="Search">
        <div className="pal-in">
          <Search className="icon" />
          <input ref={input} value={query} placeholder="Search messages, cards, pull requests, files, projects and notes" aria-label="Search"
            onChange={(e) => { setQuery(e.target.value); setSel(0); }}
            onKeyDown={(e) => {
              if (e.key === "Escape") onClose();
              else if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, rows.length - 1)); }
              else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
              else if (e.key === "Enter") { e.preventDefault(); choose(rows[sel]); }
            }} />
          <span className="kbd" aria-hidden="true">Esc</span>
        </div>
        <div className="pal-scopes" role="group" aria-label="Look in">
          {SCOPES.map((s) => {
            const chip = scopeChip(s, asked ? counts : null);
            return (
              <button key={s} type="button" className={`pal-scope${scope === s ? " on" : ""}`} aria-pressed={scope === s}
                onMouseDown={(e) => e.preventDefault()} onClick={() => pickScope(s)}>
                {chip.label}{chip.count !== null && <span className="n">{chip.count}</span>}
              </button>
            );
          })}
          <label className="pal-project" title="Look in one project">
            <span>{projectName ?? "All projects"}</span><ChevronDown className="icon sm" />
            <select aria-label="Project" value={project ?? ""} onChange={(e) => { setProject(e.target.value || null); setSel(0); input.current?.focus(); }}>
              <option value="">All projects</option>
              {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
            </select>
          </label>
        </div>
        <div className="pal-list" ref={list}>
          {found?.for === asked && found.error && <div className="pal-empty bad" role="alert">{found.error}</div>}
          {asked && !waiting && rows.length === 0 && !found?.error && <div className="pal-empty">Nothing matches “{query.trim()}”</div>}
          {!asked && rows.length === 0 && <div className="pal-empty">Type to search</div>}
          {sections.map((s) => (
            <div key={s.title || "items"} role="group" aria-label={s.title || undefined}>
              {s.title && <div className="pal-group">{s.title}</div>}
              {s.rows.map((row) => {
                const i = ++index;
                const key = row.kind === "item" ? `${row.item.kind}-${row.item.id}` : row.kind === "more" ? `more-${row.scope}`
                  : `${row.hit.kind}-${"id" in row.hit ? row.hit.id : row.hit.taskId}`;
                return (
                  <button key={key} type="button" className={`pal-item${row.kind === "hit" ? ` pal-${row.hit.kind}` : ""}${i === sel ? " active" : ""}`}
                    onMouseEnter={() => setSel(i)} onClick={() => choose(row)}>
                    {row.kind === "hit" ? <HitRow hit={row.hit} />
                      : row.kind === "more" ? <span className="faint">Show all {row.total} {s.title.toLowerCase()}</span>
                      : <ItemRow it={row.item} />}
                  </button>
                );
              })}
            </div>
          ))}
          {notAll && <div className="pal-empty">{notAll}</div>}
        </div>
        <div className="pal-foot">
          <span>↑↓ to move · {enterSays(rows[sel])} · Esc closes</span>
          {asked && searched !== null && <span>{searchedLine(searched)}</span>}
        </div>
      </div>
    </>
  );
}

/** One of the device's own items: a project, client, note, task or action. */
function ItemRow({ it }: { it: PaletteItem }) {
  const I = ICON[it.kind];
  return (
    <>
      <I className="icon" />
      {it.kind === "task" && <span className="id">{it.hint}</span>}
      <span>{it.label}</span>
      {it.kind !== "task" && it.hint && <span className="faint">{it.hint}</span>}
      <span className="kind">{KIND[it.kind]}</span>
    </>
  );
}
