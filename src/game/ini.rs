//! Byte-preserving edits for game preferences INI files.
//!
//! Only the configured resolution keys are changed. Existing comments,
//! unrelated bytes, and line endings are preserved; missing keys or sections
//! are added using the file's detected newline style.
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
struct ResolutionSettings<'a> {
    width_key: &'a str,
    height_key: &'a str,
    width: u32,
    height: u32,
}

/// Returns an updated copy of an INI document with the requested resolution.
///
/// Matching section and key names is ASCII case-insensitive. Existing matching
/// values are updated, and missing keys are added to the matching section; a
/// missing section is appended to the document.
///
/// # Errors
///
/// Returns an error if either dimension is zero.
pub fn update_resolution(
    contents: &[u8],
    section_name: &str,
    width_key: &str,
    height_key: &str,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("The display resolution must be greater than zero.".to_owned());
    }

    let resolution = ResolutionSettings {
        width_key,
        height_key,
        width,
        height,
    };
    let mut output = Vec::with_capacity(contents.len() + 64);
    let newline = preferred_newline(contents);
    let mut current_section = Vec::new();
    let mut found_section = false;
    let mut found_width = false;
    let mut found_height = false;

    for line in contents.split_inclusive(|byte| *byte == b'\n') {
        let line_content = line.strip_suffix(b"\n").unwrap_or(line);
        let line_content = line_content.strip_suffix(b"\r").unwrap_or(line_content);
        if let Some(section) = parse_section(line_content) {
            if current_section.eq_ignore_ascii_case(section_name.as_bytes()) {
                append_missing_keys(&mut output, resolution, found_width, found_height, newline);
            }
            current_section = section.to_vec();
            if current_section.eq_ignore_ascii_case(section_name.as_bytes()) {
                found_section = true;
                found_width = false;
                found_height = false;
            }
            output.extend_from_slice(line);
            continue;
        }

        if current_section.eq_ignore_ascii_case(section_name.as_bytes()) {
            if key_matches(line_content, width_key) {
                output.extend_from_slice(&replace_value(line_content, width));
                append_line_ending(&mut output, line);
                found_width = true;
                continue;
            }
            if key_matches(line_content, height_key) {
                output.extend_from_slice(&replace_value(line_content, height));
                append_line_ending(&mut output, line);
                found_height = true;
                continue;
            }
        }

        output.extend_from_slice(line);
    }

    if current_section.eq_ignore_ascii_case(section_name.as_bytes()) {
        append_missing_keys(&mut output, resolution, found_width, found_height, newline);
    } else if !found_section {
        ensure_line_break(&mut output, newline);
        output.extend_from_slice(b"[");
        output.extend_from_slice(section_name.as_bytes());
        output.push(b']');
        output.extend_from_slice(newline);
        append_key(&mut output, width_key, width, newline);
        append_key(&mut output, height_key, height, newline);
    }

    Ok(output)
}

fn parse_section(line: &[u8]) -> Option<&[u8]> {
    let trimmed = trim_ascii(line);
    (trimmed.len() >= 2 && trimmed.first() == Some(&b'[') && trimmed.last() == Some(&b']'))
        .then(|| &trimmed[1..trimmed.len() - 1])
}

fn key_matches(line: &[u8], key: &str) -> bool {
    let Some(separator) = line.iter().position(|byte| *byte == b'=') else {
        return false;
    };
    trim_ascii(&line[..separator]).eq_ignore_ascii_case(key.as_bytes())
}

fn replace_value(line: &[u8], value: u32) -> Vec<u8> {
    let separator = line
        .iter()
        .position(|byte| *byte == b'=')
        .expect("key_matches verified the separator");
    let prefix = &line[..=separator];
    let remainder = &line[separator + 1..];
    let comment_start = remainder
        .iter()
        .position(|byte| *byte == b';' || *byte == b'#')
        .unwrap_or(remainder.len());
    let value_and_spacing = &remainder[..comment_start];
    let leading_spaces = value_and_spacing
        .iter()
        .take_while(|byte| byte.is_ascii_whitespace())
        .count();
    let trailing_spaces = value_and_spacing
        .iter()
        .rev()
        .take_while(|byte| byte.is_ascii_whitespace())
        .count();
    let middle_end = value_and_spacing.len().saturating_sub(trailing_spaces);

    let mut output = Vec::with_capacity(line.len() + 10);
    output.extend_from_slice(prefix);
    output.extend_from_slice(&value_and_spacing[..leading_spaces]);
    output.extend_from_slice(value.to_string().as_bytes());
    output.extend_from_slice(&value_and_spacing[middle_end..]);
    output.extend_from_slice(&remainder[comment_start..]);
    output
}

fn append_line_ending(output: &mut Vec<u8>, original_line: &[u8]) {
    if original_line.ends_with(b"\r\n") {
        output.extend_from_slice(b"\r\n");
    } else if original_line.ends_with(b"\n") {
        output.push(b'\n');
    }
}

fn append_missing_keys(
    output: &mut Vec<u8>,
    resolution: ResolutionSettings<'_>,
    found_width: bool,
    found_height: bool,
    newline: &[u8],
) {
    ensure_line_break(output, newline);
    if !found_width {
        append_key(output, resolution.width_key, resolution.width, newline);
    }
    if !found_height {
        append_key(output, resolution.height_key, resolution.height, newline);
    }
}

fn append_key(output: &mut Vec<u8>, key: &str, value: u32, newline: &[u8]) {
    output.extend_from_slice(key.as_bytes());
    output.push(b'=');
    output.extend_from_slice(value.to_string().as_bytes());
    output.extend_from_slice(newline);
}

fn ensure_line_break(output: &mut Vec<u8>, newline: &[u8]) {
    if !output.is_empty() && !output.ends_with(b"\n") {
        output.extend_from_slice(newline);
    }
}

fn preferred_newline(contents: &[u8]) -> &'static [u8] {
    if contents.windows(2).any(|window| window == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    }
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

/// Updates a preferences file and creates its `.bak` backup on the first
/// successful change.
///
/// If the updated bytes are identical to the existing contents, the file is
/// left untouched and no backup is created. Existing backups are never
/// overwritten.
///
/// # Errors
///
/// Returns an error if the file cannot be read, the requested resolution is
/// invalid, the backup cannot be created, or the updated file cannot be
/// written.
pub fn update_file(
    path: &Path,
    section_name: &str,
    width_key: &str,
    height_key: &str,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let contents = fs::read(path)
        .map_err(|error| format!("Cannot read preferences file {}: {error}", path.display()))?;
    let updated = update_resolution(
        &contents,
        section_name,
        width_key,
        height_key,
        width,
        height,
    )?;

    if updated == contents {
        return Ok(());
    }

    let backup = backup_path(path);
    if !backup.exists() {
        fs::copy(path, &backup).map_err(|error| {
            format!(
                "Cannot create the one-time backup {}: {error}",
                backup.display()
            )
        })?;
    }

    let temporary = temporary_path(path);
    if let Err(error) = fs::write(&temporary, updated) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "Cannot write temporary preferences file {}: {error}",
            temporary.display()
        ));
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "Cannot safely replace preferences file {}: {error}",
            path.display()
        ));
    }

    Ok(())
}

/// Returns the backup path formed by appending `.bak` to the file name.
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak");
    PathBuf::from(name)
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_display_resolution_and_preserves_comments_and_other_values() {
        let input = b"; keep me\r\n[Display]\r\niSize W=1280 ; width note\r\niSize H=720\r\n[General]\r\nbAlwaysActive=1\r\n";

        let output = update_resolution(input, "Display", "iSize W", "iSize H", 3840, 2160)
            .expect("valid input should update");

        assert_eq!(
            output,
            b"; keep me\r\n[Display]\r\niSize W=3840 ; width note\r\niSize H=2160\r\n[General]\r\nbAlwaysActive=1\r\n"
        );
    }

    #[test]
    fn adds_missing_resolution_keys_to_existing_display_section() {
        let input = b"[General]\nfoo=bar\n[Display]\nbFull Screen=1\n";

        let output = update_resolution(input, "Display", "iSize W", "iSize H", 1920, 1080)
            .expect("valid input should update");

        assert_eq!(
            output,
            b"[General]\nfoo=bar\n[Display]\nbFull Screen=1\niSize W=1920\niSize H=1080\n"
        );
    }

    #[test]
    fn creates_display_section_when_missing() {
        let output =
            update_resolution(b"[General]\nfoo=bar", "Display", "iSize W", "iSize H", 1, 2)
                .expect("valid input should update");

        assert_eq!(
            output,
            b"[General]\nfoo=bar\n[Display]\niSize W=1\niSize H=2\n"
        );
    }

    #[test]
    fn rejects_zero_resolution() {
        assert!(update_resolution(b"", "Display", "iSize W", "iSize H", 0, 720).is_err());
    }

    #[test]
    fn backup_path_is_a_sibling_suffix() {
        assert_eq!(
            backup_path(Path::new("SkyrimPrefs.ini")),
            PathBuf::from("SkyrimPrefs.ini.bak")
        );
    }

    #[test]
    fn file_update_creates_a_single_backup_and_preserves_it_on_later_runs() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "bethesda-resolution-changer-ini-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("temporary directory should be created");
        let path = directory.join("prefs.ini");
        let original = b"[Display]\niSize W=1280\niSize H=720\n";
        fs::write(&path, original).expect("preferences file should be created");

        update_file(&path, "Display", "iSize W", "iSize H", 1920, 1080)
            .expect("first update should succeed");
        let backup = backup_path(&path);
        assert_eq!(fs::read(&backup).expect("backup should exist"), original);

        fs::write(&path, b"[Display]\niSize W=1920\niSize H=1080\n")
            .expect("test file should be changed");
        update_file(&path, "Display", "iSize W", "iSize H", 2560, 1440)
            .expect("second update should succeed");
        assert_eq!(fs::read(&backup).expect("backup should remain"), original);
        assert_eq!(
            fs::read(&path).expect("preferences file should remain"),
            b"[Display]\niSize W=2560\niSize H=1440\n"
        );

        fs::remove_dir_all(directory).expect("test files should be removed");
    }
}
