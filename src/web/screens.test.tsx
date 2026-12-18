// The PWA's own screens (GA-397), word for word as GA-321 has them (design/hersir-phone.md, *Every text, word for word*):
// S1 Sign in, S3 Pair with a computer, S4 waiting, paired and refused, S8 No connection; HT-146: C10 Switch computer in place
// of P3's YOUR COMPUTERS. Rendered to markup (react-dom/server); the texts are compared without their tags.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ADD_COMPUTER, COMPUTERS_TITLE, HostChip, NoConnection, PairStart, PairWait, SignIn, SwitchComputer, computerState, hostLine, orList } from "./screens";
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

  it("C10 Switch computer (HT-146): Computers, a row per computer with its state as a dot, a check on the current one, Add a computer", () => {
    const since = new Date(2026, 11, 4, 9, 12).getTime();
    const hosts = [
      host({ id: "h1", name: "PC", state: "connected" }), host({ id: "h2", name: "MacBook", state: "offline", offlineSince: since }),
      host({ id: "h3", name: "Mini", state: "connecting" }), host({ id: "h4", name: "Studio", state: "connected" }),
    ];
    const html = renderToStaticMarkup(createElement(SwitchComputer, { hosts, selected: "h1", onPick: () => {}, onPair: () => {}, onClose: () => {} }));
    expect(text(html)).toBe("Computers PC On MacBook Asleep since 09:12 Mini Connecting… Studio On Add a computer");
    expect(COMPUTERS_TITLE).toBe("Computers");
    expect(ADD_COMPUTER).toBe("Add a computer");
    // a sheet from the bottom, named by its heading; no more YOUR COMPUTERS, no Chat and Settings rows (they are the side menu's)
    expect(html).toMatch(/<div class="sheet" role="dialog" aria-modal="true" aria-labelledby="sheet-title"/);
    expect(html).toContain('<h2 id="sheet-title" class="sheet-title">Computers</h2>');
    expect(html).toContain('class="sheet-grabber"');
    expect(html).not.toMatch(/your computers/i);
    expect(html).not.toContain('href="#/chat"');
    expect(html).not.toContain('href="#/settings"');
    // the one the chat works on: marked and checked, and only that one
    expect(html.match(/aria-current="true"/g)).toHaveLength(1);
    expect(html.match(/computer-check/g)).toHaveLength(1);
    expect(html).toMatch(/<button type="button" class="computer-row on" data-state="connected" aria-current="true">/);
    // state as a dot: success when on, the hollow ring (off) asleep, a spinner while it connects
    const rows = html.split('<li>').slice(1);
    expect(rows[0]).toContain('data-status="success"');
    expect(rows[1]).toContain('data-status="off"');
    expect(rows[2]).not.toContain("data-status");
    expect(rows[2]).toContain("spin");
    expect(rows[3]).toContain('data-status="success"');
  });

  it("C10's state lines and dots for every state a computer can be in", () => {
    const since = new Date(2026, 11, 4, 9, 12).getTime();
    const st = (h: Partial<Host> & Pick<Host, "state">) => computerState(host({ id: "h", name: "PC", ...h }));
    expect(st({ state: "connected" })).toEqual({ status: "success", text: "On" });
    expect(st({ state: "this" })).toEqual({ status: "success", text: "On" });
    expect(st({ state: "connecting" })).toEqual({ status: null, text: "Connecting…" });
    expect(st({ state: "offline", offlineSince: since })).toEqual({ status: "off", text: "Asleep since 09:12" });
    expect(st({ state: "offline" })).toEqual({ status: "off", text: "Asleep" });
    expect(st({ state: "remote_off" })).toEqual({ status: "off", text: "Remote use is off on PC" });
    expect(st({ state: "old_version" })).toEqual({ status: "off", text: "Update Hersir on PC" });
    expect(st({ state: "removed" })).toEqual({ status: "danger", text: "This device was removed from PC" });
    expect(hostLine(host({ id: "h2", name: "MacBook", state: "offline", offlineSince: since }), false)).toBe("Offline since 09:12");
    expect(hostLine(host({ id: "h5", name: "PC", state: "removed" }), true)).toBe("This device was removed from PC");
  });

  it("the chip (600 px and wider) says it opens Switch computer", () => {
    const html = renderToStaticMarkup(createElement(HostChip, { host: host({ id: "h1", name: "PC", state: "connected" }), onOpen: () => {} }));
    expect(html).toContain('aria-label="PC: Connected · you work on PC now. Switch computer"');
    expect(html).not.toMatch(/your computers/i);
  });
});
