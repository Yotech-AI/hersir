// HT-74 QA: the dot right after a card's id, on the board's cards and in the List view's rows: green (--live) while an
// agent works on the card ("<agent> is working"), orange (--needs) while it is on hold ("On hold: <reason>", the hold's kind
// in words without one), green when both, none when neither; it never pulses. A card without a dot keeps its id where it
// is, the List view's rows keep their seven cells and their Live, Chief and On hold badges, and the chat side panel's
// compact board keeps its own look. Rendered to HTML on the server as BoardLeadBadge.test.tsx does; the CSS and the two
// colours in dark and light are read from components.css and tokens.css.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Task, WorkflowState } from "../types";
import { Board } from "./Board";
import { TaskList } from "./TaskList";

const states: WorkflowState[] = [{ id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a2" }];
const task = (n: number, more: Partial<Task> = {}): Task => ({
  id: `t${n}`, identifier: `HT-${n}`, projectId: "p1", title: `Card ${n}`, descriptionMd: "", stateId: "s-prog", stateName: "In progress",
  stateCategory: "in_progress", priority: 0, labels: [], hold: null, holdReason: null, bounceCount: 0, failCount: 0, sortKey: `a${n}`,
  testing: true, createdAt: 0, updatedAt: 0, byHand: false, screenshots: null, ...more,
} as Task);

// HT-1 an agent works on it; HT-2 held with a reason; HT-3 both; HT-4 neither; HT-5 held without a reason; HT-6 held with
// its question at the Chief; HT-7 an urgent held card with the agent's letters (the fullest top line); HT-8 held with its
// question at the Chief while an agent works on it
const tasks = [
  task(1),
  task(2, { hold: "needs_decision", holdReason: "CSV or JSON?" }),
  task(3, { hold: "blocked", holdReason: "The API key is missing" }),
  task(4),
  task(5, { hold: "needs_decision", holdReason: null }),
  task(6, { hold: "needs_decision", holdReason: "Which database?", withLead: true }),
  task(7, { hold: "question", holdReason: "Which port?", priority: 1, assigneeId: "fe", assigneeName: "Frontend Agent", assigneeKind: "agent" }),
  task(8, { hold: "question", holdReason: "Which port?", withLead: true }),
];
const working = new Map([["t1", "Frontend Agent"], ["t3", "QA Agent"], ["t8", "Backend Agent"]]);

const card = (html: string, id: string) => {
  const at = html.indexOf(`data-card="${id}"`);
  if (at < 0) return "";
  const next = html.indexOf("data-card=", at + 1);
  return html.slice(html.lastIndexOf("<div", at), next < 0 ? undefined : next);
};
/** A card's top line, from its opening tag to the title. */
const top = (c: string) => c.slice(c.indexOf('<div class="top">'), c.indexOf('<div class="title">'));
const dots = (html: string) => [...html.matchAll(/class="work-dot[^"]*"/g)].length;

const live = (agent: string) => `<span class="work-dot live" role="img" aria-label="${agent} is working" title="${agent} is working"></span>`;
const held = (why: string) => `<span class="work-dot hold" role="img" aria-label="On hold: ${why}" title="On hold: ${why}"></span>`;

describe("the dot on the board's cards (HT-74)", () => {
  const html = renderToStaticMarkup(<Board states={states} tasks={tasks} working={working} onMove={() => {}} onOpen={() => {}} />);

  it("is green right after the id while an agent works on the card, its tooltip '<agent> is working'", () => {
    expect(top(card(html, "HT-1"))).toContain(`<span class="id dotted">HT-1</span>${live("Frontend Agent")}`);
  });

  it("is orange right after the id while the card is on hold, its tooltip why", () => {
    expect(top(card(html, "HT-2"))).toContain(`<span class="id dotted">HT-2</span>${held("CSV or JSON?")}`);
    // without a reason: the hold's kind in words, as StatusIcon writes it
    expect(top(card(html, "HT-5"))).toContain(`<span class="id dotted">HT-5</span>${held("needs decision")}`);
  });

  it("is green, and only green, on a card an agent works on while it is on hold", () => {
    const t = top(card(html, "HT-3"));
    expect(t).toContain(`<span class="id dotted">HT-3</span>${live("QA Agent")}`);
    expect(dots(t)).toBe(1);
    expect(t).not.toContain("work-dot hold");
  });

  it("is none on a card nobody works on and that isn't held, whose id keeps its own class and place", () => {
    const t = top(card(html, "HT-4"));
    expect(dots(t)).toBe(0);
    expect(t).toMatch(/^<div class="top"><span class="id">HT-4<\/span><\/div>$/);
  });

  it("keeps the rest of the top line as it was: On hold, the priority and the agent's letters after the dot", () => {
    expect(top(card(html, "HT-2"))).toContain(`${held("CSV or JSON?")}<span class="badge needs">On hold</span>`);
    const full = top(card(html, "HT-7"));
    expect(full).toMatch(/^<div class="top"><span class="id dotted">HT-7<\/span><span class="work-dot hold"[^>]*><\/span><span class="badge needs">On hold<\/span><span class="pri urgent"/);
  });

  it("never pulses: no pulse on a board card, also while an agent works on it", () => {
    for (const id of ["HT-1", "HT-2", "HT-3", "HT-4"]) expect(card(html, id)).not.toContain("pulse");
  });

  // GA-70 (BoardLeadBadge.test.tsx): a held card whose question is with the Chief doesn't need you yet, so it has the teal
  // Chief badge and no On hold; the orange (--needs, only for "needs you") dot mustn't say otherwise
  it("is no orange On hold dot on a held card whose question is with the Chief, which keeps its Chief badge", () => {
    const t = top(card(html, "HT-6"));
    expect(t).toContain('<span class="badge live" title="Its question is with the Chief">Chief</span>');
    expect(t).not.toContain("work-dot hold");
    expect(t).not.toContain("On hold");
  });

  // without a dot the id keeps its own class: "dotted" moves the id's auto margin to the dot, and a top line with neither
  // packs everything to the right (justify-content: flex-end), the id too
  it("keeps the id in place on a held card whose question is with the Chief: no dot, so no 'dotted' either", () => {
    expect(top(card(html, "HT-6"))).toMatch(/^<div class="top"><span class="id">HT-6<\/span><span class="badge live"/);
  });

  it("gives the id 'dotted' only when a dot follows it, on every card", () => {
    for (const t of tasks) {
      const line = top(card(html, t.identifier));
      expect(line.includes('class="id dotted"'), t.identifier).toBe(dots(line) === 1);
      if (dots(line)) expect(line, t.identifier).toContain(`<span class="id dotted">${t.identifier}</span><span class="work-dot `);
    }
  });

  it("is green on a held card whose question is with the Chief while an agent works on it, beside its Chief badge", () => {
    expect(top(card(html, "HT-8"))).toContain(`<span class="id dotted">HT-8</span>${live("Backend Agent")}<span class="badge live" title="Its question is with the Chief">Chief</span>`);
  });
});

describe("the chat side panel's compact board keeps its own look (HT-74)", () => {
  const html = renderToStaticMarkup(<Board states={states} tasks={tasks} working={working} compact onMove={() => {}} onOpen={() => {}} />);

  it("has no work dot, and still its pulse for a card an agent works on", () => {
    expect(dots(html)).toBe(0);
    expect(card(html, "HT-1")).toContain('<span class="pulse" title="Frontend Agent is working"></span>');
    expect(card(html, "HT-2")).toContain('<span class="id">HT-2</span>');
    expect(html).not.toContain("dotted");
  });
});

/** The elements right under the element whose HTML is `html` (its children), by tag name. */
function children(html: string): string[] {
  const out: string[] = [];
  let depth = 0;
  for (const m of html.matchAll(/<(\/?)([a-zA-Z][\w-]*)[^>]*?(\/?)>/g)) {
    const [, close, tag, self] = m;
    if (close) { depth--; continue; }
    if (depth === 1) out.push(tag!);
    if (!self) depth++;
  }
  return out;
}

describe("the dot in the List view's rows (HT-74)", () => {
  const html = renderToStaticMarkup(<TaskList groups={[{ key: "s-prog", label: "In progress", category: "in_progress", tasks }]}
    showHeads={false} live={working} />);
  const row = (id: string) => {
    const at = html.indexOf(`id="row-${id}"`);
    return html.slice(html.lastIndexOf("<a", at), html.indexOf("</a>", at) + 4);
  };

  it("sits in the id cell, right after the id: green, orange, green when both, none when neither", () => {
    expect(row("t1")).toContain(`<span class="id">HT-1${live("Frontend Agent")}</span>`);
    expect(row("t2")).toContain(`<span class="id">HT-2${held("CSV or JSON?")}</span>`);
    expect(row("t3")).toContain(`<span class="id">HT-3${live("QA Agent")}</span>`);
    expect(row("t3")).not.toContain("work-dot hold");
    expect(row("t4")).toContain('<span class="id">HT-4</span>');
    expect(dots(row("t4"))).toBe(0);
    expect(row("t5")).toContain(`<span class="id">HT-5${held("needs decision")}</span>`);
  });

  it("is no orange On hold dot on a row whose question is with the Chief (GA-70)", () => {
    expect(row("t6")).not.toContain("work-dot hold");
    expect(row("t6")).not.toContain("On hold:");
  });

  it("keeps each row's seven cells: status, id, title, labels, assignee, badge and date", () => {
    for (const t of tasks) expect(children(row(t.id)), t.identifier).toEqual(["svg", "span", "span", "span", "span", "span", "span"]);
  });

  it("keeps the badges: Live with its pulse, Chief and On hold", () => {
    expect(row("t1")).toContain('<span class="badge live" title="Frontend Agent is working"><span class="pulse"></span>Live</span>');
    expect(row("t3")).toContain('<span class="badge live" title="QA Agent is working"><span class="pulse"></span>Live</span>');
    expect(row("t2")).toContain('<span class="badge needs">On hold</span>');
    expect(row("t6")).toContain('<span class="badge live" title="Its question is with the Chief">Chief</span>');
    expect(row("t4")).not.toContain("badge");
  });
});

describe("its CSS and colours (HT-74)", () => {
  const fs = (globalThis as unknown as { process: { getBuiltinModule: (m: string) => { readFileSync: (u: URL, e: string) => string } } }).process.getBuiltinModule("node:fs");
  const css = fs.readFileSync(new URL("../styles/components.css", import.meta.url), "utf8");
  const tokens = fs.readFileSync(new URL("../styles/tokens.css", import.meta.url), "utf8");
  /** Every rule for exactly `sel`, joined. */
  const rule = (sel: string) => [...css.matchAll(new RegExp(`(?:^|\\n)${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*\\{([^}]*)\\}`, "g"))].map((m) => m[1]).join(" ");

  it("is a round dot 7 px wide that keeps its size, green for live and orange for on hold", () => {
    expect(rule(".work-dot")).toMatch(/width: 7px; height: 7px; border-radius: 50%/);
    expect(rule(".work-dot")).toContain("flex: none");
    expect(rule(".work-dot.live")).toContain("background: var(--live)");
    expect(rule(".work-dot.hold")).toContain("background: var(--needs)");
  });

  it("doesn't blink or pulse: no animation on any of its rules", () => {
    const all = [...css.matchAll(/(?:^|\n)([^\n{}]*work-dot[^{]*)\{([^}]*)\}/g)];
    expect(all.length).toBeGreaterThan(0);
    for (const [, sel, body] of all) expect(body, sel).not.toMatch(/animation|transition/);
  });

  it("on a card takes the id's auto margin, so a card without a dot keeps its id and the rest of the top line stays right", () => {
    expect(rule(".card .top .id")).toContain("margin-right: auto");
    expect(rule(".card .top .id.dotted")).toContain("margin-right: 0");
    expect(rule(".card .top .work-dot")).toContain("margin-right: auto");
  });

  it("leaves the List view's grid at seven columns, the dot inside the id cell beside the id", () => {
    expect(rule(".task-row")).toContain("grid-template-columns: 20px auto minmax(0, 1fr) auto 150px 64px 96px");
    expect(rule(".task-row .id")).toMatch(/display: inline-flex; align-items: center; gap: 6px/);
  });

  // the two dots are easy to tell apart, in dark and in light: hues far apart, and each stands out on a card
  const block = (sel: string) => tokens.slice(tokens.indexOf(sel)).split("}")[0]!;
  const token = (b: string, name: string) => new RegExp(`${name}:\\s*(#[0-9a-f]{6})`, "i").exec(b)?.[1] ?? "";
  const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const hue = (hex: string) => {
    const [r, g, b] = rgb(hex) as [number, number, number];
    const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
    const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return (h * 60 + 360) % 360;
  };
  const lum = (hex: string) => {
    const [r, g, b] = rgb(hex).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)) as [number, number, number];
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contrast = (a: string, b: string) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p) as [number, number]; return (x + 0.05) / (y + 0.05); };

  for (const [theme, sel] of [["dark", ':root, [data-theme="dark"]'], ["light", '[data-theme="light"]']] as const) {
    it(`has green and orange easy to tell apart on a card in ${theme}`, () => {
      const b = block(sel);
      const [green, orange, cardBg] = [token(b, "--live"), token(b, "--needs"), token(b, "--raised")];
      expect([green, orange, cardBg].every(Boolean), `${theme}: --live ${green}, --needs ${orange}, --raised ${cardBg}`).toBe(true);
      const gap = Math.abs(hue(green) - hue(orange));
      expect(Math.min(gap, 360 - gap), `${theme}: hues ${hue(green)} and ${hue(orange)}`).toBeGreaterThan(90);
      expect(contrast(green, cardBg), `${theme}: green on a card`).toBeGreaterThanOrEqual(3);
      expect(contrast(orange, cardBg), `${theme}: orange on a card`).toBeGreaterThanOrEqual(3);
    });
  }
});
