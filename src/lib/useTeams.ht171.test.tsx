// HT-171 QA: the Teams store's side of HT-134's notices (src/lib/useTeams.ts), with the commands and events of src/api.ts
// stood in for:
// - TC07: your role in a workspace went from one that writes to Viewer, seen as the workspaces are read again: one notice
//   "viewer" with the workspace; the same role again adds none; a viewer from the start isn't told;
// - TC06: the `workspace-removed` event with the workspace's name: one notice "removed"; the same again adds none, and an
//   event without a name none;
// - dismissNotice closes one;
// - useCardRefusals: a card's refused changes from the outbox (`outbox-changed`), not a waiting one, not another card's.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { OutboxEntry, Workspace } from "../types";

const h = vi.hoisted(() => ({
  workspaces: [] as unknown[],
  on: {} as Record<string, (x?: unknown) => void>,
}));

// the server runs no effect: here the store starts at the first draw, as it does in the window
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useEffect = ((f: () => void) => { f(); }) as typeof R.useEffect;
  const useState = ((init: unknown) => [typeof init === "function" ? (init as () => unknown)() : init, () => {}]) as unknown as typeof R.useState;
  return { ...R, useEffect, useState, default: { ...R, useEffect, useState } };
});
vi.mock("../api", () => {
  const ok = (v: unknown) => () => Promise.resolve(v);
  const listen = (name: string) => (cb: (x?: unknown) => void) => { h.on[name] = cb; return Promise.resolve(() => {}); };
  return {
    workspaces: () => Promise.resolve(h.workspaces), outbox: ok([]), sharedProjects: ok([]), youId: ok(null), members: ok([]), workspaceProjects: ok([]),
    cardClaim: ok(null), listTasks: ok([]),
    onWorkspacesChanged: listen("workspaces"), onWorkspaceRemoved: listen("removed"), onOutboxChanged: listen("outbox"), onClaimsChanged: listen("claims"),
    onRowsChanged: listen("rows"),
  };
});

const store = await import("./useTeams");
const { useTeams, useCardRefusals, dismissNotice } = store;

const ws = (role: Workspace["role"], over: Partial<Workspace> = {}): Workspace => ({ id: "ws-y", name: "Yotech", role, memberId: "m-you", openHere: true, ...over });
let now: ReturnType<typeof useTeams>;
const Probe = ({ task }: { task?: string }) => {
  now = useTeams();
  return <i>{useCardRefusals(task ?? null).map((r) => r.id).join(",")}</i>;
};
const draw = (task?: string) => renderToStaticMarkup(<Probe task={task} />);
const settle = () => new Promise((r) => setTimeout(r, 0));
const notices = () => now.notices.map((n) => `${n.kind} ${n.workspace}`);

describe("the Teams store's notices (TC06, TC07) and a card's refusals", () => {
  it("in order: a viewer from the start isn't told; member → viewer is, once; removed is, once; dismiss closes; refusals per card", async () => {
    h.workspaces = [ws("member"), ws("viewer", { id: "ws-k", name: "Kade Logistics" })];
    draw();
    await settle();
    draw();
    expect(now.workspaces?.map((w) => w.role)).toEqual(["member", "viewer"]);
    expect(notices()).toEqual([]);

    // TC07: Ana made you a viewer of Yotech
    h.workspaces = [ws("viewer"), ws("viewer", { id: "ws-k", name: "Kade Logistics" })];
    h.on.workspaces!();
    await settle();
    draw();
    expect(notices()).toEqual(["viewer Yotech"]);
    expect(now.notices[0]!.workspaceId).toBe("ws-y");
    // read again, still a viewer: no second notice
    h.on.workspaces!();
    await settle();
    draw();
    expect(notices()).toEqual(["viewer Yotech"]);

    // TC06: removed from Kade Logistics; the same event again, and one without a name, add nothing
    h.on.removed!("Kade Logistics");
    h.on.removed!("Kade Logistics");
    h.on.removed!("");
    draw();
    expect(notices()).toEqual(["viewer Yotech", "removed Kade Logistics"]);

    // OK closes one
    dismissNotice(now.notices[0]!.id);
    draw();
    expect(notices()).toEqual(["removed Kade Logistics"]);
    dismissNotice("no-such-notice");
    draw();
    expect(notices()).toEqual(["removed Kade Logistics"]);

    // the outbox: this card's refused changes only
    const e = (over: Partial<OutboxEntry>): OutboxEntry => ({ id: "x", what: "Changed GFW-12", at: 0, refused: null, error: null, workspaceId: "ws-y", taskId: "t-12",
      tbl: "tasks", rowId: "t-12", text: null, ...over });
    h.on.outbox!([e({ id: "a", refused: "GFW-12 was deleted by Ana Ruiz.", error: "deleted" }), e({ id: "b" }),
      e({ id: "c", taskId: "t-13", refused: "No.", error: "role" }), e({ id: "d", refused: "Looks like a secret.", error: "looks_secret", tbl: "comments" })]);
    expect(draw("t-12")).toBe("<i>a,d</i>");
    expect(draw("t-13")).toBe("<i>c</i>");
    expect(draw()).toBe("<i></i>");
  });
});
