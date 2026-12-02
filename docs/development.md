# Development and releases

## Build and test

Rust is pinned through [mise](https://mise.jdx.dev/):

```sh
mise install
mise exec -- cargo fmt --all -- --check
mise exec -- cargo clippy --all-targets --locked -- -D warnings
mise exec -- cargo test --locked
```

The Windows x64 release executable requires an MSVC build environment:

```sh
mise exec -- cargo build --release --locked --target x86_64-pc-windows-msvc
```

## Source layout

- `src/game/` owns Creation Engine profiles, executable detection, and INI updates.
- `src/ui/` owns setup state and the native Windows wizard. It uses standard Win32 controls and GDI drawing, not an OpenGL or Direct3D renderer.
- `src/platform/windows.rs` owns Windows Documents and display APIs; `src/app.rs` coordinates setup and game launch.
- `assets/app-icon.svg` is the editable icon artwork. `build.rs` embeds its compiled Windows icon resource and the Common Controls manifest in MSVC builds.

If rust-analyzer reports that it cannot load the standard library, install `rust-src` for the Rust 1.100.1 toolchain selected by mise. Get the host-specific toolchain name from `rustup toolchain list`, then run:

```sh
rustup component add rust-src --toolchain <toolchain-name>
```

The name includes the host triple (for example, `1.100.1-aarch64-apple-darwin` on Apple Silicon macOS). `mise exec -- rustc --print sysroot` shows which toolchain path the project is using.

## Game profiles

Profiles are maintained in [`../data/games.json`](../data/games.json) and embedded in the executable at compile time. Each profile maps executable names, a Documents-relative preferences INI path, and the INI section and keys used for resolution. Detection matches names case-insensitively in the selected folder; it does not recurse into subfolders.

## Release process

Pull requests and pushes to `master` run formatting, Clippy, tests, and a Windows x64 release build. Non-tag builds upload the executable as a 14-day Actions artifact for testing. To publish a release:

1. Set the package version in `Cargo.toml`.
2. Add a matching `## [version]` section to `CHANGELOG.md`.
3. Create and push a matching SemVer tag, such as `v0.2.0`.

The workflow verifies the tag against the Cargo version and changelog, then publishes `bethesda-resolution-changer-win-x64.exe` with that version's notes.
