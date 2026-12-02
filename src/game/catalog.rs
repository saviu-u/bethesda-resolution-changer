//! Embedded Creation Engine game profiles and catalog validation.
//!
//! Profiles map recognizable executables to Documents-relative preference
//! paths and the INI keys used to set display resolution.
use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

const EMBEDDED_CATALOG: &str = include_str!("../../data/games.json");

#[derive(Clone, Debug, Deserialize, Serialize)]
/// A versioned list of supported game profiles.
pub struct GameCatalog {
    /// Schema version of the catalog JSON document.
    pub format_version: u32,
    /// Profiles used for detection and setup.
    pub games: Vec<GameProfile>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
/// Executable names and preferences mapping for one game.
pub struct GameProfile {
    /// Stable identifier used in configuration and setup sessions.
    pub id: String,
    /// Name shown in the setup interface.
    pub name: String,
    /// Recognized game executable file names.
    pub game_executables: Vec<String>,
    /// Recognized official launcher file names.
    pub launcher_executables: Vec<String>,
    /// Recognized script extender launchers.
    pub script_extenders: Vec<ScriptExtender>,
    /// Preferences INI path relative to the user's Documents directory.
    pub preferences_ini: String,
    /// INI section containing the resolution keys.
    pub display_section: String,
    /// INI key containing the horizontal resolution.
    pub width_key: String,
    /// INI key containing the vertical resolution.
    pub height_key: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
/// A script extender and its recognized loader executable names.
pub struct ScriptExtender {
    /// Name displayed to the user, such as `SKSE64`.
    pub name: String,
    /// Recognized loader executable file names.
    pub executables: Vec<String>,
}

impl GameCatalog {
    /// Parses and validates the catalog embedded in the executable.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded JSON is malformed or violates the
    /// catalog schema and profile constraints.
    pub fn embedded() -> Result<Self, String> {
        let catalog: Self = serde_json::from_str(EMBEDDED_CATALOG)
            .map_err(|error| format!("The embedded game catalog is invalid: {error}"))?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// Checks schema, identifiers, executable names, and relative INI paths.
    ///
    /// # Errors
    ///
    /// Returns an error describing the first invalid catalog or profile entry.
    pub fn validate(&self) -> Result<(), String> {
        if self.format_version != 1 {
            return Err(format!(
                "Unsupported game catalog format version {}.",
                self.format_version
            ));
        }

        if self.games.is_empty() {
            return Err("The game catalog contains no game profiles.".to_owned());
        }

        let mut ids = HashSet::new();
        for game in &self.games {
            if game.id.trim().is_empty() || game.name.trim().is_empty() {
                return Err("Every game profile must have an ID and a display name.".to_owned());
            }
            if !ids.insert(game.id.to_ascii_lowercase()) {
                return Err(format!("Duplicate game profile ID: {}", game.id));
            }
            if game.game_executables.is_empty() && game.launcher_executables.is_empty() {
                return Err(format!(
                    "{} must define at least one recognizable executable.",
                    game.name
                ));
            }
            if game.display_section.trim().is_empty()
                || game.width_key.trim().is_empty()
                || game.height_key.trim().is_empty()
            {
                return Err(format!(
                    "{} must define its INI section and resolution keys.",
                    game.name
                ));
            }

            let ini_path = Path::new(&game.preferences_ini);
            if ini_path.is_absolute()
                || ini_path.components().any(|component| {
                    matches!(
                        component,
                        std::path::Component::ParentDir | std::path::Component::Prefix(_)
                    )
                })
            {
                return Err(format!(
                    "{} has an unsafe Documents-relative INI path.",
                    game.name
                ));
            }

            for executable in game
                .game_executables
                .iter()
                .chain(&game.launcher_executables)
                .chain(
                    game.script_extenders
                        .iter()
                        .flat_map(|extender| &extender.executables),
                )
            {
                validate_executable_name(&game.name, executable)?;
            }

            for extender in &game.script_extenders {
                if extender.name.trim().is_empty() || extender.executables.is_empty() {
                    return Err(format!(
                        "{} has a script extender without a name or executable.",
                        game.name
                    ));
                }
            }
        }

        Ok(())
    }

    /// Finds a profile by its stable identifier, ignoring ASCII letter case.
    pub fn find(&self, id: &str) -> Option<&GameProfile> {
        self.games
            .iter()
            .find(|game| game.id.eq_ignore_ascii_case(id))
    }
}

fn validate_executable_name(game_name: &str, name: &str) -> Result<(), String> {
    let path = Path::new(name);
    if name.trim().is_empty()
        || path.file_name().and_then(|file_name| file_name.to_str()) != Some(name)
    {
        return Err(format!(
            "{game_name} contains an executable entry that is not a file name: {name}"
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_catalog_is_valid_and_contains_expected_games() {
        let catalog = GameCatalog::embedded().expect("embedded catalog should be valid");

        for id in [
            "oblivion",
            "fallout-3",
            "fallout-new-vegas",
            "skyrim-legacy",
            "skyrim-special-edition",
            "fallout-4",
            "fallout-76",
            "starfield",
        ] {
            assert!(catalog.find(id).is_some(), "missing profile {id}");
        }
    }

    #[test]
    fn catalog_rejects_executable_paths() {
        let mut catalog = GameCatalog::embedded().expect("embedded catalog should be valid");
        catalog.games[0].game_executables[0] = "../Oblivion.exe".to_owned();

        assert!(catalog.validate().is_err());
    }

    #[test]
    fn catalog_rejects_document_paths_that_escape_documents() {
        let mut catalog = GameCatalog::embedded().expect("embedded catalog should be valid");
        catalog.games[0].preferences_ini = "../outside.ini".to_owned();

        assert!(catalog.validate().is_err());
    }
}
