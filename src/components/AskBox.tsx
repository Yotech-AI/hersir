// A dialog over the window, as BackupSettings' ask (GA-328's Add a device and Add a computer; HT-148's phone request): its
// title, what it holds and its buttons. Escape and a click outside close it; Tab stays inside.
import { useEffect, useRef, type ReactNode } from "react";

/** A dialog as BackupSettings' ask: Escape and a click outside close it; Tab stays inside. */
export function AskBox({ id, title, wide, onClose, children, actions }: {
  id: string; title: string; wide?: boolean; onClose: () => void; children: ReactNode; actions: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { box.current?.querySelector<HTMLElement>("[data-autofocus], input, button")?.focus(); }, []);
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); return; }
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>("button:not([disabled]), input:not([disabled])")];
    const first = all[0], last = all[all.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus(); }
  };
  return (
    <div className="ask-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={box} className={`ask bk-ask remote-ask${wide ? " wide" : ""}`} role="dialog" aria-modal="true" aria-labelledby={`${id}-q`} onKeyDown={onKey}>
        <h2 id={`${id}-q`}>{title}</h2>
        {children}
        <div className="ask-actions">{actions}</div>
      </div>
    </div>
  );
}
