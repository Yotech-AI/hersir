// The closed sidebar's toolbar (GA-291; HT-24, Figma hersir-slim frame 01): at the top left of every page, on the background,
// in the row of the page's top bar. One menu button, Show sidebar, with the panel-left icon; it names itself and its key in
// its tooltip (the button's title, as on every Hersir button). While the Inbox exists (until HT-13) the button carries the
// Inbox's count as a small badge, the sidebar's own count, so what waits stays in sight with the sidebar closed.
import { PanelLeft } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { listChatThreads, listTasks } from "../api";
import { inboxCount } from "../lib/inbox";
import { modKey } from "../lib/keys";
import { menuTip } from "../lib/sidebar";
import { useData } from "../lib/useData";
import { useWaitingItems } from "../lib/waiting";
import { useWorkspace } from "../lib/hosts";
import { HostSign } from "./HostOffline";

type Props = {
  youId: string;
  onShow: () => void;
  /** Its width in px, so the page's top bar starts after it (app.css: --side-tools). */
  onWidth?: (px: number) => void;
};

export function SidebarToolbar({ youId, onShow, onWidth }: Props) {
  // the same reads as the sidebar's Inbox row (shared while both ask), so the count is the sidebar's
  const tasks = useData(() => listTasks());
  const threads = useData(() => listChatThreads().catch(() => []));
  const asked = useWaitingItems();
  const inbox = inboxCount(tasks.data ?? [], threads.data ?? [], youId, asked);
  const tip = menuTip(inbox, modKey());
  // GA-328: on another computer's workspace its name stays in sight with the sidebar closed too
  const ws = useWorkspace();
  const ref = useRef<HTMLDivElement>(null);
  // measured before it is drawn, and again when it grows or shrinks (the count, the font arriving)
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !onWidth) return;
    const tell = () => onWidth(Math.ceil(el.getBoundingClientRect().width));
    tell();
    if (typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(tell);
    watch.observe(el);
    return () => watch.disconnect();
  }, [onWidth]);
  return (
    <div ref={ref} className="side-tools" role="group" aria-label="Sidebar actions">
      <button type="button" className="tool" data-side-toggle aria-label={tip.label} aria-expanded="false"
        title={tip.title} onClick={onShow}>
        <PanelLeft className="icon" />
        {inbox > 0 && <span className="count" aria-hidden="true">{inbox}</span>}
      </button>
      {ws.remote && ws.shown && <HostSign host={ws.shown} compact />}
    </div>
  );
}
