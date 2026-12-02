//! Windows setup wizard for choosing a game profile, paths, and launch target.
//!
//! The wizard persists each completed step so setup can resume after an
//! interruption. It writes the completed configuration only after the user
//! reviews and confirms their selections.
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Child;
use std::rc::Rc;

use eframe::egui;
use rfd::FileDialog;

use crate::catalog::{GameCatalog, GameProfile};
use crate::config::{
    AppConfig, CONFIG_SCHEMA_VERSION, SetupSession, SetupStep, config_path, session_path,
};
use crate::detection::{DetectedGame, LaunchCandidate, TargetKind, detect_games};

/// Opens the setup wizard and returns a completed configuration when saved.
///
/// `saved_session` restores previously persisted progress, while
/// `detected_games` supplies the results of scanning the application directory.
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
    let output = Rc::new(RefCell::new(None));
    let mut app = SetupApp::new(
        application_directory,
        catalog,
        detected_games,
        documents_directory,
        saved_session,
        output.clone(),
    );
    app.persist_session();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bethesda Resolution Changer Setup")
            .with_inner_size([680.0, 560.0])
            .with_min_inner_size([560.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Bethesda Resolution Changer Setup",
        options,
        Box::new(|_| Ok(Box::new(app))),
    )
    .map_err(|error| format!("Could not open setup: {error}"))?;

    Ok(output.borrow_mut().take())
}

struct SetupApp {
    application_directory: PathBuf,
    final_config_path: PathBuf,
    session_file_path: PathBuf,
    catalog: GameCatalog,
    detected_games: Vec<DetectedGame>,
    documents_directory: PathBuf,
    session: SetupSession,
    resume_session: bool,
    custom_game_name: String,
    launcher_process: Option<Child>,
    status: Option<String>,
    error: Option<String>,
    output: Rc<RefCell<Option<AppConfig>>>,
}

impl SetupApp {
    fn new(
        application_directory: PathBuf,
        catalog: GameCatalog,
        detected_games: Vec<DetectedGame>,
        documents_directory: PathBuf,
        saved_session: Option<SetupSession>,
        output: Rc<RefCell<Option<AppConfig>>>,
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
                session.manual_mode = false;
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
            output,
        }
    }

    fn selected_profile(&self) -> Option<&GameProfile> {
        self.session
            .selected_profile_id
            .as_deref()
            .and_then(|id| self.catalog.find(id))
    }

    fn set_error(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
    }

    fn clear_error(&mut self) {
        self.error = None;
    }

    fn persist_session(&mut self) {
        if let Err(error) = self.session.save(&self.session_file_path) {
            self.set_error(error);
        }
    }

    fn change_step(&mut self, step: SetupStep) {
        self.session.step = step;
        self.status = None;
        self.clear_error();
        self.persist_session();
    }

    fn choose_manual(&mut self) {
        self.session.manual_mode = true;
        self.session.selected_profile_id = None;
        self.session.game_name = None;
        self.session.launcher_executable = None;
        self.session.preferences_ini = None;
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.custom_game_name.clear();
        self.change_step(SetupStep::ChooseProfile);
    }

    fn back_to_detected(&mut self) {
        self.session.selected_profile_id = self.session.detected_profile_id.clone();
        self.session.game_name = self
            .session
            .selected_profile_id
            .as_deref()
            .and_then(|id| self.catalog.find(id))
            .map(|profile| profile.name.clone());
        self.session.manual_mode = false;
        self.session.launcher_executable = None;
        self.session.preferences_ini = None;
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.change_step(SetupStep::DetectedGame);
    }

    fn start_recommended(&mut self) {
        let Some(profile_id) = self.session.detected_profile_id.clone() else {
            self.set_error("A recommended setup requires an automatically detected game.");
            return;
        };
        let Some(profile) = self.catalog.find(&profile_id) else {
            self.set_error("The detected game profile is no longer available.");
            return;
        };
        let Some(launcher_path) = self
            .detected_for(&profile_id)
            .and_then(DetectedGame::launcher)
            .map(|launcher| launcher.path.clone())
        else {
            self.set_error("Recommended setup requires the game's official launcher.");
            return;
        };

        self.session.manual_mode = false;
        self.session.selected_profile_id = Some(profile_id);
        self.session.game_name = Some(profile.name.clone());
        self.session.game_directory = self.application_directory.clone();
        self.session.launcher_executable = Some(launcher_path);
        self.session.preferences_ini =
            Some(self.documents_directory.join(&profile.preferences_ini));
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.change_step(SetupStep::SelectTarget);
        self.choose_recommended_target();
        if !self
            .session
            .preferences_ini
            .as_ref()
            .is_some_and(|path| path.is_file())
        {
            self.change_step(SetupStep::SelectPaths);
        }
    }

    fn detected_for(&self, profile_id: &str) -> Option<&DetectedGame> {
        self.detected_games
            .iter()
            .find(|game| game.profile_id.eq_ignore_ascii_case(profile_id))
    }

    fn choose_profile(&mut self, profile_id: &str, detected_match: bool) {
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
            self.change_step(SetupStep::DetectedGame);
            return;
        }

        self.session.manual_mode = true;
        self.session.game_directory = self.application_directory.clone();
        self.session.launcher_executable = self
            .detected_for(&profile.id)
            .and_then(DetectedGame::launcher)
            .map(|candidate| candidate.path.clone());
        self.session.preferences_ini =
            Some(self.documents_directory.join(&profile.preferences_ini));
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.change_step(SetupStep::SelectPaths);
    }

    fn choose_custom_game(&mut self) {
        self.session.manual_mode = true;
        self.session.selected_profile_id = None;
        self.session.game_name = Some("Custom game".to_owned());
        self.session.launcher_executable = None;
        self.session.preferences_ini = None;
        self.session.target_executable = None;
        self.session.target_kind = None;
        self.custom_game_name = "Custom game".to_owned();
        self.change_step(SetupStep::SelectPaths);
    }

    fn select_file(&mut self, title: &str, filters: &[&str]) -> Option<PathBuf> {
        let mut dialog = FileDialog::new()
            .set_title(title)
            .set_directory(&self.session.game_directory);
        for &filter in filters {
            dialog = dialog.add_filter(filter, &[filter]);
        }
        dialog.pick_file()
    }

    fn select_ini_file(&mut self) {
        if let Some(path) = self.select_file("Select an existing preferences INI file", &["ini"]) {
            if path.is_file() {
                self.session.preferences_ini = Some(path);
                self.status = Some("Selected preferences file exists and is ready.".to_owned());
                self.clear_error();
                self.persist_session();
            } else {
                self.set_error("The selected preferences file does not exist.");
            }
        }
    }

    fn select_launcher_file(&mut self) {
        if let Some(path) = self.select_file("Select the game's official launcher", &["exe"]) {
            self.session.launcher_executable = Some(path);
            self.status = Some("Official launcher selected.".to_owned());
            self.clear_error();
            self.persist_session();
        }
    }

    fn select_target_file(&mut self, kind: TargetKind) {
        if let Some(path) = self.select_file("Select an executable to launch", &["exe"]) {
            self.session.target_executable = Some(path);
            self.session.target_kind = Some(kind);
            self.status = Some("Launch executable selected.".to_owned());
            self.clear_error();
            self.persist_session();
        }
    }

    fn browse_game_directory(&mut self) {
        if let Some(path) = FileDialog::new()
            .set_title("Select the game's installation folder")
            .set_directory(&self.session.game_directory)
            .pick_folder()
        {
            self.session.game_directory = path;
            if let Some(profile) = self.selected_profile() {
                let profile = profile.clone();
                match crate::detection::known_launcher(&profile, &self.session.game_directory) {
                    Ok(launcher) => self.session.launcher_executable = launcher,
                    Err(error) => {
                        self.set_error(error);
                        return;
                    }
                }
            }
            self.status = Some("Game folder selected. Executables will be rescanned.".to_owned());
            self.clear_error();
            self.persist_session();
        }
    }

    fn launch_launcher_to_generate_ini(&mut self) {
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
                self.status = Some(format!(
                    "Opened {}. Finish the launcher steps to generate the preferences file, then scan again.",
                    launcher.display()
                ));
                self.clear_error();
            }
            Err(error) => self.set_error(format!(
                "Could not open the game launcher {}: {error}",
                launcher.display()
            )),
        }
    }

    fn refresh_ini(&mut self) {
        let Some(path) = self.session.preferences_ini.as_ref() else {
            self.status = Some("Select a preferences file to scan.".to_owned());
            return;
        };
        if path.is_file() {
            self.status = Some(format!("Preferences file found: {}", path.display()));
            self.clear_error();
            self.persist_session();
        } else {
            self.status = Some(format!(
                "Preferences file not found at {}. Open the launcher or select an existing INI file.",
                path.display()
            ));
        }
    }

    fn target_candidates(&self) -> Result<Vec<LaunchCandidate>, String> {
        let Some(profile) = self.selected_profile() else {
            return Ok(Vec::new());
        };
        Ok(detect_games(&self.catalog, &self.session.game_directory)?
            .into_iter()
            .find(|game| game.profile_id.eq_ignore_ascii_case(&profile.id))
            .map_or_else(Vec::new, |game| game.candidates))
    }

    fn choose_recommended_target(&mut self) {
        if self.session.target_executable.is_some() {
            return;
        }
        match self.target_candidates() {
            Ok(candidates) => {
                if let Some(candidate) = candidates
                    .iter()
                    .min_by_key(|candidate| candidate.kind.priority())
                    .cloned()
                {
                    self.session.target_executable = Some(candidate.path);
                    self.session.target_kind = Some(candidate.kind);
                    self.persist_session();
                }
            }
            Err(error) => self.set_error(error),
        }
    }

    fn finish_setup(&mut self) {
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
        *self.output.borrow_mut() = Some(config);
    }

    fn handle_launcher_exit(&mut self) {
        let Some(child) = self.launcher_process.as_mut() else {
            return;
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
                    self.status = Some(format!(
                        "The launcher closed (exit status {status}) and the preferences file now exists."
                    ));
                    self.clear_error();
                } else {
                    self.status = Some(
                        "The launcher closed, but the preferences file is still missing. Scan again or select an existing INI file."
                            .to_owned(),
                    );
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.launcher_process = None;
                self.set_error(format!("Could not check the launcher status: {error}"));
            }
        }
    }

    fn render_resume_choice(&mut self, ui: &mut egui::Ui) {
        ui.heading("An unfinished setup was found");
        ui.label("Your last completed setup step was saved. You can resume it or discard the temporary session and start over.");
        ui.horizontal(|ui| {
            if ui.button("Resume setup").clicked() {
                self.resume_session = false;
            }
            if ui.button("Start over").clicked() {
                self.session = SetupSession::new(
                    self.application_directory.clone(),
                    (self.detected_games.len() == 1)
                        .then(|| self.detected_games[0].profile_id.clone()),
                );
                self.session.manual_mode = self.detected_games.is_empty();
                if self.detected_games.len() > 1 {
                    self.session.step = SetupStep::ChooseProfile;
                    self.session.manual_mode = false;
                }
                if self.detected_games.is_empty() {
                    self.session.step = SetupStep::ManualEntry;
                }
                self.custom_game_name.clear();
                self.resume_session = false;
                self.persist_session();
            }
        });
    }

    fn render_detected_game(&mut self, ui: &mut egui::Ui) {
        let Some(profile_id) = self.session.selected_profile_id.clone() else {
            self.change_step(SetupStep::ChooseProfile);
            return;
        };
        let Some(profile) = self.catalog.find(&profile_id) else {
            self.set_error("The detected game is missing from the embedded catalog.");
            return;
        };
        let game_name = profile.name.clone();
        let launcher = self
            .detected_for(&profile_id)
            .and_then(DetectedGame::launcher)
            .map(|candidate| candidate.path.clone());

        ui.heading(format!("{game_name} detected"));
        ui.label(format!(
            "The application scanned {} and found this game.",
            self.application_directory.display()
        ));
        ui.add_space(12.0);

        match launcher {
            Some(launcher) => {
                ui.label(format!("Official launcher: {}", launcher.display()));
                if ui.button("Recommended setup").clicked() {
                    self.start_recommended();
                }
            }
            None => {
                ui.add_enabled(false, egui::Button::new("Recommended setup"));
                ui.label("Unavailable: the official launcher was not detected in this folder. Use Manual setup to select files.");
            }
        }
        if ui.button("Manual setup").clicked() {
            self.choose_manual();
        }
    }

    fn render_manual_entry(&mut self, ui: &mut egui::Ui) {
        ui.heading("No supported game detected");
        ui.label("The application scanned its own folder. Continue with Manual setup to choose a known game profile or configure a custom game.");
        if ui.button("Manual setup").clicked() {
            self.session.manual_mode = true;
            self.change_step(SetupStep::ChooseProfile);
        }
    }

    fn render_profile_selection(&mut self, ui: &mut egui::Ui) {
        let detected_only = !self.session.manual_mode && self.detected_games.len() > 1;
        if detected_only {
            ui.heading("More than one supported game was found");
            ui.label("Choose which detected game to configure. The program will not guess.");
        } else {
            ui.heading("Manual setup");
            ui.label("Choose a known game profile, or configure a custom game by selecting its executable and INI file.");
        }

        let profiles: Vec<_> = if detected_only {
            self.detected_games
                .iter()
                .filter_map(|detected| self.catalog.find(&detected.profile_id))
                .cloned()
                .collect()
        } else {
            self.catalog.games.clone()
        };

        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                for profile in profiles {
                    let label = if self.session.selected_profile_id.as_deref()
                        == Some(profile.id.as_str())
                    {
                        format!("{}  (selected)", profile.name)
                    } else {
                        profile.name.clone()
                    };
                    if ui.selectable_label(false, label).clicked() {
                        self.choose_profile(&profile.id, detected_only);
                    }
                }
            });

        if !detected_only && ui.button("Custom / unsupported game").clicked() {
            self.choose_custom_game();
        }
        if self.session.detected_profile_id.is_some()
            && self.session.manual_mode
            && ui.button("Back to detected game").clicked()
        {
            self.back_to_detected();
        }
    }

    fn render_paths(&mut self, ui: &mut egui::Ui) {
        let known_profile = self.selected_profile().cloned();
        let game_name = self
            .session
            .game_name
            .clone()
            .unwrap_or_else(|| "Custom game".to_owned());
        ui.heading(format!("Preferences for {game_name}"));
        ui.label("Select an existing INI file. The mapped Documents path is shown even if it has not been generated yet.");

        if self.session.selected_profile_id.is_none() {
            ui.horizontal(|ui| {
                ui.label("Game name");
                if ui
                    .text_edit_singleline(&mut self.custom_game_name)
                    .changed()
                {
                    self.session.game_name = Some(self.custom_game_name.clone());
                    self.persist_session();
                }
            });
        }

        ui.add_space(8.0);
        ui.label(format!(
            "Game folder: {}",
            self.session.game_directory.display()
        ));
        if ui.button("Choose game folder…").clicked() {
            self.browse_game_directory();
        }

        if let Some(profile) = &known_profile {
            let expected = self.documents_directory.join(&profile.preferences_ini);
            ui.separator();
            ui.label("Expected preferences file (relative to Documents):");
            ui.monospace(&profile.preferences_ini);
            if self.session.preferences_ini.is_none() {
                self.session.preferences_ini = Some(expected.clone());
            }
            let selected_ini = self.session.preferences_ini.as_deref().unwrap_or(&expected);
            ui.label(format!("Current selection: {}", selected_ini.display()));
            if !selected_ini.is_file() {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    "This file does not exist yet. Generate it with the game launcher or select an existing INI file.",
                );
            }
        } else {
            ui.separator();
            ui.label(
                "Custom games have no mapped INI path. Select the exact existing preferences file.",
            );
        }

        ui.horizontal(|ui| {
            if ui.button("Choose existing INI…").clicked() {
                self.select_ini_file();
            }
            if ui.button("Scan / refresh INI").clicked() {
                self.refresh_ini();
            }
        });

        ui.separator();
        ui.label("Official launcher used to generate a missing INI (optional if the INI already exists):");
        if let Some(launcher) = self.session.launcher_executable.as_ref() {
            ui.label(launcher.display().to_string());
        } else {
            ui.colored_label(
                egui::Color32::YELLOW,
                "No official launcher is selected. Choose one if you want the app to open it for INI generation.",
            );
        }
        ui.horizontal(|ui| {
            if ui.button("Choose launcher…").clicked() {
                self.select_launcher_file();
            }
            let can_open = self
                .session
                .launcher_executable
                .as_ref()
                .is_some_and(|path| path.is_file());
            if ui
                .add_enabled(can_open, egui::Button::new("Open launcher to generate INI"))
                .clicked()
            {
                self.launch_launcher_to_generate_ini();
            }
        });

        if self.launcher_process.is_some() {
            ui.label("The launcher is open. Complete its setup, then use Scan / refresh INI.");
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if self.session.detected_profile_id.is_some()
                && self.session.manual_mode
                && ui.button("Back to detected game").clicked()
            {
                self.back_to_detected();
            } else if ui.button("Back").clicked() {
                if self.session.manual_mode {
                    self.change_step(SetupStep::ChooseProfile);
                } else {
                    self.change_step(SetupStep::DetectedGame);
                }
            }
            let can_continue = self
                .session
                .preferences_ini
                .as_ref()
                .is_some_and(|path| path.is_file())
                && (self.session.selected_profile_id.is_some()
                    || !self.custom_game_name.trim().is_empty());
            if ui
                .add_enabled(can_continue, egui::Button::new("Continue to launch target"))
                .clicked()
            {
                self.session.game_name = self
                    .selected_profile()
                    .map(|game| game.name.clone())
                    .or_else(|| Some(self.custom_game_name.trim().to_owned()));
                self.change_step(SetupStep::SelectTarget);
                self.choose_recommended_target();
            }
        });
    }

    fn render_target_options(&mut self, ui: &mut egui::Ui) {
        let Some(profile) = self.selected_profile().cloned() else {
            self.render_custom_target(ui);
            return;
        };
        let candidates = match self.target_candidates() {
            Ok(candidates) => candidates,
            Err(error) => {
                self.set_error(error);
                ui.heading("Could not scan for launch executables");
                ui.label(
                    "Choose a game folder again, or use Manual to select the launch executable.",
                );
                self.render_manual_target(ui);
                self.render_target_navigation(ui);
                return;
            }
        };
        let recommendation = candidates
            .iter()
            .min_by_key(|candidate| candidate.kind.priority())
            .cloned();

        ui.heading(format!("Choose what to start for {}", profile.name));
        ui.label("All launch methods are shown. Missing executables are disabled; use Browse for a manual override.");

        for extender in &profile.script_extenders {
            if extender.executables.is_empty() {
                continue;
            }
            for name in &extender.executables {
                let kind = TargetKind::ScriptExtender(extender.name.clone());
                self.render_candidate_option(
                    ui,
                    &format!("{} ({name})", extender.name),
                    kind,
                    find_candidate(
                        &candidates,
                        &TargetKind::ScriptExtender(extender.name.clone()),
                        name,
                    ),
                    recommendation.as_ref(),
                );
            }
        }
        if profile.script_extenders.is_empty() {
            ui.add_enabled(
                false,
                egui::Button::new("Script extender — not defined for this game"),
            );
            ui.label(
                "Unavailable: no known script extender executable is mapped for this profile.",
            );
            if ui.button("Browse for a script extender…").clicked() {
                self.select_target_file(TargetKind::ScriptExtender(
                    "Custom script extender".to_owned(),
                ));
            }
        }

        for name in &profile.game_executables {
            self.render_candidate_option(
                ui,
                &format!("Game executable ({name})"),
                TargetKind::GameExecutable,
                find_candidate(&candidates, &TargetKind::GameExecutable, name),
                recommendation.as_ref(),
            );
        }
        for name in &profile.launcher_executables {
            self.render_candidate_option(
                ui,
                &format!("Official launcher ({name})"),
                TargetKind::Launcher,
                find_candidate(&candidates, &TargetKind::Launcher, name),
                recommendation.as_ref(),
            );
        }
        if profile.launcher_executables.is_empty() {
            ui.add_enabled(
                false,
                egui::Button::new("Official launcher — not defined for this game"),
            );
            ui.label("Unavailable: this profile has no known separate game launcher.");
            if ui.button("Browse for an official launcher…").clicked() {
                self.select_target_file(TargetKind::Launcher);
            }
        }

        self.render_manual_target(ui);
        self.render_target_navigation(ui);
    }

    fn render_candidate_option(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        kind: TargetKind,
        candidate: Option<LaunchCandidate>,
        recommendation: Option<&LaunchCandidate>,
    ) {
        let recommended = recommendation.is_some_and(|recommended| {
            candidate.as_ref().is_some_and(|candidate| {
                candidate.path == recommended.path && candidate.kind == recommended.kind
            })
        });
        match candidate {
            Some(candidate) => {
                let text = if recommended {
                    format!("{label}  — Recommended")
                } else {
                    label.to_owned()
                };
                let selected = self.session.target_executable.as_deref() == Some(&candidate.path)
                    && self.session.target_kind.as_ref() == Some(&candidate.kind);
                if ui.selectable_label(selected, text).clicked() {
                    self.session.target_executable = Some(candidate.path);
                    self.session.target_kind = Some(kind);
                    self.persist_session();
                }
            }
            None => {
                ui.add_enabled(false, egui::Button::new(label));
                ui.horizontal(|ui| {
                    ui.label("Unavailable: executable was not detected.");
                    if ui.button(format!("Browse for {label}…")).clicked() {
                        self.select_target_file(kind);
                    }
                });
            }
        }
    }

    fn render_custom_target(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!(
            "Choose what to start for {}",
            self.custom_game_name
        ));
        ui.label("Custom games have no automatic executable map. These choices can be supplied manually.");
        for (label, kind) in [
            (
                "Script extender",
                TargetKind::ScriptExtender("Custom script extender".to_owned()),
            ),
            ("Game executable", TargetKind::GameExecutable),
            ("Official launcher", TargetKind::Launcher),
        ] {
            ui.add_enabled(false, egui::Button::new(format!("{label} — not detected")));
            if ui.button(format!("Browse for {label}…")).clicked() {
                self.select_target_file(kind);
            }
        }
        self.render_manual_target(ui);
        self.render_target_navigation(ui);
    }

    fn render_manual_target(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let selected = self.session.target_kind == Some(TargetKind::Manual);
        let path_text = self
            .session
            .target_executable
            .as_ref()
            .filter(|_| selected)
            .map_or_else(
                || "Choose an executable manually".to_owned(),
                |path| path.display().to_string(),
            );
        if ui
            .selectable_label(selected, format!("Manual — {path_text}"))
            .clicked()
        {
            self.session.target_kind = Some(TargetKind::Manual);
            self.session.target_executable = None;
            self.persist_session();
        }
        if ui.button("Browse for executable…").clicked() {
            self.select_target_file(TargetKind::Manual);
        }
    }

    fn render_target_navigation(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Back to preferences").clicked() {
                self.change_step(SetupStep::SelectPaths);
            }
            let can_continue = self
                .session
                .target_executable
                .as_ref()
                .is_some_and(|path| path.is_file())
                && self.session.target_kind.is_some();
            if ui
                .add_enabled(can_continue, egui::Button::new("Review setup"))
                .clicked()
            {
                self.change_step(SetupStep::Review);
            }
        });
    }

    fn render_review(&mut self, ui: &mut egui::Ui) {
        ui.heading("Review setup");
        ui.label(format!(
            "Game: {}",
            self.session.game_name.as_deref().unwrap_or("Custom game")
        ));
        ui.label(format!(
            "Start: {}",
            self.session.target_executable.as_deref().map_or_else(
                || "Not selected".to_owned(),
                |path| path.display().to_string()
            )
        ));
        ui.label(format!(
            "Target type: {}",
            self.session
                .target_kind
                .as_ref()
                .map_or_else(|| "Not selected".to_owned(), TargetKind::label)
        ));
        ui.label(format!(
            "Preferences: {}",
            self.session.preferences_ini.as_deref().map_or_else(
                || "Not selected".to_owned(),
                |path| path.display().to_string()
            )
        ));
        ui.label("Setup is saved beside this application. The original game files will not be renamed or replaced.");
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Back").clicked() {
                self.change_step(SetupStep::SelectTarget);
            }
            if ui.button("Save setup and launch game").clicked() {
                self.finish_setup();
            }
        });
    }

    fn render_status(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = self.error.as_ref() {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        if let Some(status) = self.status.as_ref() {
            ui.colored_label(egui::Color32::LIGHT_BLUE, status);
        }
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_launcher_exit();
        if self.resume_session {
            egui::CentralPanel::default().show(context, |ui| self.render_resume_choice(ui));
            return;
        }

        egui::CentralPanel::default().show(context, |ui| {
            ui.heading("Bethesda Resolution Changer");
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
            ui.separator();
            match self.session.step {
                SetupStep::ManualEntry => self.render_manual_entry(ui),
                SetupStep::DetectedGame => self.render_detected_game(ui),
                SetupStep::ChooseProfile => self.render_profile_selection(ui),
                SetupStep::SelectPaths => self.render_paths(ui),
                SetupStep::SelectTarget => self.render_target_options(ui),
                SetupStep::Review => self.render_review(ui),
            }
            ui.separator();
            self.render_status(ui);
        });

        if self.output.borrow().is_some() {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if context.input(|input| input.viewport().close_requested()) {
            self.persist_session();
        }
    }
}

fn find_candidate(
    candidates: &[LaunchCandidate],
    kind: &TargetKind,
    executable_name: &str,
) -> Option<LaunchCandidate> {
    candidates
        .iter()
        .find(|candidate| {
            candidate.kind == *kind
                && candidate
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(executable_name))
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_has_the_expected_embedded_catalog() {
        let catalog = crate::catalog::GameCatalog::embedded().expect("catalog is valid");
        assert_eq!(catalog.games.len(), 8);
    }
}
