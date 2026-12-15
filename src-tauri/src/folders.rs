//! The agents' folders (`gizai_core::folders`) in the app. HT-49: the agent form no longer has Folders; what is left is
//! the check of the onboarding's folder, and the Chief's folders, which are none any more.
use std::path::Path;

use gizai_core::folders::{self, Folder, FolderCheck, Places};
use gizai_core::team::Member;

use crate::AppState;

/// What the agent form shows next to each folder: why it's refused, or a warning.
pub fn check(st: &AppState, list: &[Folder]) -> Vec<FolderCheck> {
    folders::check(list, &Places::of(&st.db))
}

/// The Chief's folders, for `--add-dir` in a board check and a Coordinator's turn. HT-49: none any more: agents get extra
/// folders from their CLI's own settings, and folders saved before are left unread.
pub fn lead_folders(_st: &AppState, _lead: &Member) -> Vec<Folder> {
    vec![]
}

/// For `update_checkout` (GA-44), before it updates a project's linked folder after you said yes in the chat. HT-49: the
/// Chief has no folders of Hersir's own any more, so none of them refuses it.
pub fn lead_may_update(_st: &AppState, _folder: &Path) -> Result<(), String> {
    Ok(())
}
