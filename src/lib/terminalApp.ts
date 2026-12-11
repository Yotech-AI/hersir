// Settings → MCP servers → Terminal app (GA-417, on GA-404's terminal key): the section's words. Its status is
// terminal_client_status's: the key's fingerprint, when it was made and when a terminal client last used it; never the
// key, which is in the keychain only. The terminal app of 0.23.0 and 0.24.0 read it there; Hersir has none since HT-2.
import type { TerminalClientStatus } from "../types";
import { dateTime } from "./claudeDesktop";

export const TA_TITLE = "Terminal app";
export const TA_TEXT = "For the terminal app of 0.23.0 and 0.24.0, which Hersir no longer has.";
export const TA_KEY = "The terminal app signs in with this key, which has your rights over this Hersir. It is in your keychain only; Hersir keeps its fingerprint.";
export const TA_NO_KEY = "There is no key yet. Hersir makes it when it starts and keeps it in your keychain (on Linux that needs a Secret Service, such as gnome-keyring or KeePassXC).";
export const TA_NEW = "Make a new key";
export const TA_ASK_TITLE = "Make a new key?";
export const TA_ASK_TEXT = "A terminal app that is open now reconnects with the new key; anything else with the old key is refused.";
export const TA_MADE = "A new key is in your keychain. The old one is refused from now on.";

/** "Made 23 Nov 2026, 14:02" ("Made" without a time). */
export const madeText = (s: Pick<TerminalClientStatus, "madeAt">) => (s.madeAt != null ? `Made ${dateTime(s.madeAt)}` : "Made");

/** "Last used 8 Dec 2026, 09:15", or "Not used yet". */
export const usedText = (s: Pick<TerminalClientStatus, "lastUsedAt">) => (s.lastUsedAt != null ? `Last used ${dateTime(s.lastUsedAt)}` : "Not used yet");
