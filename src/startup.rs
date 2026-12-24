//! Neutral start-up and game-folder helpers.

use std::fs;
use std::path::{Path, PathBuf};

/// A game folder holds `th095.dat` (any letter case).
pub fn is_game_dir(dir: &Path) -> bool {
    crate::sources::find_file(dir, "th095.dat").is_file()
}

/// Resolves the folder to run directly: explicit `--assets`,
/// `TH095_ASSETS_DIR` / `TH095_DIR`, installed `$XDG_DATA_HOME/th095-rs`,
/// then the current directory.
pub fn resolve_game_dir(explicit: Option<&Path>) -> Result<PathBuf, String> {
    fn canonical_game_dir(path: &Path, label: &str) -> Result<PathBuf, String> {
        if !is_game_dir(path) {
            return Err(format!(
                "{label} {}: no th095.dat in this folder",
                path.display()
            ));
        }
        fs::canonicalize(path)
            .map_err(|e| format!("cannot resolve {label} {}: {e}", path.display()))
    }
    if let Some(dir) = explicit {
        return canonical_game_dir(dir, "assets directory");
    }
    for key in ["TH095_ASSETS_DIR", "TH095_DIR"] {
        if let Some(dir) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            return canonical_game_dir(Path::new(&dir), key);
        }
    }
    if let Some(dir) = crate::installer::installed_data_dir() {
        return canonical_game_dir(&dir, "installed assets directory");
    }
    if let Ok(cwd) = std::env::current_dir()
        && is_game_dir(&cwd)
    {
        return canonical_game_dir(&cwd, "current directory");
    }
    Err("no game assets found (need th095.dat; thbgm.dat is optional)".to_owned())
}
