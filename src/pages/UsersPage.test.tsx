// GA-389 QA: Users in the Settings window (#/users), rendered to HTML on the server and called as a function for Add
// person. What the page's top bar and toolbar held is in the content's header now: "Users", the number of people, and Add
// person at the right, which opens the person drawer as before (the drawer shows above the window: app.css z-index, checked
// in a browser). The people table is as it was, sorted by name, with its footer.
import { describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Person } from "../types";

const state = vi.hoisted(() => ({ people: null as unknown, error: null as string | null, opened: [] as unknown[] }));
vi.mock("../lib/useData", () => ({ useData: () => ({ data: state.people, error: state.error, reload: () => {}, setData: () => {} }) }));
vi.mock("../lib/drawers", () => ({ useDrawer: () => (req: unknown) => { state.opened.push(req); } }));

const { UsersPage } = await import("./UsersPage");

const PEOPLE: Person[] = [
  { id: "u2", name: "Sanne de Vries", handle: "sanne", email: "sanne@example.com", openTasks: 2 },
  { id: "u1", name: "Bram Jansen", handle: "bram", email: null, openTasks: 0 },
];
const render = (people: Person[] | null = PEOPLE, error: string | null = null) => {
  Object.assign(state, { people, error });
  return renderToStaticMarkup(<UsersPage />);
};
const text = (html: string) => html.replace(/<[^>]+>/g, "|").replace(/\|+/g, "|");

describe("Users in the Settings window", () => {
  it("has Users, the number of people and Add person in the content's header, and no top bar or toolbar of its own", () => {
    const html = render();
    const head = html.slice(0, html.indexOf('<div class="sw-body sw-table">'));
    expect(head).toMatch(/^<header class="sw-head"><h3 id="sw-item" class="sw-title">Users<\/h3><span class="faint sw-extra">2 people<\/span><div class="actions"><button class="btn"><svg[^>]*lucide-plus[^>]*>.*?<\/svg>Add person<\/button><\/div><\/header>$/);
    for (const gone of ['class="topbar"', "island-head", "<b>Users</b>", 'class="toolbar']) expect(html).not.toContain(gone);
    expect(html).toContain('<p class="sw-note faint">People can be assigned tasks and mentioned. Agents are set up on the Team page.</p>');
  });

  it("shows the people table as before: its columns, sorted by name, and its footer (its rows draw in a browser: the table is virtual)", () => {
    const html = render();
    const t = text(html);
    expect(t).toContain("|Name|↑|Handle|Email|Open tasks|");
    expect(t).toContain("Only you sign in for now; the shared (paid) version adds logins for others.");
    // the table is given the people and sorts them by name
    state.people = PEOPLE;
    const table = ((UsersPage as () => ReactElement<{ children?: ReactNode }>)().props.children as ReactElement<Record<string, unknown>>[])
      .find((c) => c && typeof c === "object" && (c.type as { name?: string }).name === "DataTable")!;
    expect(table.props.rows).toBe(PEOPLE);
    expect(table.props.initialSort).toEqual([{ id: "name", desc: false }]);
    const cols = table.props.columns as { key: string; header: string; cell: (p: Person) => ReactNode }[];
    expect(cols.map((c) => [c.key, c.header])).toEqual([["name", "Name"], ["handle", "Handle"], ["email", "Email"], ["open", "Open tasks"]]);
    const cells = (p: Person) => cols.map((c) => text(renderToStaticMarkup(<>{c.cell(p)}</>)));
    expect(cells(PEOPLE[0]!)).toEqual(["|SV|Sanne de Vries|", "|@sanne|", "sanne@example.com", "2"]);
    expect(cells(PEOPLE[1]!)).toEqual(["|BJ|Bram Jansen|", "|@bram|", "|—|", "0"]);
  });

  it("says no number while the people load, and shows an error in the content", () => {
    expect(render(null)).toContain('<span class="faint sw-extra"> people</span>');
    const html = render([], "listUsers failed");
    expect(html.slice(html.indexOf('<div class="sw-body sw-table">'))).toContain('<div class="error-banner">listUsers failed</div>');
  });

  it("Add person opens the person drawer", () => {
    state.people = PEOPLE;
    state.opened.length = 0;
    type El = ReactElement<Record<string, unknown> & { children?: ReactNode }>;
    const find = (n: ReactNode): El[] => {
      if (!n || typeof n !== "object") return [];
      if (Array.isArray(n)) return n.flatMap(find);
      const el = n as El;
      const kids = [el.props?.children, el.props?.actions, el.props?.extra] as ReactNode[];
      return [...(el.type === "button" ? [el] : []), ...kids.flatMap(find)];
    };
    const tree = (UsersPage as () => El)();
    const [add] = find(tree).filter((b) => ([] as ReactNode[]).concat(b.props.children).includes("Add person"));
    (add!.props.onClick as () => void)();
    expect(state.opened).toEqual([{ kind: "person" }]);
  });
});
