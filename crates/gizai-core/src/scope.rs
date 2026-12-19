//! Which settings belong to this computer and which are shared (GA-218). A restore keeps this computer's: its programs
//! and paths, its capacity and state, its desktop notifications and its backups stay as they were, whatever the snapshot
//! says, and only a setting today doesn't have comes from the snapshot. Every other app-wide setting (`org_id` ''), and
//! every org's setting (`org_id` not ''), is shared: it comes from the snapshot.
//!
//! Sync (Gizai Cloud) will send the shared settings only, never this computer's. So a new setting must go on one side:
//! a path, a program, a port or anything else that is only true on one computer goes in THIS_COMPUTER (or starts with
//! one of THIS_COMPUTER_PREFIXES); a setting that is about the work (the team's rules, the limits of a run) is shared,
//! and needs nothing here.

/// This computer's app-wide settings, by key.
pub const THIS_COMPUTER: &[&str] = &[
    // its programs and paths. HT-20: mcp_servers, mcp_tools, mcp_last_run, cli_tools_seen and cli_tools_asked are gone
    // (`servers_gone`), and stay here so one from an older snapshot is never shared.
    "claude_bin",
    "gh_bin",
    "clis",
    "mcp_servers",
    "mcp_tools",
    "mcp_last_run",
    "mcp_browser",
    "cli_tools_seen",
    "cli_tools_asked",
    "editor_roots",
    "github_push_over",
    // HT-90: Claude Code's memory is no longer imported; an older snapshot may still have this.
    "claude_memory_imports",
    // its capacity and state
    "runs_memory_gb",
    "runs_memory_per_run_gb",
    "max_concurrent_runs",
    "agents_paused",
    "subscription_limits",
    "onboarding",
    "update_auto_check",
    "update_last_check",
    // the ports its previews take: checked against max_concurrent_runs (ten for each run at once)
    "preview_port_from",
    "preview_port_to",
    // its desktop notifications (`notify_*`, below)
    "notify_hold",
    "notify_waiting",
    "notify_lead_asks",
    "notify_lead_answered",
    // its backups (GA-216), and the last one that failed there
    "backup_folder",
    "backup_every",
    "backup_on_quit",
    "backup_keep",
    "backup_last_error",
    // its restores (GA-218)
    LAST_RESTORE,
    RESTORE_RESULT,
    // its Hersir Cloud account and Cloud Backup (GA-359): the account it signed in to (its token and keys are in the
    // keychain), Cloud Backup's switches, its last cloud backup and the last one that failed; and the name and version
    // Hersir Cloud last took from it (GA-386)
    "cloud_account",
    "cloud_backup",
    "cloud_last_backup",
    "cloud_last_error",
    "cloud_device_sent",
    // Hersir on your other computers (GA-325): its switch Use from other devices, whether it keeps this computer awake while
    // that is on, and the host the window showed last; the devices removed here that Hersir Cloud still has to hear
    // about (GA-380); its last check of app.hersir.dev (GA-401)
    "remote_on",
    "remote_keep_awake",
    "remote_last_host",
    "remote_unpair_pending",
    "remote_web_check",
    // HT-127: which of its old keychain items are still to move into the one item (its keychain, not another computer's)
    "keychain_left_to_move",
];

/// This computer's own tables, which a restore keeps as they are today and sync never sends: Remote's paired devices,
/// their log, and the hosts this computer is paired with (GA-325); the Hersir Cloud workspaces open here, the projects
/// shared from or opened on this computer, their members, the outbox and the audit log's heads (HT-136).
pub const THIS_COMPUTER_TABLES: &[&str] = &[
    "remote_devices", "remote_log", "remote_hosts",
    "cloud_workspaces", "cloud_projects", "cloud_members", "cloud_outbox", "cloud_audit_heads",
];

/// Every app-wide setting whose key starts with one of these is this computer's too: the desktop notifications' switches,
/// and the switches per kind of push that each paired phone set here (HT-154, `remote_push_kinds:<device id>`).
pub const THIS_COMPUTER_PREFIXES: &[&str] = &["notify_", "remote_push_kinds:"];

/// The snapshot this computer's data came back from, its computer, its last change and the before-restore snapshot
/// (GA-218, docs/backup-format.md): where a sync knows this computer's data starts.
pub const LAST_RESTORE: &str = "last_restore";
/// How the last restore went at the start, for the window, until it is dismissed (GA-218).
pub const RESTORE_RESULT: &str = "restore_result";

/// Whether app-wide setting `key` is this computer's: a restore keeps today's value, and sync never sends it.
pub fn this_computer(key: &str) -> bool {
    THIS_COMPUTER.contains(&key) || THIS_COMPUTER_PREFIXES.iter().any(|p| key.starts_with(p))
}

/// Whether the setting `key` of `org_id` ('' app-wide) is shared: every org's setting is.
pub fn shared(key: &str, org_id: &str) -> bool {
    !org_id.is_empty() || !this_computer(key)
}
