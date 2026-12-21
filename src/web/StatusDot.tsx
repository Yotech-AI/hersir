// The status dot (HT-145; design/pwa-2/README.md, *Colours*): every status shown by colour has one, 8 px, before its word.
// live: working now; needs: needs you; success: on, done or active; danger: failed or ended; off: a hollow text-3 ring for
// asleep, offline, no plan or cancelled, which have no colour of their own. Teal is only for working now and gold only for
// needs you. The word beside it says the status, so the dot itself is hidden from screen readers.

export type Status = "live" | "needs" | "success" | "danger" | "off";

export function StatusDot({ status, className }: { status: Status; className?: string }) {
  return <span className={`status-dot${className ? ` ${className}` : ""}`} data-status={status} aria-hidden="true" />;
}
