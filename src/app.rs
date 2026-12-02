//! Coordinates application startup, setup resumption, configuration, and game launch.
use std::path::Path;

use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

use crate::catalog::GameCatalog;
use crate::config::{AppConfig, SetupSession, config_path, session_path};
use crate::detection::detect_games;

/// Runs setup when needed, otherwise updates resolution and launches the
/// configured game target.
///
/// `--setup` forces the wizard to run again; all other arguments are forwarded
/// to the configured launch executable.
///
/// # Errors
///
/// Returns an error if application paths, saved state, platform data, setup,
/// or game launch cannot be completed.
pub fn run() -> Result<i32, String> {
    let arguments = parse_arguments(std::env::args().skip(1));
    if arguments.help_requested {
        MessageDialog::new()
            .set_title("Bethesda Resolution Changer - Help")
            .set_description(HELP_TEXT)
            .set_level(MessageLevel::Info)
            .show();
        return Ok(0);
    }

    let application_path = std::env::current_exe()
        .map_err(|error| format!("Cannot locate the running application: {error}"))?;
    let application_directory = application_path
        .parent()
        .ok_or_else(|| "The application has no parent folder.".to_owned())?
        .to_path_buf();
    let setup_requested = arguments.setup_requested;
    let game_arguments = arguments.game_arguments;
    let final_config_path = config_path(&application_directory);
    let session_file_path = session_path(&application_directory);

    if setup_requested {
        remove_setup_session(&session_file_path)?;
    } else if final_config_path.exists() {
        let config = AppConfig::load(&final_config_path)?;
        return launch_game(&config, &game_arguments);
    }

    let catalog = GameCatalog::embedded()?;
    let detections = detect_games(&catalog, &application_directory)?;
    let documents_directory = crate::platform::documents_directory()?;
    let saved_session = if !setup_requested && session_file_path.exists() {
        load_or_restart_session(&session_file_path)?
    } else {
        None
    };
    let completed = crate::ui::run_setup(
        application_directory,
        catalog,
        detections,
        documents_directory,
        saved_session,
    )?;

    match completed {
        Some(completion) if completion.launch_after_setup => {
            launch_game(&completion.config, &game_arguments)
        }
        Some(_) => Ok(0),
        None => Ok(0),
    }
}

const HELP_TEXT: &str = "\
Usage: bethesda-resolution-changer-win-x64.exe [OPTIONS] [GAME_ARGUMENTS...]

Options:
  --help, -h       Show this help and exit.
  --setup, -setup  Run setup again.

With no options, update the configured game's resolution and launch it.
GAME_ARGUMENTS are passed to the configured launch target.
Choose Save setup only to save without launching now.";

struct CommandLineArguments {
    help_requested: bool,
    setup_requested: bool,
    game_arguments: Vec<String>,
}

fn parse_arguments(arguments: impl IntoIterator<Item = String>) -> CommandLineArguments {
    let mut parsed = CommandLineArguments {
        help_requested: false,
        setup_requested: false,
        game_arguments: Vec::new(),
    };
    for argument in arguments {
        if argument.eq_ignore_ascii_case("--help") || argument.eq_ignore_ascii_case("-h") {
            parsed.help_requested = true;
        } else if argument.eq_ignore_ascii_case("--setup")
            || argument.eq_ignore_ascii_case("-setup")
        {
            parsed.setup_requested = true;
        } else {
            parsed.game_arguments.push(argument);
        }
    }
    parsed
}

fn launch_game(config: &AppConfig, arguments: &[String]) -> Result<i32, String> {
    let status = crate::runner::run(config, arguments)?;
    Ok(status.code().unwrap_or(1))
}

fn remove_setup_session(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "Cannot clear the temporary setup session {}: {error}",
            path.display()
        )),
    }
}

fn load_or_restart_session(path: &Path) -> Result<Option<SetupSession>, String> {
    match SetupSession::load(path) {
        Ok(session) => Ok(Some(session)),
        Err(error) => {
            let restart = MessageDialog::new()
                .set_title("Saved setup could not be resumed")
                .set_description(format!(
                    "{error}\n\nStart a fresh setup and discard the damaged session?"
                ))
                .set_level(MessageLevel::Warning)
                .set_buttons(MessageButtons::YesNo)
                .show();
            if restart != MessageDialogResult::Yes {
                return Err("The setup session was not changed.".to_owned());
            }
            remove_setup_session(path)?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_removal_tolerates_a_missing_session_file() {
        let path = std::env::temp_dir().join(format!(
            "bethesda-resolution-changer-missing-{}.json",
            std::process::id()
        ));
        assert!(remove_setup_session(&path).is_ok());
    }

    #[test]
    fn help_and_setup_switches_are_not_forwarded_to_the_game() {
        let parsed = parse_arguments(
            ["--help", "--setup", "-setup", "-fullscreen"]
                .into_iter()
                .map(str::to_owned),
        );

        assert!(parsed.help_requested);
        assert!(parsed.setup_requested);
        assert_eq!(parsed.game_arguments, ["-fullscreen"]);
    }
}
