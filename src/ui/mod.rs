//! Native Windows setup wizard.
mod state;
mod theme;
mod window;

use std::path::PathBuf;

use crate::catalog::GameCatalog;
use crate::config::{AppConfig, SetupSession};
use crate::detection::DetectedGame;

/// Opens the setup wizard and returns a completed configuration when saved.
///
/// # Errors
///
/// Returns an error if the setup window cannot be opened.
pub fn run_setup(
    application_directory: PathBuf,
    catalog: GameCatalog,
    detected_games: Vec<DetectedGame>,
    documents_directory: PathBuf,
    saved_session: Option<SetupSession>,
) -> Result<Option<AppConfig>, String> {
    window::run(state::SetupWizard::new(
        application_directory,
        catalog,
        detected_games,
        documents_directory,
        saved_session,
    ))
}
