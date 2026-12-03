import { createContext, useContext, type ReactNode } from "react";

/** GA-393: inside, the forms are laid out as Claude Desktop's settings: a section is its title (and at most one short
 *  line) above its rows, and each field is a row with its label at the left and its control at the right, a thin line
 *  between rows. A `wide` field (a list or a block) keeps its label above it, full width. Only the Settings window turns
 *  this on, so the drawers that use Field keep their two-column grid. */
const Rows = createContext(false);

export function FormRows({ children }: { children: ReactNode }) {
  return <Rows.Provider value={true}>{children}</Rows.Provider>;
}

/** A form section: a short intro column (heading + one sentence) beside a two-column field grid; in FormRows, the
 *  heading and its line above the rows. `id` is the section's, for a link that opens the form there. */
export function FormSection({ id, title, text, children }: { id?: string; title: string; text?: ReactNode; children: ReactNode }) {
  const rows = useContext(Rows);
  return (
    <section className={`form-section${rows ? " rows" : ""}`} id={id}>
      <header><h3>{title}</h3>{text && <p>{text}</p>}</header>
      <div className="fields">{children}</div>
    </section>
  );
}

/** One field: label, control, then a hint, warning or error. `wide` spans both columns; `id` is the field's own. In
 *  FormRows: the label with its hint under it at the left, the control at the right, centred on the row, and a warning or
 *  error under the row, in full, the hint staying (Memory for agent runs keeps this computer's memory in view); a `wide`
 *  one has its label and hint above the control, full width. */
export function Field({ id, label, hint, warn, error, wide, htmlFor, children }: {
  id?: string; label: string; hint?: ReactNode; warn?: string | null; error?: string | null; wide?: boolean; htmlFor?: string; children: ReactNode;
}) {
  const rows = useContext(Rows);
  const note = error ? <span className="error">{error}</span> : warn ? <span className="warn">{warn}</span> : null;
  if (rows) {
    return (
      <div className={`field row${wide ? " wide" : ""}`} id={id}>
        <label htmlFor={htmlFor}>{label}</label>
        {hint ? <span className="hint">{hint}</span> : null}
        <div className="control">{children}</div>
        {note}
      </div>
    );
  }
  return (
    <div className={`field${wide ? " wide" : ""}`} id={id}>
      <label htmlFor={htmlFor}>{label}</label>
      {children}
      {note ?? (hint ? <span className="hint">{hint}</span> : null)}
    </div>
  );
}
