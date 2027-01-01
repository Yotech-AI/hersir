//! The crate's integration tests as one test program (GA-213): every file in this folder is a module, declared below.
//! Each file in tests/ is a test program of its own that links the crate and all its dependencies again, so a new test
//! file goes here, with its `mod` line. The tests of all these files run side by side in one process: a file whose
//! tests change process-wide state (`std::env::set_var`, `set_current_dir`) or count on it stays in tests/, alone.
//! Paths in `include_str!` and `#[path]` are relative to this folder.
//! run_memory_flow_test.rs stays in tests/ too: its run pushes a command past a 1 GB slice's limit, which Linux throttles
//! for a minute or more before it ends it, and side by side with the tests here it once ran past its 120 s limit.

mod after_result_flow_test;
mod agent_runs_test;
mod app_id_test;
mod app_state_test;
mod archive_flow_test;
mod ask_lead_flow_test;
mod backups_flow_test;
mod board_changes_flow_test;
mod board_flow_test;
mod builds_on_flow_test;
mod card_flow_test;
mod changes_flow_test;
mod docs_changelog_flow_test;
mod docs_decision_tool_test;
mod docs_server_test;
mod chat_files_flow_test;
mod chat_flow_test;
mod chat_limits_test;
mod chief_archive_test;
mod chief_card_time_test;
mod chief_flow_test;
mod chief_folder_flow_test;
mod chief_questions_test;
mod claude_desktop_answer_limits_test;
mod claude_desktop_ask_chief_test;
mod claude_desktop_board_view_test;
mod claude_desktop_chief_test;
mod claude_desktop_flow_test;
mod claude_desktop_views_test;
mod claude_memory_switch_test;
mod cli_run_flow_test;
mod cloud_flow_test;
mod commands_off_main_thread_test;
mod computer_busy_flow_test;
mod editor_flow_test;
// HT-108: Codex in the flow tests of a card's run: the fake of its app server, and what it heard.
mod fake_codex;
mod folders_flow_test;
mod ga191_perf_test;
mod ga319_approve_gaps_test;
mod ga323_chat_allow_list_test;
mod ga352_chat_cli_and_mode_test;
mod ga380_host_files_test;
mod ga386_device_names_test;
mod ga421_forward_measure_test;
mod ga433_hersir_server_test;
mod ht1_start_test;
mod ht3_client_api_gone_test;
mod ht4_terminal_chief_gone_test;
mod ga399_push_test;
mod ga401_web_check_test;
mod ga31_flow_test;
mod ga49_flow_test;
mod git_folder_flow_test;
mod glass_support_test;
mod hand_flow_test;
mod housekeeping_flow_test;
mod ht6_main_chat_test;
mod ht61_chat_steps_test;
mod ht63_send_in_answer_test;
mod ht7_waiting_items_test;
mod ht11_one_long_chat_test;
mod ht12_waiting_test;
mod ht127_keychain_flow_test;
mod ht17_own_setup_test;
mod ht18_outside_per_answer_test;
mod ht19_own_setup_flow_test;
mod ht22_defaults_flow_test;
mod ht23_picks_flow_test;
mod ht25_status_bar_test;
mod ht27_search_flow_test;
mod ht29_pull_rows_test;
mod ht30_show_progress_test;
mod ht44_coordinators_test;
mod ht45_hand_to_coordinator_test;
mod ht48_coordinators_on_screen_test;
mod ht46_lean_chief_test;
mod ht47_coordinator_checks_test;
mod ht88_agents_md_flow_test;
mod ht56_coordinator_named_flow_test;
mod ht64_board_watch_test;
mod ht49_agent_basics_test;
mod ht59_coordinators_pill_flow_test;
mod ht71_coordinator_box_flow_test;
mod ht65_chief_pill_flow_test;
mod ht70_waiting_links_test;
mod ht72_heartbeat_test;
mod ht73_board_summary_test;
mod ht81_asks_test;
mod ht83_review_and_merges_test;
mod ht86_conflict_hold_flow_test;
mod ht89_no_memory_flow_test;
mod ht90_chief_memory_flow_test;
mod ht93_deploy_waits_no_more_test;
mod ht99_gemini_entry_flow_test;
mod ht100_cli_can_test;
mod ht101_acp_flow_test;
mod ht102_codex_flow_test;
mod ht103_opencode_flow_test;
mod ht104_grok_flow_test;
mod ht105_muse_flow_test;
mod ht106_check_again_test;
mod ht107_antigravity_flow_test;
mod ht108_codex_run_flow_test;
mod ht116_worktrees_flow_test;
mod ht162_worktrees_flow_test;
mod ht160_sign_in_without_a_browser_test;
mod ht168_worktrees_flow_test;
mod ht166_sccache_hint_flow_test;
mod ht113_team_rules_flow_test;
mod ht117_acp_turn_tokens_flow_test;
mod lead_files_test;
mod ht111_batch_flow_test;
mod ht136_sharing_flow_test;
mod ht139_shared_copy_flow_test;
// HT-140: Take and claims on shared cards, with two Hersirs on the fake Hersir Cloud
mod ht140_claims_flow_test;
mod ht142_teams_on_screen_flow_test;
mod ht170_claims_read_flow_test;
mod ht171_teams_design_flow_test;
mod ht154_push_kinds_test;
mod ht155_site_flow_test;
// HT-169 QA: shared labels with the names of a member's own labels, with two Hersirs on the fake Hersir Cloud
mod ht169_shared_labels_flow_test;
mod ht176_same_account_flow_test;
mod ht177_sent_from_flow_test;
mod ht187_background_jobs_test;
mod lead_merge_test;
mod limits_flow_test;
mod login_path_other_systems_test;
mod logs_test;
// HT-6 QA: which chat is the one you write in, for tests that need more than one.
mod main_chat;
mod mcp_pipe_test;
mod mcp_run_flow_test;
mod mcp_socket_test;
mod memory_flow_test;
mod memory_groups_flow_test;
mod memory_per_project_flow_test;
mod navigation_test;
mod nested_repo_flow_test;
mod notifications_test;
mod nudge_flow_test;
mod office_docs;
// GA-311 QA: the fake and the real LibreOffice for the PDF copies (lead_files_test, chat_files_flow_test), shared with
// the agents crate's tests.
#[path = "../../../crates/gizai-agents/tests/support/fake_soffice.rs"]
mod fake_soffice;
mod onboarding_flow_test;
mod option_links_flow_test;
mod outside_auto_flow_test;
mod outside_chat_mark_test;
mod own_push_test;
mod paste_guard_test;
mod pasted_test;
mod pending_actions_test;
mod pr_check_rounds_test;
mod pull_flow_test;
mod push_after_run_test;
mod qa_pass_pull_flow_test;
mod refused_tool_mark_test;
mod remote_account;
mod remote_device_flow_test;
mod remote_dispatch_test;
mod remote_files_flow_test;
mod remote_flow_test;
mod repo_check_test;
mod restore_flow_test;
mod run_commits_test;
mod run_cpu_settings_test;
mod run_flow_test;
mod run_leftovers_flow_test;
mod run_memory_settings_test;
mod screenshots_settings_test;
mod servers_gone_flow_test;
mod slash_commands_flow_test;
mod team_lead_mcp_rules_test;
mod terminal_flow_test;
mod test_runs_at_once_flow_test;
mod teams_flow_test;
mod tools_test;
mod trusted_sources_flow_test;
mod typed_account_flow_test;
mod update_flow_test;
mod version_test;
#[cfg(windows)]
mod windows_manifest_test;
mod worktree_flow_test;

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
