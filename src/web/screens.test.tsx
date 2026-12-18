// The PWA's own screens (GA-397), word for word as GA-321 has them (design/hersir-phone.md, *Every text, word for word*):
// S1 Sign in, S3 Pair with a computer, S4 waiting, paired and refused, S8 No connection, and P3's YOUR COMPUTERS. Rendered
// to markup (react-dom/server); the texts are compared without their tags.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { HostSwitcher, NoConnection, PairStart, PairWait, SignIn, hostLine, orList } from "./screens";
import type { Host } from "../types";

/** The page's text: tags out, entities read, spaces as one. */
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&")
  .replace(/\s+/g, " ").trim();

const host = (h: Partial<Host> & Pick<Host, "id" | "name" | "state">): Host => ({ offlineSince: null, projects: [], inbox: 0, message: null, ...h } as Host);

describe("GA-321's screens, word for word", () => {
  it("S1 Sign in", () => {
    const html = renderToStaticMarkup(createElement(SignIn, { onSignIn: async () => {}, cloudSite: "https://cloud.hersir.dev" }));
    expect(text(html)).toBe("Hersir Sign in to Hersir Cloud See and work on your computers' projects from this phone: their boards, cards and chats. "
      + "Your computers do the work. Sign in No account yet? Create one at cloud.hersir.dev , with Personal: Cloud Backup and Hersir on your other devices.");
    expect(html).toContain("<h1 class=\"t-drawer-title\">Sign in to Hersir Cloud</h1>");
    // why it shows again
    const again = renderToStaticMarkup(createElement(SignIn, { problem: "This device was removed from Hersir Cloud on the account page. Sign in to use it again.",
      onSignIn: async () => {}, cloudSite: "https://cloud.hersir.dev" }));
    expect(again).toContain('role="alert"');
    expect(text(again)).toContain("This device was removed from Hersir Cloud on the account page. Sign in to use it again.");
  });

  it("S3 Pair with a computer: the three steps, the code field and its hint, Pair", () => {
    const html = renderToStaticMarkup(createElement(PairStart, { onPair: async () => {} }));
    expect(text(html)).toBe("Hersir Pair with a computer Hersir on your phone works with the computers that hold your projects. Pair each one once; nothing is copied "
      + "to this phone. 1 On the computer, open Hersir: Settings Hersir Cloud Use from other devices Add a device. 2 Scan the code it shows with your "
      + "phone's camera. The link opens Hersir here. 3 Or type the code it shows: Code It works for 5 minutes after the computer shows it. Pair");
    expect(html).toContain('placeholder="HP-____-____-____-____-____-__"');
    // the arrows are Lucide's arrow-right (design/README.md), three of them
    expect(html.match(/lucide-arrow-right/g)).toHaveLength(3);
    // with a computer already, it has a way back; removed from one, it says so
    const removed = renderToStaticMarkup(createElement(PairStart, { onPair: async () => {}, onBack: () => {}, note: "This device was removed from PC." }));
    expect(removed).toContain('aria-label="Back"');
    expect(text(removed)).toContain("Pair with a computer This device was removed from PC.");
  });

  it("S4 waiting, paired and refused", () => {
    const until = new Date(2026, 11, 4, 14, 7).getTime();
    const props = { host: "PC", phone: "iPhone (Safari)", onPhone: () => {}, onCancel: () => {}, onOpen: () => {} };
    const waiting = text(renderToStaticMarkup(createElement(PairWait, { ...props, view: { kind: "waiting", until } })));
    expect(waiting).toBe("Hersir Pair with PC Accept this phone on PC: it asks 'Add iPhone (Safari) to PC?' and what it may do. This phone's name PC and your "
      + "account page show this name. Waiting for PC… The code works until 14:07. Cancel");
    const paired = renderToStaticMarkup(createElement(PairWait, { ...props, view: { kind: "paired" } }));
    expect(text(paired)).toContain("Paired with PC Open PC's board");
    expect(text(paired)).not.toContain("Cancel");
    // HT-145: the paired state is a success dot before its words, no longer a check icon
    expect(paired).toContain('<span class="status-dot" data-status="success" aria-hidden="true"></span><b>Paired with PC</b>');
    expect(paired).not.toContain("lucide-circle-check");
    for (const message of ["That code has expired: show a new one on PC.", "PC didn't add this phone."]) {
      const refused = renderToStaticMarkup(createElement(PairWait, { ...props, view: { kind: "refused", message } }));
      expect(refused).toContain('role="alert"');
      expect(text(refused)).toContain(message);
      expect(text(refused)).not.toContain("Waiting for PC");
    }
  });

  it("S8 No connection", () => {
    expect(text(renderToStaticMarkup(createElement(NoConnection, { hosts: ["PC", "MacBook"], onRetry: () => {} }))))
      .toBe("No connection This phone is offline, so Hersir can't reach PC or MacBook. It tries again as soon as the phone is back online. Try again");
    expect(orList(["PC"])).toBe("PC");
    expect(orList(["PC", "MacBook", "Mini"])).toBe("PC, MacBook or Mini");
  });

  it("P3's YOUR COMPUTERS: a row per computer with GA-321's lines, the selected one marked, Pair with a computer, then Chat and Settings (GA-400)", () => {
    const since = new Date(2026, 11, 4, 9, 12).getTime();
    const hosts = [
      host({ id: "h1", name: "PC", state: "connected" }), host({ id: "h2", name: "MacBook", state: "offline", offlineSince: since }),
      host({ id: "h3", name: "Mini", state: "connecting" }), host({ id: "h4", name: "Studio", state: "connected" }),
    ];
    const html = renderToStaticMarkup(createElement(HostSwitcher, { hosts, selected: "h1", onPick: () => {}, onPair: () => {}, onClose: () => {} }));
    expect(text(html)).toBe("YOUR COMPUTERS PC PC Connected · you work on PC now MB MacBook Offline since 09:12 MI Mini Connecting… ST Studio Connected Pair with a computer Chat Settings");
    expect(html).toContain('aria-label="Your computers"');
    expect(html.match(/aria-current="true"/g)).toHaveLength(1);
    // GA-400: Chat and Settings link to #/chat and #/settings; the place the PWA is on is marked, and only that one
    expect(html).toContain('href="#/chat"');
    expect(html).toContain('href="#/settings"');
    expect(html).not.toContain('aria-current="page"');
    const inSettings = renderToStaticMarkup(createElement(HostSwitcher, { hosts, selected: "h1", onPick: () => {}, onPair: () => {}, onClose: () => {}, place: "settings" }));
    expect(inSettings.match(/aria-current="page"/g)).toHaveLength(1);
    expect(inSettings).toMatch(/<a[^>]*aria-current="page"[^>]*href="#\/settings"|<a[^>]*href="#\/settings"[^>]*aria-current="page"/);
    const inChat = renderToStaticMarkup(createElement(HostSwitcher, { hosts, selected: "h1", onPick: () => {}, onPair: () => {}, onClose: () => {}, place: "chat" }));
    expect(inChat).toMatch(/<a[^>]*href="#\/chat"[^>]*aria-current="page"|<a[^>]*aria-current="page"[^>]*href="#\/chat"/);
    expect(hostLine(hosts[1], false)).toBe("Offline since 09:12");
    expect(hostLine(host({ id: "h5", name: "PC", state: "removed" }), true)).toBe("This device was removed from PC");
  });
});
