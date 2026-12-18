// GA-400 QA: the PWA's manifest and icons (public/), what Chrome's Install app and iOS's Home Screen read: a name,
// start_url and scope at the root, display standalone, the app's colours, and PNG icons whose real sizes are the ones the
// manifest says (192 and 512 px, and a maskable 512), each file in public/; web.html links the manifest, the
// apple-touch-icon (180 px) and the favicon. Files are read from disk; node:fs comes in through a computed specifier, as
// in rebrand.test.ts. The app's own builds (not the PWA's) take nothing from public/.
import { describe, expect, it } from "vitest";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const zlib = await import(/* @vite-ignore */ ["node", "zlib"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const bytes = (path: string): Uint8Array => new Uint8Array(fs.readFileSync(new URL(`../../${path}`, import.meta.url)));

/** A PNG's width and height from its IHDR, and whether it is a PNG at all. */
function png(path: string): { width: number; height: number } {
  const b = bytes(path);
  expect([...b.subarray(0, 8)], `${path} is a PNG`).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const v = new DataView(b.buffer, b.byteOffset);
  return { width: v.getUint32(16), height: v.getUint32(20) };
}

/** An 8-bit RGBA PNG's pixels (HT-130 QA), as src/brand.test.ts decodes the app's icons. */
function pixels(path: string) {
  const b = bytes(path), v = new DataView(b.buffer, b.byteOffset);
  let p = 8, w = 0, h = 0;
  const idat: Uint8Array[] = [];
  while (p < b.length) {
    const len = v.getUint32(p), type = String.fromCharCode(...b.subarray(p + 4, p + 8));
    if (type === "IHDR") {
      [w, h] = [v.getUint32(p + 8), v.getUint32(p + 12)];
      expect([path, b[p + 16], b[p + 17]], "an 8-bit RGBA PNG").toEqual([path, 8, 6]);
    }
    if (type === "IDAT") idat.push(b.subarray(p + 8, p + 8 + len));
    p += 12 + len;
  }
  const all = new Uint8Array(idat.reduce((n, d) => n + d.length, 0));
  idat.reduce((at, d) => { all.set(d, at); return at + d.length; }, 0);
  const raw = zlib.inflateSync(all) as Uint8Array, stride = w * 4, px = new Uint8Array(h * stride);
  for (let y = 0; y < h; y++) {
    const filter = raw[y * (stride + 1)] ?? 0;
    for (let x = 0; x < stride; x++) {
      const val = raw[y * (stride + 1) + 1 + x] ?? 0, a = x >= 4 ? px[y * stride + x - 4] ?? 0 : 0, up = y ? px[(y - 1) * stride + x] ?? 0 : 0;
      const c = x >= 4 && y ? px[(y - 1) * stride + x - 4] ?? 0 : 0, pa = Math.abs(up - c), pb = Math.abs(a - c), pc = Math.abs(a + up - 2 * c);
      px[y * stride + x] = (val + [0, a, up, (a + up) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? up : c][filter]!) & 255;
    }
  }
  return { w, h, px, at: (x: number, y: number) => Array.from(px.subarray((y * w + x) * 4, (y * w + x) * 4 + 4)) };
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

// HT-130 QA: the PWA's icons are the app icon's new look, hersir.dev's blue H (#2563eb) on a white badge, made by
// design/brand/make-icons.mjs; since HT-133 from the website's badge master, design/brand/hersir-badge.svg
describe("the PWA's icons: the blue longboat H on a white badge (HT-130)", () => {
  const isBlue = (px: Uint8Array, i: number) => px[i * 4] === 0x25 && px[i * 4 + 1] === 0x63 && px[i * 4 + 2] === 0xeb && px[i * 4 + 3] === 255;
  // any pixel of the H or its smoothing: bluer than it is red, on the white
  const bluish = (px: Uint8Array, i: number) => px[i * 4 + 3]! > 0 && px[i * 4 + 2]! - px[i * 4]! > 40;
  const amber = (px: Uint8Array, i: number) => px[i * 4] === 0xf2 && px[i * 4 + 1] === 0xa5 && px[i * 4 + 2] === 0x3a;

  it("icon-192.png and icon-512.png are the master: the blue H on the white badge, the corners see-through", () => {
    for (const [f, size] of [["public/icon-192.png", 192], ["public/icon-512.png", 512]] as const) {
      const im = pixels(f), n = size * size;
      expect([f, im.w, im.h]).toEqual([f, size, size]);
      let blue = 0, old = 0;
      for (let i = 0; i < n; i++) { if (isBlue(im.px, i)) blue++; if (amber(im.px, i)) old++; }
      expect([f, blue > n * 0.03, old]).toEqual([f, true, 0]);
      expect([f, im.at(0, 0)[3], im.at(size >> 1, Math.round(size * 0.1))]).toEqual([f, 0, [255, 255, 255, 255]]);
    }
  });

  it("the maskable icon and the apple-touch-icon are white to the square's corners, without one see-through pixel", () => {
    for (const [f, size] of [["public/icon-maskable-512.png", 512], ["public/apple-touch-icon.png", 180]] as const) {
      const im = pixels(f), n = size * size;
      expect([f, im.w, im.h]).toEqual([f, size, size]);
      let seeThrough = 0, blue = 0;
      for (let i = 0; i < n; i++) { if (im.px[i * 4 + 3] !== 255) seeThrough++; if (isBlue(im.px, i)) blue++; }
      expect([f, seeThrough, blue > n * 0.03]).toEqual([f, 0, true]);
      for (const [x, y] of [[0, 0], [size - 1, 0], [0, size - 1], [size - 1, size - 1]]) expect([f, x, y, im.at(x, y)]).toEqual([f, x, y, [255, 255, 255, 255]]);
    }
  });

  // HT-133 QA: the apple-touch-icon is the master on a white square (GW-63), so it keeps the master's edge, ink #131619 at
  // 10 % (231 over a whole pixel on white); the maskable icon is only the master's H on white, no badge and no edge.
  it("the apple-touch-icon shows the master's badge edge; the maskable icon has none, white along every border (HT-133)", () => {
    const apple = pixels("public/apple-touch-icon.png");
    expect(apple.at(90, 0)).toEqual([231, 231, 232, 255]);
    const mask = pixels("public/icon-maskable-512.png");
    let off = 0;
    for (let i = 0; i < 512; i++) for (const [x, y] of [[i, 0], [i, 511], [0, i], [511, i]]) if (mask.at(x!, y!).join() !== "255,255,255,255") off++;
    expect(off).toBe(0);
  });

  it("the maskable icon keeps the whole H inside its safe zone, the middle circle 80 % across", () => {
    const im = pixels("public/icon-maskable-512.png"), c = 256;
    let farthest = 0;
    for (let y = 0; y < 512; y++) for (let x = 0; x < 512; x++) if (bluish(im.px, y * 512 + x)) farthest = Math.max(farthest, Math.hypot(x + 0.5 - c, y + 0.5 - c));
    // the H reaches about 57 % of the radius; the safe zone is 40 % of the icon's width from its middle
    expect(farthest).toBeGreaterThan(0);
    expect(farthest).toBeLessThan(0.4 * 512);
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
