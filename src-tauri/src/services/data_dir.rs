//! Changing the runtime data directory ("更改数据目录" in Settings).
//!
//! The new location is stored in `<exe_dir>/data-location.txt` and takes
//! effect on the next start (restart from the UI). Optionally the existing
//! database, quarantine, config, history and backups are migrated to the new
//! folder first. The old folder is left untouched — nothing is deleted.

use std::path::{Path, PathBuf};

use crate::errors::AppError;
use crate::models::environment::DataDirectoryChange;
use crate::services::paths::{self, RuntimePaths};
use crate::services::AppState;

fn normalize_dir(path: &Path) -> PathBuf {
    // Canonicalize when possible (resolves `..`, short names), otherwise
    // keep the cleaned absolute path.
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(windows)]
fn same_dir(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

#[cfg(not(windows))]
fn same_dir(a: &Path, b: &Path) -> bool {
    a == b
}

/// Recursively copies the contents of `from` into `to` (existing files are
/// skipped; errors on individual entries are ignored so one locked file does
/// not abort the migration).
fn copy_dir_best_effort(from: &Path, to: &Path) -> Result<(), AppError> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    let entries = std::fs::read_dir(from)?;
    for entry in entries.flatten() {
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            let _ = copy_dir_best_effort(&source, &target);
        } else if source.is_file() && !target.exists() {
            let _ = std::fs::copy(&source, &target);
        }
    }
    Ok(())
}

impl AppState {
    /// Sets the data directory for the next start. Pass an empty string (or
    /// the default `<exe_dir>/data`) to clear the pointer file and return to
    /// the default location.
    pub fn set_data_directory(
        &self,
        new_dir: &str,
        migrate: bool,
    ) -> Result<DataDirectoryChange, AppError> {
        let raw = new_dir.trim().trim_matches('"').trim();
        if raw.is_empty() {
            return Err(AppError::InvalidInput("请填写新的数据目录路径".to_string()));
        }
        let target = PathBuf::from(raw);
        if !target.is_absolute() {
            return Err(AppError::InvalidInput(
                "请填写完整路径，例如 D:\\AsterData".to_string(),
            ));
        }
        let exe_dir = &self.paths.executable_dir;
        let default_dir = exe_dir.join("data");
        let normalized_target = normalize_dir(&target);
        let is_default = same_dir(&normalized_target, &normalize_dir(&default_dir));

        if is_default {
            // Back to the default location: drop the pointer file.
            let pointer = paths::write_location_file(exe_dir, None)?;
            return Ok(DataDirectoryChange {
                data_dir: default_dir.to_string_lossy().into_owned(),
                location_file: pointer.to_string_lossy().into_owned(),
                migrated: false,
            });
        }

        if same_dir(&normalized_target, &normalize_dir(&self.paths.data_dir)) {
            return Err(AppError::InvalidInput(
                "新目录与当前数据目录相同，无需更改".to_string(),
            ));
        }
        if normalized_target.exists() && !normalized_target.is_dir() {
            return Err(AppError::InvalidInput(format!(
                "目标路径不是文件夹：{}",
                normalized_target.display()
            )));
        }
        // Refuse to point at one of Aster's own program folders.
        if same_dir(&normalized_target, exe_dir) {
            return Err(AppError::InvalidInput(
                "不能用程序所在目录作为数据目录，请选择单独的子目录".to_string(),
            ));
        }

        let target_db = normalized_target.join("database").join("app.db");
        if migrate && target_db.exists() {
            return Err(AppError::InvalidInput(
                "目标目录已包含 Aster 数据库（database/app.db）。请选择空目录，或取消“迁移现有数据”后重试。"
                    .to_string(),
            ));
        }

        let target_paths = RuntimePaths::resolve(exe_dir, Some(&normalized_target), false)?;
        target_paths.ensure_directories()?;

        let mut migrated = false;
        if migrate {
            self.database.copy_to_file(&target_db)?;
            copy_dir_best_effort(&self.paths.quarantine_dir, &target_paths.quarantine_dir)?;
            copy_dir_best_effort(&self.paths.config_dir, &target_paths.config_dir)?;
            copy_dir_best_effort(&self.paths.history_dir, &target_paths.history_dir)?;
            copy_dir_best_effort(&self.paths.backups_dir, &target_paths.backups_dir)?;
            migrated = true;
        }

        let pointer = paths::write_location_file(exe_dir, Some(&normalized_target))?;
        Ok(DataDirectoryChange {
            data_dir: normalized_target.to_string_lossy().into_owned(),
            location_file: pointer.to_string_lossy().into_owned(),
            migrated,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_compare_paths() {
        let a = std::env::temp_dir();
        assert!(same_dir(&normalize_dir(&a), &normalize_dir(&a)));
        assert!(!same_dir(Path::new("C:\\AsterData"), Path::new("C:\\AsterData2")));
    }
}