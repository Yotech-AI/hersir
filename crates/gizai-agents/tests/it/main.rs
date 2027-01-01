//! The crate's integration tests as one test program (GA-213): every file in this folder is a module, declared below.
//! Each file in tests/ is a test program of its own that links the crate and all its dependencies again, so a new test
//! file goes here, with its `mod` line. The tests of all these files run side by side in one process: a file whose
//! tests change process-wide state (`std::env::set_var`, `set_current_dir`) or count on it stays in tests/, alone.
//! Paths in `include_str!` and `#[path]` are relative to this folder.
//! run_memory_test.rs and run_leftovers_test.rs stay in tests/ too: their runs push a command past a 1 GB slice's limit,
//! which Linux throttles for a minute or more before it ends it; with all four side by side here, two of them ran past
//! their runs' 120 s cap.

mod agents_md_test;
mod behind_test;
mod bitbucket_prompt_test;
mod changelog_result_test;
mod changes_test;
mod chat_stream_test;
mod checkout_test;
mod claude_desktop_test;
mod cli_test;
mod connection_test;
mod copies_test;
mod docs_log_test;
mod editor_test;
mod fake_stream_test;
mod ga433_hersir_server_test;
mod ga434_names_test;
mod ht100_wire_test;
mod ht101_acp_wire_test;
mod ht102_codex_wire_test;
mod ht103_opencode_test;
mod ht104_grok_test;
mod ht105_muse_test;
mod ht107_antigravity_test;
mod ht127_one_item_test;
mod ht108_codex_run_test;
mod ht16_permission_prompt_test;
mod ht162_save_changed_copies_test;
mod ht168_scratch_test;
mod ht61_steps_test;
mod ht63_user_lines_test;
mod ht187_jobs_test;
mod ht19_own_setup_test;
mod ht64_merge_refusal_test;
mod git_folder_test;
mod folders_cli_test;
mod folders_cli_windows_test;
mod github_test;
mod keychain_test;
mod libreoffice_test;
mod mcp_cleanup_test;
mod mcp_oauth_test;
mod mcp_run_test;
mod memory_result_test;
mod models_test;
mod nested_repo_test;
mod nested_repo_windows_test;
mod os_test;
mod package_test;
mod parse_test;
mod pr_check_git_test;
mod prepare_test;
mod process_test;
mod prompt_screenshots_test;
mod prompt_test;
mod push_new_commits_test;
mod redact_test;
mod release_sig_test;
mod release_update_test;
mod repo_settings_test;
mod run_cpu_test;
mod run_secrets_test;
mod run_temp_test;
mod screenshots_collect_test;
mod signal_log_test;
mod terminal_test;
mod typed_test;
mod update_test;
mod web_check_test;
mod ht111_batch_test;
mod ht166_sccache_hint_test;
mod worktree_test;

/// Cargo builds only the files declared above, so a file in tests/it/ without its `mod` line would never run.
#[test]
fn every_file_in_tests_it_is_declared() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("it");
    let main = std::fs::read_to_string(dir.join("main.rs")).unwrap();
    let declared: Vec<&str> = main.lines().filter_map(|l| l.strip_prefix("mod ")?.strip_suffix(';')).collect();
    let mut missing: Vec<String> = std::fs::read_dir(&dir).unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.strip_suffix(".rs").is_some_and(|m| m != "main" && !declared.contains(&m)))
        .collect();
    missing.sort();
    assert!(missing.is_empty(), "tests/it/main.rs doesn't declare {missing:?}: add `mod <name>;` for each, or its tests never run");
}
