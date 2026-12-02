//! Native executable entry point.
//!
//! Windows builds show GUI errors and run the setup or launch flow. Other
//! targets print that the supported executable is intended for Proton/Wine.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    match bethesda_resolution_changer::app::run() {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("Bethesda Resolution Changer")
                .set_description(error)
                .set_level(rfd::MessageLevel::Error)
                .show();
            std::process::exit(1);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "Bethesda Resolution Changer is distributed as a Windows executable for Proton/Wine."
    );
}
