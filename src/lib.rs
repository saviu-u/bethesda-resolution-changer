//! Core logic for Bethesda Resolution Changer.
//!
//! The crate loads an embedded game catalog, detects launch targets, guides the
//! user through setup on Windows, and updates a game's preferences INI before
//! launching it. The Windows executable can also run under Proton.
#![warn(missing_docs)]

/// Game profile data and validation for the embedded catalog.
pub mod catalog;
/// Persistent application configuration and resumable setup state.
pub mod config;
/// Game executable detection and launch-target prioritization.
pub mod detection;
/// Byte-preserving updates to game preferences INI files.
pub mod ini;
/// Resolution update and game process launch orchestration.
pub mod runner;

#[cfg(windows)]
/// Windows shell and display APIs used by setup and launch.
pub mod platform;

#[cfg(windows)]
/// Native setup wizard and its state transitions.
pub mod ui;

#[cfg(windows)]
/// Application startup and setup-versus-launch flow.
pub mod app;

/// Human-readable application name.
pub const APP_NAME: &str = "Bethesda Resolution Changer";
/// Package version embedded at compile time.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
