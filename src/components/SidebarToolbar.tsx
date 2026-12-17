// The closed sidebar's toolbar (GA-291; HT-24, Figma hersir-slim frame 01): at the top left of every page, on the background,
// in the row of the page's top bar. One menu button, Show sidebar, with the panel-left icon; it names itself and its key in
// its tooltip (the button's title, as on every Hersir button). HT-13: no count on it; what waits for you is in the chat.
import { PanelLeft } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { modKey } from "../lib/keys";
import { menuTip } from "../lib/sidebar";
import { HostChip } from "./HostChip";

type Props = {
  onShow: () => void;
  /** Its width in px, so the page's top bar starts after it (app.css: --side-tools). */
  onWidth?: (px: number) => void;
};

export function SidebarToolbar({ onShow, onWidth }: Props) {
  const tip = menuTip(modKey());
  const ref = useRef<HTMLDivElement>(null);
  // measured before it is drawn, and again when it grows or shrinks (the host chip, the font arriving)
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
      </button>
      {/* GA-328, HT-43: on another computer's workspace "On PC" stays in sight with the sidebar closed too */}
      <HostChip />
    </div>
  );
}
