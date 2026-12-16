//! Settings that persist between runs: recent projects and whether the
//! details pane is shown. Stored as JSON in `$XDG_CONFIG_HOME/bones-ui/`
//! (default `~/.config/bones-ui/settings.json`).

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 12;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Project roots, most recent first.
    pub recent: Vec<PathBuf>,
    pub show_details: bool,
    /// Sidebar groups the user folded, by name.
    pub folded_groups: Vec<String>,
    /// The user's sidebar choice; `None` follows the window width.
    pub sidebar_open: Option<bool>,
    /// Label tags in list rows.
    pub show_labels: bool,
    /// Show the dependency graph instead of the list.
    pub graph: bool,
    /// UI zoom factor; `None` is 100%.
    pub zoom: Option<f32>,
}

impl Global for Settings {}

impl Settings {
    fn path() -> Option<PathBuf> {
        if cfg!(test) {
            return None;
        }
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("bones-ui").join("settings.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        let Some(path) = Self::path() else { return };
        let result = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            // Write then rename, so a crash never leaves half a file.
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
            std::fs::rename(tmp, &path)
        })();
        if let Err(e) = result {
            tracing::warn!("could not save {}: {e}", path.display());
        }
    }

    pub fn get(cx: &App) -> &Self {
        static DEFAULT: std::sync::LazyLock<Settings> = std::sync::LazyLock::new(Settings::default);
        cx.try_global::<Self>().unwrap_or(&DEFAULT)
    }

    /// Change the settings and save them.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut Self)) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        let s = cx.global_mut::<Self>();
        f(s);
        s.save();
    }

    /// Recent projects that still have a `.bones/` directory.
    pub fn recent_projects(&self) -> Vec<PathBuf> {
        self.recent
            .iter()
            .filter(|p| p.join(".bones").is_dir())
            .cloned()
            .collect()
    }

    pub fn push_recent(&mut self, root: &Path) {
        self.recent.retain(|p| p != root);
        self.recent.insert(0, root.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }
}

/// `~/src/foo` for paths under the home directory.
pub fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME")
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return format!("~/{}", rest.display());
    }
    path.display().to_string()
}

/// [`display_path`], cut from the left to at most `max` characters.
pub fn short_path(path: &Path, max: usize) -> String {
    let full = display_path(path);
    let n = full.chars().count();
    if n <= max {
        return full;
    }
    let tail: String = full.chars().skip(n + 1 - max).collect();
    format!("…{tail}")
}

pub fn project_name(root: &Path) -> String {
    root.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_is_deduped_and_capped() {
        let mut s = Settings::default();
        for i in 0..20 {
            s.push_recent(Path::new(&format!("/p/{i}")));
        }
        s.push_recent(Path::new("/p/5"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], Path::new("/p/5"));
        assert_eq!(
            s.recent.iter().filter(|p| *p == Path::new("/p/5")).count(),
            1
        );
    }
}
