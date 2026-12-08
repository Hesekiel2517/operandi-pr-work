//! File > Open Recent: the scene files opened or saved lately, newest
//! first, kept per user across launches (Jason, 2026-11-28; UIC-315).
//! Each entry opens its file as File > Open does; Clear Menu empties the
//! list. A file that has gone is dropped from the list when picked.
use crate::menu_forms::ListEntry;
use crate::*;
use std::path::Path;

/// How many scenes the list keeps.
pub(crate) const LIMIT: usize = 10;

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Remembered {
    version: u32,
    /// Most recent first.
    recent: Vec<PathBuf>,
}

impl Operandi {
    /// Launch: the remembered list, without files that have gone.
    pub(crate) fn load_recent_scenes(&mut self) {
        let path = self.environment.paths().recent_scenes();
        let remembered: Remembered = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        self.recent_scenes = remembered
            .recent
            .into_iter()
            .filter(|p| p.is_file())
            .take(LIMIT)
            .collect();
    }

    fn save_recent_scenes(&self) {
        let remembered = Remembered {
            version: 1,
            recent: self.recent_scenes.clone(),
        };
        let path = self.environment.paths().recent_scenes();
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        if let Ok(bytes) = serde_json::to_vec_pretty(&remembered) {
            // Losing the list is harmless; never block modeling on it.
            let _ = resource_write::write_bytes(&path, &temp, &bytes);
        }
    }

    /// `path` was opened or saved: first in Open Recent.
    pub(crate) fn remember_scene(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent_scenes.retain(|p| *p != path);
        self.recent_scenes.insert(0, path);
        self.recent_scenes.truncate(LIMIT);
        self.save_recent_scenes();
    }

    /// Opens Open Recent's entry `index`, or drops it when its file has
    /// gone.
    pub(crate) fn open_recent_scene(&mut self, index: usize) {
        let Some(path) = self.recent_scenes.get(index).cloned() else {
            return;
        };
        if !path.is_file() {
            self.recent_scenes.remove(index);
            self.save_recent_scenes();
            self.status = format!(
                "{} isn't there any more; removed it from Open Recent",
                path.display()
            );
            return;
        }
        self.request_open_path(path);
    }

    /// Open Recent's Clear Menu.
    pub(crate) fn clear_recent_scenes(&mut self) {
        self.recent_scenes.clear();
        self.save_recent_scenes();
        self.status = "Open Recent cleared".into();
    }
}

/// File > Open Recent's entries: each scene by its file name (with its
/// folder when two share a name); one greyed entry when there are none.
pub(crate) fn entries(a: &Operandi) -> Vec<ListEntry> {
    if a.recent_scenes.is_empty() {
        return vec![ListEntry {
            label: "No Recent Scenes".into(),
            line: "operandi.scene.openRecent".into(),
            why: Some("No recent scenes yet".into()),
            on: false,
        }];
    }
    // Two files with the same name show their folder too.
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string())
    };
    a.recent_scenes
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let shared = a
                .recent_scenes
                .iter()
                .filter(|q| name(q) == name(p))
                .count()
                > 1;
            let label = match p.parent().filter(|_| shared) {
                Some(folder) => format!("{} ({})", name(p), folder.display()),
                None => name(p),
            };
            ListEntry {
                label,
                line: format!("operandi.scene.openRecent index:{i}"),
                why: None,
                on: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene_file(dir: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, b"x").unwrap();
        std::fs::canonicalize(path).unwrap()
    }

    #[test]
    fn open_recent_lists_newest_first_and_forgets_gone_files() {
        let mut a = Operandi::empty();
        assert_eq!(entries(&a)[0].label, "No Recent Scenes");
        assert!(entries(&a)[0].why.is_some());
        let root = a.environment.paths().recent_scenes().with_extension("dir");
        let one = scene_file(&root.join("a"), "one.opscene");
        let two = scene_file(&root.join("a"), "two.opscene");
        let twin = scene_file(&root.join("b"), "two.opscene");
        a.remember_scene(&one);
        a.remember_scene(&two);
        a.remember_scene(&one);
        let labels: Vec<String> = entries(&a).into_iter().map(|e| e.label).collect();
        assert_eq!(labels, ["one.opscene", "two.opscene"]);
        assert_eq!(entries(&a)[1].line, "operandi.scene.openRecent index:1");
        // Two files with one name show their folders.
        a.remember_scene(&twin);
        assert!(entries(&a)[0].label.starts_with("two.opscene ("));
        // Kept across launches.
        let mut b = Operandi::empty();
        b.environment = a.environment.clone();
        b.load_recent_scenes();
        assert_eq!(b.recent_scenes, a.recent_scenes);
        // A file that has gone is dropped when picked.
        std::fs::remove_file(&one).unwrap();
        let at = a.recent_scenes.iter().position(|p| *p == one).unwrap();
        a.open_recent_scene(at);
        assert!(!a.recent_scenes.contains(&one), "{}", a.status);
        // Clear Menu.
        a.execute("operandi.scene.clearRecent");
        assert!(a.recent_scenes.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_file_menu_has_open_recent_and_the_standard_keys() {
        let a = Operandi::empty();
        let menu = a
            .menu_model(&eframe::egui::Context::default())
            .into_iter()
            .find(|m| m.id == "menu.file")
            .unwrap();
        use crate::app_menu::Entry;
        let keys: Vec<(String, String)> = menu
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::Item(i) => Some((i.title.clone(), i.command_key.clone())),
                _ => None,
            })
            .take(4)
            .collect();
        assert_eq!(
            keys,
            [
                ("New".into(), "n".into()),
                ("Open…".into(), "o".into()),
                ("Save".into(), "s".into()),
                ("Save As…".into(), "S".into()),
            ]
        );
        assert!(menu.entries.iter().any(
            |e| matches!(e, Entry::Submenu(m) if m.id == "menu.file.openRecent" && m.title == "Open Recent")
        ));
    }
}
