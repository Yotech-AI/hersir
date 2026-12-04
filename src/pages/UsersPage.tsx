import { Plus } from "lucide-react";
import { listUsers } from "../api";
import { useData } from "../lib/useData";
import { useDrawer } from "../lib/drawers";
import type { Person } from "../types";
import { DataTable, type Col } from "../components/DataTable";
import { Avatar } from "../components/Avatar";
import { WindowPane } from "../components/WindowPane";

/** Users in the Settings window (GA-389), #/users: the people, with their number and Add person in the content's header. */
export function UsersPage() {
  const { data, error } = useData(() => listUsers());
  const open = useDrawer();
  const cols: Col<Person>[] = [
    { key: "name", header: "Name", sort: (p) => p.name, cell: (p) => <span className="who" style={{ color: "var(--text)" }}><Avatar name={p.name} />{p.name}</span> },
    { key: "handle", header: "Handle", sort: (p) => p.handle, cell: (p) => <span className="mono faint">@{p.handle}</span> },
    { key: "email", header: "Email", sort: (p) => p.email ?? "", cell: (p) => p.email ?? <span className="faint">—</span> },
    { key: "open", header: "Open tasks", align: "right", sort: (p) => p.openTasks, cell: (p) => p.openTasks },
  ];
  return (
    <WindowPane title="Users" className="sw-table" extra={<span className="faint sw-extra">{data?.length ?? ""} people</span>}
      actions={<button className="btn" onClick={() => open({ kind: "person" })}><Plus className="icon" />Add person</button>}>
      <p className="sw-note faint">People can be assigned tasks and mentioned. Agents are set up on the Team page.</p>
      {error && <div className="error-banner">{error}</div>}
      <DataTable rows={data ?? []} columns={cols} rowId={(p) => p.id} initialSort={[{ id: "name", desc: false }]}
        footer={<span>Only you sign in for now; the shared (paid) version adds logins for others.</span>} />
    </WindowPane>
  );
}
