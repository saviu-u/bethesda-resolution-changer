# Changelog

## [1.0.0] - 2026-12-02

This release marks the first stable standalone Rust release of Bethesda Resolution Changer.

### Added

- Native Windows setup wizard with light, dark, and high-contrast theme support.
- Automatic detection of supported Creation Engine games and launch executables.
- Resumable setup, settings-file polling, manual executable selection, and copyable review values.
- `--help`/`-h` help output and `--setup` setup restart support, while retaining `-setup` compatibility.
- Windows Steam and Linux Proton launch instructions.
- Version-checked CI release automation that publishes the Windows x64 executable only.

### Changed

- Replaced the .NET/OpenGL application with a standalone Rust native Win32/GDI executable.
- Generalized configuration from Skyrim to Oblivion, Fallout 3, Fallout: New Vegas, Skyrim, Fallout 4, Fallout 76, and Starfield.
- Improved launch-target selection feedback and preselection of detected games.
- Simplified setup completion actions to **Save** and **Save and Launch**.

### Fixed

- Resolution updates preserve unrelated INI content and create a one-time backup.
- Selected manually browsed launch executables remain selected instead of being replaced by the first detected entry.
- Windows and Proton documentation now reflect the actual wrapper launch behavior.

## [0.2.0]

### Added

- Replaced the .NET application with a standalone Rust Windows x64 executable.
- Added first-run setup, game and launch-target detection, and manual profile/path selection.
- Added profiles for Oblivion, Fallout 3, Fallout: New Vegas, Skyrim (original and Special/Anniversary Edition), Fallout 4, Fallout 76, and Starfield.
- Added byte-preserving resolution updates and one-time INI backups.
- Added resumable setup state and the `-setup` option.
- Added Rust CI and version-checked Windows releases.

### Changed

- Renamed the application to Bethesda Resolution Changer.
- Removed the requirement to rename or replace the game's executable.

## [0.1.0] - 2025-05-07

- Initial Skyrim-only .NET release.
