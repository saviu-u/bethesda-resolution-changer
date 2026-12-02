//! On-disk application configuration and resumable setup-session state.
//!
//! The completed configuration is stored beside the executable. Setup progress
//! is stored separately so an interrupted wizard can resume without replacing
//! the last completed configuration.
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::detection::TargetKind;

/// File name for the completed configuration beside the application.
pub const CONFIG_FILE_NAME: &str = "bethesda-resolution-changer.json";
/// Hidden file name used to persist an unfinished setup session.
pub const SESSION_FILE_NAME: &str = ".bethesda-resolution-changer.setup-session.json";
/// Current schema version for completed configurations.
pub const CONFIG_SCHEMA_VERSION: u32 = 1;
/// Current schema version for resumable setup sessions.
pub const SESSION_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, Serialize)]
/// Configuration used to update a game's resolution and launch its executable.
pub struct AppConfig {
    /// Version of this serialized configuration's schema.
    pub schema_version: u32,
    /// Catalog profile ID, or `None` for a custom game.
    pub game_id: Option<String>,
    /// Display name used in messages and setup review.
    pub game_name: String,
    /// Installation folder used as the game's working directory.
    pub game_directory: PathBuf,
    /// Executable started after the INI resolution has been updated.
    pub launch_executable: PathBuf,
    /// Category of the selected launch executable.
    pub launch_target_kind: TargetKind,
    /// Detected or selected official launcher, if available.
    pub launcher_executable: Option<PathBuf>,
    /// Preferences INI file to update before launch.
    pub preferences_ini: PathBuf,
    /// INI section containing the resolution keys.
    pub display_section: String,
    /// INI key containing the horizontal resolution.
    pub width_key: String,
    /// INI key containing the vertical resolution.
    pub height_key: String,
}

impl AppConfig {
    /// Validates required fields and the configuration schema version.
    ///
    /// This checks the configuration's structure; it does not check whether
    /// referenced files currently exist.
    ///
    /// # Errors
    ///
    /// Returns an error when the schema version or required values are invalid.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != CONFIG_SCHEMA_VERSION {
            return Err(format!(
                "The setup file uses unsupported format version {}. Run setup again.",
                self.schema_version
            ));
        }
        if self.game_name.trim().is_empty() {
            return Err("The setup file does not contain a game name. Run setup again.".to_owned());
        }
        if self.launch_executable.as_os_str().is_empty() {
            return Err(
                "The setup file does not contain a launch executable. Run setup again.".to_owned(),
            );
        }
        if self.preferences_ini.as_os_str().is_empty() {
            return Err(
                "The setup file does not contain a preferences file. Run setup again.".to_owned(),
            );
        }
        if self.display_section.trim().is_empty()
            || self.width_key.trim().is_empty()
            || self.height_key.trim().is_empty()
        {
            return Err(
                "The setup file is missing resolution settings. Run setup again.".to_owned(),
            );
        }

        Ok(())
    }

    /// Loads and validates a completed configuration from `path`.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read, parsed, or validated.
    pub fn load(path: &Path) -> Result<Self, String> {
        let contents = fs::read(path)
            .map_err(|error| format!("Cannot read setup file {}: {error}", path.display()))?;
        let config: Self = serde_json::from_slice(&contents)
            .map_err(|error| format!("Cannot parse setup file {}: {error}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    /// Validates and serializes this configuration, then writes it via a
    /// temporary sibling file.
    ///
    /// # Errors
    ///
    /// Returns an error if validation, serialization, writing, or renaming
    /// fails.
    pub fn save_atomically(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let contents = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("Cannot serialize setup: {error}"))?;
        write_atomically(path, &contents)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
/// Progress saved while the setup wizard is unfinished.
pub struct SetupSession {
    /// Version of this serialized session's schema.
    pub schema_version: u32,
    /// Automatically detected profile ID before any manual override.
    pub detected_profile_id: Option<String>,
    /// Profile currently selected by the user.
    pub selected_profile_id: Option<String>,
    /// Selected profile name or custom game name.
    pub game_name: Option<String>,
    /// Game installation folder used for scanning and launching.
    pub game_directory: PathBuf,
    /// Whether the user has entered manual setup.
    pub manual_mode: bool,
    /// Selected official launcher, when one is available.
    pub launcher_executable: Option<PathBuf>,
    /// Preferences INI path selected or suggested during setup.
    pub preferences_ini: Option<PathBuf>,
    /// Executable selected as the launch target.
    pub target_executable: Option<PathBuf>,
    /// Category assigned to the selected launch target.
    pub target_kind: Option<TargetKind>,
    /// Wizard step to resume after restarting the application.
    pub step: SetupStep,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
/// A page in the setup wizard's persisted progress.
pub enum SetupStep {
    /// No game was detected; prompt the user to begin manual setup.
    ManualEntry,
    /// Show the automatically detected game and recommended setup option.
    DetectedGame,
    /// Let the user choose a detected or known game profile.
    ChooseProfile,
    /// Select the game's directory, preferences INI, and optional launcher.
    SelectPaths,
    /// Choose which game executable or launcher to start.
    SelectTarget,
    /// Review and save the completed setup.
    Review,
}

impl SetupSession {
    /// Creates initial setup state for an application folder and detected game.
    pub fn new(game_directory: PathBuf, detected_profile_id: Option<String>) -> Self {
        let step = if detected_profile_id.is_some() {
            SetupStep::DetectedGame
        } else {
            SetupStep::ManualEntry
        };
        Self {
            schema_version: SESSION_SCHEMA_VERSION,
            detected_profile_id: detected_profile_id.clone(),
            selected_profile_id: detected_profile_id,
            game_name: None,
            game_directory,
            manual_mode: false,
            launcher_executable: None,
            preferences_ini: None,
            target_executable: None,
            target_kind: None,
            step,
        }
    }

    /// Loads a saved setup session and checks its schema version.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read, parsed, or has an
    /// unsupported schema version.
    pub fn load(path: &Path) -> Result<Self, String> {
        let contents = fs::read(path)
            .map_err(|error| format!("Cannot read setup session {}: {error}", path.display()))?;
        let session: Self = serde_json::from_slice(&contents)
            .map_err(|error| format!("Cannot parse setup session {}: {error}", path.display()))?;
        if session.schema_version != SESSION_SCHEMA_VERSION {
            return Err(format!(
                "The saved setup session has unsupported format version {}. Start setup over.",
                session.schema_version
            ));
        }
        Ok(session)
    }

    /// Serializes this session and writes it through a temporary sibling file.
    ///
    /// # Errors
    ///
    /// Returns an error if serialization or file replacement fails.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let contents = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("Cannot save setup progress: {error}"))?;
        write_atomically(path, &contents)
    }
}

/// Writes bytes to a temporary sibling file, then renames it to `path`.
///
/// # Errors
///
/// Returns an error if writing the temporary file or renaming it fails.
pub fn write_atomically(path: &Path, contents: &[u8]) -> Result<(), String> {
    let temporary = temporary_path(path);
    fs::write(&temporary, contents).map_err(|error| {
        format!(
            "Cannot write temporary file {}: {error}",
            temporary.display()
        )
    })?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("Cannot replace file {}: {error}", path.display()));
    }
    Ok(())
}

/// Returns the completed configuration path inside the application directory.
pub fn config_path(application_directory: &Path) -> PathBuf {
    application_directory.join(CONFIG_FILE_NAME)
}

/// Returns the unfinished setup-session path inside the application directory.
pub fn session_path(application_directory: &Path) -> PathBuf {
    application_directory.join(SESSION_FILE_NAME)
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut temporary = path.as_os_str().to_os_string();
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    temporary.push(format!(".{}.{}.tmp", std::process::id(), time));
    PathBuf::from(temporary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example_config() -> AppConfig {
        AppConfig {
            schema_version: CONFIG_SCHEMA_VERSION,
            game_id: Some("skyrim-special-edition".to_owned()),
            game_name: "Skyrim Special Edition".to_owned(),
            game_directory: PathBuf::from("C:/Games/Skyrim"),
            launch_executable: PathBuf::from("C:/Games/Skyrim/skse64_loader.exe"),
            launch_target_kind: TargetKind::ScriptExtender("SKSE64".to_owned()),
            launcher_executable: Some(PathBuf::from("C:/Games/Skyrim/SkyrimSELauncher.exe")),
            preferences_ini: PathBuf::from(
                "C:/Users/Player/Documents/My Games/Skyrim Special Edition/SkyrimPrefs.ini",
            ),
            display_section: "Display".to_owned(),
            width_key: "iSize W".to_owned(),
            height_key: "iSize H".to_owned(),
        }
    }

    #[test]
    fn setup_config_round_trips() {
        let config = example_config();
        let serialized = serde_json::to_vec(&config).expect("config should serialize");
        let parsed: AppConfig =
            serde_json::from_slice(&serialized).expect("config should deserialize");

        assert_eq!(parsed.game_id, config.game_id);
        assert_eq!(parsed.launch_executable, config.launch_executable);
        assert_eq!(parsed.launch_target_kind, config.launch_target_kind);
    }

    #[test]
    fn invalid_config_schema_is_rejected() {
        let mut config = example_config();
        config.schema_version += 1;

        assert!(config.validate().is_err());
    }

    #[test]
    fn session_starts_at_detection_or_manual_profile_selection() {
        let detected = SetupSession::new(PathBuf::from("game"), Some("fallout-4".to_owned()));
        let unknown = SetupSession::new(PathBuf::from("game"), None);

        assert_eq!(detected.step, SetupStep::DetectedGame);
        assert_eq!(unknown.step, SetupStep::ManualEntry);
    }
}
