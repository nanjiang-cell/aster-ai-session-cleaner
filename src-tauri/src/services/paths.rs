//! Runtime path resolution with portable-mode support.
//!
//! Resolution order (first match wins):
//! 1. `AI_SESSION_CLEANER_DATA_DIR` environment variable — explicit override.
//! 2. A `data-location.txt` pointer file next to the executable — written by
//!    the "更改数据目录" action in Settings (`Configured`).
//! 3. A `portable.flag` file next to the executable — portable mode; data
//!    lives in `<exe_dir>/data`.
//! 4. Debug builds — development mode; data lives in the repository's
//!    `data/` directory so local runs never write outside the workspace.
//! 5. Release builds without a flag — data lives next to the executable in
//!    `<exe_dir>/data` (still not AppData).
//!
//! Unless the user explicitly points the data directory elsewhere, P1 never
//! writes to AppData by default and never assumes a fixed drive letter: every
//! path is derived from the executable location or the workspace root.

use std::fs;
use std::path::{Path, PathBuf};

use crate::errors::AppError;
use crate::models::app_info::RuntimePathsInfo;

/// Name of the portable marker file.
pub const PORTABLE_FLAG_FILE: &str = "portable.flag";

/// Name of the pointer file that stores a user-chosen data directory.
pub const DATA_LOCATION_FILE: &str = "data-location.txt";

/// Environment variable that overrides the data directory.
pub const DATA_DIR_ENV: &str = "AI_SESSION_CLEANER_DATA_DIR";

/// Where runtime data lives for this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataMode {
    /// `AI_SESSION_CLEANER_DATA_DIR` was set.
    Override,
    /// `data-location.txt` next to the executable points at a custom folder.
    Configured,
    /// `portable.flag` was found next to the executable.
    Portable,
    /// Debug build without a portable flag.
    Development,
    /// Release build without a portable flag.
    Executable,
}

impl DataMode {
    pub fn as_str(self) -> &'static str {
        match self {
            DataMode::Override => "override",
            DataMode::Configured => "configured",
            DataMode::Portable => "portable",
            DataMode::Development => "development",
            DataMode::Executable => "executable",
        }
    }
}

/// Reads `<exe_dir>/data-location.txt`. Relative paths are resolved against
/// the executable directory; empty / missing files mean "no custom location".
pub fn read_location_file(executable_dir: &Path) -> Option<PathBuf> {
    let path = executable_dir.join(DATA_LOCATION_FILE);
    let content = fs::read_to_string(path).ok()?;
    let trimmed = content.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = PathBuf::from(trimmed);
    if candidate.is_absolute() {
        Some(candidate)
    } else {
        Some(executable_dir.join(candidate))
    }
}

/// Writes (`Some(dir)`) or removes (`None`) the data-location pointer file.
/// Returns the pointer file path.
pub fn write_location_file(executable_dir: &Path, target: Option<&Path>) -> Result<PathBuf, AppError> {
    let path = executable_dir.join(DATA_LOCATION_FILE);
    match target {
        Some(dir) => {
            fs::write(&path, format!("{}\r\n", dir.display())).map_err(|error| {
                AppError::Path(format!(
                    "无法写入数据目录位置文件 {}：{error}",
                    path.display()
                ))
            })?;
        }
        None => {
            if path.exists() {
                fs::remove_file(&path).map_err(|error| {
                    AppError::Path(format!(
                        "无法移除数据目录位置文件 {}：{error}",
                        path.display()
                    ))
                })?;
            }
        }
    }
    Ok(path)
}

/// All runtime directories derived from one data root.
#[derive(Debug, Clone)]
pub struct RuntimePaths {
    pub mode: DataMode,
    pub executable_dir: PathBuf,
    pub data_dir: PathBuf,
    pub database_dir: PathBuf,
    pub database_file: PathBuf,
    pub config_dir: PathBuf,
    pub history_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub quarantine_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub portable_flag_present: bool,
}

impl RuntimePaths {
    /// Resolves paths from `executable_dir` and the process environment.
    ///
    /// This is separated from [`RuntimePaths::resolve_for_current_process`]
    /// so it can be tested deterministically with temporary directories.
    pub fn resolve(
        executable_dir: &Path,
        override_dir: Option<&Path>,
        is_debug: bool,
    ) -> Result<Self, AppError> {
        let portable_flag = executable_dir.join(PORTABLE_FLAG_FILE);
        let portable_flag_present = portable_flag.is_file();
        let configured_dir = read_location_file(executable_dir);

        let (mode, data_dir) = if let Some(dir) = override_dir {
            (DataMode::Override, dir.to_path_buf())
        } else if let Some(dir) = configured_dir {
            (DataMode::Configured, dir)
        } else if portable_flag_present {
            (DataMode::Portable, executable_dir.join("data"))
        } else if is_debug {
            // Development mode: place data next to the workspace's Cargo.toml
            // (the parent of `src-tauri`), never in the build output folder.
            let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| AppError::Path("无法定位工作区根目录".to_string()))?;
            (DataMode::Development, workspace_root.join("data"))
        } else {
            (DataMode::Executable, executable_dir.join("data"))
        };

        let database_dir = data_dir.join("database");
        let database_file = database_dir.join("app.db");

        Ok(Self {
            mode,
            executable_dir: executable_dir.to_path_buf(),
            config_dir: data_dir.join("config"),
            history_dir: data_dir.join("history"),
            cache_dir: data_dir.join("cache"),
            logs_dir: data_dir.join("logs"),
            quarantine_dir: data_dir.join("quarantine"),
            backups_dir: data_dir.join("backups"),
            database_dir,
            database_file,
            data_dir,
            portable_flag_present,
        })
    }

    /// Resolves paths for the currently running executable.
    pub fn resolve_for_current_process() -> Result<Self, AppError> {
        let executable = std::env::current_exe()?;
        let executable_dir = executable
            .parent()
            .ok_or_else(|| AppError::Path("无法确定可执行文件所在目录".to_string()))?
            .to_path_buf();

        let override_dir = std::env::var_os(DATA_DIR_ENV)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);

        Self::resolve(&executable_dir, override_dir.as_deref(), cfg!(debug_assertions))
    }

    /// Creates every runtime directory. Safe to call repeatedly.
    pub fn ensure_directories(&self) -> Result<(), AppError> {
        for dir in [
            &self.data_dir,
            &self.database_dir,
            &self.config_dir,
            &self.history_dir,
            &self.cache_dir,
            &self.logs_dir,
            &self.quarantine_dir,
            &self.backups_dir,
        ] {
            fs::create_dir_all(dir).map_err(|error| {
                AppError::Path(format!("无法创建目录 {}：{error}", dir.display()))
            })?;
        }
        Ok(())
    }

    /// Serializable view for the settings page.
    pub fn to_info(&self) -> RuntimePathsInfo {
        RuntimePathsInfo {
            mode: self.mode.as_str().to_string(),
            executable_dir: self.executable_dir.to_string_lossy().into_owned(),
            data_dir: self.data_dir.to_string_lossy().into_owned(),
            database_dir: self.database_dir.to_string_lossy().into_owned(),
            database_file: self.database_file.to_string_lossy().into_owned(),
            config_dir: self.config_dir.to_string_lossy().into_owned(),
            history_dir: self.history_dir.to_string_lossy().into_owned(),
            cache_dir: self.cache_dir.to_string_lossy().into_owned(),
            logs_dir: self.logs_dir.to_string_lossy().into_owned(),
            quarantine_dir: self.quarantine_dir.to_string_lossy().into_owned(),
            backups_dir: self.backups_dir.to_string_lossy().into_owned(),
            portable_flag_present: self.portable_flag_present,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "ai-session-cleaner-paths-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        path
    }

    #[test]
    fn portable_flag_places_data_next_to_executable() {
        let exe_dir = temp_dir("portable");
        fs::write(exe_dir.join(PORTABLE_FLAG_FILE), b"").expect("write flag");

        let paths = RuntimePaths::resolve(&exe_dir, None, false).expect("resolve");
        assert_eq!(paths.mode, DataMode::Portable);
        assert!(paths.portable_flag_present);
        assert_eq!(paths.data_dir, exe_dir.join("data"));
        assert_eq!(
            paths.database_file,
            exe_dir.join("data").join("database").join("app.db")
        );
        assert_eq!(paths.quarantine_dir, exe_dir.join("data").join("quarantine"));

        fs::remove_dir_all(&exe_dir).ok();
    }

    #[test]
    fn release_without_flag_still_avoids_appdata() {
        let exe_dir = temp_dir("release");
        let paths = RuntimePaths::resolve(&exe_dir, None, false).expect("resolve");
        assert_eq!(paths.mode, DataMode::Executable);
        assert!(!paths.portable_flag_present);
        assert_eq!(paths.data_dir, exe_dir.join("data"));
        fs::remove_dir_all(&exe_dir).ok();
    }

    #[test]
    fn override_wins_over_portable_flag() {
        let exe_dir = temp_dir("override-exe");
        let custom = temp_dir("override-data");
        fs::write(exe_dir.join(PORTABLE_FLAG_FILE), b"").expect("write flag");

        let paths = RuntimePaths::resolve(&exe_dir, Some(&custom), false).expect("resolve");
        assert_eq!(paths.mode, DataMode::Override);
        assert_eq!(paths.data_dir, custom);

        fs::remove_dir_all(&exe_dir).ok();
        fs::remove_dir_all(&custom).ok();
    }

    #[test]
    fn debug_without_flag_uses_workspace_data_dir() {
        let exe_dir = temp_dir("debug");
        let paths = RuntimePaths::resolve(&exe_dir, None, true).expect("resolve");
        assert_eq!(paths.mode, DataMode::Development);
        assert!(paths.data_dir.ends_with("data"));
        assert!(!paths.data_dir.starts_with(&exe_dir));
        fs::remove_dir_all(&exe_dir).ok();
    }

    #[test]
    fn ensure_directories_creates_expected_layout() {
        let exe_dir = temp_dir("ensure");
        let paths = RuntimePaths::resolve(&exe_dir, None, false).expect("resolve");
        paths.ensure_directories().expect("ensure");

        for dir in [
            &paths.data_dir,
            &paths.database_dir,
            &paths.config_dir,
            &paths.history_dir,
            &paths.cache_dir,
            &paths.logs_dir,
            &paths.quarantine_dir,
            &paths.backups_dir,
        ] {
            assert!(dir.is_dir(), "missing directory {}", dir.display());
        }

        fs::remove_dir_all(&exe_dir).ok();
    }

    #[test]
    fn location_file_redirects_data_dir_and_beats_portable_flag() {
        let exe_dir = temp_dir("location-exe");
        let custom = temp_dir("location-data");
        fs::write(exe_dir.join(PORTABLE_FLAG_FILE), b"").expect("write flag");
        let written = write_location_file(&exe_dir, Some(&custom)).expect("write pointer");
        assert!(written.is_file());

        let paths = RuntimePaths::resolve(&exe_dir, None, false).expect("resolve");
        assert_eq!(paths.mode, DataMode::Configured);
        assert_eq!(paths.data_dir, custom);
        assert_eq!(paths.database_file, custom.join("database").join("app.db"));

        // Removing the pointer restores the portable-mode default.
        write_location_file(&exe_dir, None).expect("remove pointer");
        let paths = RuntimePaths::resolve(&exe_dir, None, false).expect("resolve again");
        assert_eq!(paths.mode, DataMode::Portable);
        assert_eq!(paths.data_dir, exe_dir.join("data"));

        fs::remove_dir_all(&exe_dir).ok();
        fs::remove_dir_all(&custom).ok();
    }

    #[test]
    fn env_override_still_wins_over_location_file() {
        let exe_dir = temp_dir("override-env-exe");
        let custom = temp_dir("override-env-custom");
        let env_dir = temp_dir("override-env-data");
        write_location_file(&exe_dir, Some(&custom)).expect("write pointer");

        let paths = RuntimePaths::resolve(&exe_dir, Some(&env_dir), false).expect("resolve");
        assert_eq!(paths.mode, DataMode::Override);
        assert_eq!(paths.data_dir, env_dir);

        fs::remove_dir_all(&exe_dir).ok();
        fs::remove_dir_all(&custom).ok();
        fs::remove_dir_all(&env_dir).ok();
    }
}
