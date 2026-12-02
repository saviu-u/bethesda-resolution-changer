//! Applies the selected display resolution and launches the configured target.
//!
//! Launching is implemented for Windows builds, including when that executable
//! is run in a Proton/Wine environment.
#[cfg(any(windows, test))]
use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;
use std::process::ExitStatus;

use crate::config::AppConfig;

#[cfg(windows)]
/// Updates the configured INI to the primary display size, then starts the
/// selected executable with the supplied arguments.
///
/// The game installation directory is used as the child process working
/// directory when it exists.
///
/// # Errors
///
/// Returns an error if configuration validation, file checks, display
/// detection, INI update, or process startup fails.
pub fn run(config: &AppConfig, arguments: &[String]) -> Result<ExitStatus, String> {
    use crate::{ini, platform};

    config.validate()?;

    if !config.launch_executable.is_file() {
        return Err(format!(
            "The selected launch executable no longer exists: {}. Run with `-setup` to choose another one.",
            config.launch_executable.display()
        ));
    }
    if !config.preferences_ini.is_file() {
        return Err(format!(
            "The preferences file no longer exists: {}. Run with `-setup` to locate it or generate it.",
            config.preferences_ini.display()
        ));
    }

    let (width, height) = platform::primary_screen_size()?;
    ini::update_file(
        &config.preferences_ini,
        &config.display_section,
        &config.width_key,
        &config.height_key,
        width,
        height,
    )?;

    let working_directory = if config.game_directory.is_dir() {
        config.game_directory.clone()
    } else {
        config
            .launch_executable
            .parent()
            .map(PathBuf::from)
            .ok_or_else(|| "The launch executable has no parent folder.".to_owned())?
    };

    Command::new(&config.launch_executable)
        .args(arguments)
        .current_dir(&working_directory)
        .status()
        .map_err(|error| {
            format!(
                "Could not start {}: {error}",
                config.launch_executable.display()
            )
        })
}

#[cfg(not(windows))]
/// Reports that game launching is unavailable in non-Windows builds.
///
/// The distributed Windows executable is intended to run on Linux through
/// Proton/Wine.
///
/// # Errors
///
/// Always returns an explanatory error on non-Windows targets.
pub fn run(_config: &AppConfig, _arguments: &[String]) -> Result<ExitStatus, String> {
    Err("The game launcher is available only in the Windows executable.".to_owned())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn non_windows_build_explains_its_runtime_limit() {
        #[cfg(not(windows))]
        assert!(
            run(
                &AppConfig {
                    schema_version: 1,
                    game_id: None,
                    game_name: "Custom".to_owned(),
                    game_directory: PathBuf::from("."),
                    launch_executable: PathBuf::from("game.exe"),
                    launch_target_kind: crate::detection::TargetKind::Manual,
                    launcher_executable: None,
                    preferences_ini: PathBuf::from("prefs.ini"),
                    display_section: "Display".to_owned(),
                    width_key: "iSize W".to_owned(),
                    height_key: "iSize H".to_owned(),
                },
                &[],
            )
            .is_err()
        );
    }
}
