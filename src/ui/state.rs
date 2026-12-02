//! Setup wizard state, validation, and game/profile selection.
use std::path::{Path, PathBuf};
use std::process::Child;

use rfd::FileDialog;

use crate::catalog::{GameCatalog, GameProfile};
use crate::config::{
    AppConfig, CONFIG_SCHEMA_VERSION, SetupSession, SetupStep, config_path, session_path,
};
use crate::detection::{DetectedGame, LaunchCandidate, TargetKind, detect_games};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Game,
    SettingsFile,
    LaunchTarget,
    Review,
}

impl Page {
    pub(super) const ALL: [Self; 4] = [
        Self::Game,
        Self::SettingsFile,
        Self::LaunchTarget,
        Self::Review,
    ];

    pub(super) fn index(self) -> usize {
        match self {
            Self::Game => 0,
            Self::SettingsFile => 1,
            Self::LaunchTarget => 2,
            Self::Review => 3,
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::SettingsFile => "Settings file",
            Self::LaunchTarget => "Launch target",
            Self::Review => "Review",
        }
    }

    pub(super) fn subtitle(self) -> &'static str {
        match self {
            Self::Game => "Choose the game this setup will configure.",
            Self::SettingsFile => "Find or create the game's settings file.",
            Self::LaunchTarget => "Choose which game executable Steam or Proton should start.",
            Self::Review => "Check the selected files before saving your setup.",
        }
    }
}

pub(super) struct GameOption {
    pub(super) profile_id: String,
    pub(super) label: String,
    pub(super) detected: bool,
}

pub(super) struct SetupWizard {
    pub(super) application_directory: PathBuf,
    pub(super) final_config_path: PathBuf,
    pub(super) session_file_path: PathBuf,
    pub(super) catalog: GameCatalog,
    pub(super) detected_games: Vec<DetectedGame>,
    pub(super) documents_directory: PathBuf,
    pub(super) session: SetupSession,
    pub(super) resume_session: bool,
    pub(super) custom_game_name: String,
    pub(super) launcher_process: Option<Child>,
    pub(super) status: Option<String>,
    pub(super) error: Option<String>,
    pub(super) output: Option<AppConfig>,
}

impl SetupWizard {
    pub(super) fn new(
        application_directory: PathBuf,
        catalog: GameCatalog,
        detected_games: Vec<DetectedGame>,
        documents_directory: PathBuf,
        saved_session: Option<SetupSession>,
    ) -> Self {
        let session_file_path = session_path(&application_directory);
        let final_config_path = config_path(&application_directory);
        let resume_session = saved_session.is_some();
        let mut session = saved_session.unwrap_or_else(|| {
            let detected_id =
                (detected_games.len() == 1).then(|| detected_games[0].profile_id.clone());
            let mut session = SetupSession::new(application_directory.clone(), detected_id);
            if detected_games.len() > 1 {
                session.step = SetupStep::ChooseProfile;
            }
            if detected_games.is_empty() {
                session.manual_mode = true;
            }
            session
        });

        if session.game_name.is_none() {
            session.game_name = session
                .selected_profile_id
                .as_deref()
                .and_then(|id| catalog.find(id))
                .map(|profile| profile.name.clone());
        }
        if session.manual_mode && session.step == SetupStep::DetectedGame {
            session.step = SetupStep::ChooseProfile;
        }

        let custom_game_name = session
            .game_name
            .clone()
            .filter(|_| session.selected_profile_id.is_none())
            .unwrap_or_default();

        Self {
            application_directory,
            final_config_path,
            session_file_path,
            catalog,
            detected_games,
            documents_directory,
            session,
            resume_session,
            custom_game_name,
            launcher_process: None,
            status: None,
            error: None,
            output: None,
        }
    }

    pub(super) fn selected_profile(&self) -> Option<&GameProfile> {
        self.session
            .selected_profile_id
            .as_deref()
            .and_then(|id| self.catalog.find(id))
    }

    pub(super) fn current_page(&self) -> Page {
        match self.session.step {
            SetupStep::ManualEntry | SetupStep::DetectedGame | SetupStep::ChooseProfile => {
                Page::Game
            }
            SetupStep::SelectPaths => Page::SettingsFile,
            SetupStep::SelectTarget => Page::LaunchTarget,
            SetupStep::Review => Page::Review,
        }
    }

    pub(super) fn page_is_complete(&self, page: Page) -> bool {
        match page {
            Page::Game => {
                (self.session.selected_profile_id.is_some()
                    || !self.custom_game_name.trim().is_empty())
                    && self.session.game_directory.is_dir()
            }
            Page::SettingsFile => self
                .session
                .preferences_ini
                .as_ref()
                .is_some_and(|path| path.is_file()),
            Page::LaunchTarget => {
                self.session.target_kind.is_some()
                    && self
                        .session
                        .target_executable
                        .as_ref()
                        .is_some_and(|path| path.is_file())
            }
            Page::Review => false,
        }
    }

    pub(super) fn can_visit(&self, page: Page) -> bool {
        page.index() <= self.current_page().index()
            && Page::ALL[..page.index()]
                .iter()
                .all(|previous| self.page_is_complete(*previous))
    }

    pub(super) fn visit(&mut self, page: Page) {
        if !self.can_visit(page) {
            return;
        }
        self.session.step = match page {
            Page::Game => {
                if self.is_custom_game_selected() {
                    SetupStep::ManualEntry
                } else if self.session.selected_profile_id.is_some() && self.session.manual_mode {
                    SetupStep::ChooseProfile
                } else if self.session.detected_profile_id.is_some() {
                    SetupStep::DetectedGame
                } else {
                    SetupStep::ManualEntry
                }
            }
            Page::SettingsFile => SetupStep::SelectPaths,
            Page::LaunchTarget => SetupStep::SelectTarget,
            Page::Review => SetupStep::Review,
        };
        self.status = None;
        self.clear_error();
        self.persist_session();
    }

    pub(super) fn game_options(&self) -> Vec<GameOption> {
        let detected_only = !self.session.manual_mode && self.detected_games.len() > 1;
        let profiles: Vec<&GameProfile> = if detected_only {
            self.detected_games
                .iter()
                .filter_map(|detected| self.catalog.find(&detected.profile_id))
                .collect()
        } else {
            self.catalog.games.iter().collect()
        };

        profiles
            .into_iter()
            .map(|profile| GameOption {
                profile_id: profile.id.clone(),
                label: profile.name.clone(),
                detected: self
                    .detected_games
                    .iter()
                    .any(|game| game.profile_id.eq_ignore_ascii_case(&profile.id)),
            })
            .collect()
    }

    pub(super) fn set_error(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
    }

    pub(super) fn set_status(&mut self, message: impl Into<String>) {
        self.status = Some(message.into());
        self.clear_error();
    }

    pub(super) fn clear_error(&mut self) {
        self.error = None;
    }

    pub(super) fn persist_session(&mut self) {
        if let Err(error) = self.session.save(&self.session_file_path) {
            self.set_error(error);
        }
    }

    pub(super) fn choose_manual(&mut self) {
        self.session.manual_mode = true;
        self.session.selected_profile_id = None;
        self.session.game_name = None;
        self.session.launcher_executable = None;
        self.session.preferences_ini = None;
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.custom_game_name.clear();
        self.session.step = SetupStep::ChooseProfile;
        self.persist_session();
    }

    pub(super) fn choose_profile(&mut self, profile_id: &str, detected_match: bool) {
        let Some(profile) = self.catalog.find(profile_id) else {
            self.set_error("The selected game profile was not found.");
            return;
        };
        self.session.selected_profile_id = Some(profile.id.clone());
        self.session.game_name = Some(profile.name.clone());
        if detected_match {
            self.session.detected_profile_id = Some(profile.id.clone());
            self.session.manual_mode = false;
            self.session.launcher_executable = None;
            self.session.preferences_ini = None;
            self.session.target_executable = None;
            self.session.target_kind = None;
            self.session.step = SetupStep::DetectedGame;
            self.persist_session();
            return;
        }

        self.session.manual_mode = true;
        self.session.launcher_executable = self
            .detected_for(&profile.id)
            .and_then(DetectedGame::launcher)
            .map(|candidate| candidate.path.clone());
        if self.session.launcher_executable.is_none() {
            match crate::detection::known_launcher(profile, &self.session.game_directory) {
                Ok(launcher) => self.session.launcher_executable = launcher,
                Err(error) => {
                    self.set_error(error);
                    return;
                }
            }
        }
        self.session.preferences_ini =
            Some(self.documents_directory.join(&profile.preferences_ini));
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.session.step = SetupStep::SelectPaths;
        self.persist_session();
    }

    pub(super) fn choose_custom_game(&mut self) {
        self.session.manual_mode = true;
        self.session.selected_profile_id = None;
        self.session.game_name = Some("Custom game".to_owned());
        self.session.launcher_executable = None;
        self.session.preferences_ini = None;
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.custom_game_name = "Custom game".to_owned();
        self.session.step = SetupStep::ManualEntry;
        self.persist_session();
    }

    pub(super) fn continue_with_detected_game(&mut self) {
        let Some(profile_id) = self.session.detected_profile_id.clone() else {
            self.set_error("No automatically detected game is selected.");
            return;
        };
        let Some(profile) = self.catalog.find(&profile_id) else {
            self.set_error("The detected game profile is no longer available.");
            return;
        };

        self.session.manual_mode = false;
        self.session.selected_profile_id = Some(profile_id.clone());
        self.session.game_name = Some(profile.name.clone());
        self.session.launcher_executable = self
            .detected_for(&profile_id)
            .and_then(DetectedGame::launcher)
            .map(|candidate| candidate.path.clone());
        if self.session.launcher_executable.is_none() {
            match crate::detection::known_launcher(profile, &self.session.game_directory) {
                Ok(launcher) => self.session.launcher_executable = launcher,
                Err(error) => {
                    self.set_error(error);
                    return;
                }
            }
        }
        self.session.preferences_ini =
            Some(self.documents_directory.join(&profile.preferences_ini));
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.auto_select_unique_target();
        self.session.step = SetupStep::SelectPaths;
        self.persist_session();
    }

    pub(super) fn is_custom_game_selected(&self) -> bool {
        self.session.selected_profile_id.is_none() && !self.custom_game_name.trim().is_empty()
    }

    pub(super) fn advance_from_game(&mut self) {
        if !self.is_custom_game_selected() {
            self.set_error("Enter a name for the custom game.");
            return;
        }
        if !self.session.game_directory.is_dir() {
            self.set_error("Choose an existing game installation folder.");
            return;
        }
        self.session.game_name = Some(self.custom_game_name.trim().to_owned());
        self.session.step = SetupStep::SelectPaths;
        self.persist_session();
    }

    pub(super) fn return_to_game_selection(&mut self) {
        self.custom_game_name.clear();
        self.session.game_name = None;
        self.session.step = if self.detected_games.len() > 1 {
            SetupStep::ChooseProfile
        } else {
            SetupStep::ManualEntry
        };
        self.persist_session();
    }

    fn detected_for(&self, profile_id: &str) -> Option<&DetectedGame> {
        self.detected_games
            .iter()
            .find(|game| game.profile_id.eq_ignore_ascii_case(profile_id))
    }

    pub(super) fn set_game_directory(&mut self, path: PathBuf) {
        self.session.game_directory = path;
        if let Some(profile) = self.selected_profile().cloned() {
            match crate::detection::known_launcher(&profile, &self.session.game_directory) {
                Ok(launcher) => self.session.launcher_executable = launcher,
                Err(error) => {
                    self.set_error(error);
                    return;
                }
            }
        }
        self.set_status("Game folder selected.");
        self.persist_session();
    }

    pub(super) fn update_custom_game_name(&mut self, name: String) {
        self.custom_game_name = name.clone();
        self.session.game_name = Some(name);
    }

    pub(super) fn browse_game_directory(&mut self) {
        if let Some(path) = FileDialog::new()
            .set_title("Select the game's installation folder")
            .set_directory(&self.session.game_directory)
            .pick_folder()
        {
            self.set_game_directory(path);
        }
    }

    pub(super) fn browse_ini(&mut self) {
        let initial_directory = self
            .session
            .preferences_ini
            .as_ref()
            .and_then(|path| path.parent())
            .filter(|path| path.is_dir())
            .unwrap_or(&self.documents_directory);
        if let Some(path) = self.pick_file_in(
            "Select an existing settings INI file",
            "ini",
            initial_directory,
        ) {
            if path.is_file() {
                self.session.preferences_ini = Some(path);
                self.set_status("Settings file selected.");
                self.persist_session();
            } else {
                self.set_error("The selected settings file does not exist.");
            }
        }
    }

    pub(super) fn refresh_ini(&mut self) {
        let Some(path) = self.session.preferences_ini.as_ref() else {
            self.set_status("Browse for an existing settings file before checking again.");
            return;
        };
        if path.is_file() {
            self.set_status(format!("Settings file found: {}", path.display()));
            self.persist_session();
        } else {
            self.set_status(format!(
                "Settings file not found at {}. Open the official launcher or choose an existing file.",
                path.display()
            ));
        }
    }

    pub(super) fn browse_launcher(&mut self) {
        if let Some(path) = self.pick_file("Select the game's official launcher", "exe") {
            self.session.launcher_executable = Some(path);
            self.set_status("Official launcher selected.");
            self.persist_session();
        }
    }

    pub(super) fn open_launcher(&mut self) {
        let Some(launcher) = self.session.launcher_executable.clone() else {
            self.set_error("Choose or detect the game's official launcher first.");
            return;
        };
        if !launcher.is_file() {
            self.set_error(format!(
                "The selected launcher does not exist: {}",
                launcher.display()
            ));
            return;
        }
        match std::process::Command::new(&launcher)
            .current_dir(&self.session.game_directory)
            .spawn()
        {
            Ok(child) => {
                self.launcher_process = Some(child);
                self.set_status(
                    "Opened the official launcher. Finish its setup and close it; this page will check for the settings file automatically.",
                );
            }
            Err(error) => self.set_error(format!(
                "Could not open the game launcher {}: {error}",
                launcher.display()
            )),
        }
    }

    pub(super) fn handle_launcher_exit(&mut self) -> bool {
        let Some(child) = self.launcher_process.as_mut() else {
            return false;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                self.launcher_process = None;
                if self
                    .session
                    .preferences_ini
                    .as_ref()
                    .is_some_and(|path| path.is_file())
                {
                    self.set_status(format!(
                        "The launcher closed (exit status {status}) and the preferences file now exists."
                    ));
                    self.persist_session();
                } else {
                    self.set_status(
                        "The settings file is still missing. Browse for an existing file or check again.",
                    );
                }
                true
            }
            Ok(None) => false,
            Err(error) => {
                self.launcher_process = None;
                self.set_error(format!("Could not check the launcher status: {error}"));
                true
            }
        }
    }

    fn pick_file(&self, title: &str, filter: &str) -> Option<PathBuf> {
        self.pick_file_in(title, filter, &self.session.game_directory)
    }

    fn pick_file_in(&self, title: &str, filter: &str, directory: &Path) -> Option<PathBuf> {
        FileDialog::new()
            .set_title(title)
            .set_directory(directory)
            .add_filter(filter, &[filter])
            .pick_file()
    }

    pub(super) fn target_candidates(&self) -> Result<Vec<LaunchCandidate>, String> {
        let Some(profile) = self.selected_profile() else {
            return Ok(Vec::new());
        };
        Ok(detect_games(&self.catalog, &self.session.game_directory)?
            .into_iter()
            .find(|game| game.profile_id.eq_ignore_ascii_case(&profile.id))
            .map_or_else(Vec::new, |game| game.candidates))
    }

    pub(super) fn auto_select_unique_target(&mut self) {
        if self.session.target_executable.is_some() {
            return;
        }
        match self.target_candidates() {
            Ok(candidates) => {
                if let Some(candidate) = crate::detection::unambiguous_candidate(&candidates) {
                    self.session.target_executable = Some(candidate.path.clone());
                    self.session.target_kind = Some(candidate.kind.clone());
                }
            }
            Err(error) => self.set_error(error),
        }
    }

    pub(super) fn select_target(&mut self, candidate: LaunchCandidate) {
        self.session.target_executable = Some(candidate.path);
        self.session.target_kind = Some(candidate.kind);
        self.set_status("Launch target selected.");
        self.persist_session();
    }

    pub(super) fn browse_target(&mut self) {
        if let Some(path) = self.pick_file("Select an executable to launch", "exe") {
            self.select_target(LaunchCandidate {
                path,
                kind: TargetKind::Manual,
            });
        }
    }

    pub(super) fn advance_from_settings_file(&mut self) {
        let Some(ini) = self.session.preferences_ini.as_ref() else {
            self.set_error("Select an existing preferences INI file to continue.");
            return;
        };
        if !ini.is_file() {
            self.set_error(format!(
                "The preferences file does not exist: {}.",
                ini.display()
            ));
            return;
        }
        let game_name = self
            .selected_profile()
            .map(|profile| profile.name.clone())
            .unwrap_or_else(|| self.custom_game_name.trim().to_owned());
        if game_name.is_empty() {
            self.set_error("Enter a name for the custom game.");
            return;
        }
        self.session.game_name = Some(game_name);
        self.session.step = SetupStep::SelectTarget;
        self.auto_select_unique_target();
        self.status = None;
        self.persist_session();
    }

    pub(super) fn advance_from_target(&mut self) {
        let Some(path) = self.session.target_executable.as_ref() else {
            self.set_error("Select an executable to continue.");
            return;
        };
        if !path.is_file() {
            self.set_error(format!(
                "The selected launch executable does not exist: {}.",
                path.display()
            ));
            return;
        }
        self.session.step = SetupStep::Review;
        self.status = None;
        self.persist_session();
    }

    pub(super) fn finish_setup(&mut self) {
        let Some(target_executable) = self.session.target_executable.clone() else {
            self.set_error("Select an executable to continue.");
            return;
        };
        let Some(preferences_ini) = self.session.preferences_ini.clone() else {
            self.set_error("Select an existing preferences INI file to continue.");
            return;
        };
        if !target_executable.is_file() {
            self.set_error(format!(
                "The selected launch executable does not exist: {}",
                target_executable.display()
            ));
            return;
        }
        if !preferences_ini.is_file() {
            self.set_error(format!(
                "The preferences file does not exist: {}. Generate it or select an existing file before continuing.",
                preferences_ini.display()
            ));
            return;
        }
        let Some(target_kind) = self.session.target_kind.clone() else {
            self.set_error("Choose a launch target before continuing.");
            return;
        };
        let game_name = self
            .selected_profile()
            .map(|profile| profile.name.clone())
            .unwrap_or_else(|| self.custom_game_name.trim().to_owned());
        if game_name.trim().is_empty() {
            self.set_error("Enter a name for the custom game.");
            return;
        }

        let profile = self.selected_profile();
        let config = AppConfig {
            schema_version: CONFIG_SCHEMA_VERSION,
            game_id: self.session.selected_profile_id.clone(),
            game_name,
            game_directory: self.session.game_directory.clone(),
            launch_executable: target_executable,
            launch_target_kind: target_kind,
            launcher_executable: self.session.launcher_executable.clone(),
            preferences_ini,
            display_section: profile.map_or_else(
                || "Display".to_owned(),
                |profile| profile.display_section.clone(),
            ),
            width_key: profile
                .map_or_else(|| "iSize W".to_owned(), |profile| profile.width_key.clone()),
            height_key: profile.map_or_else(
                || "iSize H".to_owned(),
                |profile| profile.height_key.clone(),
            ),
        };
        if let Err(error) = config.save_atomically(&self.final_config_path) {
            self.set_error(error);
            return;
        }
        if self.session_file_path.exists() {
            if let Err(error) = std::fs::remove_file(&self.session_file_path) {
                self.status = Some(format!(
                    "Setup was saved, but the temporary setup session could not be removed: {error}"
                ));
            }
        }
        self.output = Some(config);
    }

    pub(super) fn reset_session(&mut self) {
        let detected_profile_id =
            (self.detected_games.len() == 1).then(|| self.detected_games[0].profile_id.clone());
        self.session = SetupSession::new(self.application_directory.clone(), detected_profile_id);
        if self.detected_games.len() > 1 {
            self.session.step = SetupStep::ChooseProfile;
        }
        self.session.manual_mode = self.detected_games.is_empty();
        self.custom_game_name.clear();
        self.resume_session = false;
        self.status = None;
        self.clear_error();
        self.persist_session();
    }

    pub(super) fn persist_on_close(&mut self) {
        if !self.resume_session && self.output.is_none() {
            self.persist_session();
        }
    }
}
