// HT-137: an invite's page, https://app.hersir.dev/invite#t=<token> (HT-134's TW31 to TW37; TP02 and TP03 at a phone's
// width), on the first-start frame. Signed out: sign in first (on cloud.hersir.dev, and back here). Signed in: Join, which
// is `POST /invites/accept { token }` once; then You're in, with Open, which opens the workspace.
//
// HT-186: Hersir Cloud's two refusals (PROTOCOL.md, *Invites*). `404 not_found`: the invite ran out, was used or withdrawn,
// or went to another address; it never says which, so one page names them all and offers signing in with another address.
// `402 plan_required`: no free seat, 10 viewers already, or a workspace whose plan ended; its sentence says which, the
// invite stays, and Try again joins once there is room.
//
// The contract has no call that reads an invite before it is accepted, so the pages before Join don't name the
// workspace or who invited you.
import { useState } from "react";
import { ExternalLink } from "lucide-react";
import { Icon } from "../Icon";
import { CloudError } from "../errors";
import type { WebDevice } from "../device";
import type { SignInVia } from "../signin";
import { Mark, Problem } from "../screens";
import { acceptInvite, type Workspace } from "./api";
import { message } from "./parts";
import { WsMark } from "./Workspace";
import {
  INVITE_DEAD_TITLE, INVITE_FULL_TEXT, INVITE_FULL_TITLE, INVITE_ONCE, INVITE_SIGNED_OUT, INVITE_SIGNED_OUT_TITLE, JOIN_ROWS, JOIN_TITLE, inviteDeadText,
  joinedText, joinedTitle,
} from "./words";

/** Where Hersir for a computer is. */
export const DOWNLOAD_URL = "https://hersir.dev/download";

function Page({ who, mark, children }: { who?: string | null; mark?: string | null; children: React.ReactNode }) {
  return (
    <div className="inv web-own">
      <div className="inv-top"><span className="side-mark"><Mark /></span>Hersir{who && <span className="end">{who}</span>}</div>
      <main className="inv-col">
        {mark ? <span className="big-mark"><WsMark name={mark} /></span> : null}
        {children}
      </main>
    </div>
  );
}

/** Signed out (TW31): sign in or make an account, and come back. HT-173: a sign-in that can't start (a browser without
 *  `crypto.subtle`, storage refused) says why here, and the tab stays. */
export function InviteSignedOut({ onSignIn }: { onSignIn: (via: SignInVia) => void | Promise<void> }) {
  const [err, setErr] = useState<string | null>(null);
  const go = (via: SignInVia) => {
    setErr(null);
    Promise.resolve().then(() => onSignIn(via)).catch((e: unknown) => setErr(message(e)));
  };
  return (
    <Page>
      <h1>{INVITE_SIGNED_OUT_TITLE}</h1>
      <p>{INVITE_SIGNED_OUT}</p>
      <Problem text={err} />
      <div className="acts">
        <button type="button" className="btn google" onClick={() => go("google")}>Continue with Google</button>
        <button type="button" className="btn" onClick={() => go("email")}>Continue with email</button>
      </div>
      <p className="small">{INVITE_ONCE}</p>
    </Page>
  );
}

type View =
  | { kind: "ask" }
  | { kind: "joined"; w: Workspace }
  | { kind: "refused"; code: string | null; text: string };

/** Signed in (TW32 to TW37). `onOpen`: the workspace's page once joined; `onHome`: the app without it. */
export function InviteSignedIn({ d, token, onOpen, onHome, onSignIn }: {
  d: WebDevice; token: string; onOpen: (w: Workspace) => void; onHome: () => void; onSignIn: (via: SignInVia) => void;
}) {
  const [view, setView] = useState<View>({ kind: "ask" });
  const [busy, setBusy] = useState(false);
  const email = d.account?.email ?? null;
  const join = () => {
    setBusy(true);
    acceptInvite(d, token).then((w) => setView({ kind: "joined", w }), (e) => {
      setView({ kind: "refused", code: e instanceof CloudError ? e.code : null, text: message(e) });
    }).finally(() => setBusy(false));
  };
  if (view.kind === "joined") {
    const w = view.w;
    return (
      <Page who={email} mark={w.name}>
        <h1>{joinedTitle(w.name)}</h1>
        <p>{joinedText(w.name)}</p>
        <div className="acts">
          <button type="button" className="btn primary" onClick={() => onOpen(w)}>Open {w.name}</button>
          <a className="btn" href={DOWNLOAD_URL} target="_blank" rel="noopener noreferrer">Get Hersir for your computer<Icon icon={ExternalLink} size={16} /></a>
        </div>
      </Page>
    );
  }
  if (view.kind === "refused") {
    const dead = view.code === "not_found";
    const full = view.code === "plan_required";
    return (
      <Page who={email}>
        <h1>{dead ? INVITE_DEAD_TITLE : full ? INVITE_FULL_TITLE : "Joining didn't work"}</h1>
        <p>{dead ? inviteDeadText(email) : view.text}</p>
        {full && <p>{INVITE_FULL_TEXT}</p>}
        <div className="acts">
          {dead ? (
            <><button type="button" className="btn primary" onClick={() => onSignIn("email")}>Sign in with the invite's address</button>
              <button type="button" className="btn ghost" onClick={onHome}>Open app.hersir.dev</button></>
          ) : (
            <><button type="button" className="btn" disabled={busy} aria-busy={busy || undefined} onClick={join}>Try again</button>
              <button type="button" className="btn ghost" onClick={onHome}>Not now</button></>
          )}
        </div>
      </Page>
    );
  }
  return (
    <Page who={email}>
      <h1>{JOIN_TITLE}</h1>
      <div className="rows">
        {JOIN_ROWS.map(([k, v]) => <div key={k}><span className="k">{k}</span><span>{v}</span></div>)}
      </div>
      <div className="acts">
        <button type="button" className="btn primary" disabled={busy} aria-busy={busy || undefined} onClick={join}>Join</button>
        <button type="button" className="btn ghost" onClick={onHome}>Not now</button>
      </div>
      {email && <p className="small">Signed in as {email} · <button type="button" className="link tm-accent" onClick={() => onSignIn("email")}>Not you?</button></p>}
    </Page>
  );
}
