// HT-32 QA: a card's Screenshots tab without any screenshots yet links to the screenshot settings. Agents and runs is split
// into Coding CLIs, Defaults and Runs, and the screenshot settings are on Runs: the link is #/settings/runs, and the address
// it gives opens the tab that has them. Rendered on the server: effects don't run, so nothing loads.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Project, Task } from "../../types";

vi.mock("../../api", () => ({ agentCliTools: () => Promise.resolve({ browser: {} }), screenshotBytes: () => Promise.resolve(new Uint8Array()) }));

const { ScreenshotsView } = await import("./ScreenshotsView");
const { parseHash } = await import("../../router");

const task = { id: "t1", identifier: "GA-1", projectId: "p1", title: "Card", descriptionMd: "", stateId: "s1", stateName: "Review", stateCategory: "review",
  priority: 0, labels: [], bounceCount: 0, failCount: 0, sortKey: "a0", testing: true, createdAt: 0, updatedAt: 0, byHand: false, screenshots: null } as Task;
/** A project with screenshots on and a preview: no run has taken any yet, so the tab links to the settings. */
const project = { id: "p1", name: "Northwind", previewCommand: "npm run preview", screenshots: { on: true } } as unknown as Project;
const render = () => renderToStaticMarkup(
  <ScreenshotsView task={task} sets={[]} error={null} project={project} agent={null} onShowProps={() => {}} onViewRun={() => {}} />,
);

describe("Screenshot settings on a card's empty Screenshots tab (HT-32)", () => {
  it("links to Settings → Runs, where the screenshot settings are now", () => {
    const html = render();
    expect(html).toContain('data-reason="no-run"');
    const link = /<a class="link accent" href="([^"]+)">Screenshot settings<\/a>/.exec(html);
    expect(link?.[1]).toBe("#/settings/runs");
    expect(parseHash(link?.[1] ?? "")).toEqual({ page: "settings", id: "runs" });
    expect(html).not.toContain("#/settings/agents");
  });
});
