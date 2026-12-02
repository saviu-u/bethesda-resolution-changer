//! Windows-specific access to user folders and display dimensions.
use std::ffi::c_void;
use std::path::PathBuf;

const CSIDL_PERSONAL: i32 = 0x0005;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetFolderPathW(
        window: *mut c_void,
        folder: i32,
        token: *mut c_void,
        flags: u32,
        path: *mut u16,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetSystemMetrics(index: i32) -> i32;
    fn SetProcessDPIAware() -> i32;
}

/// Returns the current Windows user's Documents directory.
///
/// # Errors
///
/// Returns an error if the Windows shell API fails or provides an empty path.
pub fn documents_directory() -> Result<PathBuf, String> {
    let mut buffer = [0_u16; 260];
    let result = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            CSIDL_PERSONAL,
            std::ptr::null_mut(),
            0,
            buffer.as_mut_ptr(),
        )
    };
    if result < 0 {
        return Err(format!(
            "Windows could not locate the Documents folder (HRESULT {result:#x})."
        ));
    }

    let length = buffer
        .iter()
        .position(|character| *character == 0)
        .unwrap_or(buffer.len());
    if length == 0 {
        return Err("Windows returned an empty Documents folder path.".to_owned());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

/// Returns the primary display dimensions in physical pixels.
///
/// The process is marked DPI-aware before querying the Windows display metrics.
///
/// # Errors
///
/// Returns an error if Windows reports non-positive display dimensions.
pub fn primary_screen_size() -> Result<(u32, u32), String> {
    unsafe {
        SetProcessDPIAware();
    }
    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    if width <= 0 || height <= 0 {
        return Err("Windows could not determine the primary display resolution.".to_owned());
    }
    Ok((width as u32, height as u32))
}
