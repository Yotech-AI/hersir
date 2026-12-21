// HT-171 (HT-134's TC06 and TC07): what Hersir tells you once about a workspace, above the page, until you close it. Only
// with TEAMS_ON, on the desktop; App loads this file with import() only while a notice waits (lib/useTeams' `notices`).
//
// - You were removed (TC06): "You were removed from Yotech", "Its projects are gone from this computer; your branches and
//   worktrees stay.", OK.
// - You became a viewer (TC07): "You can only view Yotech's projects now", how many of your waiting changes weren't sent
//   and where they are, and Waiting to be sent, which opens Settings → Hersir Cloud, where they are listed to copy (OK when
//   none waits). Who made you a viewer isn't known on this computer, so the design's "Ana Ruiz made you a viewer." isn't
//   said.
import { Eye, UserMinus } from "lucide-react";
import { href } from "../../router";
import { OUTBOX_TITLE, REMOVED_LINE, removedTitle, viewerNowLine, viewerNowTitle } from "../../lib/teams";
import { dismissNotice, useTeams } from "../../lib/useTeams";
import { Notice } from "./Notice";

export function TeamsNotices() {
  const t = useTeams();
  if (t.notices.length === 0) return null;
  return (
    <div className="teams-notices">
      {t.notices.map((n) => {
        if (n.kind === "removed") {
          return <Notice key={n.id} icon={UserMinus} fail role="alert" title={removedTitle(n.workspace)} text={REMOVED_LINE}
            actions={<button type="button" className="btn sm" onClick={() => dismissNotice(n.id)}>OK</button>} />;
        }
        const waiting = t.outbox.filter((i) => i.workspaceId === n.workspaceId).length;
        const line = viewerNowLine(null, waiting);
        return (
          <Notice key={n.id} icon={Eye} role="status" title={viewerNowTitle(n.workspace)} text={line || undefined} actions={waiting > 0
            ? <a className="btn sm" href={href({ page: "settings", id: "cloud" })} onClick={() => dismissNotice(n.id)}>{OUTBOX_TITLE}</a>
            : <button type="button" className="btn sm" onClick={() => dismissNotice(n.id)}>OK</button>} />
        );
      })}
    </div>
  );
}
