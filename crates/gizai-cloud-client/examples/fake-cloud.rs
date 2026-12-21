//! A fake Hersir Cloud on 127.0.0.1 for local runs: `cargo run -p gizai-cloud-client --example fake-cloud [port]`.
//! It prints its address, its entitlement key and its Reverb (the relay, GA-325), and runs until it is stopped (Ctrl+C,
//! or its PID ended). Everything is in memory.
//!
//! - The port: the first argument that isn't an option, else `HERSIR_FAKE_CLOUD_PORT`, else any free one.
//! - The entitlement key: random, unless `HERSIR_FAKE_CLOUD_SEED` holds the base64 of a 32-byte Ed25519 seed, so the
//!   key stays the same from one run to the next.
//!
//! HT-160, for a script (`scripts/teams-cage.sh`):
//!
//! - `--control <port>` starts the control endpoint on that port (0: any free one), `gizai_cloud_client::fake::control`:
//!   accounts, workspaces, members, roles, a refusal of the next call, and what the fake holds.
//! - `--workspace <name>` makes a workspace, and each `--member <email>[:<role>[:<name>]]` an account with that email and
//!   a member of it with that role (`member` by default) and name: the first one owns it (its role is `owner`).
//! - `--ready-file <path>` writes, once all of it is up, lines a shell can `source`: `HERSIR_CLOUD_URL`,
//!   `HERSIR_CLOUD_ENTITLEMENT_KEY` (what a Hersir needs), `HERSIR_FAKE_CLOUD_REVERB`, `HERSIR_FAKE_CLOUD_PID`, and
//!   `HERSIR_FAKE_CLOUD_CONTROL` and `HERSIR_FAKE_CLOUD_WORKSPACE` when there are. The file appears whole (it is
//!   written beside it and renamed), so a script waits for it to exist.
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::fake::{FakeCloud, Options, control};

/// What the command line asks for.
#[derive(Default)]
struct Args {
    port: Option<u16>,
    control: Option<u16>,
    ready_file: Option<std::path::PathBuf>,
    workspace: Option<String>,
    /// (email, role, name)
    members: Vec<(String, Option<String>, Option<String>)>,
}

fn args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    let port = |p: &str| p.trim().parse::<u16>().unwrap_or_else(|_| fail(&format!("\"{p}\" isn't a port")));
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().unwrap_or_else(|| fail(&format!("{name} needs a value")));
        match arg.as_str() {
            "--control" => a.control = Some(port(&value("--control"))),
            "--ready-file" => a.ready_file = Some(value("--ready-file").into()),
            "--workspace" => a.workspace = Some(value("--workspace")),
            "--member" => {
                let m = value("--member");
                let mut parts = m.splitn(3, ':').map(|p| p.trim().to_string());
                let email = parts.next().filter(|e| e.contains('@')).unwrap_or_else(|| fail(&format!("--member \"{m}\": the email comes first")));
                let role = parts.next().filter(|r| !r.is_empty());
                if role.as_deref().is_some_and(|r| !["owner", "admin", "member", "viewer"].contains(&r)) {
                    fail(&format!("--member \"{m}\": the role is owner, admin, member or viewer"));
                }
                a.members.push((email, role, parts.next().filter(|n| !n.is_empty())));
            }
            "--help" | "-h" => {
                println!("fake-cloud [port] [--control <port>] [--ready-file <path>] [--workspace <name> --member <email>[:<role>[:<name>]]…]");
                std::process::exit(0);
            }
            p if !p.starts_with("--") && a.port.is_none() => a.port = Some(port(p)),
            other => fail(&format!("\"{other}\" isn't an option (--help lists them)")),
        }
    }
    if !a.members.is_empty() && a.workspace.is_none() {
        fail("--member needs --workspace");
    }
    a
}

fn main() {
    let a = args();
    let port = a.port.or_else(|| std::env::var("HERSIR_FAKE_CLOUD_PORT").ok().map(|p| p.trim().parse::<u16>()
        .unwrap_or_else(|_| fail(&format!("HERSIR_FAKE_CLOUD_PORT \"{p}\" isn't a port")))))
        .unwrap_or(0);
    let entitlement_seed = std::env::var("HERSIR_FAKE_CLOUD_SEED").ok().map(|s| {
        STANDARD.decode(s.trim()).ok().and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
            .unwrap_or_else(|| fail("HERSIR_FAKE_CLOUD_SEED isn't the base64 of 32 bytes"))
    });
    let fake = Arc::new(FakeCloud::start_with(Options { port, entitlement_seed }).unwrap_or_else(|e| fail(&format!("It couldn't start: {e}"))));
    let account = fake.account();
    let reverb = control::reverb(&fake);
    println!("Fake Hersir Cloud at {}", fake.url());
    println!("Entitlement key: {}", fake.entitlement_key_b64());
    println!("Account {} ({}), with an active plan. Any client id signs in, straight away; a sign-in with a login_hint", account.id, account.email);
    println!("signs in the account with that email, made when there is none.");
    println!("Reverb (the relay's socket): {reverb}");

    // the workspace and its members, the first one its owner
    let mut workspace = None;
    if let Some(name) = &a.workspace {
        let mut members = a.members.iter();
        let owner = match members.next() {
            Some((email, role, _)) if role.as_deref().is_none_or(|r| r == "owner") => fake.account_with_email(email),
            Some((email, _, _)) => fail(&format!("--member {email}: the first member owns the workspace, so its role is owner")),
            None => account.clone(),
        };
        let w = fake.add_workspace(&owner.id, name);
        if let Some(shown) = a.members.first().and_then(|m| m.2.as_deref()) {
            fake.set_member_name(&w.id, &owner.id, shown);
        }
        for (email, role, shown) in members {
            let them = fake.account_with_email(email);
            fake.join(&w.id, &them.id, role.as_deref().unwrap_or("member"), shown.as_deref());
        }
        println!("Workspace {name} ({}):", w.id);
        for m in fake.workspace_members(&w.id) {
            println!("  {} <{}>, {}", m["name"].as_str().unwrap_or_default(), m["email"].as_str().unwrap_or_default(), m["role"].as_str().unwrap_or_default());
        }
        workspace = Some(w.id);
    }

    let control_url = a.control.map(|p| {
        let addr = control::serve(fake.clone(), p).unwrap_or_else(|e| fail(&format!("The control endpoint couldn't start: {e}")));
        let url = format!("http://{addr}");
        println!("Control endpoint: {url} (GET / shows the accounts and workspaces)");
        url
    });

    println!();
    // the data folder's and the keychain file's variables are in docs/remote.md: only secrets.rs names the keychain's
    println!("Two Hersirs (debug builds) against it: each with its own data folder and keychain file, as docs/remote.md");
    println!("shows (Two Hersirs on one computer), and both with");
    println!("  HERSIR_CLOUD_URL={} HERSIR_CLOUD_ENTITLEMENT_KEY={}", fake.url(), fake.entitlement_key_b64());
    println!("Stop it with Ctrl+C.");

    if let Some(path) = &a.ready_file {
        let mut lines = vec![
            ("HERSIR_CLOUD_URL", fake.url().to_string()),
            ("HERSIR_CLOUD_ENTITLEMENT_KEY", fake.entitlement_key_b64()),
            ("HERSIR_FAKE_CLOUD_REVERB", reverb.clone()),
            ("HERSIR_FAKE_CLOUD_PID", std::process::id().to_string()),
        ];
        if let Some(url) = &control_url {
            lines.push(("HERSIR_FAKE_CLOUD_CONTROL", url.clone()));
        }
        if let Some(ws) = &workspace {
            lines.push(("HERSIR_FAKE_CLOUD_WORKSPACE", ws.clone()));
        }
        // single quotes: no value has one, so `source` reads each as it is
        let text: String = lines.iter().map(|(k, v)| format!("{k}='{v}'\n")).collect();
        let part = path.with_extension("part");
        std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, path))
            .unwrap_or_else(|e| fail(&format!("{} couldn't be written: {e}", path.display())));
    }
    use std::io::Write;
    let _ = std::io::stdout().flush();
    loop {
        std::thread::park();
    }
}

fn fail(why: &str) -> ! {
    eprintln!("fake-cloud: {why}");
    std::process::exit(2);
}
