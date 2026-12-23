// HT-137: the words of the account page and a workspace's pages, word for word from HT-134's design (design/teams/README.md
// on its branch, *Final texts*) and HT-129's (design/pwa-2/README.md, *Words that change*, and the frames AC1, DV1, PB1 to
// PB8). A frame's sample data (names, dates, counts) comes from Hersir Cloud here.
import type { WorkspaceRole } from "./api";

export const ROLE_NAMES: Record<WorkspaceRole, string> = { owner: "Owner", admin: "Admin", member: "Member", viewer: "Viewer" };

/** The role menu (TW07). */
export const ROLE_TEXT = (ws: string): Record<WorkspaceRole, string> => ({
  owner: `Everything, also the plan, the seats and deleting ${ws}. There can be several.`,
  admin: "Invites people, changes roles, removes members, reads the audit log.",
  member: "Makes, moves and comments on cards, takes them on their computer, shares projects.",
  viewer: "Reads the boards, cards and comments. Free, up to 10.",
});

/** The invite's roles (TW10). */
export const INVITE_ROLE_TEXT: Record<"member" | "admin" | "viewer", string> = {
  member: "Makes, moves and comments on cards, and takes them on their own computer. Uses a seat.",
  admin: "A member who also invites people, changes roles and reads the audit log. Uses a seat.",
  viewer: "Reads the boards, cards and comments. Free, up to 10.",
};

// ---- the switcher and Make a workspace (TW01, TW02) ----
export const YOUR_COMPUTERS = "Your computers";
export const WORKSPACES = "Workspaces";
export const MAKE_WORKSPACE = "Make a workspace";
export const MAKE_TEXT = "Where your team shares projects: their boards, cards and comments. You're its owner.";
export const MAKE_NOTE = "Members join once it has a plan. You pick one after this, in Plan and seats.";

// ---- the Overview (TW03 to TW05) ----
export const NEW_LEAD = (ws: string) => `You made ${ws} and you're its owner. What's left before your team works on one board:`;
export const LEAD = "Your team's shared projects. Agents run on each member's own computer.";
export const VIEWER_LEAD = "You're a viewer: you read its boards, cards and comments, and change nothing.";
export const STEPS = {
  made: ["Make the workspace", "Done. Only you are in it."],
  plan: ["Pick a plan", "Members need a seat: €10 a seat a month, billed yearly, or €12 monthly, at least 2 seats, without VAT. Viewers are free, up to 10."],
  invite: ["Invite people", "By email, each with a role. They sign in with a Hersir Cloud account of their own."],
  share: ["Share a project", "In Hersir, on the computer the project is on: the project's page, Share with a workspace. Its board goes up; its code, logs and keys stay on that computer."],
} as const;
export const SHARED_NONE = "A project shows here once someone shares it from Hersir on their computer.";

// ---- Members (TW06 to TW09) ----
export const ONLY_ADMINS = (names: string) => `Only owners and admins invite people and change roles: ${names}.`;
export const ONLY_YOU = "Only you so far. Invite the people you work with: each gets an email with a link, and signs in with a Hersir Cloud account of their own.";
export const NO_COMPUTER = "None yet";

// ---- Invite (TW10 to TW12) ----
export const INVITE_TITLE = (ws: string) => `Invite people to ${ws}`;
export const EMAILS_HINT = "One or more. Each gets an email with a link that works once, for 7 days.";
export const AUDIT_NOTE = (ws: string) => `The email says that ${ws} keeps an audit log of what its members do.`;
export const viewersLeft = (n: number) => `Viewers need no seat: ${n} of 10 free viewers left.`;
export const seatsUse = (n: number, left: number) => `Uses ${n} of the ${left === 1 ? "1 seat" : `${left} seats`} left.`;
export const noSeats = (n: number, left: number) =>
  `${n === 1 ? "1 member needs a seat" : `${n} members need ${n} seats`}, and ${left === 0 ? "none is" : left === 1 ? "1 is" : `${left} are`} left. Add a seat in Plan and seats, or invite them as viewers.`;

// ---- the code (TW13, TW14) ----
export const CODE_LABEL = "Your authenticator's code";
export const CODE_ROLE = "Changing a role asks for it, so a stolen sign-in alone can't.";
export const CODE_REMOVE = "Removing a member asks for it, so a stolen sign-in alone can't.";
export const CODE_EXPORT = "An export asks for it, so a stolen sign-in alone can't take the log.";
export const CODE_DELETE = "Deleting a workspace asks for it, so a stolen sign-in alone can't.";

const ROLE_ASK: Record<WorkspaceRole, string> = { owner: "an owner", admin: "an admin", member: "a member", viewer: "a viewer" };
export const roleAsk = (name: string, r: WorkspaceRole) => `Make ${name} ${ROLE_ASK[r]}?`;
const first = (name: string) => name.split(/\s+/)[0] || name;
export const roleWhy = (name: string, r: WorkspaceRole, from: WorkspaceRole) => {
  const seat = (r === "viewer") === (from === "viewer") ? `${first(name)} keeps the same seat.`
    : r === "viewer" ? `${first(name)}'s seat is free for someone else.` : `${first(name)} takes a seat.`;
  const what: Record<WorkspaceRole, string> = {
    owner: "Owners do everything, also the plan, the seats and deleting the workspace.",
    admin: "Admins invite people, change roles, remove members and read the audit log.",
    member: "Members make, move and comment on cards, and take them on their own computer.",
    viewer: "Viewers read the boards, cards and comments, and change nothing.",
  };
  return `${what[r]} ${seat}`;
};

// ---- Remove and leave (TW15 to TW18) ----
export const removeTitle = (name: string, ws: string) => `Remove ${name} from ${ws}?`;
export const removeWhat = (name: string, ws: string) => [
  `${first(name)} can't open ${ws}'s projects any more: not here, not on ${first(name)}'s computers.`,
  `${first(name)}'s computers delete their copies of them at their next contact. ${first(name)}'s branches and worktrees stay there.`,
  `What is already on ${first(name)}'s disk can't be pulled back.`,
];
export const cardsOf = (name: string) => `${first(name)}'s cards`;
export const giveTo = "Give them to";
export const giveText = (to: string) => `Each waits for ${first(to)}'s Take.`;
export const KEEP_ASSIGNED = "Leave them as they are";
export const keepAssignedText = (name: string) => `They stay assigned to ${first(name)} until someone gives them to someone else.`;
export const removeButton = (name: string) => `Remove ${first(name)}`;
export const leaveTitle = (ws: string) => `Leave ${ws}?`;
export const LEAVE_TEXT = "You can't open its projects any more. Your computers delete their copies of them; your branches and worktrees stay. Your own projects aren't touched, and your seat is free for someone else.";
export const onlyOwnerTitle = (ws: string) => `You're ${ws}'s only owner`;
export const onlyOwnerText = (ws: string) => `Make another member an owner first, then leave. Or delete ${ws}, at the end of Plan and seats.`;

// ---- the audit log (TW19 to TW24) ----
export const auditChanged = (ws: string, seen: string, before: string) =>
  `${ws}'s audit log changed after this browser saw it on ${seen}: events before ${before} aren't what they were. Tell YoTech at security@hersir.dev.`;
export const auditBroken = (ws: string, before: string) =>
  `${ws}'s audit log doesn't check: events up to ${before} aren't what they were. Tell YoTech at security@hersir.dev.`;
export const AUDIT_KEPT = "Kept a year. An export has the IP addresses too, of the last 30 days.";
/** The log's events lead to one another, but this build has no key for Hersir Cloud's signature (or the browser can't check it). */
export const AUDIT_UNSIGNED = "Hersir Cloud's signature can't be checked here yet.";
export const AUDIT_NONE = "No events match. Try a longer time, or everyone.";
export const auditNoAccess = (ws: string, admins: string) => `Only ${ws}'s owners and admins see its audit log. Ask ${admins} for the events about you.`;
export const EXPORT_TITLE = "Export the audit log";
export const EXPORT_TEXT = "A CSV of every event in the dates you pick. The export shows in the audit log too.";

/** What an event's kind says (TW19), after who did it: the kinds of PROTOCOL.md's *The audit log*. */
export const KIND_TEXT: Record<string, string> = {
  "workspace.created": "made the workspace",
  "workspace.renamed": "renamed the workspace",
  "workspace.ownership_given": "made an owner",
  "workspace.deleted": "deleted the workspace",
  "invite.sent": "sent an invite",
  "invite.withdrawn": "withdrew an invite",
  "invite.accepted": "accepted an invite",
  "invite.expired": "an invite ran out",
  "member.role_changed": "changed a role",
  "member.removed": "removed a member",
  "member.left": "left the workspace",
  "device.opened": "opened the workspace",
  "device.closed": "closed the workspace",
  "project.shared": "shared a project",
  "project.unshared": "stopped sharing a project",
  "project.archived": "archived a project",
  "project.deleted": "deleted a project",
  "column.added": "added a column",
  "column.renamed": "renamed a column",
  "column.removed": "removed a column",
  "card.deleted": "deleted a card",
  "card.restored": "restored a card",
  "claim.taken": "took a card",
  "claim.released": "released a card",
  "claim.expired": "a claim ran out",
  "run.started": "started a run",
  "run.ended": "ended a run",
  "comment.deleted": "deleted a comment",
  "audit.exported": "exported the audit log",
  "plan.ended": "ended the plan",
};

// ---- Plan and seats (TW25 to TW30) ----
export const PLAN_LEAD = "Members need a seat. Viewers are free, up to 10.";
export const HOW_OFTEN = "Yearly is €10 a seat a month, €120 a seat a year. Monthly is €12 a seat a month.";
export const SEATS_TEXT = "At least 2. One for each owner, admin and member; you can add more later.";
export const SEAT_INCLUDES = "Hersir Personal for that member: Cloud Backup, 25 GB a seat shared by the workspace, and Hersir on their other computers and phone.";
export const TOTAL_TEXT = "Without VAT. Stripe asks for your VAT number; a business in the EU outside Spain is reverse-charged.";
export const STRIPE_AFTER = "Stripe's page opens; you come back here after.";
export const BILLING_TEXT = "Payment method, invoices, VAT number and cancelling are on Stripe's page; you come back here after.";
export const DELETE_TEXT = "Ends the plan and deletes its shared projects from Hersir Cloud. Every member's own copy and projects stay on their computers.";
export const DELETE_WHAT = (n: number) => [
  "Its plan ends and its shared projects are deleted from Hersir Cloud.",
  `${n === 1 ? "Its 1 other member" : `Its ${n} other members`} can't open them any more. Each member's own copy and own projects stay on their computers.`,
  "Its audit log is deleted after a year, as it would have been.",
];
export const paymentFailed = "Stripe couldn't take the payment";
export const PAYMENT_FAILED_TEXT = (ws: string) => `It tries again over the next days. If it still fails, ${ws}'s boards turn read-only for everyone.`;
export const planEnded = (ws: string) => `${ws}'s plan ended`;
export const PLAN_ENDED_TEXT = "Its boards are read-only for everyone for 60 days. Then its shared projects are deleted from Hersir Cloud; every member's copy and own projects stay.";
/** 60 days later. */
export const PLAN_OVER_TEXT = "That is over 60 days ago, so its shared projects are deleted from Hersir Cloud. Every member's copy and own projects stay.";
export const planEndedLine = (ws: string) => `${ws}'s plan ended, so its boards are read-only.`;
/** Back from Checkout, before Stripe told Hersir Cloud. */
export const PLAN_SOON = "Stripe has your payment. The plan is on within a minute.";

// ---- the invite's page (TW31 to TW37) ----
export const INVITE_SIGNED_OUT_TITLE = "You're invited to a workspace in Hersir";
export const INVITE_SIGNED_OUT = "A workspace shares its projects' boards in Hersir. Sign in or make an account with the address this invite went to. You sign in on cloud.hersir.dev and come back here.";
export const INVITE_ONCE = "The invite works once, for 7 days.";
export const JOIN_TITLE = "Join the workspace?";
export const JOIN_ROWS: [string, string][] = [
  ["You can", "See its shared projects, make, move and comment on cards, and take them on your own computer, where your own agents run them."],
  ["Its owners see", "Your name, your email, and the names of the computers you open it on."],
  ["Its audit log keeps", "What you do in it, when, and from which computer, for a year. Not the text of cards or comments."],
];
export const joinedTitle = (ws: string) => `You're in ${ws}`;
export const joinedText = (ws: string) => `Its shared projects' boards are here, on app.hersir.dev. To work on its cards with your own agents, open ${ws} in Hersir on your computer: Settings, Hersir Cloud, Workspaces.`;
/** `404 not_found`: ran out, used, withdrawn or for another account. Hersir Cloud never says which. */
export const INVITE_DEAD_TITLE = "This invite doesn't work";
export const inviteDeadText = (email: string | null) =>
  `It ran out, was used already or was withdrawn, or it went to another address${email ? ` than ${email}` : ""}. Sign in with the address it went to, or ask for a new one.`;
/** `402 plan_required`: no free seat, 10 viewers already, or the workspace is read-only. Hersir Cloud's sentence says which. */
export const INVITE_FULL_TITLE = "You can't join yet";
export const INVITE_FULL_TEXT = "Your invite keeps working until it runs out: try again after that.";

// ---- the account (AC1, DV1, PB1 to PB9) ----
export const SECURITY_HEAD = "Sign-in and security, on cloud.hersir.dev";
export const SECURITY_FOOT = "These open cloud.hersir.dev, where you sign in, and bring you back here.";
export const DEVICES_FOOT = "Remove signs that device out at once.";
export const PERSONAL = "Hersir Personal";
export const PERSONAL_NONE = "Hersir on your phone and other devices, and Cloud Backup. €5 a month or €48 a year, VAT included.";
export const PAYMENT_ON_STRIPE = "Payment is on Stripe's page; you come back here after.";
export const PERSONAL_CANCELLED = "Until then everything works. After that this phone stops reaching your computers, and Cloud Backup makes no new backups.";
export const PERSONAL_FAILED = "Your last payment didn't go through. Stripe tries again over the next days; everything keeps working meanwhile.";
export const personalEnded = (hosts: string) => `This phone can't reach ${hosts} until you upgrade again.`;
/** With a seat, Hersir Cloud doesn't tell whether the account pays for a plan of its own as well. */
export const PAY_TWICE = "If you also pay for Hersir Personal yourself, cancel it on Stripe's page.";
export const PERSONAL_ON = "Hersir Personal is on. Thank you.";
export const TEAM_ON = (ws: string) => `${ws}'s plan is on. Thank you.`;
export const UPGRADE_TITLE = "Upgrade to Personal";
