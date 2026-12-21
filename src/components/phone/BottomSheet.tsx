// The phone's sheets (HT-146; design/pwa-2/README.md, *The look*): on float with yt-shadow over the scrim. A sheet from the
// bottom (C10's Switch computer, S2's Sign out, HT-149's + in the text box) has its grabber, which drags it down to close
// it, and its title; the side menu (C9) comes from the left. In a module of its own, so the text box (Composer.tsx) has it
// without the shell's places and search.
import { useEffect, useRef, useState, type CSSProperties, type PointerEvent, type ReactNode, type RefObject } from "react";

/** A sheet's keys and focus: Escape closes it; it takes the focus when it opens (the first of `first` it has, else the
 *  panel) and gives it back to what had it when it closes. `onClose` may be a new function on every render. */
export function useSheet(panel: RefObject<HTMLElement | null>, onClose: () => void, first: readonly string[] = []) {
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const opener = typeof document !== "undefined" ? (document.activeElement as HTMLElement | null) : null;
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); close.current(); } };
    window.addEventListener("keydown", key);
    const p = panel.current;
    const to = first.map((f) => p?.querySelector<HTMLElement>(f)).find(Boolean) ?? p;
    to?.focus();
    return () => { window.removeEventListener("keydown", key); opener?.focus?.(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, when the sheet opens
  }, []);
}

/** A sheet from the bottom on float (C10): its grabber, which drags it down to close it, and its title; a tap beside it
 *  closes it, as Escape does. `first`: what takes the focus when it opens, the first of them it has. `role` "alertdialog"
 *  and `describedBy` (its text's id): a sheet that asks before something that can't be undone (S2, Sign out). */
export function BottomSheet({ title, onClose, first, role = "dialog", describedBy, children }: {
  title: string; onClose: () => void; first?: readonly string[]; role?: "dialog" | "alertdialog"; describedBy?: string; children: ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);
  useSheet(panel, onClose, first);
  const drag = useRef<{ y: number; by: number } | null>(null);
  const [by, setBy] = useState(0);
  const down = (e: PointerEvent<HTMLDivElement>) => {
    drag.current = { y: e.clientY, by: 0 };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    drag.current.by = Math.max(0, e.clientY - drag.current.y);
    setBy(drag.current.by);
  };
  // dragged down by more than a row: it closes; less, and it goes back up
  const up = () => { const far = (drag.current?.by ?? 0) > 64; drag.current = null; setBy(0); if (far) onClose(); };
  const style: CSSProperties | undefined = by ? { transform: `translateY(${by}px)`, transition: "none" } : undefined;
  return (
    <div className="web-scrim sheet-scrim" onClick={onClose}>
      <div ref={panel} className="sheet" role={role} aria-modal="true" aria-labelledby="sheet-title" aria-describedby={describedBy} tabIndex={-1} style={style}
        onClick={(e) => e.stopPropagation()}>
        <div className="sheet-head" onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up}>
          <span className="sheet-grabber" aria-hidden="true" />
          <h2 id="sheet-title" className="sheet-title">{title}</h2>
        </div>
        {children}
      </div>
    </div>
  );
}
