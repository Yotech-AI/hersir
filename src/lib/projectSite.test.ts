// HT-156 QA: what the screens make of a project's website (lib/projectSite.ts). The form refuses what the backend refuses,
// word for word (HT-155's contract), but stays quiet while you are still typing "http://" or "https://"; only the kept data
// URL of a PNG is ever drawn as the icon, so the webview never asks the site for anything; the project page's name is the
// site's name, else its title, else the address; "Reading the site…" only while nothing was read since the address was set.
import { describe, expect, it } from "vitest";
import { readingSite, shortAddress, siteIconSrc, siteLabel, websiteProblem, websiteTyping, WEBSITE_REFUSED } from "./projectSite";
import type { ProjectSite } from "../types";

const PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const site = (o: Partial<ProjectSite> = {}): ProjectSite =>
  ({ title: null, description: null, siteName: null, imageUrl: null, fetchedAt: 1, error: null, ...o });

describe("the Website field's check (HT-156)", () => {
  it("refuses with the contract's line, word for word", () => {
    expect(WEBSITE_REFUSED).toBe("Use a website address that starts with http:// or https://.");
  });

  it("takes http(s) with a host, and an empty field (no website)", () => {
    for (const ok of ["https://example.com", "http://example.com", "HTTPS://Example.com/shop?x=1", "  https://example.com  ", "https://localhost:8080", "", "   "]) {
      expect(websiteProblem(ok), ok).toBeNull();
    }
    expect(websiteProblem(null)).toBeNull();
    expect(websiteProblem(undefined)).toBeNull();
  });

  it("refuses anything else, so nothing is saved", () => {
    for (const bad of ["example.com", "www.example.com", "ftp://example.com", "javascript:alert(1)", "data:text/html,hi", "file:///etc/passwd",
      "https://", "http://", "https:// example.com", "https://exa mple.com", "mailto:a@example.com", `https://${"a".repeat(2050)}.com`]) {
      expect(websiteProblem(bad), bad).toBe(WEBSITE_REFUSED);
    }
  });

  it("as you type: quiet while it is still the start of http:// or https://, then the same check", () => {
    for (const typing of ["h", "H", "ht", "http", "http:", "http:/", "http://", "https", "https:/", "https://", ""]) {
      expect(websiteTyping(typing), typing).toBeNull();
    }
    expect(websiteTyping("example.com")).toBe(WEBSITE_REFUSED);
    expect(websiteTyping("e")).toBe(WEBSITE_REFUSED);
    expect(websiteTyping("ftp://x")).toBe(WEBSITE_REFUSED);
    expect(websiteTyping("https://e")).toBeNull();
    // on Save, "https://" alone is refused (the drawer checks with websiteProblem)
    expect(websiteProblem("https://")).toBe(WEBSITE_REFUSED);
  });
});

describe("the icon the screens draw (HT-156)", () => {
  it("is only the kept data URL of a PNG", () => {
    expect(siteIconSrc(PNG)).toBe(PNG);
  });

  it("anything else gives the colour dot, so the webview loads nothing from the site", () => {
    for (const no of [null, undefined, "", "https://example.com/favicon.ico", "http://example.com/icon.png", "//example.com/icon.png",
      "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=", "data:text/html;base64,PGI+aGk8L2I+", "data:image/png;base64,abc\"onerror=\"x",
      `${PNG} https://example.com/x.png`, "javascript:alert(1)"]) {
      expect(siteIconSrc(no), String(no)).toBeNull();
    }
  });
});

describe("the project page's site name (HT-156)", () => {
  it("is the site's name, else its title, else the address without its scheme", () => {
    expect(siteLabel(site({ siteName: "Shop", title: "Shop | Home" }), "https://shop.example.com/")).toBe("Shop");
    expect(siteLabel(site({ siteName: "  ", title: "Shop | Home" }), "https://shop.example.com/")).toBe("Shop | Home");
    expect(siteLabel(site(), "https://shop.example.com/")).toBe("shop.example.com");
    expect(siteLabel(null, "http://example.com/shop")).toBe("example.com/shop");
    expect(shortAddress(" HTTPS://example.com/ ")).toBe("example.com");
  });

  it("says it is reading the site only while nothing was read since the address was set", () => {
    expect(readingSite({ websiteUrl: "https://example.com", site: null })).toBe(true);
    expect(readingSite({ websiteUrl: "https://example.com", site: undefined })).toBe(true);
    expect(readingSite({ websiteUrl: "https://example.com", site: site({ error: "The site didn't answer." }) })).toBe(false);
    expect(readingSite({ websiteUrl: "https://example.com", site: site({ title: "Example" }) })).toBe(false);
    expect(readingSite({ websiteUrl: null, site: null })).toBe(false);
    expect(readingSite({ websiteUrl: "  ", site: null })).toBe(false);
  });
});
