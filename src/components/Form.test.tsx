// GA-393 QA: Form.tsx is shared by Settings and the drawers (agent, project, person, task). Settings' rows come from the
// Settings window's own CSS (.settings-panel in app.css), so Field and FormSection keep main's markup: label, control,
// then a hint, warning or error, the warning or error in the hint's place. Only `keepHint` (Settings' Memory and CPU rows)
// keeps the hint beside it, and FieldControls is left out of the layout (display: contents) outside Settings. Field and
// FormSection have no hooks, so the tests that call components as plain functions keep working.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Field, FieldControls, FormSection } from "./Form";

const fs = (globalThis as unknown as { process: { getBuiltinModule: (m: string) => { readFileSync: (u: URL, e: string) => string } } }).process.getBuiltinModule("node:fs");
const read = (file: string) => fs.readFileSync(new URL(`../styles/${file}`, import.meta.url), "utf8");
const input = <input id="x" className="input" />;

describe("Field's markup, as the drawers have it", () => {
  it("is the label, the control, then the hint; wide and id as before", () => {
    expect(renderToStaticMarkup(<Field label="Name" htmlFor="x" hint="A short line.">{input}</Field>))
      .toBe('<div class="field"><label for="x">Name</label><input id="x" class="input"/><span class="hint">A short line.</span></div>');
    expect(renderToStaticMarkup(<Field id="f" label="Notes" wide>{input}</Field>))
      .toBe('<div class="field wide" id="f"><label>Notes</label><input id="x" class="input"/></div>');
  });
  it("shows a warning or an error in the hint's place, the error first", () => {
    expect(renderToStaticMarkup(<Field label="Name" hint="A short line." warn="Careful.">{input}</Field>))
      .toBe('<div class="field"><label>Name</label><input id="x" class="input"/><span class="warn">Careful.</span></div>');
    expect(renderToStaticMarkup(<Field label="Name" hint="A short line." warn="Careful." error="Refused.">{input}</Field>))
      .toBe('<div class="field"><label>Name</label><input id="x" class="input"/><span class="error">Refused.</span></div>');
  });
  it("with keepHint keeps the hint before a warning or an error, and shows it alone otherwise", () => {
    expect(renderToStaticMarkup(<Field label="Memory" hint="This computer has 64 GB." error="Refused." keepHint>{input}</Field>))
      .toBe('<div class="field"><label>Memory</label><input id="x" class="input"/><span class="hint">This computer has 64 GB.</span><span class="error">Refused.</span></div>');
    expect(renderToStaticMarkup(<Field label="Memory" hint="This computer has 64 GB." warn="Careful." keepHint>{input}</Field>))
      .toBe('<div class="field"><label>Memory</label><input id="x" class="input"/><span class="hint">This computer has 64 GB.</span><span class="warn">Careful.</span></div>');
    expect(renderToStaticMarkup(<Field label="Memory" hint="This computer has 64 GB." keepHint>{input}</Field>))
      .toBe('<div class="field"><label>Memory</label><input id="x" class="input"/><span class="hint">This computer has 64 GB.</span></div>');
    expect(renderToStaticMarkup(<Field label="Memory" error="Refused." keepHint>{input}</Field>))
      .toBe('<div class="field"><label>Memory</label><input id="x" class="input"/><span class="error">Refused.</span></div>');
  });
  it("FormSection is its title and text above its fields; FieldControls is one box around several controls", () => {
    expect(renderToStaticMarkup(<FormSection id="s" title="Runs" text="One line."><Field label="A">{input}</Field></FormSection>))
      .toBe('<section class="form-section" id="s"><header><h3>Runs</h3><p>One line.</p></header><div class="fields"><div class="field"><label>A</label><input id="x" class="input"/></div></div></section>');
    expect(renderToStaticMarkup(<Field label="Folder"><FieldControls><span>/a</span><button>Browse…</button></FieldControls></Field>))
      .toBe('<div class="field"><label>Folder</label><div class="field-controls"><span>/a</span><button>Browse…</button></div></div>');
  });
  it("Field, FieldControls and FormSection are plain functions: they can be called without React rendering them", () => {
    expect(() => Field({ label: "A", children: input })).not.toThrow();
    expect(() => FieldControls({ children: input })).not.toThrow();
    expect(() => FormSection({ title: "A", children: input })).not.toThrow();
  });
});

/** The selectors of every rule in `css`, comments left out, each selector list split on its top-level commas. */
function selectors(css: string): string[] {
  const out: string[] = [];
  for (const m of css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{/g)) {
    const head = m[1]!.trim();
    if (head.startsWith("@")) continue;
    let depth = 0, from = 0;
    for (let i = 0; i < head.length; i++) {
      if (head[i] === "(") depth++;
      else if (head[i] === ")") depth--;
      else if (head[i] === "," && depth === 0) { out.push(head.slice(from, i).trim()); from = i + 1; }
    }
    out.push(head.slice(from).trim());
  }
  return out;
}

describe("Settings' rows are the Settings window's own CSS", () => {
  const app = read("app.css");
  const block = app.slice(app.indexOf("/* ---------- Settings' rows (GA-393)"), app.indexOf("/* ---------- the Settings window (GA-389"));
  it("every rule of the rows starts at .settings-panel, also in the narrow window's media query", () => {
    const all = selectors(block);
    expect(all.length).toBeGreaterThan(20);
    expect(all.filter((s) => !s.startsWith(".settings-panel "))).toEqual([]);
    expect(block).toMatch(/@media \(max-width: 900px\)/);
  });
  it("lays a field out as a row with its control at the right, and a wide one as a block, in the Settings window only", () => {
    expect(block).toContain(".settings-panel .fields > .field:not(.wide) { display: grid; grid-template-columns: minmax(0, 1fr) auto;");
    expect(block).toMatch(/\.settings-panel \.fields > \.field:not\(\.wide\) > :not\(label:first-child, \.hint, \.warn, \.error\) \{ grid-column: 2;[^}]*justify-self: end; align-self: center;/);
    expect(block).toMatch(/\.settings-panel \.form-section > \.fields > \* \+ \* \{ border-top: 1px solid var\(--line\); \}/);
    // a warning or an error goes under the row, full width
    expect(block).toMatch(/\.settings-panel \.fields > \.field:not\(\.wide\) > \.warn, \.settings-panel \.fields > \.field:not\(\.wide\) > \.error \{ grid-column: 1 \/ -1;/);
  });
  it("leaves the drawers' grid as it is: a form section beside its two-column fields, and FieldControls out of the layout", () => {
    const comp = read("components.css");
    expect(comp).toContain(".form-section { display: grid; grid-template-columns: 220px minmax(0, 1fr);");
    expect(comp).toContain(".fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr));");
    expect(comp).toContain(".field { display: flex; flex-direction: column; gap: 6px; min-width: 0; }");
    expect(comp).toMatch(/(^|\n)\.field-controls \{ display: contents; \}/);
    expect(selectors(comp).filter((s) => s.includes("field-controls"))).toEqual([".field-controls"]);
  });
});
