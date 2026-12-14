//! An agent's CLI tools as the agent form saves them (`save_agent_cli_tools`). HT-20: the form has no Tools section any
//! more: it sends the agent's switches back as they were saved, with the Chief's After the Chief uses a tool from outside
//! Hersir (GA-418, Auto or Ask for my OK) in Permissions. A switch the agent's CLI can't take is still refused with why.
use serde::Deserialize;

use gizai_core::cli_tools::{self as core_tools, CliTools};

use crate::AppState;

/// The agent's CLI tools as the agent form gets them (`T.CliTools`): its saved switches, and its Take screenshots of what
/// it built (GA-182), its role's default until set.
pub use core_tools::SavedCliTools;

/// What the agent form saves (`T.CliTools`): the CLI's tools, and Take screenshots of what it built; left out, that switch
/// keeps what was saved.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliToolsInput {
    #[serde(flatten)]
    pub tools: CliTools,
    #[serde(default)]
    pub screenshots: Option<bool>,
}

/// The agent's saved CLI tools with its Take screenshots of what it built (`SavedCliTools`, its role's default until set).
/// HT-21: read apart, as an agent's settings (`team::Member`) no longer have them.
pub fn saved(st: &AppState, agent_id: &str) -> Result<SavedCliTools, String> {
    let m = gizai_core::team::agent(&st.db, agent_id).map_err(|e| e.to_string())?;
    core_tools::agent_saved(&st.db, agent_id, &m.role_key).map_err(|e| e.to_string())
}

/// Saves the agent form's CLI tools (`save`) and its Take screenshots of what it built (GA-182), and returns them as saved.
/// Only you: no Chief tool calls this.
pub fn save_input(st: &AppState, agent_id: &str, input: CliToolsInput) -> Result<SavedCliTools, String> {
    save(st, agent_id, input.tools)?;
    if let Some(on) = input.screenshots {
        core_tools::set_agent_screenshots(&st.db, &st.you_id, agent_id, on).map_err(|e| e.to_string())?;
    }
    saved(st, agent_id)
}

/// Saves the agent's Web and Built-in tool switches (Slash commands and skills among them), the browser's certificate
/// option and the Chief's Auto switch. Only you: no Chief tool calls this. A switch its CLI can't take is refused with why.
pub fn save(st: &AppState, agent_id: &str, tools: CliTools) -> Result<CliTools, String> {
    use gizai_agents::tool_catalog;
    let agent = gizai_core::team::agent(&st.db, agent_id).map_err(|e| e.to_string())?;
    // HT-22: an agent on Default on its default line's CLI
    let agent = gizai_core::runs_on::effective(&st.db, agent).map_err(|e| e.to_string())?;
    let cli = crate::clis::of_agent(st, agent.adapter.as_deref())?;
    let kind = gizai_agents::cli::Kind::parse(&cli.kind).unwrap_or(gizai_agents::cli::Kind::Other);
    let (search, fetch, domains) = tool_catalog::web_support(kind);
    for (on, why) in [(tools.web_search, search), (tools.web_fetch, fetch), (tools.web_fetch && !tools.fetch_domains.is_empty(), domains),
                      (tools.slash_commands, tool_catalog::slash_support(kind))] {
        if let (true, Some(why)) = (on, why) {
            return Err(format!("{} runs on {}: {why}", agent.name, cli.name));
        }
    }
    if let Some(t) = tools.builtin.iter().find(|t| !tool_catalog::switchable(kind, t)) {
        if tool_catalog::find(kind, t.trim()).is_some_and(|c| c.how == tool_catalog::how::SLASH) {
            return Err(format!("{t} comes only with Slash commands and skills: switch that on for {} instead", agent.name));
        }
        return Err(format!("{t} can't be switched on for {}: {} gives it through its own settings, or not at all", agent.name, cli.name));
    }
    core_tools::set_cli_tools(&st.db, &st.you_id, agent_id, tools).map_err(|e| e.to_string())
}
