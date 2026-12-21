// HT-142: a notice (HT-134's `.notice`): an icon, a bold line, a second line, and its buttons at the end. `fail`: red edge.
import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";

export function Notice({ icon: I, title, text, actions, fail, role }: {
  icon: LucideIcon; title: ReactNode; text?: ReactNode; actions?: ReactNode; fail?: boolean; role?: "alert" | "status";
}) {
  return (
    <div className={`notice${fail ? " fail" : ""}`} role={role}>
      <I className="icon" aria-hidden="true" />
      <div className="grow"><b>{title}</b>{text && <span>{text}</span>}</div>
      {actions && <div className="acts">{actions}</div>}
    </div>
  );
}
