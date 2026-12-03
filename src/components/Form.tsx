import type { ReactNode } from "react";

/* GA-393: in the Settings window (.settings-panel, src/styles/app.css) the same markup is laid out as Claude Desktop's
   settings: a section is its title (and at most one short line) above its rows, and each field is a row with its label
   and hint at the left and its control at the right, a thin line between rows; a `wide` field (a list or a block) keeps
   its label above it, full width. The CSS does it, not a React context, so the drawers that use Field keep their
   two-column grid and these stay plain functions without hooks. */

/** A form section: a short intro column (heading + one sentence) beside a two-column field grid. `id` is the section's,
 *  for a link that opens the form there. */
export function FormSection({ id, title, text, children }: { id?: string; title: string; text?: ReactNode; children: ReactNode }) {
  return (
    <section className="form-section" id={id}>
      <header><h3>{title}</h3>{text && <p>{text}</p>}</header>
      <div className="fields">{children}</div>
    </section>
  );
}

/** One field: label, control, then a hint, warning or error. `wide` spans both columns; `id` is the field's own.
 *  `keepHint`: the hint stays beside a warning or error, before it (a hint with a value worked out for this computer,
 *  such as Settings' Memory for agent runs, GA-393). */
export function Field({ id, label, hint, warn, error, wide, keepHint, htmlFor, children }: {
  id?: string; label: string; hint?: ReactNode; warn?: string | null; error?: string | null; wide?: boolean; keepHint?: boolean; htmlFor?: string; children: ReactNode;
}) {
  const note = error ? <span className="error">{error}</span> : warn ? <span className="warn">{warn}</span> : null;
  const tip = hint ? <span className="hint">{hint}</span> : null;
  return (
    <div className={`field${wide ? " wide" : ""}`} id={id}>
      <label htmlFor={htmlFor}>{label}</label>
      {children}
      {note && keepHint && tip}
      {note ?? tip}
    </div>
  );
}

/** A field's controls when it has more than one (a status line above a button, a choice and a box under it): in the
 *  Settings window's rows they stack at the right as one control; elsewhere the box is left out of the layout
 *  (display: contents), so they show as before. */
export function FieldControls({ children }: { children: ReactNode }) {
  return <div className="field-controls">{children}</div>;
}
