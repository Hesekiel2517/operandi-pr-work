//! Auto Fit (AA-30), the timeline's Actions menu: a preference for every
//! scene, saved per user in `action-preferences.json`.
use crate::Operandi;
use crate::prefs_file::PrefsFile;
use serde::{Deserialize, Serialize};

/// What the file holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ActionPreferences {
    version: u32,
    auto_fit: bool,
}

impl Default for ActionPreferences {
    fn default() -> Self {
        Self {
            version: 1,
            auto_fit: false,
        }
    }
}

impl PrefsFile for ActionPreferences {
    const INVALID: &'static str = "Invalid action preferences";
    fn valid(&self) -> bool {
        self.version == 1
    }
}

impl Operandi {
    /// Reads Auto Fit at launch and saves it when it changes.
    pub(crate) fn keep_auto_fit(&mut self) {
        let path = self.environment.paths().action_preferences();
        let Some(saved) = &mut self.action_preferences else {
            let saved = ActionPreferences::load(&path);
            self.editor.action_auto_fit = saved.auto_fit;
            self.action_preferences = Some(saved);
            return;
        };
        if saved.auto_fit != self.editor.action_auto_fit {
            saved.auto_fit = self.editor.action_auto_fit;
            if let Err(e) = saved.save(&path) {
                self.status = format!("Could not keep Auto Fit: {e}");
            }
        }
    }
}
