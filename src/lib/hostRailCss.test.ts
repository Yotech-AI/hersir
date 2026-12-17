// HT-43 QA: the Computers rail left of the sidebar (GA-328's HostRail; GA-394 kept its scrollbar away) is gone, and its CSS
// with it: the window's grid has no column for it, open or closed, and the closed sidebar's toolbar starts at the window's
// own gap again. Which other computer the window shows is now the chip "On PC" (HostChip.tsx) beside the menu button: in the
// closed sidebar's toolbar and in the sidebar's head before Close sidebar, as tall as the tools beside it, its name cut off
// with an ellipsis rather than pushing the head's buttons out. Files are read from disk (Vitest hands .css back empty);
// node:fs comes in through a computed specifier, as in islands.test.ts.
import { describe, expect, it } from "vitest";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const css = { app: read("src/styles/app.css"), components: read("src/styles/components.css") };
const noComments = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, "");

/** The declarations of every rule for exactly `selector` (each selector of a list on its own), merged in order; null if none. */
function decl(text: string, selector: string): Map<string, string> | null {
  const flat = noComments(text).replace(/@media[^{]*\{([\s\S]*?\})\s*\}/g, "$1");
  const out = new Map<string, string>();
  let found = false;
  for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (!(m[1] ?? "").split(",").map((s) => s.trim().replace(/\s+/g, " ")).includes(selector)) continue;
    found = true;
    for (const d of (m[2] ?? "").split(";")) {
      const at = d.indexOf(":");
      if (at > 0) out.set(d.slice(0, at).trim(), d.slice(at + 1).trim().replace(/\s+/g, " "));
    }
  }
  return found ? out : null;
}

describe("the rail's CSS is gone (HT-43)", () => {
  it.each([".host-rail", ".host-tile", ".has-rail", ".host-badge", ".host-corner", ".host-dot", ".host-add", ".host-name", ".host-sign"])(
    "no rule names %s", (sel) => {
      const code = noComments(css.app) + noComments(css.components);
      expect(code).not.toMatch(new RegExp(`${sel.replace(".", "\\.")}(?![\\w-])`));
    });

  it("the window's grid has no rail column, open or closed, and the closed sidebar's toolbar sits 12px from the window's edge (HT-38)", () => {
    expect(decl(css.app, ".app.has-rail")).toBeNull();
    expect(decl(css.app, ".app.has-rail.side-closed")).toBeNull();
    expect(decl(css.app, ".app.has-rail .side-tools")).toBeNull();
    // HT-38 (the flat window) put it 12px from the window's left edge; sidebarClosedCss.test.ts has the rest of its place
    expect(decl(css.app, ".side-tools")?.get("left")).toBe("12px");
  });
});

describe("the chip \"On PC\" beside the menu button (HT-43)", () => {
  const chip = decl(css.app, ".host-chip")!;

  it("is a button as tall as the tools beside it, in the toolbar's row and the sidebar's head", () => {
    expect(chip).not.toBeNull();
    expect(chip.get("height")).toBe("var(--size-tool)");
    expect(chip.get("display")).toBe("inline-flex");
    expect(chip.get("align-items")).toBe("center");
    expect(chip.get("cursor")).toBe("pointer");
    // its font is the window's, not the browser's button font
    expect(chip.get("font")).toBe("inherit");
  });

  it("a long name is cut off with an ellipsis: the chip shrinks to a cap and its words don't wrap, so Close sidebar stays in the head", () => {
    expect(chip.get("min-width")).toBe("0");
    expect(chip.get("max-width")).toMatch(/^\d+px$/);
    expect(chip.get("flex")).toBe("0 1 auto");
    const words = decl(css.app, ".host-chip > span")!;
    expect([words.get("overflow"), words.get("text-overflow"), words.get("white-space"), words.get("min-width")]).toEqual(["hidden", "ellipsis", "nowrap", "0"]);
    // the head's name takes the room that is left
    expect(decl(css.components, ".side-name")?.get("flex")).toBe("1");
    expect(decl(css.components, ".side-name")?.get("min-width")).toBe("0");
  });

  it("its state icon is small and doesn't shrink; an older Hersir's is gold (needs you), as the rail's corner was", () => {
    const icon = decl(css.app, ".host-chip .icon")!;
    expect([icon.get("width"), icon.get("height"), icon.get("flex")]).toEqual(["14px", "14px", "none"]);
    expect(decl(css.app, '.host-chip[data-state="old_version"] .icon')?.get("color")).toBe("var(--needs)");
  });

  it("a hover on the background (the closed sidebar's toolbar) and on the sidebar island each have their own colour; the focus ring shows", () => {
    expect(decl(css.app, ".host-chip:hover")?.get("background")).toBe("var(--canvas-hover)");
    expect(decl(css.app, ".side .host-chip:hover")?.get("background")).toBe("var(--hover)");
    expect(decl(css.app, ".host-chip:focus-visible")?.get("outline")).toBe("2px solid var(--focus)");
  });
});
