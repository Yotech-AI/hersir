// One item's content in the Settings window (GA-389; SettingsWindow.tsx): a header with the item's name and, at its right,
// what the page's top bar and tab bar held (Save settings, the period chips, Add person), and under it the item's own
// content, which scrolls on its own.
import type { ReactNode } from "react";

/** `title`: the open item's name. `extra`: after the name, small (Usage's days). `actions`: at the header's right. */
export function WindowPane({ title, extra, actions, children, className }: {
  title: string; extra?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string;
}) {
  return (
    <>
      <header className="sw-head">
        <h3 id="sw-item" className="sw-title">{title}</h3>
        {extra}
        {actions && <div className="actions">{actions}</div>}
      </header>
      <div className={`sw-body${className ? ` ${className}` : ""}`}>{children}</div>
    </>
  );
}
