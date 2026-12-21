import { createContext, Fragment, memo, useContext, useState } from "react";
import Markdown, { type Components } from "react-markdown";
import type { Element, ElementContent } from "hast";
import { Check, Copy, FileCode } from "lucide-react";
import remarkGfm from "remark-gfm";
import { openUrl } from "@tauri-apps/plugin-opener";
import { viewUrl } from "../lib/markdown";
import { parseItemUrl, splitItemLinks, type ItemKind } from "../lib/itemLinks";
import { openItem } from "../lib/openItem";
import { useBesideChat } from "../lib/besideChat";
import { modClick } from "../lib/keys";
import { useItemHover } from "./ItemHoverCard";

/** Plain text (a message you sent in the chat) with its links to Gizai items shown as chips. */
export function LinkedText({ text }: { text: string }) {
  return <>{splitItemLinks(text).map((p, i) => "link" in p
    ? <ItemChip key={i} kind={p.link.kind} itemKey={p.link.key}>{p.link.label}</ItemChip>
    : <Fragment key={i}>{p.text}</Fragment>)}</>;
}

/** A link to a Gizai item (the @ picker's): a chip with its name that opens the item's page in Gizai. Resting the pointer
 *  on it, or tabbing to it, shows its hover card (GA-287) in place of a browser tooltip. On the Chat page a card's chip
 *  opens the card beside the chat instead, and Ctrl+click (Cmd+click on macOS) its page (GA-297). */
export function ItemChip({ kind, itemKey, children }: { kind: ItemKind; itemKey: string; children: React.ReactNode }) {
  const hover = useItemHover(kind, itemKey);
  const beside = useBesideChat();
  const open = (e: React.MouseEvent) => {
    if (kind === "task" && beside && !modClick(e)) beside(itemKey);
    else openItem(kind, itemKey).catch(() => {});
  };
  return (
    <>
      <a {...hover.chip} className={`item-chip kind-${kind}`} href={`hersir:${kind}/${encodeURIComponent(itemKey)}`}
        onClick={(e) => { e.preventDefault(); e.stopPropagation(); hover.hide(); open(e); }}>{children}</a>
      {hover.card}
    </>
  );
}

/** The text of a Markdown node and everything under it. */
const textOf = (n: Element | ElementContent): string => (n.type === "text" ? n.value : "children" in n ? n.children.map(textOf).join("") : "");

/** A code block: its code, which wraps long lines (components.css), and Copy at its top right, which puts the code on the
 *  clipboard as written, without the newline Markdown ends it with, and shows a tick for two seconds. */
function CodeBlock({ node, children }: { node?: Element; children?: React.ReactNode }) {
  const [copied, setCopied] = useState(false);
  const copy = (e: React.MouseEvent) => {
    e.stopPropagation();
    navigator.clipboard.writeText(node ? textOf(node).replace(/\n$/, "") : "").then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    }, () => {});
  };
  return (
    <div className="code-block">
      <pre>{children}</pre>
      <button type="button" className="code-copy" aria-label={copied ? "Copied" : "Copy"} title={copied ? "Copied" : "Copy"} onClick={copy}>
        {copied ? <Check className="icon" /> : <Copy className="icon" />}</button>
    </div>
  );
}

/** T3 Code's file links: a file a chat answer names in inline code and Hersir found (AnswerRow's FileLinksIn), by the code
 *  as written: where it is (its title) and what opens it. None outside a chat answer. */
export type FileLink = { title: string; open: () => void };
export const FileLinks = createContext<ReadonlyMap<string, FileLink>>(new Map());

/** Code: inline code that is one of FileLinks is a link with a file icon (a code block's text ends in a newline, so it never
 *  is one). */
function Code({ className, children }: { className?: string; children?: React.ReactNode }) {
  const link = useContext(FileLinks).get(typeof children === "string" ? children : "");
  if (!link) return <code className={className}>{children}</code>;
  return (
    <button type="button" className="file-link" title={link.title} onClick={(e) => { e.stopPropagation(); link.open(); }}>
      <FileCode className="icon sm" /><code>{children}</code></button>
  );
}

const PLUGINS = [remarkGfm];
const COMPONENTS: Components = {
  pre: ({ node, children }) => <CodeBlock node={node}>{children}</CodeBlock>,
  code: ({ className, children }) => <Code className={className}>{children}</Code>,
  a: ({ href, children }) => {
    const item = parseItemUrl(href);
    if (item) return <ItemChip kind={item.kind} itemKey={item.key}>{children}</ItemChip>;
    return (
      <a href={href || undefined} title={href || undefined}
        onClick={(e) => { e.preventDefault(); e.stopPropagation(); if (href) openUrl(href).catch(() => {}); }}>{children}</a>
    );
  },
  // Remote images are blocked by the content security policy; show the alt text instead.
  img: ({ alt }) => <span className="faint">[image{alt ? `: ${alt}` : ""}]</span>,
};

/** GA-349: the links of Hersir's view in Claude Desktop's chat (src/widget), which has no Tauri: a web link opens with
 *  `openLink` (the host's ui/open-link), and a link to a Hersir item is its text alone, as Claude Desktop can't open it. */
const outside = new WeakMap<(url: string) => void, Components>();
function outsideComponents(openLink: (url: string) => void): Components {
  let c = outside.get(openLink);
  if (!c) {
    c = {
      a: ({ href, children }) => (parseItemUrl(href) ? <>{children}</> : (
        <a href={href || undefined} title={href || undefined} target="_blank" rel="noreferrer"
          onClick={(e) => { e.preventDefault(); e.stopPropagation(); if (href) openLink(href); }}>{children}</a>
      )),
      img: COMPONENTS.img,
    };
    outside.set(openLink, c);
  }
  return c;
}

/** Renders Markdown (GFM). Raw HTML is never rendered; links are http(s)/mailto, which open in the system browser, or hersir:
 *  (or gizai:) links to items, which show as chips and open in Hersir. Memoised on its text (GA-176): when the screen around it redraws
 *  (a streamed piece of the chat's answer, a live run's clock), the same text isn't parsed again. `openLink` (GA-349, the
 *  view in Claude Desktop's chat): web links open with it instead, and links to items are plain text. */
export const MarkdownView = memo(function MarkdownView({ md, openLink }: { md: string; openLink?: (url: string) => void }) {
  return (
    <div className="prose">
      <Markdown remarkPlugins={PLUGINS} skipHtml urlTransform={viewUrl} components={openLink ? outsideComponents(openLink) : COMPONENTS}>
        {md}
      </Markdown>
    </div>
  );
});
