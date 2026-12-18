// HT-156: the project page's Website block, when the project has a website (HT-155 reads it in the background after a
// save, and again on Refresh): its icon (32 px) or the project's colour dot, the site's name or title as a link that opens
// in the browser, and its description, two lines at most. While the read after a save hasn't ended: "Reading the site…".
// What went wrong in the last read (`site.error`) is one muted line. Everything the site said is shown as text, never as
// HTML, and its image (`imageUrl`) is never shown: the webview loads nothing from the site.
import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { RefreshCw } from "lucide-react";
import { refreshProjectSite } from "../api";
import type { Project } from "../types";
import { useWorkspace } from "../lib/hosts";
import { readingSite, siteLabel, websiteProblem } from "../lib/projectSite";
import { isWebApp } from "../lib/webApp";
import { ProjectMark } from "./ProjectMark";

const why = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** `onRead`: the project as Refresh returned it, with what was read. Refresh reads on this computer only, so the web app
 *  and another computer's workspace have none. */
export function ProjectWebsite({ project: p, onRead }: { project: Project; onRead: (p: Project) => void }) {
  const ws = useWorkspace();
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { setErr(null); }, [p.id, p.websiteUrl]);
  const url = p.websiteUrl?.trim();
  if (!url) return null;
  const site = p.site ?? null;
  const reading = readingSite(p);
  const description = site?.description?.trim();
  const label = siteLabel(site, url);
  // only an http(s) address becomes a link (the backend saves no other)
  const link = websiteProblem(url) === null;
  const refresh = () => {
    if (busy) return;
    setBusy(true);
    setErr(null);
    refreshProjectSite(p.id).then(onRead, (e) => setErr(why(e))).finally(() => setBusy(false));
  };
  return (
    <section aria-label="Website">
      <div className="section-head"><h3>Website</h3>
        {!isWebApp() && !ws.remote && (
          <button type="button" className="link" disabled={busy} aria-busy={busy || undefined} onClick={refresh} title="Read the site again">
            <RefreshCw className={`icon sm${busy ? " spin" : ""}`} />Refresh</button>
        )}
      </div>
      <div className="panel site-block">
        <ProjectMark icon={p.siteIcon} color={p.color} size={32} dot="site-dot" />
        <div className="site-text">
          {link
            ? <a className="site-name" href={url} title={url} onClick={(e) => { e.preventDefault(); openUrl(url).catch(() => {}); }}>{label}</a>
            : <span className="site-name" title={url}>{label}</span>}
          {reading ? <p className="faint" role="status">Reading the site…</p> : description && <p className="site-desc muted" title={description}>{description}</p>}
          {!reading && site?.error && <p className="faint">{site.error}</p>}
          {err && <p className="site-fail" role="alert">{err}</p>}
        </div>
      </div>
    </section>
  );
}
