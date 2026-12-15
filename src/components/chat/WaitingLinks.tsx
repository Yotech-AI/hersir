// HT-70: the row of links under a block of Waiting for you, and under a question or an approval in the chat: each card it
// is about as a chip ("HT-55 · The Chief chat shows no…"; a click opens it beside the chat, Ctrl+click or Cmd+click on
// macOS its page) and the card's open pull request as a link ("Pull request #316", with GitHub's or Bitbucket's icon),
// which opens it in the browser. Hersir fills them from the cards themselves (`waiting()`'s `links`), not from what an
// agent wrote.
import { memo } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Github } from "lucide-react";
import { getTask, pullRequestsFor } from "../../api";
import { cardChip, pullLink, pullLinkTitle } from "../../lib/waiting";
import type { CardRef, ChatAsk, PullRequest, PullRow, WaitingLink } from "../../types";
import { ItemChip } from "../MarkdownView";
import { useOnCards } from "./ChatBlocks";

/** Bitbucket's bucket, drawn as Lucide draws its icons (Lucide has none for Bitbucket). */
function BitbucketIcon({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="M3 4h18l-2.6 16H5.6z" />
      <path d="M9 9h6l-.9 6H9.9z" />
    </svg>
  );
}

/** A pull request's link: its provider's icon and "Pull request #316"; a click opens it in the browser. */
function PullLink({ p }: { p: PullRequest }) {
  const Icon = p.provider === "bitbucket" ? BitbucketIcon : Github;
  return (
    <a className="wf-pull-link" href={p.url} title={pullLinkTitle(p.number, p.provider)}
      onClick={(e) => { e.preventDefault(); e.stopPropagation(); openUrl(p.url).catch(() => {}); }}>
      <Icon className="icon sm" />{pullLink(p.number)}
    </a>
  );
}

/** The links of a block or a message; nothing when it is about no card. */
export const WaitingLinks = memo(function WaitingLinks({ links }: { links: readonly WaitingLink[] }) {
  if (!links.length) return null;
  return (
    <ul className="wf-links" aria-label="Cards and pull requests">
      {links.map((l) => (
        <li key={l.card.id}>
          <ItemChip kind="task" itemKey={l.card.id}><span className="wf-chip-text">{cardChip(l.card)}</span></ItemChip>
          {l.pullRequest && <PullLink p={l.pullRequest} />}
        </li>
      ))}
    </ul>
  );
});

/** A pull request row as a link's pull request: only an open one (open or draft) with a number, as `waiting()` gives. */
function linkPull(r: PullRow | undefined): PullRequest | null {
  if (!r || r.number == null || (r.state !== "open" && r.state !== "draft")) return null;
  return {
    number: r.number, title: r.title, added: r.additions ?? 0, removed: r.deletions ?? 0, files: r.files ?? 0,
    qa: r.qa ?? undefined, url: r.url, provider: r.provider,
  };
}

/** The links of the cards a question or an approval names, in its order, as `waiting()` gives them: each card that is
 *  still there by its id (`taskIds`), as it is now; without ids, its identifiers (`tasks`) with no title. Each with its
 *  open pull request. */
async function askLinks(taskIds: readonly string[], tasks: readonly string[]): Promise<WaitingLink[]> {
  const [cards, rows] = await Promise.all([
    taskIds.length
      ? Promise.all(taskIds.map((id) => getTask(id).then((t) => ({ id: t.identifier, title: t.title }), () => null)))
      : Promise.resolve(tasks.map((id) => ({ id, title: "" }))),
    pullRequestsFor([...(taskIds.length ? taskIds : tasks)]).catch(() => [] as PullRow[]),
  ]);
  return cards.filter((c): c is CardRef => !!c).map((card) => ({ card, pullRequest: linkPull(rows.find((r) => r.identifier === card.id)) }));
}

const NO_LINKS: WaitingLink[] = [];

/** HT-70: under a question or an approval in the chat, the same links as its block under Waiting for you; asked again
 *  after each change to a card. */
export const AskLinks = memo(function AskLinks({ ask }: { ask: Pick<ChatAsk, "taskIds" | "tasks"> }) {
  const key = ask.taskIds.length || ask.tasks.length ? JSON.stringify([ask.taskIds, ask.tasks]) : "";
  const links = useOnCards(key, () => {
    const [ids, identifiers] = JSON.parse(key) as [string[], string[]];
    return askLinks(ids, identifiers);
  }, NO_LINKS);
  return <WaitingLinks links={links} />;
});
