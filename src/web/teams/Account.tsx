// HT-137: your account on app.hersir.dev, moved from cloud.hersir.dev (decision 0004; HT-129's AC1, DV1, PB1 to PB9 on a
// phone, HT-132's at a computer's width; HT-134's TW38 and TW39 with Teams). Settings' pages one level down:
//
// - Account (#/account): the profile, your workspaces (only with TEAMS_ON: Open, Leave), and *Sign-in and security, on
//   cloud.hersir.dev*: Password, Two-step sign-in, Google and Delete account, each a link out (the app changes none of them);
// - Devices (#/account/devices): this phone or browser (Rename), the computers (Remove, Add a computer), the other phones and
//   browsers (Remove); "Computers" as in Switch computer;
// - Plan and billing (#/account/plan): Hersir Personal in each state (No plan, Active, Cancelled · active until …,
//   Payment failed, Ended on …), Upgrade's sheet (how often, the billing address's country, a business with a VAT number)
//   before Stripe Checkout opens, Manage billing (Stripe's portal), and after Checkout "Hersir Personal is on. Thank you.".
//
// The account page isn't part of Teams: it shows without the switch.
import { useState, type ReactNode } from "react";
import { CreditCard, ExternalLink, Laptop, Monitor, MonitorSmartphone, Plus, Settings, Smartphone, User } from "lucide-react";
import { Icon } from "../Icon";
import { BottomSheet } from "../../components/phone/PhoneShell";
import { TEAMS_ON } from "../../lib/teams";
import type { WebDevice } from "../device";
import { andList } from "../screens";
import {
  accountDevices, checkout, members as readMembers, personal, portal, removeDevice, renameDevice, type AccountDevice, type Interval,
  type Personal, type Workspace,
} from "./api";
import { Ask, Dotw, dayOf, goTo, message } from "./parts";
import { refreshWorkspaces, useLoad, useWorkspaces } from "./store";
import { accountHref, wsHref, type AccountTab } from "./route";
import { LeaveAsk, OnlyOwnerAsk } from "./Members";
import {
  BILLING_TEXT, DEVICES_FOOT, PAYMENT_ON_STRIPE, PERSONAL, PERSONAL_CANCELLED, PERSONAL_FAILED, PERSONAL_NONE, PERSONAL_ON, ROLE_NAMES, SECURITY_FOOT,
  SECURITY_HEAD, STRIPE_AFTER, UPGRADE_TITLE, personalEnded,
} from "./words";

export const TAB_NAMES: Record<AccountTab, string> = { account: "Account", devices: "Devices", plan: "Plan and billing" };
const TABS: [AccountTab, typeof User][] = [["account", User], ["devices", MonitorSmartphone], ["plan", CreditCard]];

/** At a computer's width the account's pages have a side like a workspace's (HT-132's Settings: Account, Devices, Plan and
 *  billing), with ☰ and the computer chip on top and Settings at its foot. */
export function AccountSide({ tab, top }: { tab: AccountTab; top: ReactNode }) {
  return (
    <aside className="side tm-side" aria-label="Account">
      <div className="side-main">
        <div className="side-top tm-side-top">{top}</div>
        <div className="nav-section">
          <div className="nav-label">Account</div>
          {TABS.map(([t, icon]) => (
            <a key={t} className={`nav-item${t === tab ? " on" : ""}`} href={accountHref(t)} aria-current={t === tab ? "page" : undefined}>
              <Icon icon={icon} size={16} /><span>{TAB_NAMES[t]}</span></a>
          ))}
        </div>
      </div>
      <div className="side-foot"><div className="side-foot-rows">
        <a className="nav-item" href="#/settings"><Icon icon={Settings} size={16} /><span>Settings</span></a>
      </div></div>
    </aside>
  );
}

/** Where cloud.hersir.dev keeps what the app only links to (decision 0004). */
export function securityLinks(server: string) {
  const base = server.replace(/\/+$/, "");
  return {
    password: `${base}/account/password`,
    twoStep: `${base}/account/two-factor`,
    google: `${base}/account/google`,
    delete: `${base}/account/delete`,
  };
}

/** What Settings' account pages work with (main.ts). */
export type AccountModel = {
  d: WebDevice;
  /** Whether the page is drawn at a phone's width: "this phone", and Upgrade as a sheet. */
  phone: boolean;
  /** The paired computers' names. */
  hosts: string[];
  /** Add a computer (P1). */
  pair: () => void;
};

export function AccountPage({ tab, model, back }: { tab: AccountTab; model: AccountModel; back: string | null }) {
  return (
    <div className={model.phone ? "web-settings tm-account" : "ws-col tm-account desk"}>
      {!model.phone && <h1>{TAB_NAMES[tab]}</h1>}
      {tab === "account" ? <AccountTabPage model={model} /> : tab === "devices" ? <DevicesTab model={model} /> : <PlanTab model={model} back={back} />}
    </div>
  );
}

/** A row that links out to cloud.hersir.dev; at a computer's width it says where on its end (HT-132's AC1). */
function LinkOut({ href, title, sub, end, danger = false }: { href: string; title: string; sub?: string; end: string; danger?: boolean }) {
  return (
    <a className={`tm-row tm-link${danger ? " danger" : ""}`} href={href} rel="noopener noreferrer">
      <span className="tm-row-text"><span className="tm-row-title">{title}</span>{sub && <span className="tm-row-sub">{sub}</span>}</span>
      <span className="tm-out">{end}</span>
      <Icon icon={ExternalLink} size={16} label="Opens cloud.hersir.dev" />
    </a>
  );
}

/** What your place in a workspace gives you. */
function seatOf(w: Workspace): string {
  if (w.role === "viewer") return "free: viewers need no seat.";
  if (w.status === "active" || w.status === "past_due") return "your seat includes Hersir Personal.";
  return w.status === "lapsed" ? "its Hersir Team ended." : "no Hersir Team yet.";
}

/** Hersir Personal's text when a seat includes it and your own plan is off or ended. */
const coveredBy = (ws: string) => `Your seat in ${ws} includes it, so you don't need a plan of your own.`;

function AccountTabPage({ model }: { model: AccountModel }) {
  const { d } = model;
  const links = securityLinks(d.server);
  const teams = useWorkspaces();
  const owned = (teams.list ?? []).filter((w) => w.role === "owner");
  // the workspaces you alone own, which Delete account deletes too (TW38)
  const alone = useLoad(async () => {
    if (!TEAMS_ON || owned.length === 0) return [] as string[];
    const out: string[] = [];
    for (const w of owned) {
      const list = await readMembers(d, w.id).catch(() => []);
      if (list.filter((m) => m.role === "owner").length <= 1) out.push(w.name);
    }
    return out;
  }, [owned.map((w) => w.id).join(",")]);
  const [leaving, setLeaving] = useState<{ w: Workspace; only: boolean } | null>(null);
  const deleteSub = `Deletes your account, your backups and every pairing.${alone.data && alone.data.length
    ? ` ${andList(alone.data)} ${alone.data.length === 1 ? "goes" : "go"} too: you're ${alone.data.length === 1 ? "its" : "their"} only owner.` : ""}`;
  return (
    <>
      <section className="web-section" aria-labelledby="tm-profile">
        <h2 id="tm-profile" className="web-group">Profile</h2>
        <div className="tm-rows">
          <div className="tm-row"><span className="tm-row-text"><span className="tm-row-title">Email</span><span className="tm-row-sub">{d.account?.email ?? "Not known on this device"}</span></span></div>
        </div>
      </section>
      {TEAMS_ON && (teams.list?.length ?? 0) > 0 && (
        <section className="web-section" aria-labelledby="tm-your-ws">
          <h2 id="tm-your-ws" className="web-group">Workspaces</h2>
          <p className="web-text">The teams you're in. Each one's members, roles and plan are on its own pages.</p>
          <div className="tm-rows">
            {teams.list!.map((w) => (
              <div key={w.id} className="tm-row" data-workspace={w.id}>
                <span className="tm-row-text"><span className="tm-row-title">{w.name}</span>
                  <span className="tm-row-sub">{ROLE_NAMES[w.role]} · {seatOf(w)}</span></span>
                <span className="tm-row-end">
                  <a className="btn sm" href={wsHref(w.id)}>Open</a>
                  <button type="button" className="btn ghost sm" onClick={() => setLeaving({ w, only: w.role === "owner" && (alone.data ?? []).includes(w.name) })}>Leave</button>
                </span>
              </div>
            ))}
          </div>
        </section>
      )}
      <section className="web-section" aria-labelledby="tm-security">
        <h2 id="tm-security" className="web-group">{SECURITY_HEAD}</h2>
        <div className="tm-rows">
          <LinkOut href={links.password} title="Password" sub="Change it" end="Change on cloud.hersir.dev" />
          <LinkOut href={links.twoStep} title="Two-step sign-in" sub="With an authenticator app" end="Codes and recovery on cloud.hersir.dev" />
          <LinkOut href={links.google} title="Google" sub="Sign in with Google" end="On cloud.hersir.dev" />
        </div>
        <div className="tm-rows">
          <LinkOut href={links.delete} title="Delete account" sub={deleteSub} end="Delete on cloud.hersir.dev" danger />
        </div>
        <p className="web-text">{SECURITY_FOOT}</p>
      </section>
      {leaving && (leaving.only ? <OnlyOwnerAsk w={leaving.w} onClose={() => setLeaving(null)} />
        : <LeaveAsk d={d} w={leaving.w} onCancel={() => setLeaving(null)} onOnlyOwner={() => setLeaving({ w: leaving.w, only: true })}
          onLeft={() => { setLeaving(null); void refreshWorkspaces(); }} />)}
    </>
  );
}

const isComputer = (x: AccountDevice) => x.kind === "desktop" || x.kind === "computer";

/** A device's line: On, or since when it was last seen. */
function lastSeen(x: AccountDevice): string {
  if (x.online) return "On";
  if (!x.lastSeenAt) return "Not seen yet";
  const days = Math.floor((Date.now() - x.lastSeenAt) / 86_400_000);
  if (days < 1) return `Asleep since ${new Date(x.lastSeenAt).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}`;
  return days === 1 ? "Last used yesterday" : `Last used on ${dayOf(x.lastSeenAt)}`;
}

function DevicesTab({ model }: { model: AccountModel }) {
  const { d, phone, hosts, pair } = model;
  const all = useLoad(() => accountDevices(d), []);
  const [name, setName] = useState<string | null>(null);
  const [shown, setShown] = useState(d.name ?? "");
  const [err, setErr] = useState<string | null>(null);
  const [removing, setRemoving] = useState<AccountDevice | null>(null);
  const me = phone ? "This phone" : "This browser";
  const list = all.data ?? [];
  const computers = list.filter(isComputer);
  const others = list.filter((x) => !isComputer(x) && x.id !== d.deviceId);
  const save = () => {
    const n = (name ?? "").trim();
    if (!n) return;
    setErr(null);
    renameDevice(d, n).then(() => { d.name = n; setShown(n); setName(null); }, (e) => setErr(message(e)));
  };
  const row = (x: AccountDevice) => (
    <div key={x.id} className="tm-row" data-device={x.id}>
      <Icon icon={isComputer(x) ? (/mac|book|laptop/i.test(x.name) ? Laptop : Monitor) : Smartphone} size={20} />
      <span className="tm-row-text"><span className="tm-row-title">{x.name}</span>
        <span className="tm-row-sub">{isComputer(x) ? <Dotw kind={x.online ? "ok" : "off"}>{lastSeen(x)}</Dotw> : lastSeen(x)}</span></span>
      <button type="button" className="link tm-danger" onClick={() => setRemoving(x)}>Remove</button>
    </div>
  );
  return (
    <>
      <section className="web-section" aria-labelledby="tm-me">
        <h2 id="tm-me" className="web-group">{me}</h2>
        <div className="tm-rows">
          {name === null ? (
            <div className="tm-row"><Icon icon={Smartphone} size={20} />
              <span className="tm-row-text"><span className="tm-row-title">{shown || me}</span>
                {hosts.length > 0 && <span className="tm-row-sub">Paired with {andList(hosts)}</span>}</span>
              <button type="button" className="link tm-accent" onClick={() => setName(shown)}>Rename</button></div>
          ) : (
            <form className="tm-row" onSubmit={(e) => { e.preventDefault(); save(); }}>
              <input className="input" aria-label={`${me}'s name`} value={name} maxLength={255} autoFocus onChange={(e) => setName(e.target.value)} />
              <button type="button" className="btn ghost sm" onClick={() => setName(null)}>Cancel</button>
              <button type="submit" className="btn primary sm" disabled={!name.trim()}>Save</button>
            </form>
          )}
        </div>
        {err && <p className="error-line" role="alert">{err}</p>}
      </section>
      <section className="web-section" aria-labelledby="tm-computers">
        <h2 id="tm-computers" className="web-group">Computers</h2>
        {all.error && !all.data && <p className="error-line" role="alert">{all.error}</p>}
        <div className="tm-rows">
          {computers.map(row)}
          <button type="button" className="tm-row tm-add" onClick={pair}><Icon icon={Plus} size={20} /><span>Add a computer</span></button>
        </div>
      </section>
      {others.length > 0 && (
        <section className="web-section" aria-labelledby="tm-others">
          <h2 id="tm-others" className="web-group">Other phones and browsers</h2>
          <div className="tm-rows">{others.map(row)}</div>
        </section>
      )}
      <p className="web-text">{DEVICES_FOOT}</p>
      {removing && (
        <RemoveDeviceAsk x={removing} onCancel={() => setRemoving(null)} onRemove={() => removeDevice(d, removing.id).then(() => { setRemoving(null); all.again(); })} />
      )}
    </>
  );
}

function RemoveDeviceAsk({ x, onCancel, onRemove }: { x: AccountDevice; onCancel: () => void; onRemove: () => Promise<void> }) {
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <Ask title={`Remove ${x.name}?`} onCancel={onCancel} danger>
      <p>{DEVICES_FOOT} {isComputer(x) ? `To use ${x.name} here again, sign in there and pair it.` : "To use it again, sign in there."}</p>
      {err && <p className="error-line" role="alert">{err}</p>}
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        <button type="button" className="btn danger" disabled={busy} aria-busy={busy || undefined}
          onClick={() => { setBusy(true); onRemove().catch((e) => { setErr(message(e)); setBusy(false); }); }}>Remove</button>
      </div>
    </Ask>
  );
}

/** The state's line, with its dot (PB1 to PB5). */
export function planState(p: Personal): { kind: "ok" | "fail" | "off"; text: string } {
  if (p.status === "active" && p.validUntil) return { kind: "off", text: `Cancelled · active until ${dayOf(p.validUntil, true)}` };
  if (p.status === "active") return { kind: "ok", text: "Active" };
  if (p.status === "past_due") return { kind: "fail", text: "Payment failed" };
  if (p.status === "lapsed") return { kind: "off", text: p.validUntil ? `Ended on ${dayOf(p.validUntil, true)}` : "Ended" };
  return { kind: "off", text: "No plan" };
}

function PlanTab({ model, back }: { model: AccountModel; back: string | null }) {
  const { d, phone, hosts } = model;
  const plan = useLoad(() => personal(d), []);
  const teams = useWorkspaces();
  const [upgrading, setUpgrading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const manage = () => {
    setBusy(true);
    setErr(null);
    portal(d).then(goTo, (e) => { setErr(message(e)); setBusy(false); });
  };
  const seat = TEAMS_ON ? (teams.list ?? []).find((w) => w.role !== "viewer" && (w.status === "active" || w.status === "past_due")) : undefined;
  const owned = TEAMS_ON ? (teams.list ?? []).filter((w) => w.role === "owner") : [];
  const p = plan.data;
  const st = p ? planState(p) : null;
  const billingRow = (sub: string) => (
    <button type="button" className="tm-row tm-link" disabled={busy} aria-busy={busy || undefined} onClick={manage}>
      <span className="tm-row-text"><span className="tm-row-title">Manage billing</span><span className="tm-row-sub">{sub}</span></span>
      <Icon icon={ExternalLink} size={16} label="Opens Stripe" />
    </button>
  );
  return (
    <>
      {back === "checkout" && p?.status === "active" && <div className="notice tm-ok" role="status"><Dotw kind="ok">{PERSONAL_ON}</Dotw></div>}
      {plan.error && !p && <p className="error-line" role="alert">{plan.error}</p>}
      {p && st && !phone && <PlanRows p={p} st={st} hosts={hosts} seat={seat?.name ?? null} busy={busy} err={err} onManage={manage} onUpgrade={() => setUpgrading(true)} />}
      {p && st && phone && (
        <section className="web-section tm-plan" aria-labelledby="tm-personal">
          <p className="tm-state"><Dotw kind={st.kind}>{st.text}</Dotw></p>
          <h2 id="tm-personal" className="tm-plan-name">{PERSONAL}</h2>
          {p.status === "none" && seat && <p className="web-text">{coveredBy(seat.name)}</p>}
          {p.status === "none" && !seat && <><p className="web-text">{PERSONAL_NONE}</p>
            <button type="button" className="btn primary web-wide" onClick={() => setUpgrading(true)}>Upgrade</button>
            <p className="web-text tm-small">{PAYMENT_ON_STRIPE}</p></>}
          {p.status === "active" && !p.validUntil && <><p className="web-text">€5 a month or €48 a year, VAT included.</p>
            <div className="tm-rows">{billingRow("Card, invoices and cancelling, on Stripe")}</div></>}
          {p.status === "active" && p.validUntil && <><p className="web-text">{PERSONAL_CANCELLED}</p>
            <div className="tm-rows">{billingRow("Renew it on Stripe")}</div></>}
          {p.status === "past_due" && <><p className="web-text">{PERSONAL_FAILED}</p>
            <button type="button" className="btn primary web-wide" disabled={busy} aria-busy={busy || undefined} onClick={manage}>Check your card</button>
            <p className="web-text tm-small">Opens Stripe's billing page.</p></>}
          {p.status === "lapsed" && seat && <><p className="web-text">{coveredBy(seat.name)}</p>
            <div className="tm-rows">{billingRow("Invoices, on Stripe")}</div></>}
          {p.status === "lapsed" && !seat && <><p className="web-text">{personalEnded(hosts.length ? andList(hosts) : "your computers")}{p.readOnlyUntil
            ? ` Your cloud backups can be restored until ${dayOf(p.readOnlyUntil, true)}; then they are deleted.` : ""}</p>
            <button type="button" className="btn primary web-wide" onClick={() => setUpgrading(true)}>Upgrade</button>
            <div className="tm-rows">{billingRow("Invoices, on Stripe")}</div></>}
          {err && <p className="error-line" role="alert">{err}</p>}
        </section>
      )}
      {seat && (
        <section className="web-section" aria-labelledby="tm-through">
          <h2 id="tm-through" className="web-group">Through {seat.name}</h2>
          <p className="web-text">Included in your seat in {seat.name}: Cloud Backup and Hersir on your other devices.{p?.status === "active" && !p.validUntil
            ? ` Your own plan is paid too: cancel it on Stripe's page so you don't pay twice.` : ""}</p>
        </section>
      )}
      {owned.length > 0 && (
        <section className="web-section" aria-labelledby="tm-owned">
          <h2 id="tm-owned" className="web-group">Workspaces you own</h2>
          <p className="web-text">Each workspace's plan is on its own page, for its owners.</p>
          <div className="tm-rows">
            {owned.map((w) => (
              <a key={w.id} className="tm-row tm-nav" href={wsHref(w.id, "plan")} data-workspace={w.id}>
                <span className="tm-row-text"><span className="tm-row-title">{w.name}</span><span className="tm-row-sub">{teamState(w)}</span></span>
                <span className="tm-out">Plan and seats</span>
              </a>
            ))}
          </div>
        </section>
      )}
      {upgrading && <UpgradeAsk d={d} phone={phone} onCancel={() => setUpgrading(false)} />}
    </>
  );
}

/** A workspace's Hersir Team, in a few words. */
function teamState(w: Workspace): string {
  const seats = `${w.seats} ${w.seats === 1 ? "seat" : "seats"}`;
  if (w.status === "active") return `Hersir Team · ${seats}`;
  if (w.status === "past_due") return `Hersir Team · payment failed`;
  if (w.status === "lapsed") return "Hersir Team ended";
  return "No plan yet";
}

/** Plan and billing at a computer's width (HT-132's PB1 to PB5): Hersir Personal's row with its state's dot on the end,
 *  then the row that acts. */
function PlanRows({ p, st, hosts, seat, busy, err, onManage, onUpgrade }: {
  p: Personal; st: ReturnType<typeof planState>; hosts: string[]; seat: string | null; busy: boolean; err: string | null; onManage: () => void; onUpgrade: () => void;
}) {
  const cancelled = p.status === "active" && !!p.validUntil;
  const covered = !!seat && (p.status === "none" || p.status === "lapsed");
  const sub = covered ? coveredBy(seat!) : p.status === "none" ? PERSONAL_NONE
    : p.status === "past_due" ? PERSONAL_FAILED
    : p.status === "lapsed" ? `${personalEnded(hosts.length ? andList(hosts) : "your computers")}${p.readOnlyUntil
      ? ` Your cloud backups can be restored until ${dayOf(p.readOnlyUntil, true)}; then they are deleted.` : ""}`
    : cancelled ? PERSONAL_CANCELLED : "€5 a month or €48 a year, VAT included.";
  const manageBtn = (label: string, primary = false) => (
    <button type="button" className={`btn sm${primary ? " primary" : ""}`} disabled={busy} aria-busy={busy || undefined} onClick={onManage}>
      <Icon icon={ExternalLink} size={16} />{label}</button>
  );
  const upgradeBtn = <button type="button" className="btn primary sm" onClick={onUpgrade}>Upgrade</button>;
  const row = (title: string | null, text: string, end: ReactNode) => (
    <div className="ws-row"><div className="grow">{title && <b>{title}</b>}<span>{text}</span></div><div className="end">{end}</div></div>
  );
  return (
    <section className="web-section tm-plan" aria-labelledby="tm-personal">
      <h2 id="tm-personal" className="web-group">Plan</h2>
      <div className="ws-rows">
        {row(PERSONAL, sub, <Dotw kind={st.kind}>{st.text}</Dotw>)}
        {p.status === "none" && !covered && row(null, PAYMENT_ON_STRIPE, upgradeBtn)}
        {p.status === "active" && row("Billing", cancelled ? "Renew it on Stripe's page; you come back here after." : BILLING_TEXT, manageBtn("Manage billing"))}
        {p.status === "past_due" && row("Billing", "Check your card on Stripe's page; you come back here after.", manageBtn("Check your card", true))}
        {p.status === "lapsed" && <>{!covered && row(null, PAYMENT_ON_STRIPE, upgradeBtn)}{row("Invoices", "On Stripe's page.", manageBtn("Manage billing"))}</>}
      </div>
      {err && <p className="error-line" role="alert">{err}</p>}
    </section>
  );
}

/** The countries Upgrade offers first (the EU, then a few others); the browser's own is picked to start with. */
const COUNTRIES: [string, string][] = [
  ["AT", "Austria"], ["BE", "Belgium"], ["BG", "Bulgaria"], ["HR", "Croatia"], ["CY", "Cyprus"], ["CZ", "Czechia"], ["DK", "Denmark"],
  ["EE", "Estonia"], ["FI", "Finland"], ["FR", "France"], ["DE", "Germany"], ["GR", "Greece"], ["HU", "Hungary"], ["IE", "Ireland"],
  ["IT", "Italy"], ["LV", "Latvia"], ["LT", "Lithuania"], ["LU", "Luxembourg"], ["MT", "Malta"], ["NL", "Netherlands"], ["PL", "Poland"],
  ["PT", "Portugal"], ["RO", "Romania"], ["SK", "Slovakia"], ["SI", "Slovenia"], ["ES", "Spain"], ["SE", "Sweden"],
  ["NO", "Norway"], ["CH", "Switzerland"], ["GB", "United Kingdom"], ["US", "United States"], ["CA", "Canada"], ["AU", "Australia"],
];
const browserCountry = () => {
  const region = (navigator.language ?? "").split("-")[1]?.toUpperCase();
  return COUNTRIES.some(([c]) => c === region) ? region! : "NL";
};

/** PB6: how often, the billing address's country and a business with a VAT number, then Stripe Checkout (PB7). On a phone a
 *  sheet from the bottom; at a computer's width a dialog over the page (HT-132). */
function UpgradeAsk({ d, phone, onCancel }: { d: WebDevice; phone: boolean; onCancel: () => void }) {
  const [interval, setInterval] = useState<Interval>("year");
  const [country, setCountry] = useState(browserCountry);
  const [business, setBusiness] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const go = () => {
    setBusy(true);
    setErr(null);
    checkout(d, { interval, country, business }).then(goTo, (e) => { setErr(message(e)); setBusy(false); });
  };
  const body = (
    <div className="tm-upgrade">
      <div className="role-opts" role="radiogroup" aria-label="How often">
        {([["year", "Yearly", "€48 a year, VAT included"], ["month", "Monthly", "€5 a month, VAT included"]] as const).map(([v, t, s]) => (
          <label key={v} className={`role-opt${interval === v ? " on" : ""}`}>
            <input type="radio" name="tm-interval" checked={interval === v} onChange={() => setInterval(v)} />
            <span><b>{t}</b><span>{s}</span></span>
          </label>
        ))}
      </div>
      <div className="fld"><label htmlFor="tm-country">Country of your billing address</label>
        <select id="tm-country" className="select" value={country} onChange={(e) => setCountry(e.target.value)}>
          {COUNTRIES.map(([c, n]) => <option key={c} value={c}>{n}</option>)}
        </select></div>
      <label className="tm-check"><input type="checkbox" checked={business} onChange={(e) => setBusiness(e.target.checked)} />I buy for a business, with a VAT number</label>
      {err && <p className="error-line" role="alert">{err}</p>}
      {phone && <>
        <button type="button" className="btn primary web-wide" disabled={busy} aria-busy={busy || undefined} onClick={go}>Continue to payment</button>
        <p className="web-text tm-small">{STRIPE_AFTER}</p></>}
    </div>
  );
  return phone ? <BottomSheet title={UPGRADE_TITLE} onClose={onCancel}>{body}</BottomSheet>
    : <Ask title={UPGRADE_TITLE} onCancel={onCancel}>{body}
      <p className="faint tm-ask-note">{STRIPE_AFTER}</p>
      <div className="ask-actions">
        <button type="button" className="btn ghost" onClick={onCancel}>Cancel</button>
        <button type="button" className="btn primary" disabled={busy} aria-busy={busy || undefined} onClick={go}>Continue to payment</button></div></Ask>;
}

/** Settings' Account group (the phone's S1): the three pages one level down. */
export function AccountRows() {
  return (
    <section className="web-section" aria-labelledby="tm-account-group">
      <h2 id="tm-account-group" className="web-group">Account</h2>
      <div className="tm-rows">
        {(["account", "devices", "plan"] as AccountTab[]).map((t) => (
          <a key={t} className="tm-row tm-nav" href={accountHref(t)}><span className="tm-row-title">{TAB_NAMES[t]}</span></a>
        ))}
      </div>
    </section>
  );
}
