// Docs from another computer, cleaned before they are drawn (GA-381, GA-375's #9). A Docs page's HTML is Markdown Hersir
// rendered in Rust with raw HTML shown as text (crates/gizai-docs/src/markdown.rs), but on another computer's workspace it
// comes from that host as the host sends it. DOMPurify keeps what that renderer writes (headings with their ids, lists,
// task lists' ticked boxes, tables and their alignment, code, quotes, links and images) and drops the rest: scripts, event
// handlers (onerror, onclick…), javascript: and other script links, <style>, <iframe>, <object>, <embed>, SVG and MathML,
// forms, and video and audio. Where DOMPurify can't run (no DOM), the HTML is shown as text: never drawn uncleaned.
import DOMPurify, { type DOMPurify as Purifier } from "dompurify";

/** A form and its controls: none is drawn. A task list's box (`<input type="checkbox" disabled>`) is kept, disabled. */
const FORMS = ["form", "button", "select", "option", "optgroup", "textarea", "datalist", "output", "fieldset", "legend", "label"];
/** The only inline style the renderer writes: a table cell's alignment. */
const ALIGN = /^text-align:\s*(left|center|right)\s*;?$/i;
/** A heading's id as the renderer makes it (slugify): kept for "On this page", also when it names one of the document's own
 *  properties (a heading "Images" or "Title"), which DOMPurify drops otherwise. */
const SLUG = /^[a-z0-9_-]+$/;

let purifier: Purifier | null = null;

function made(): Purifier | null {
  if (purifier) return purifier;
  if (typeof window === "undefined") return null;
  const p = DOMPurify(window);
  if (!p.isSupported) return null;
  p.addHook("uponSanitizeElement", (node, data) => {
    // only a task list's box: any other input goes, with its type
    if (data.tagName === "input" && (node as Element).getAttribute?.("type")?.toLowerCase() !== "checkbox") node.parentNode?.removeChild(node);
  });
  p.addHook("uponSanitizeAttribute", (node, data) => {
    if (data.attrName === "style") data.keepAttr = ALIGN.test(data.attrValue.trim());
    else if (data.attrName === "id" && /^h[1-6]$/i.test(node.nodeName) && SLUG.test(data.attrValue)) data.forceKeepAttr = true;
  });
  p.addHook("afterSanitizeAttributes", (node) => {
    if (node.nodeName === "INPUT") node.setAttribute("disabled", "");
  });
  purifier = p;
  return p;
}

/** Text as HTML, for where DOMPurify can't run. */
function escaped(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

/** A host's Docs HTML, cleaned: only what Hersir's own Markdown rendering writes. */
export function cleanDocsHtml(html: string): string {
  const p = made();
  if (!p) return escaped(html);
  return p.sanitize(html, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ["style", "iframe", "frame", "frameset", "object", "embed", "applet", "base", "link", "meta", "template",
      "video", "audio", "source", "track", "picture", ...FORMS],
    FORBID_ATTR: ["action", "formaction", "form", "srcset", "ping"],
    ALLOW_DATA_ATTR: false,
  });
}
