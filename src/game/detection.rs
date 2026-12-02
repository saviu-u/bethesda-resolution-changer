//! Game-folder scanning and launch-target selection.
//!
//! Detection matches catalog executable names case-insensitively in the
//! selected folder. Recommended targets prefer script extenders, then game
//! executables, then official launchers.
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::{GameCatalog, GameProfile};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
/// Category of executable selected to start the game.
pub enum TargetKind {
    /// A script extender loader, identified by its display name.
    ScriptExtender(String),
    /// The game's main executable.
    GameExecutable,
    /// The game's official launcher.
    Launcher,
    /// An executable selected manually by the user.
    Manual,
}

impl TargetKind {
    /// Returns the human-readable label shown in the setup interface.
    pub fn label(&self) -> String {
        match self {
            Self::ScriptExtender(name) => format!("{name} script extender"),
            Self::GameExecutable => "Game executable".to_owned(),
            Self::Launcher => "Official launcher".to_owned(),
            Self::Manual => "Manual executable".to_owned(),
        }
    }

    /// Returns recommendation order; lower values are preferred.
    pub fn priority(&self) -> u8 {
        match self {
            Self::ScriptExtender(_) => 0,
            Self::GameExecutable => 1,
            Self::Launcher => 2,
            Self::Manual => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A recognized executable path and its launch-target category.
pub struct LaunchCandidate {
    /// Category of this executable.
    pub kind: TargetKind,
    /// Full path to the recognized executable.
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A detected catalog profile and its recognized launch executables.
pub struct DetectedGame {
    /// Stable ID of the matching game profile.
    pub profile_id: String,
    /// Launch candidates found for this profile.
    pub candidates: Vec<LaunchCandidate>,
}

impl DetectedGame {
    /// Returns the candidate with the best recommendation priority, if any.
    pub fn recommended_target(&self) -> Option<&LaunchCandidate> {
        self.candidates
            .iter()
            .min_by_key(|candidate| candidate.kind.priority())
    }

    /// Returns the first detected official launcher, if any.
    pub fn launcher(&self) -> Option<&LaunchCandidate> {
        self.candidates
            .iter()
            .find(|candidate| candidate.kind == TargetKind::Launcher)
    }
}

/// Returns the only candidate when a game folder has exactly one launch option.
///
/// Setup uses this to avoid choosing silently when both an extender and a
/// game executable or launcher are available.
pub fn unambiguous_candidate(candidates: &[LaunchCandidate]) -> Option<&LaunchCandidate> {
    (candidates.len() == 1).then(|| &candidates[0])
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn include_selected_candidate(
    mut candidates: Vec<LaunchCandidate>,
    selected: Option<LaunchCandidate>,
) -> Vec<LaunchCandidate> {
    if let Some(selected) = selected
        && !candidates.contains(&selected)
    {
        candidates.push(selected);
    }
    candidates
}

/// Scans one game folder and returns all catalog profiles with matching files.
///
/// The scan is not recursive and does not validate the executable contents; it
/// matches file names against the catalog.
///
/// # Errors
///
/// Returns an error if the folder or any of its entries cannot be inspected.
pub fn detect_games(
    catalog: &GameCatalog,
    game_directory: &Path,
) -> Result<Vec<DetectedGame>, String> {
    let entries = fs::read_dir(game_directory).map_err(|error| {
        format!(
            "Cannot scan the game folder {}: {error}",
            game_directory.display()
        )
    })?;
    let files = entries
        .map(|entry| {
            let entry = entry
                .map_err(|error| format!("Cannot inspect a file in the game folder: {error}"))?;
            let metadata = entry.metadata().map_err(|error| {
                format!(
                    "Cannot inspect {} in the game folder: {error}",
                    entry.path().display()
                )
            })?;
            Ok(metadata.is_file().then(|| entry.path()))
        })
        .collect::<Result<Vec<_>, String>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();

    let detected = catalog
        .games
        .iter()
        .filter_map(|profile| {
            let candidates = candidates_for_files(profile, &files);
            (!candidates.is_empty()).then(|| DetectedGame {
                profile_id: profile.id.clone(),
                candidates,
            })
        })
        .collect::<Vec<_>>();
    Ok(detected)
}

fn candidates_for_files(profile: &GameProfile, files: &[PathBuf]) -> Vec<LaunchCandidate> {
    let mut candidates = Vec::new();

    add_candidates(
        &mut candidates,
        files,
        profile.script_extenders.iter().flat_map(|extender| {
            extender.executables.iter().map(move |name| {
                (
                    name.as_str(),
                    TargetKind::ScriptExtender(extender.name.clone()),
                )
            })
        }),
    );
    add_candidates(
        &mut candidates,
        files,
        profile
            .game_executables
            .iter()
            .map(|name| (name.as_str(), TargetKind::GameExecutable)),
    );
    add_candidates(
        &mut candidates,
        files,
        profile
            .launcher_executables
            .iter()
            .map(|name| (name.as_str(), TargetKind::Launcher)),
    );

    candidates
}

fn add_candidates<'a>(
    candidates: &mut Vec<LaunchCandidate>,
    files: &[PathBuf],
    names: impl IntoIterator<Item = (&'a str, TargetKind)>,
) {
    for (name, kind) in names {
        if let Some(path) = files.iter().find(|path| {
            path.file_name()
                .and_then(|file_name| file_name.to_str())
                .is_some_and(|file_name| file_name.eq_ignore_ascii_case(name))
        }) {
            candidates.push(LaunchCandidate {
                kind,
                path: path.clone(),
            });
        }
    }
}

/// Finds a profile's first known launcher in `directory`, if one exists.
///
/// # Errors
///
/// Returns an error if the directory cannot be scanned.
pub fn known_launcher(profile: &GameProfile, directory: &Path) -> Result<Option<PathBuf>, String> {
    for name in &profile.launcher_executables {
        if let Some(path) = find_case_insensitive_file(directory, name)? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// Finds a file by name in a directory, ignoring ASCII letter case.
///
/// This checks only direct children of `directory`.
///
/// # Errors
///
/// Returns an error if the directory or any of its entries cannot be inspected.
pub fn find_case_insensitive_file(directory: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let entries = fs::read_dir(directory).map_err(|error| {
        format!(
            "Cannot scan the game folder {}: {error}",
            directory.display()
        )
    })?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("Cannot inspect a game-folder entry: {error}"))?;
        let metadata = entry.metadata().map_err(|error| {
            format!(
                "Cannot inspect {} in the game folder: {error}",
                entry.path().display()
            )
        })?;
        if metadata.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|file_name| file_name.eq_ignore_ascii_case(name))
        {
            return Ok(Some(entry.path()));
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_game_and_extender_case_insensitively_and_prioritizes_extender() {
        let catalog = GameCatalog::embedded().expect("embedded catalog should be valid");
        let profile = catalog.find("fallout-4").expect("Fallout 4 is cataloged");
        let files = [
            PathBuf::from("/game/fallout4.exe"),
            PathBuf::from("/game/F4SE_LOADER.EXE"),
            PathBuf::from("/game/Fallout4Launcher.exe"),
        ];
        let detected = candidates_for_files(profile, &files);
        let game = DetectedGame {
            profile_id: profile.id.clone(),
            candidates: detected,
        };

        assert_eq!(
            game.recommended_target().map(|target| &target.kind),
            Some(&TargetKind::ScriptExtender("F4SE".to_owned()))
        );
        assert!(game.launcher().is_some());
        assert_eq!(game.candidates.len(), 3);
    }

    #[test]
    fn only_a_single_launch_option_can_be_preselected() {
        let candidate = LaunchCandidate {
            kind: TargetKind::GameExecutable,
            path: PathBuf::from("/game/fallout4.exe"),
        };
        assert_eq!(
            unambiguous_candidate(std::slice::from_ref(&candidate)),
            Some(&candidate)
        );
        assert!(unambiguous_candidate(&[]).is_none());
        assert!(
            unambiguous_candidate(&[
                candidate,
                LaunchCandidate {
                    kind: TargetKind::ScriptExtender("F4SE".to_owned()),
                    path: PathBuf::from("/game/f4se_loader.exe"),
                },
            ])
            .is_none()
        );
    }

    #[test]
    fn selected_manual_target_is_available_in_the_launch_target_list() {
        let detected = LaunchCandidate {
            kind: TargetKind::GameExecutable,
            path: PathBuf::from("/game/fallout4.exe"),
        };
        let manual = LaunchCandidate {
            kind: TargetKind::Manual,
            path: PathBuf::from("/custom/alternate.exe"),
        };

        let candidates = include_selected_candidate(vec![detected.clone()], Some(manual.clone()));

        assert_eq!(candidates, [detected, manual]);
    }

    #[test]
    fn already_detected_selected_target_is_not_duplicated() {
        let selected = LaunchCandidate {
            kind: TargetKind::GameExecutable,
            path: PathBuf::from("/game/fallout4.exe"),
        };

        let candidates = include_selected_candidate(vec![selected.clone()], Some(selected.clone()));

        assert_eq!(candidates, [selected]);
    }

    #[test]
    fn game_executable_is_recommended_before_launcher() {
        let candidates = vec![
            LaunchCandidate {
                kind: TargetKind::Launcher,
                path: PathBuf::from("Launcher.exe"),
            },
            LaunchCandidate {
                kind: TargetKind::GameExecutable,
                path: PathBuf::from("Game.exe"),
            },
        ];
        let detected = DetectedGame {
            profile_id: "example".to_owned(),
            candidates,
        };

        assert_eq!(
            detected.recommended_target().map(|target| &target.kind),
            Some(&TargetKind::GameExecutable)
        );
    }

    #[test]
    fn manual_is_not_an_automatic_target() {
        let game = DetectedGame {
            profile_id: "example".to_owned(),
            candidates: Vec::new(),
        };
        assert!(game.recommended_target().is_none());
    }

    #[test]
    fn scans_case_insensitively_and_reports_multiple_profiles() {
        let catalog = GameCatalog::embedded().expect("embedded catalog should be valid");
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "bethesda-resolution-changer-detect-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("temporary directory should be created");
        fs::write(directory.join("fallout4.exe"), b"").expect("fake game file should be created");
        fs::write(directory.join("F4SE_LOADER.EXE"), b"").expect("fake extender should be created");
        fs::write(directory.join("StarfieldLauncher.exe"), b"")
            .expect("fake launcher should be created");

        let detected = detect_games(&catalog, &directory).expect("folder scan should succeed");
        assert_eq!(detected.len(), 2);
        assert!(detected.iter().any(|game| game.profile_id == "fallout-4"));
        assert!(detected.iter().any(|game| game.profile_id == "starfield"));
        let fallout = detected
            .iter()
            .find(|game| game.profile_id == "fallout-4")
            .expect("Fallout 4 should be detected");
        assert_eq!(
            fallout
                .recommended_target()
                .map(|candidate| &candidate.kind),
            Some(&TargetKind::ScriptExtender("F4SE".to_owned()))
        );

        fs::remove_dir_all(directory).expect("test files should be removed");
    }
}
