fn main() {
    println!("cargo:rerun-if-changed=assets/app-icon.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let mut resource = winres::WindowsResource::new();
        resource
            .set_icon("assets/app-icon.ico")
            .set_manifest_file("assets/app.manifest");
        resource
            .compile()
            .expect("failed to embed the application icon");
    }
}
