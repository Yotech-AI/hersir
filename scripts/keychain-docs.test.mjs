// HT-127 QA: Hersir keeps all its secrets in one keychain item (the service `hersir`, the account `secrets`), reads it once
// per start and keeps it in memory, and asks no more after a Deny until Try again. The docs say so word for word
// (docs/features/cli.md and tools.md, docs/agent-tools.md, docs/PLATFORMS.md, docs/install.md), and their words match the
// code they describe (crates/gizai-agents/src/secrets.rs, the line Settings shows, its two commands).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");
/** A `## title` (or deeper) section's text, up to the next heading of its level or higher; null when it isn't there. */
const section = (md, title, level = 2) => {
  const head = `${"#".repeat(level)} ${title}\n`;
  const at = md.indexOf(head);
  if (at < 0) return null;
  const rest = md.slice(at + head.length);
  const next = rest.search(new RegExp(`^#{1,${level}} `, "m"));
  return next < 0 ? rest : rest.slice(0, next);
};

const SAID_NO = "Hersir can't read its secrets: the keychain said no. Allow Hersir in the keychain prompt to use them.";
const secrets = read("crates/gizai-agents/src/secrets.rs");

describe("the code: one item, and the line after a no", () => {
  it("keeps the secrets in the one item hersir / secrets, and says no in the card's words", () => {
    expect(secrets).toContain('pub const SERVICE: &str = "hersir";');
    expect(secrets).toContain('pub const ITEM: &str = "secrets";');
    expect(secrets).toContain(`pub const SAID_NO: &str = "${SAID_NO}";`);
  });

  it("gives the app the one item, with HERSIR_FAKE_KEYCHAIN's file still in its place in tests", () => {
    const moving = secrets.slice(secrets.indexOf("pub fn from_env_moving("));
    expect(moving).toContain("Some(path) => Arc::new(FileKeychain::new(path)),");
    expect(moving).toContain("OneItem::new(OsKeychain::new(SERVICE), OsKeychain::new(OLD_SERVICE))");
    expect(read("src-tauri/src/lib.rs")).toContain("gizai_agents::secrets::from_env_moving(Some(Arc::new(keychain::Left::new(db.clone()))))");
  });

  it("shows the line with Try again in Settings → Hersir Cloud and Bitbucket, through two commands only the host answers", () => {
    const line = read("src/components/KeychainSaidNo.tsx");
    expect(line).toContain("<span>{status.message}</span>");
    expect(line).toContain('{asking ? "Asking…" : "Try again"}');
    expect(read("src-tauri/src/keychain.rs")).toContain("message: said_no.then(|| SAID_NO.to_string())");
    expect(read("src/components/CloudSettings.tsx")).toContain("<KeychainSaidNo seen={s} />");
    expect(read("src/components/BitbucketSettings.tsx")).toContain("<KeychainSaidNo seen={status} onAgain={refresh}>");
    const api = read("src/api.ts");
    expect(api).toContain('export const keychainStatus = () => invoke<T.KeychainStatus>("keychain_status");');
    expect(api).toContain('export const keychainTryAgain = () => invoke<T.KeychainStatus>("keychain_try_again");');
    const dispatch = read("src-tauri/src/remote/dispatch.rs");
    const hostOnly = dispatch.slice(dispatch.indexOf("pub const HOST_ONLY"));
    expect(hostOnly.slice(0, hostOnly.indexOf("];"))).toContain('"keychain_status", "keychain_try_again",');
    const allowed = dispatch.slice(dispatch.indexOf("pub const ALLOWED"));
    expect(allowed.slice(0, allowed.indexOf("];"))).not.toContain('"keychain_');
  });
});

describe("the docs say where the secrets live", () => {
  it("docs/features/cli.md: one item, read once per start, Try again after a no", () => {
    const keys = section(read("docs/features/cli.md"), "Your keys stay yours");
    expect(keys).toContain("- Your Hersir Cloud and Bitbucket logins stay in your system's keychain, in one item that Hersir reads once per start: macOS asks for your keychain password once at most. Say no, and Hersir asks no more until you press Try again in Settings → Hersir Cloud or Bitbucket.\n");
    expect(keys).not.toContain("MCP sign-ins");
  });

  it("docs/features/tools.md: the MCP servers' old secrets stay, unused", () => {
    expect(read("docs/features/tools.md")).toContain("The servers' secrets stay in your keychain, unused: deleting them would make macOS ask for each.\n");
  });

  it("docs/agent-tools.md: the one item, the move once, and the line after a no as the code has it", () => {
    const s = section(read("docs/agent-tools.md"), "Secrets", 3);
    expect(s).toContain("Hersir's keychain still holds Hersir's own secrets, Hersir Cloud's and the Bitbucket login, through the `keyring` crate (Secret Service on Linux, the login keychain on macOS, Credential Manager on Windows).");
    expect(s).toContain("Since HT-127 they are all in one keychain item: the service `hersir`, the account `secrets`, holding a JSON object key → value (`secrets::OneItem`). Hersir reads it once per start and keeps it in memory, so macOS asks for the keychain password once at most, however many parts of Hersir want a secret. Saving or removing one writes the whole item once. The first read after the update moves the old items, one per key (under `hersir`, else `gizai` from before 0.17.0), into it, once, and leaves them where they are, so an older Hersir still finds them. One that can't be read then is tried again at the next start (the setting `keychain_left_to_move`).");
    expect(s).toContain(`When the keychain says no (Deny or Cancel in its prompt), Hersir asks it no more until it restarts. Settings → Hersir Cloud and Bitbucket show one line, "${SAID_NO}", with Try again, which asks once more.`);
    expect(read("src-tauri/src/keychain.rs")).toContain('pub const LEFT_KEY: &str = "keychain_left_to_move";');
  });

  it("docs/PLATFORMS.md: the keychain's row and macOS's prompt, once per update only for a build signed ad hoc (HT-128)", () => {
    const p = read("docs/PLATFORMS.md");
    expect(p).toContain("| The keychain (Hersir Cloud, the Bitbucket login) | `secrets.rs` (the keyring crate): one item, the service `hersir` and the account `secrets`, read once per start and kept in memory (HT-127, `OneItem`) | Secret Service | the login keychain (`apple-native`): it asks for the password once, and once per update of a build signed ad hoc (see [below](#install-update-and-ci)) | Credential Manager (`windows-native`) |\n");
    // HT-128 gave the release's ready-made macOS build one signature, so only a build signed ad hoc asks after each update
    expect(p).toContain("- **macOS's keychain prompt.** macOS ties Always Allow to the app's signature. Hersir keeps its secrets in one item (HT-127), so macOS asks once at most, not once per secret. A release's ready-made build keeps one signature, Hersir's own certificate (HT-128, below), so Always Allow holds from one update to the next; a build signed ad hoc changes its signature with every build, so after each of its updates macOS asks once more for the login keychain's password. Deny makes Hersir ask no more until Try again in Settings → Hersir Cloud or Bitbucket.\n");
    expect(p).toContain("- **Hersir's own certificate on macOS (decided, HT-128).**");
    expect(p).not.toContain("a card of its own");
    // the link goes to a heading that is there
    expect(p).toMatch(/^## Install, update and CI$/m);
  });

  it("docs/install.md: one prompt after an update, none after the next for a release's signed build, and Try again after Deny", () => {
    expect(read("docs/install.md")).toContain("After an update, macOS may ask once for your keychain password, as Hersir keeps all its secrets in one item: choose Always Allow. A release's ready-made build for macOS is signed with Hersir's own certificate, so that answer holds from one update to the next; only the first update to such a build asks once more. A build of your own is signed ad hoc, and asks again after each update. Deny, and Hersir asks no more until you press Try again in Settings → Hersir Cloud or Bitbucket.\n");
  });
});
