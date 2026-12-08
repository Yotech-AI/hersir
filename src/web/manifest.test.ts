// GA-400 QA: the PWA's manifest and icons (public/), what Chrome's Install app and iOS's Home Screen read: a name,
// start_url and scope at the root, display standalone, the app's colours, and PNG icons whose real sizes are the ones the
// manifest says (192 and 512 px, and a maskable 512), each file in public/; web.html links the manifest, the
// apple-touch-icon (180 px) and the favicon. Files are read from disk; node:fs comes in through a computed specifier, as
// in rebrand.test.ts. The app's own builds (not the PWA's) take nothing from public/.
import { describe, expect, it } from "vitest";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const bytes = (path: string): Uint8Array => new Uint8Array(fs.readFileSync(new URL(`../../${path}`, import.meta.url)));

/** A PNG's width and height from its IHDR, and whether it is a PNG at all. */
function png(path: string): { width: number; height: number } {
  const b = bytes(path);
  expect([...b.subarray(0, 8)], `${path} is a PNG`).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const v = new DataView(b.buffer, b.byteOffset);
  return { width: v.getUint32(16), height: v.getUint32(20) };
}

type Manifest = {
  id?: string; name: string; short_name?: string; start_url: string; scope?: string; display: string; background_color: string; theme_color: string;
  icons: { src: string; sizes: string; type: string; purpose?: string }[];
};
const manifest = JSON.parse(read("public/manifest.webmanifest")) as Manifest;

describe("the manifest (Chrome's Install app)", () => {
  it("names Hersir, starts at the root in its own window, with the app's colours", () => {
    expect(manifest.name).toBe("Hersir");
    expect(manifest.short_name).toBe("Hersir");
    expect(manifest.start_url).toBe("/");
    expect(manifest.scope).toBe("/");
    expect(manifest.display).toBe("standalone");
    expect(manifest.background_color).toMatch(/^#[0-9a-f]{6}$/i);
    expect(manifest.theme_color).toMatch(/^#[0-9a-f]{6}$/i);
  });

  it("icons at 192 and 512 px for any use and a maskable 512, each a PNG of the size it says", () => {
    const any = manifest.icons.filter((i) => (i.purpose ?? "any").split(" ").includes("any")).map((i) => i.sizes);
    expect(any).toEqual(expect.arrayContaining(["192x192", "512x512"]));
    expect(manifest.icons.some((i) => i.purpose === "maskable" && i.sizes === "512x512")).toBe(true);
    for (const icon of manifest.icons) {
      expect(icon.type).toBe("image/png");
      expect(icon.src.startsWith("/")).toBe(true);
      const [w, h] = icon.sizes.split("x").map(Number);
      expect(png(`public${icon.src}`), icon.src).toEqual({ width: w, height: h });
    }
  });
});

describe("web.html (the PWA's page)", () => {
  const html = read("web.html");

  it("links the manifest, the apple-touch-icon and the favicon, each in public/", () => {
    expect(html).toContain('<link rel="manifest" href="/manifest.webmanifest" />');
    expect(html).toMatch(/<link rel="apple-touch-icon" href="\/apple-touch-icon.png" \/>/);
    expect(png("public/apple-touch-icon.png")).toEqual({ width: 180, height: 180 });
    expect(html).toContain('<link rel="icon" href="/favicon.svg" type="image/svg+xml" />');
    expect(read("public/favicon.svg")).toMatch(/^<svg /);
  });

  it("the theme colour is the manifest's; iOS gets the Home Screen title Hersir", () => {
    expect(html).toContain(`<meta name="theme-color" content="${manifest.theme_color}" />`);
    expect(html).toContain('<meta name="apple-mobile-web-app-title" content="Hersir" />');
  });

  it("the app's other pages don't link it", () => {
    for (const page of ["index.html", "browser.html", "docs.html", "mcp-app.html", "mcp-host.html"]) expect(read(page), page).not.toContain("manifest.webmanifest");
  });
});
