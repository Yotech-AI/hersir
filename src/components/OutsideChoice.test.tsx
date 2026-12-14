// GA-418 QA: the Chief's one switch in its agent form → Permissions (HT-20): After the Chief uses a tool
// from outside Hersir: Ask for my OK (the default, also for an agent saved before) or Auto, with the warning under Auto.
// Only the form of an agent with Chat on shows it. Rendered to HTML on the server; the choice is used on the element tree.
import { describe, expect, it } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { OutsideChoice } from "./OutsideChoice";
import { AgentDrawer } from "./AgentForm";
import { draftFrom } from "../lib/agents";
import type { Member } from "../types";

const LABEL = "After the Chief uses a tool from outside Hersir:";
const AUTO_TEXT = "Nothing waits for your OK: what the Chief does runs at once in every chat, also after it used the web, the browser or an MCP server. What they return could steer the Chief.";

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&")
  .replace(/\s+/g, " ").trim();
const radio = (html: string, value: string) =>
  (html.match(/<input type="radio"[^>]*>/g) ?? []).find((i) => i.includes('name="outside-auto"') && i.includes(`value="${value}"`)) ?? "";

describe("After the Chief uses a tool from outside Hersir (GA-418)", () => {
  it("shows Ask for my OK and Auto as two radio buttons in a named group, Ask chosen by default", () => {
    const html = renderToStaticMarkup(<OutsideChoice auto={false} onChange={() => {}} />);
    expect(text(html)).toContain(`${LABEL} Ask for my OK Auto`);
    expect(html).toContain('role="radiogroup" aria-label="After the Chief uses a tool from outside Hersir"');
    expect(html.match(/name="outside-auto"/g)).toHaveLength(2);
    expect(radio(html, "ask")).toContain('checked=""');
    expect(radio(html, "auto")).not.toContain("checked");
    expect(text(html)).not.toContain("Nothing waits for your OK");
    expect(html).toMatch(/<label class="check"><input type="radio" [^>]*value="ask"[^>]*\/> Ask for my OK<\/label>/);
    expect(html).toMatch(/<label class="check"><input type="radio" [^>]*value="auto"[^>]*\/> Auto<\/label>/);
  });

  it("shows Auto chosen with the card's warning under it, read out when it changes", () => {
    const html = renderToStaticMarkup(<OutsideChoice auto onChange={() => {}} />);
    expect(radio(html, "auto")).toContain('checked=""');
    expect(radio(html, "ask")).not.toContain("checked");
    expect(text(html)).toContain(AUTO_TEXT);
    expect(html).toContain('aria-describedby="outside-auto-text"');
    expect(html).toMatch(/<div aria-live="polite"><span id="outside-auto-text" class="warn">/);
  });

  it("hands the form true for Auto and false for Ask", () => {
    const got: boolean[] = [];
    const tree = OutsideChoice({ auto: false, onChange: (v) => got.push(v) });
    const inputs: Record<string, unknown>[] = [];
    const walk = (n: ReactNode) => {
      if (Array.isArray(n)) n.forEach(walk);
      else if (n && typeof n === "object" && "props" in n) {
        const p = (n as ReactElement<Record<string, unknown>>).props;
        if (p.name === "outside-auto") inputs.push(p);
        walk(p.children as ReactNode);
      }
    };
    walk(tree);
    (inputs.find((p) => p.value === "auto") as { onChange: () => void }).onChange();
    (inputs.find((p) => p.value === "ask") as { onChange: () => void }).onChange();
    expect(got).toEqual([true, false]);
  });

  it("is in the Chief's agent form → Permissions (HT-20: no Tools section), and in no other agent's form", () => {
    const chief = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />);
    const permissions = chief.indexOf("<h3>Permissions</h3>");
    const at = chief.indexOf(LABEL);
    expect(at).toBeGreaterThan(permissions);
    expect(at).toBeLessThan(chief.indexOf("<h3>Instructions</h3>"));
    expect(chief).not.toContain("<h3>Tools</h3>");
    expect(chief).not.toContain(">MCP servers<");
    expect(radio(chief, "ask")).toContain('checked=""');
    for (const preset of [{ name: "Backend Agent", role: "backend" }, { name: "Scout", role: "research", chat: false }]) {
      const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={preset} onClose={() => {}} />);
      expect(html, preset.name).not.toContain(LABEL);
      expect(html, preset.name).not.toContain('name="outside-auto"');
    }
  });

  it("loads a Chief saved before the switch as Ask, and one saved with Auto as Auto", () => {
    const m = { actorId: "a1", name: "Chief", roleKey: "lead", kind: "agent", isLead: true, allowedTools: [], chatEnabled: true,
      cliTools: { webSearch: true, webFetch: false, fetchDomains: [], insecureCerts: false, builtin: [], slashCommands: false, screenshots: false } } as unknown as Member;
    expect(draftFrom(m).cliTools.outsideAuto).toBeFalsy();
    const auto = { ...m, cliTools: { ...m.cliTools, outsideAuto: true } } as Member;
    expect(draftFrom(auto).cliTools.outsideAuto).toBe(true);
  });
});
