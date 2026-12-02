use std::mem::size_of;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW,
    COLOR_WINDOWFRAME, COLOR_WINDOWTEXT, CreateSolidBrush, DeleteObject, GetSysColor, HBRUSH,
};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};

pub(super) struct Theme {
    pub(super) dark: bool,
    pub(super) input: u32,
    pub(super) button: u32,
    pub(super) border: u32,
    pub(super) text: u32,
    pub(super) muted: u32,
    pub(super) accent: u32,
    pub(super) accent_text: u32,
    pub(super) success: u32,
    pub(super) warning: u32,
    pub(super) error: u32,
    pub(super) window_brush: HBRUSH,
    pub(super) sidebar_brush: HBRUSH,
    pub(super) input_brush: HBRUSH,
}

impl Theme {
    pub(super) fn load() -> Result<Self, String> {
        let high_contrast = high_contrast_enabled();
        let dark = if high_contrast {
            false
        } else {
            crate::platform::windows::preferred_dark_mode()?.unwrap_or(false)
        };
        if dark && !high_contrast {
            Self::dark()
        } else {
            Self::system()
        }
    }

    pub(super) fn system() -> Result<Self, String> {
        let highlight = color(COLOR_HIGHLIGHT);
        Self::from_colors(
            false,
            color(COLOR_WINDOW),
            color(COLOR_BTNFACE),
            color(COLOR_WINDOW),
            color(COLOR_BTNFACE),
            color(COLOR_WINDOWFRAME),
            color(COLOR_WINDOWTEXT),
            color(COLOR_GRAYTEXT),
            highlight,
            color(COLOR_HIGHLIGHTTEXT),
            rgb(34, 128, 69),
            rgb(148, 88, 0),
            rgb(170, 45, 45),
        )
    }

    fn dark() -> Result<Self, String> {
        Self::from_colors(
            true,
            rgb(30, 30, 30),
            rgb(24, 24, 24),
            rgb(38, 38, 38),
            rgb(48, 48, 48),
            rgb(75, 75, 75),
            rgb(242, 242, 242),
            rgb(180, 180, 180),
            color(COLOR_HIGHLIGHT),
            rgb(255, 255, 255),
            rgb(111, 204, 132),
            rgb(238, 191, 102),
            rgb(255, 131, 117),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_colors(
        dark: bool,
        window: u32,
        sidebar: u32,
        input: u32,
        button: u32,
        border: u32,
        text: u32,
        muted: u32,
        accent: u32,
        accent_text: u32,
        success: u32,
        warning: u32,
        error: u32,
    ) -> Result<Self, String> {
        let window_brush = unsafe { CreateSolidBrush(window) };
        if window_brush.is_null() {
            return Err("Windows could not create the window background.".to_owned());
        }
        let sidebar_brush = unsafe { CreateSolidBrush(sidebar) };
        if sidebar_brush.is_null() {
            unsafe {
                DeleteObject(window_brush as _);
            }
            return Err("Windows could not create the sidebar background.".to_owned());
        }
        let input_brush = unsafe { CreateSolidBrush(input) };
        if input_brush.is_null() {
            unsafe {
                DeleteObject(window_brush as _);
                DeleteObject(sidebar_brush as _);
            }
            return Err("Windows could not create the input background.".to_owned());
        }

        Ok(Self {
            dark,
            input,
            button,
            border,
            text,
            muted,
            accent,
            accent_text,
            success,
            warning,
            error,
            window_brush,
            sidebar_brush,
            input_brush,
        })
    }
}

impl Drop for Theme {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.window_brush as _);
            DeleteObject(self.sidebar_brush as _);
            DeleteObject(self.input_brush as _);
        }
    }
}

pub(super) fn set_dark_title_bar(hwnd: HWND, dark: bool) -> Result<(), String> {
    let value = i32::from(dark);
    for attribute in [20, 19] {
        let result = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute,
                (&value as *const i32).cast(),
                size_of::<i32>() as u32,
            )
        };
        if result == 0 {
            return Ok(());
        }
    }
    Err("Windows could not apply the system appearance to the title bar.".to_owned())
}

fn high_contrast_enabled() -> bool {
    let mut settings = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size_of::<HIGHCONTRASTW>() as u32,
            (&mut settings as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && settings.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

fn color(index: i32) -> u32 {
    unsafe { GetSysColor(index) }
}

const fn rgb(red: u8, green: u8, blue: u8) -> u32 {
    red as u32 | ((green as u32) << 8) | ((blue as u32) << 16)
}
