//! Native Win32 window, controls, and CPU-painted setup stepper.
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{GlobalFree, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_WINDOW, CreateFontW, CreatePen,
    CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject, DrawFocusRect, DrawTextW,
    Ellipse, EndPaint, FF_DONTCARE, FW_BOLD, FW_NORMAL, FillRect, GetSysColorBrush, HDC, HFONT,
    LineTo, MoveToEx, OUT_DEFAULT_PRECIS, PS_SOLID, RoundRect, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, TRANSPARENT, UpdateWindow,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::SystemServices::{SS_LEFT, SS_NOPREFIX, SS_PATHELLIPSIS};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::state::{Page, SetupWizard};
use super::theme::{self, Theme};
use crate::config::SetupStep;
use crate::detection::{LaunchCandidate, TargetKind, include_selected_candidate};

const CLASS_NAME: &str = "BethesdaResolutionChangerSetup";
const WINDOW_TITLE: &str = "Bethesda Resolution Changer";
const CLIENT_WIDTH: i32 = 940;
const CLIENT_HEIGHT: i32 = 620;
const SIDEBAR_WIDTH: i32 = 240;
const CONTENT_X: i32 = 272;
const CONTENT_WIDTH: i32 = 632;
const STEP_CONTROL_BASE: u16 = 500;
const ID_STATUS: u16 = 600;
const ID_GAME_LIST: u16 = 601;
const ID_TARGET_LIST: u16 = 602;
const ID_GAME_NAME: u16 = 603;
const ID_GAME_DIRECTORY: u16 = 604;
const ID_INI_PATH: u16 = 605;
const ID_SETTINGS_STATUS: u16 = 607;
const ID_TARGET_PATH: u16 = 608;
const ID_GAME_CONTINUE: u16 = 620;
const ID_GAME_MANUAL: u16 = 621;
const ID_GAME_CUSTOM: u16 = 622;
const ID_GAME_BACK_CUSTOM: u16 = 623;
const ID_PREFERENCES_BROWSE_GAME: u16 = 630;
const ID_PREFERENCES_BROWSE_INI: u16 = 631;
const ID_SETTINGS_CHECK_AGAIN: u16 = 632;
const ID_TARGET_BROWSE: u16 = 640;
const ID_RESUME: u16 = 650;
const ID_START_OVER: u16 = 651;
const ID_BACK: u16 = 660;
const ID_NEXT: u16 = 661;
const ID_SAVE: u16 = 662;
const ID_SAVE_ONLY: u16 = 663;
const ID_COPY_TARGET: u16 = 670;
const ID_COPY_INI: u16 = 671;
const TIMER_SETTINGS_FILE: usize = 1;
const CONTROL_HEIGHT: i32 = 27;

#[derive(Clone, Copy)]
struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Bounds {
    const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

pub(super) fn run(wizard: SetupWizard) -> Result<Option<super::state::SetupCompletion>, String> {
    let instance = unsafe { GetModuleHandleW(null()) };
    if instance.is_null() {
        return Err("Windows could not load the application instance.".to_owned());
    }

    let mut state = WindowState::new(wizard, instance)?;
    let class_name = wide(CLASS_NAME);
    let icon = unsafe {
        LoadImageW(
            instance,
            resource_ordinal(1),
            windows_sys::Win32::UI::WindowsAndMessaging::IMAGE_ICON,
            32,
            32,
            windows_sys::Win32::UI::WindowsAndMessaging::LR_DEFAULTSIZE
                | windows_sys::Win32::UI::WindowsAndMessaging::LR_SHARED,
        )
    };
    if icon.is_null() {
        return Err("The application icon could not be loaded from its resources.".to_owned());
    }
    let window_class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hIcon: icon as _,
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
        lpszClassName: class_name.as_ptr(),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&window_class) } == 0 {
        return Err("Windows could not register the setup window.".to_owned());
    }

    let mut client = RECT {
        left: 0,
        top: 0,
        right: CLIENT_WIDTH,
        bottom: CLIENT_HEIGHT,
    };
    let style = (WS_OVERLAPPEDWINDOW & !(WS_THICKFRAME | WS_MAXIMIZEBOX)) | WS_CAPTION | WS_SYSMENU;
    if unsafe { AdjustWindowRectEx(&mut client, style, 0, 0) } == 0 {
        return Err("Windows could not size the setup window.".to_owned());
    }

    let title = wide(WINDOW_TITLE);
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            client.right - client.left,
            client.bottom - client.top,
            null_mut(),
            null_mut(),
            instance,
            (&mut state as *mut WindowState).cast::<c_void>(),
        )
    };
    if hwnd.is_null() {
        return Err("Windows could not create the setup window.".to_owned());
    }
    if unsafe { SetWindowTextW(hwnd, title.as_ptr()) } == 0 {
        unsafe {
            DestroyWindow(hwnd);
        }
        return Err("Windows could not set the setup-window title.".to_owned());
    }
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon as isize);
        ShowWindow(hwnd, windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW);
        UpdateWindow(hwnd);
    }
    state.apply_appearance(hwnd);

    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result == 0 {
            break;
        }
        if result == -1 {
            return Err("Windows could not read setup-window messages.".to_owned());
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    if let Some(error) = state.fatal_error.take() {
        return Err(error);
    }
    Ok(state.wizard.output.take())
}

struct WindowState {
    wizard: SetupWizard,
    instance: HINSTANCE,
    theme: Theme,
    font: HFONT,
    controls: Vec<HWND>,
    game_list: HWND,
    target_list: HWND,
    game_name_edit: HWND,
    target_path_display: HWND,
    ini_path_display: HWND,
    game_options: Vec<super::state::GameOption>,
    target_candidates: Vec<LaunchCandidate>,
    selected_game_index: Option<usize>,
    selected_target_index: Option<usize>,
    status_is_error: bool,
    settings_file_found: bool,
    fatal_error: Option<String>,
}

impl WindowState {
    fn new(mut wizard: SetupWizard, instance: HINSTANCE) -> Result<Self, String> {
        let theme = match Theme::load() {
            Ok(theme) => theme,
            Err(error) => {
                wizard.set_status(format!(
                    "Windows appearance could not be read: {error}. Using standard system colors."
                ));
                Theme::system()?
            }
        };
        let face = wide("Segoe UI");
        let font = unsafe {
            CreateFontW(
                -16,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_DONTCARE) as u32,
                face.as_ptr(),
            )
        };
        if font.is_null() {
            return Err("Windows could not create the application font.".to_owned());
        }
        Ok(Self {
            wizard,
            instance,
            theme,
            font,
            controls: Vec::new(),
            game_list: null_mut(),
            target_list: null_mut(),
            game_name_edit: null_mut(),
            target_path_display: null_mut(),
            ini_path_display: null_mut(),
            game_options: Vec::new(),
            target_candidates: Vec::new(),
            selected_game_index: None,
            selected_target_index: None,
            status_is_error: false,
            settings_file_found: false,
            fatal_error: None,
        })
    }

    fn apply_appearance(&mut self, hwnd: HWND) {
        if let Err(error) = theme::set_dark_title_bar(hwnd, self.theme.dark) {
            self.wizard.set_status(format!(
                "{error} The window content still follows Windows colors."
            ));
            self.rebuild_or_fail(hwnd);
        }
    }

    fn rebuild_controls(&mut self, hwnd: HWND) -> Result<(), String> {
        for control in self.controls.drain(..) {
            unsafe {
                DestroyWindow(control);
            }
        }
        self.game_list = null_mut();
        self.target_list = null_mut();
        self.game_name_edit = null_mut();
        self.target_path_display = null_mut();
        self.ini_path_display = null_mut();
        self.game_options.clear();
        self.target_candidates.clear();
        self.selected_game_index = None;
        self.selected_target_index = None;

        self.create_step_buttons(hwnd)?;
        if self.wizard.resume_session {
            self.create_resume_page(hwnd)?;
        } else {
            match self.wizard.current_page() {
                Page::Game => self.create_game_page(hwnd)?,
                Page::SettingsFile => self.create_settings_file_page(hwnd)?,
                Page::LaunchTarget => self.create_target_page(hwnd)?,
                Page::Review => self.create_review_page(hwnd)?,
            }
        }
        self.create_status(hwnd)?;
        self.update_action_enabled();
        Ok(())
    }

    fn create_step_buttons(&mut self, parent: HWND) -> Result<(), String> {
        for (index, page) in Page::ALL.into_iter().enumerate() {
            let id = STEP_CONTROL_BASE + index as u16;
            let button = self.create_control(
                parent,
                "BUTTON",
                page.title(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                Bounds::new(16, 190 + index as i32 * 67, SIDEBAR_WIDTH - 30, 54),
                id,
            )?;
            unsafe {
                EnableWindow(
                    button,
                    i32::from(!self.wizard.resume_session && self.wizard.can_visit(page)),
                );
            }
        }
        Ok(())
    }

    fn create_resume_page(&mut self, parent: HWND) -> Result<(), String> {
        self.create_label(
            parent,
            "An unfinished setup was found.",
            CONTENT_X,
            145,
            CONTENT_WIDTH,
            32,
        )?;
        self.create_label(
            parent,
            "Your progress was saved. Resume where you left off, or discard the temporary session and start over.",
            CONTENT_X,
            188,
            CONTENT_WIDTH - 20,
            58,
        )?;
        self.create_button(parent, "Resume setup", ID_RESUME, CONTENT_X, 285, 170)?;
        self.create_button(
            parent,
            "Start over",
            ID_START_OVER,
            CONTENT_X + 186,
            285,
            170,
        )?;
        Ok(())
    }

    fn create_game_page(&mut self, parent: HWND) -> Result<(), String> {
        match self.wizard.session.step {
            SetupStep::DetectedGame => {
                let profile_name = self.wizard.selected_profile().map_or_else(
                    || "Detected game".to_owned(),
                    |profile| profile.name.clone(),
                );
                self.create_label(parent, "Detected game", CONTENT_X, 145, CONTENT_WIDTH, 22)?;
                self.create_edit(
                    parent,
                    &profile_name,
                    Bounds::new(CONTENT_X, 170, CONTENT_WIDTH - 18, CONTROL_HEIGHT),
                    ID_GAME_NAME,
                    true,
                )?;
                self.create_game_directory_row(parent, 222)?;
                self.create_label(
                    parent,
                    "This folder is used to find the game's launcher and launch options.",
                    CONTENT_X,
                    282,
                    CONTENT_WIDTH - 18,
                    36,
                )?;
                self.create_button(parent, "Continue", ID_GAME_CONTINUE, CONTENT_X, 329, 140)?;
                self.create_button(
                    parent,
                    "Choose another game",
                    ID_GAME_MANUAL,
                    CONTENT_X + 156,
                    329,
                    190,
                )?;
            }
            SetupStep::ManualEntry | SetupStep::ChooseProfile => {
                if self.wizard.is_custom_game_selected() {
                    self.create_label(parent, "Custom game", CONTENT_X, 145, CONTENT_WIDTH, 24)?;
                    self.create_label(parent, "Game name", CONTENT_X, 180, 160, 22)?;
                    let name = self.wizard.custom_game_name.clone();
                    self.game_name_edit = self.create_edit(
                        parent,
                        &name,
                        Bounds::new(CONTENT_X, 204, CONTENT_WIDTH - 18, CONTROL_HEIGHT),
                        ID_GAME_NAME,
                        false,
                    )?;
                    self.create_game_directory_row(parent, 250)?;
                    self.create_label(
                        parent,
                        "Choose the folder containing the game executable.",
                        CONTENT_X,
                        309,
                        CONTENT_WIDTH - 18,
                        34,
                    )?;
                    self.create_button(parent, "Continue", ID_GAME_CONTINUE, CONTENT_X, 352, 140)?;
                    self.create_button(
                        parent,
                        "Choose a supported game",
                        ID_GAME_BACK_CUSTOM,
                        CONTENT_X + 156,
                        352,
                        210,
                    )?;
                    return Ok(());
                }

                let detected_only =
                    !self.wizard.session.manual_mode && self.wizard.detected_games.len() > 1;
                let heading = if detected_only {
                    "More than one supported game was found."
                } else if self.wizard.detected_games.is_empty() {
                    "No supported game was detected. Choose a profile to continue."
                } else {
                    "Choose a known game profile, or configure a custom game."
                };
                self.create_label(parent, heading, CONTENT_X, 143, CONTENT_WIDTH, 32)?;
                let options = self.wizard.game_options();
                let list = self.create_control(
                    parent,
                    "LISTBOX",
                    "",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32,
                    Bounds::new(CONTENT_X, 184, CONTENT_WIDTH - 18, 184),
                    ID_GAME_LIST,
                )?;
                for (index, option) in options.iter().enumerate() {
                    let label = if option.detected {
                        format!("{}  (detected)", option.label)
                    } else {
                        option.label.clone()
                    };
                    let label = wide(&label);
                    unsafe {
                        SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as isize);
                    }
                    if self.wizard.session.selected_profile_id.as_deref()
                        == Some(option.profile_id.as_str())
                    {
                        self.selected_game_index = Some(index);
                    }
                }
                if self.selected_game_index.is_none() {
                    self.selected_game_index = options.iter().position(|option| option.detected);
                }
                self.game_options = options;
                self.game_list = list;
                if let Some(index) = self.selected_game_index {
                    unsafe {
                        SendMessageW(list, LB_SETCURSEL, index, 0);
                    }
                }
                self.create_game_directory_row(parent, 384)?;
                let continue_button =
                    self.create_button(parent, "Continue", ID_GAME_CONTINUE, CONTENT_X, 440, 140)?;
                unsafe {
                    EnableWindow(
                        continue_button,
                        i32::from(self.selected_game_index.is_some()),
                    );
                }
                if detected_only {
                    self.create_button(
                        parent,
                        "Use all profiles",
                        ID_GAME_MANUAL,
                        CONTENT_X + 156,
                        440,
                        170,
                    )?;
                } else {
                    self.create_button(
                        parent,
                        "Custom game",
                        ID_GAME_CUSTOM,
                        CONTENT_X + 156,
                        440,
                        170,
                    )?;
                }
            }
            SetupStep::SelectPaths | SetupStep::SelectTarget | SetupStep::Review => {
                self.wizard.visit(Page::Game);
                return self.create_game_page(parent);
            }
        }
        Ok(())
    }

    fn create_game_directory_row(&mut self, parent: HWND, y: i32) -> Result<(), String> {
        self.create_label(parent, "Game installation folder", CONTENT_X, y, 280, 22)?;
        let game_directory = self.wizard.session.game_directory.display().to_string();
        self.create_edit(
            parent,
            &game_directory,
            Bounds::new(CONTENT_X, y + 24, CONTENT_WIDTH - 144, CONTROL_HEIGHT),
            ID_GAME_DIRECTORY,
            true,
        )?;
        self.create_button(
            parent,
            "Browse...",
            ID_PREFERENCES_BROWSE_GAME,
            CONTENT_X + CONTENT_WIDTH - 132,
            y + 24,
            114,
        )?;
        Ok(())
    }

    fn create_settings_file_page(&mut self, parent: HWND) -> Result<(), String> {
        let profile = self.wizard.selected_profile();
        let preferences = self
            .wizard
            .session
            .preferences_ini
            .as_ref()
            .map_or_else(String::new, |path| path.display().to_string());
        self.create_label(
            parent,
            if profile.is_some() {
                "Expected settings file"
            } else {
                "Settings file"
            },
            CONTENT_X,
            142,
            280,
            22,
        )?;
        self.create_edit(
            parent,
            &preferences,
            Bounds::new(CONTENT_X, 166, CONTENT_WIDTH - 144, CONTROL_HEIGHT),
            ID_INI_PATH,
            true,
        )?;
        self.create_button(
            parent,
            "Browse...",
            ID_PREFERENCES_BROWSE_INI,
            CONTENT_X + CONTENT_WIDTH - 132,
            166,
            114,
        )?;

        let preferences_exists = self.wizard.settings_file_exists();
        self.settings_file_found = preferences_exists;
        let status_text = if preferences_exists {
            "Settings file found. You can continue."
        } else if self.wizard.session.preferences_ini.is_some() {
            "Settings file not found yet."
        } else {
            "Choose an existing settings file."
        };
        self.create_control(
            parent,
            "STATIC",
            status_text,
            WS_CHILD | WS_VISIBLE,
            Bounds::new(CONTENT_X, 205, CONTENT_WIDTH - 18, 26),
            ID_SETTINGS_STATUS,
        )?;

        let instructions = if self.wizard.selected_profile().is_some() {
            "If missing, open the game or its launcher normally to create this file. This page checks automatically; choose Check again to refresh now."
        } else {
            "Choose an existing settings file for this custom game. This page checks automatically; choose Check again to refresh now."
        };
        self.create_label(parent, instructions, CONTENT_X, 242, CONTENT_WIDTH - 18, 48)?;
        let check_button = self.create_button(
            parent,
            "Check again",
            ID_SETTINGS_CHECK_AGAIN,
            CONTENT_X,
            306,
            150,
        )?;
        unsafe {
            EnableWindow(
                check_button,
                i32::from(!self.settings_file_found && !preferences.is_empty()),
            );
        }

        self.create_button(parent, "Back", ID_BACK, CONTENT_X, 557, 112)?;
        let next = self.create_button(parent, "Next", ID_NEXT, CONTENT_X + 476, 557, 130)?;
        unsafe {
            EnableWindow(
                next,
                i32::from(self.wizard.page_is_complete(Page::SettingsFile)),
            );
        }
        Ok(())
    }

    fn create_target_page(&mut self, parent: HWND) -> Result<(), String> {
        self.create_label(
            parent,
            "When there are multiple launch options, choose the one you want. The app will not guess.",
            CONTENT_X,
            140,
            CONTENT_WIDTH - 18,
            48,
        )?;
        let candidates = match self.wizard.target_candidates() {
            Ok(candidates) => candidates,
            Err(error) => {
                self.wizard.set_error(error);
                Vec::new()
            }
        };
        let selected_candidate = self
            .wizard
            .session
            .target_executable
            .as_ref()
            .zip(self.wizard.session.target_kind.as_ref())
            .map(|(path, kind)| LaunchCandidate {
                path: path.clone(),
                kind: kind.clone(),
            });
        self.target_candidates = include_selected_candidate(candidates, selected_candidate);
        let rows = self.target_rows();
        if rows.is_empty() {
            self.create_label(
                parent,
                "No launch executable was detected. Browse to choose one manually.",
                CONTENT_X,
                207,
                CONTENT_WIDTH - 18,
                42,
            )?;
        } else {
            let list = self.create_control(
                parent,
                "LISTBOX",
                "",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32,
                Bounds::new(CONTENT_X, 198, CONTENT_WIDTH - 18, 230),
                ID_TARGET_LIST,
            )?;
            for label in &rows {
                let label = wide(label);
                unsafe {
                    SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as isize);
                }
            }
            self.target_list = list;
            if let Some(index) = self.selected_target_index {
                unsafe {
                    SendMessageW(list, LB_SETCURSEL, index, 0);
                }
            }
        }
        self.create_button(
            parent,
            "Browse for executable...",
            ID_TARGET_BROWSE,
            CONTENT_X,
            447,
            230,
        )?;
        self.create_button(parent, "Back", ID_BACK, CONTENT_X, 557, 112)?;
        let next = self.create_button(parent, "Next", ID_NEXT, CONTENT_X + 476, 557, 130)?;
        unsafe {
            EnableWindow(
                next,
                i32::from(self.wizard.page_is_complete(Page::LaunchTarget)),
            );
        }
        Ok(())
    }

    fn target_rows(&mut self) -> Vec<String> {
        self.selected_target_index = None;
        let rows: Vec<String> = self
            .target_candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| {
                if self.wizard.session.target_executable.as_deref()
                    == Some(candidate.path.as_path())
                    && self.wizard.session.target_kind.as_ref() == Some(&candidate.kind)
                {
                    self.selected_target_index = Some(index);
                }
                let label = match &candidate.kind {
                    TargetKind::ScriptExtender(name) => format!("{name} script extender"),
                    _ => candidate.kind.label(),
                };
                let executable = candidate
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Executable");
                format!("{label}  -  {executable}")
            })
            .collect();
        if self.selected_target_index.is_none() && !rows.is_empty() {
            self.selected_target_index = Some(0);
        }
        rows
    }

    fn create_review_page(&mut self, parent: HWND) -> Result<(), String> {
        self.create_label(parent, "Game", CONTENT_X, 145, 180, 22)?;
        let game_name = self
            .wizard
            .session
            .game_name
            .clone()
            .unwrap_or_else(|| "Custom game".to_owned());
        self.create_control(
            parent,
            "STATIC",
            &game_name,
            WS_CHILD | WS_VISIBLE | SS_LEFT | SS_NOPREFIX,
            Bounds::new(CONTENT_X, 168, CONTENT_WIDTH - 18, 30),
            ID_GAME_NAME,
        )?;
        self.create_label(parent, "Launch target", CONTENT_X, 220, 180, 22)?;
        let target_path = self.wizard.session.target_executable.as_ref().map_or_else(
            || "Not selected".to_owned(),
            |path| path.display().to_string(),
        );
        self.target_path_display = self.create_control(
            parent,
            "STATIC",
            &target_path,
            WS_CHILD | WS_VISIBLE | SS_LEFT | SS_NOPREFIX | SS_PATHELLIPSIS,
            Bounds::new(CONTENT_X, 246, CONTENT_WIDTH - 112, 26),
            ID_TARGET_PATH,
        )?;
        self.create_button(
            parent,
            "Copy",
            ID_COPY_TARGET,
            CONTENT_X + CONTENT_WIDTH - 82,
            243,
            82,
        )?;
        self.create_label(parent, "Settings file", CONTENT_X, 305, 180, 22)?;
        let ini_path = self.wizard.session.preferences_ini.as_ref().map_or_else(
            || "Not selected".to_owned(),
            |path| path.display().to_string(),
        );
        self.ini_path_display = self.create_control(
            parent,
            "STATIC",
            &ini_path,
            WS_CHILD | WS_VISIBLE | SS_LEFT | SS_NOPREFIX | SS_PATHELLIPSIS,
            Bounds::new(CONTENT_X, 331, CONTENT_WIDTH - 112, 26),
            ID_INI_PATH,
        )?;
        self.create_button(
            parent,
            "Copy",
            ID_COPY_INI,
            CONTENT_X + CONTENT_WIDTH - 82,
            328,
            82,
        )?;
        self.create_label(
            parent,
            "Save keeps your choices for next time. Save and Launch updates the resolution and starts the selected target now.",
            CONTENT_X,
            402,
            CONTENT_WIDTH - 18,
            48,
        )?;
        self.create_button(parent, "Back", ID_BACK, CONTENT_X, 557, 112)?;
        self.create_button(
            parent,
            "Save and Launch",
            ID_SAVE,
            CONTENT_X + 424,
            557,
            208,
        )?;
        self.create_button(parent, "Save", ID_SAVE_ONLY, CONTENT_X + 260, 557, 154)?;
        Ok(())
    }

    fn create_status(&mut self, parent: HWND) -> Result<(), String> {
        if self.wizard.current_page() == Page::SettingsFile && self.wizard.error.is_none() {
            return Ok(());
        }
        let (text, is_error) = if let Some(error) = self.wizard.error.as_ref() {
            (error.clone(), true)
        } else if let Some(status) = self.wizard.status.as_ref() {
            (status.clone(), false)
        } else {
            return Ok(());
        };
        self.status_is_error = is_error;
        self.create_control(
            parent,
            "STATIC",
            &text,
            WS_CHILD | WS_VISIBLE,
            Bounds::new(CONTENT_X, 508, CONTENT_WIDTH - 18, 44),
            ID_STATUS,
        )?;
        Ok(())
    }

    fn create_label(
        &mut self,
        parent: HWND,
        text: &str,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<HWND, String> {
        self.create_control(
            parent,
            "STATIC",
            text,
            WS_CHILD | WS_VISIBLE,
            Bounds::new(x, y, width, height),
            0,
        )
    }

    fn create_button(
        &mut self,
        parent: HWND,
        text: &str,
        id: u16,
        x: i32,
        y: i32,
        width: i32,
    ) -> Result<HWND, String> {
        self.create_control(
            parent,
            "BUTTON",
            text,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
            Bounds::new(x, y, width, CONTROL_HEIGHT),
            id,
        )
    }

    fn create_edit(
        &mut self,
        parent: HWND,
        text: &str,
        bounds: Bounds,
        id: u16,
        read_only: bool,
    ) -> Result<HWND, String> {
        let mut style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32;
        if read_only {
            style |= ES_READONLY as u32;
        }
        self.create_control(parent, "EDIT", text, style, bounds, id)
    }

    fn create_control(
        &mut self,
        parent: HWND,
        class: &str,
        text: &str,
        style: u32,
        bounds: Bounds,
        id: u16,
    ) -> Result<HWND, String> {
        let class_name = class;
        let class = wide(class_name);
        let text = wide(text);
        let control = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                text.as_ptr(),
                style,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                parent,
                id as usize as _,
                self.instance,
                null(),
            )
        };
        if control.is_null() {
            return Err(format!(
                "Windows could not create the {class_name} control."
            ));
        }
        unsafe {
            SendMessageW(
                control,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                self.font as usize,
                1,
            );
        }
        self.controls.push(control);
        Ok(control)
    }

    fn sync_inputs(&mut self) {
        if !self.game_name_edit.is_null() {
            self.wizard
                .update_custom_game_name(window_text(self.game_name_edit));
        }
    }

    fn handle_command(&mut self, hwnd: HWND, id: u16, notification: u16) {
        if id == ID_GAME_LIST && notification == LBN_SELCHANGE as u16 {
            let index = unsafe { SendMessageW(self.game_list, LB_GETCURSEL, 0, 0) };
            self.selected_game_index = usize::try_from(index).ok();
            self.update_action_enabled();
            return;
        }
        if id == ID_TARGET_LIST && notification == LBN_SELCHANGE as u16 {
            let index = unsafe { SendMessageW(self.target_list, LB_GETCURSEL, 0, 0) };
            self.selected_target_index = usize::try_from(index).ok();
            self.update_action_enabled();
            return;
        }
        if id == ID_GAME_NAME
            && notification == windows_sys::Win32::UI::WindowsAndMessaging::EN_CHANGE as u16
        {
            self.sync_inputs();
            self.update_action_enabled();
            return;
        }
        if notification != BN_CLICKED as u16 {
            return;
        }
        self.sync_inputs();
        match id {
            id if (STEP_CONTROL_BASE..STEP_CONTROL_BASE + 4).contains(&id) => {
                if let Some(page) = Page::ALL.get((id - STEP_CONTROL_BASE) as usize) {
                    self.wizard.visit(*page);
                }
            }
            ID_RESUME => self.wizard.resume_session = false,
            ID_START_OVER => self.wizard.reset_session(),
            ID_GAME_CONTINUE => self.continue_game(),
            ID_GAME_MANUAL => self.wizard.choose_manual(),
            ID_GAME_CUSTOM => self.wizard.choose_custom_game(),
            ID_GAME_BACK_CUSTOM => self.wizard.return_to_game_selection(),
            ID_PREFERENCES_BROWSE_GAME => self.wizard.browse_game_directory(),
            ID_PREFERENCES_BROWSE_INI => self.wizard.browse_ini(),
            ID_SETTINGS_CHECK_AGAIN => self.wizard.refresh_ini(),
            ID_TARGET_BROWSE => {
                let candidates = self.target_candidates.clone();
                self.wizard.browse_target(&candidates);
            }
            ID_BACK => self.go_back(),
            ID_NEXT => self.go_next(),
            ID_SAVE => self.wizard.finish_setup(true),
            ID_SAVE_ONLY => self.wizard.finish_setup(false),
            ID_COPY_TARGET => self.copy_review_value(hwnd, self.target_path_display),
            ID_COPY_INI => self.copy_review_value(hwnd, self.ini_path_display),
            _ => {}
        }

        if self.wizard.output.is_some() {
            unsafe {
                DestroyWindow(hwnd);
            }
            return;
        }
        self.update_settings_file_timer(hwnd);
        self.rebuild_or_fail(hwnd);
    }

    fn continue_game(&mut self) {
        if self.wizard.is_custom_game_selected() {
            self.wizard.advance_from_game();
            return;
        }
        if self.wizard.session.step == SetupStep::DetectedGame {
            self.wizard.continue_with_detected_game();
            return;
        }
        let Some(option) = self
            .selected_game_index
            .and_then(|index| self.game_options.get(index))
        else {
            self.wizard.set_error("Select a game before continuing.");
            return;
        };
        self.wizard
            .choose_profile(&option.profile_id, option.detected);
        if option.detected && self.wizard.session.step == SetupStep::DetectedGame {
            self.wizard.continue_with_detected_game();
        }
    }

    fn go_back(&mut self) {
        let previous = match self.wizard.current_page() {
            Page::Game => return,
            Page::SettingsFile => Page::Game,
            Page::LaunchTarget => Page::SettingsFile,
            Page::Review => Page::LaunchTarget,
        };
        self.wizard.visit(previous);
    }

    fn go_next(&mut self) {
        match self.wizard.current_page() {
            Page::Game => self.continue_game(),
            Page::SettingsFile => self.wizard.advance_from_settings_file(),
            Page::LaunchTarget => {
                if let Some(candidate) = self
                    .selected_target_index
                    .and_then(|index| self.target_candidates.get(index))
                    .cloned()
                {
                    self.wizard.select_target(candidate);
                }
                self.wizard.advance_from_target();
            }
            Page::Review => self.wizard.finish_setup(true),
        }
    }

    fn update_action_enabled(&self) {
        let next_enabled = match self.wizard.current_page() {
            Page::SettingsFile => self.wizard.page_is_complete(Page::SettingsFile),
            Page::LaunchTarget => {
                self.selected_target_index.is_some()
                    || self.wizard.page_is_complete(Page::LaunchTarget)
            }
            _ => false,
        };
        let game_continue_enabled = self.wizard.session.game_directory.is_dir()
            && (self.wizard.session.step == SetupStep::DetectedGame
                || self.wizard.is_custom_game_selected()
                || self.selected_game_index.is_some());
        for control in &self.controls {
            let id = unsafe { GetDlgCtrlID(*control) };
            if id == i32::from(ID_NEXT) {
                unsafe {
                    EnableWindow(*control, i32::from(next_enabled));
                }
            } else if id == i32::from(ID_GAME_CONTINUE) {
                unsafe {
                    EnableWindow(*control, i32::from(game_continue_enabled));
                }
            }
        }
    }

    fn update_settings_file_timer(&mut self, hwnd: HWND) {
        let should_poll = self.wizard.current_page() == Page::SettingsFile
            && self.wizard.session.preferences_ini.is_some()
            && !self.wizard.settings_file_exists();
        if should_poll {
            let timer = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(
                    hwnd,
                    TIMER_SETTINGS_FILE,
                    1000,
                    None,
                )
            };
            if timer == 0 {
                self.wizard.set_error(
                    "Windows could not monitor the settings file. Use Check again to refresh it.",
                );
            }
        } else {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, TIMER_SETTINGS_FILE);
            }
        }
    }

    fn handle_settings_file_timer(&mut self, hwnd: HWND) {
        if !self.wizard.settings_file_exists() || self.settings_file_found {
            return;
        }
        self.wizard.refresh_ini();
        self.settings_file_found = true;
        self.rebuild_or_fail(hwnd);
        self.update_settings_file_timer(hwnd);
    }

    fn copy_review_value(&mut self, hwnd: HWND, control: HWND) {
        let value = window_text(control);
        if value.is_empty() {
            self.wizard.set_error("There is no value to copy.");
            return;
        }
        match copy_to_clipboard(hwnd, &value) {
            Ok(()) => self.wizard.set_status("Copied to clipboard."),
            Err(error) => self.wizard.set_error(error),
        }
    }

    fn refresh_appearance(&mut self, hwnd: HWND) {
        match Theme::load() {
            Ok(theme) => self.theme = theme,
            Err(error) => {
                self.wizard
                    .set_error(format!("Windows appearance could not be read: {error}."));
                self.rebuild_or_fail(hwnd);
                return;
            }
        }
        self.apply_appearance(hwnd);
        unsafe {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, null(), 1);
            windows_sys::Win32::Graphics::Gdi::RedrawWindow(
                hwnd,
                null(),
                null_mut(),
                windows_sys::Win32::Graphics::Gdi::RDW_INVALIDATE
                    | windows_sys::Win32::Graphics::Gdi::RDW_ALLCHILDREN
                    | windows_sys::Win32::Graphics::Gdi::RDW_ERASE,
            );
        }
    }

    fn rebuild_or_fail(&mut self, hwnd: HWND) {
        if let Err(error) = self.rebuild_controls(hwnd) {
            self.fatal_error = Some(error.clone());
            show_message_box(hwnd, "Bethesda Resolution Changer", &error);
            unsafe {
                DestroyWindow(hwnd);
            }
        }
        unsafe {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, null(), 1);
        }
    }

    fn paint_shell(&self, hwnd: HWND) {
        let mut rect = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
            return;
        }
        let mut paint = windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT::default();
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        if hdc.is_null() {
            return;
        }
        unsafe {
            FillRect(hdc, &rect, self.theme.window_brush);
        }
        let sidebar = RECT {
            left: 0,
            top: 0,
            right: SIDEBAR_WIDTH,
            bottom: rect.bottom,
        };
        unsafe {
            FillRect(hdc, &sidebar, self.theme.sidebar_brush);
        }
        self.paint_brand(hdc);
        self.paint_page_header(hdc);
        unsafe {
            EndPaint(hwnd, &paint);
        }
    }

    fn paint_brand(&self, hdc: HDC) {
        draw_monitor_mark(hdc, 25, 32, self.theme.accent, self.theme.accent_text);
        draw_bold_text(
            hdc,
            "Bethesda",
            RECT {
                left: 24,
                top: 92,
                right: SIDEBAR_WIDTH - 18,
                bottom: 118,
            },
            self.theme.text,
            19,
            self.font,
        );
        draw_bold_text(
            hdc,
            "Resolution Changer",
            RECT {
                left: 24,
                top: 117,
                right: SIDEBAR_WIDTH - 12,
                bottom: 145,
            },
            self.theme.text,
            15,
            self.font,
        );
        draw_text(
            hdc,
            "SETUP",
            RECT {
                left: 24,
                top: 158,
                right: SIDEBAR_WIDTH - 18,
                bottom: 178,
            },
            self.theme.muted,
            windows_sys::Win32::Graphics::Gdi::DT_LEFT,
            self.font,
        );
        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        draw_text(
            hdc,
            &version,
            RECT {
                left: 24,
                top: CLIENT_HEIGHT - 32,
                right: SIDEBAR_WIDTH - 16,
                bottom: CLIENT_HEIGHT - 10,
            },
            self.theme.muted,
            windows_sys::Win32::Graphics::Gdi::DT_LEFT,
            self.font,
        );
    }

    fn paint_page_header(&self, hdc: HDC) {
        let title = if self.wizard.resume_session {
            "Continue setup"
        } else {
            self.wizard.current_page().title()
        };
        let subtitle = if self.wizard.resume_session {
            "Your previous progress is ready."
        } else {
            self.wizard.current_page().subtitle()
        };
        let step_label = if self.wizard.resume_session {
            "SETUP"
        } else {
            match self.wizard.current_page() {
                Page::Game => "STEP 1 OF 4",
                Page::SettingsFile => "STEP 2 OF 4",
                Page::LaunchTarget => "STEP 3 OF 4",
                Page::Review => "STEP 4 OF 4",
            }
        };
        draw_text(
            hdc,
            step_label,
            RECT {
                left: CONTENT_X,
                top: 20,
                right: CONTENT_X + CONTENT_WIDTH,
                bottom: 37,
            },
            self.theme.accent,
            windows_sys::Win32::Graphics::Gdi::DT_LEFT
                | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE,
            self.font,
        );
        draw_bold_text(
            hdc,
            title,
            RECT {
                left: CONTENT_X,
                top: 39,
                right: CONTENT_X + CONTENT_WIDTH,
                bottom: 74,
            },
            self.theme.text,
            25,
            self.font,
        );
        draw_text(
            hdc,
            subtitle,
            RECT {
                left: CONTENT_X,
                top: 75,
                right: CONTENT_X + CONTENT_WIDTH,
                bottom: 111,
            },
            self.theme.muted,
            windows_sys::Win32::Graphics::Gdi::DT_LEFT
                | windows_sys::Win32::Graphics::Gdi::DT_WORDBREAK,
            self.font,
        );
    }

    fn draw_step_button(&self, item: &DRAWITEMSTRUCT) {
        let index = item.CtlID.saturating_sub(u32::from(STEP_CONTROL_BASE)) as usize;
        let Some(page) = Page::ALL.get(index).copied() else {
            return;
        };
        let current = self.wizard.current_page();
        let active = page == current;
        let complete = page.index() < current.index() && self.wizard.page_is_complete(page);
        let enabled = self.wizard.can_visit(page);
        let hdc = item.hDC;
        let rect = item.rcItem;
        let accent = self.theme.accent;
        let text = if active {
            self.theme.accent_text
        } else if enabled {
            self.theme.text
        } else {
            self.theme.muted
        };
        unsafe {
            FillRect(hdc, &rect, self.theme.sidebar_brush);
        }
        if active {
            let brush = unsafe { CreateSolidBrush(accent) };
            let pen = unsafe { CreatePen(PS_SOLID, 1, accent) };
            let old_brush = unsafe { SelectObject(hdc, brush as _) };
            let old_pen = unsafe { SelectObject(hdc, pen as _) };
            unsafe {
                RoundRect(hdc, rect.left, rect.top, rect.right, rect.bottom, 10, 10);
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                DeleteObject(brush as _);
                DeleteObject(pen as _);
            }
        }

        let center_x = rect.left + 28;
        let center_y = (rect.top + rect.bottom) / 2;
        let circle_brush = if active || complete {
            unsafe { CreateSolidBrush(accent) }
        } else {
            self.theme.sidebar_brush
        };
        let pen_color = if active || complete {
            accent
        } else {
            self.theme.muted
        };
        let pen = unsafe { CreatePen(PS_SOLID, 1, pen_color) };
        let old_pen = unsafe { SelectObject(hdc, pen as _) };
        let old_brush = unsafe { SelectObject(hdc, circle_brush as _) };
        unsafe {
            Ellipse(
                hdc,
                center_x - 12,
                center_y - 12,
                center_x + 12,
                center_y + 12,
            );
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
            if active || complete {
                DeleteObject(circle_brush as _);
            }
        }
        if complete {
            let check_pen = unsafe { CreatePen(PS_SOLID, 2, self.theme.accent_text) };
            let old = unsafe { SelectObject(hdc, check_pen as _) };
            unsafe {
                MoveToEx(hdc, center_x - 6, center_y, null_mut());
                LineTo(hdc, center_x - 1, center_y + 5);
                LineTo(hdc, center_x + 7, center_y - 5);
                SelectObject(hdc, old);
                DeleteObject(check_pen as _);
            }
        } else {
            draw_text(
                hdc,
                &(index + 1).to_string(),
                RECT {
                    left: center_x - 9,
                    top: center_y - 10,
                    right: center_x + 9,
                    bottom: center_y + 10,
                },
                if active { self.theme.accent_text } else { text },
                windows_sys::Win32::Graphics::Gdi::DT_CENTER
                    | windows_sys::Win32::Graphics::Gdi::DT_VCENTER
                    | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE,
                self.font,
            );
        }
        draw_text(
            hdc,
            page.title(),
            RECT {
                left: rect.left + 52,
                top: rect.top,
                right: rect.right - 8,
                bottom: rect.bottom,
            },
            text,
            windows_sys::Win32::Graphics::Gdi::DT_LEFT
                | windows_sys::Win32::Graphics::Gdi::DT_VCENTER
                | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE,
            self.font,
        );
        if item.itemState & ODS_FOCUS != 0 {
            let focus_rect = rect;
            unsafe {
                DrawFocusRect(hdc, &focus_rect);
            }
        }
        unsafe {
            DeleteObject(pen as _);
        }
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let hdc = item.hDC;
        let rect = item.rcItem;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let selected = item.itemState & ODS_SELECTED != 0;
        let id = item.CtlID as u16;
        let primary = matches!(id, ID_GAME_CONTINUE | ID_RESUME | ID_NEXT | ID_SAVE);
        let fill = if primary && !disabled {
            self.theme.accent
        } else if selected && !disabled {
            self.theme.input
        } else {
            self.theme.button
        };
        let text = if primary && !disabled {
            self.theme.accent_text
        } else if disabled {
            self.theme.muted
        } else {
            self.theme.text
        };
        let brush = unsafe { CreateSolidBrush(fill) };
        let pen = unsafe { CreatePen(PS_SOLID, 1, self.theme.border) };
        unsafe {
            FillRect(hdc, &rect, self.theme.window_brush);
        }
        let old_brush = unsafe { SelectObject(hdc, brush as _) };
        let old_pen = unsafe { SelectObject(hdc, pen as _) };
        unsafe {
            RoundRect(hdc, rect.left, rect.top, rect.right, rect.bottom, 8, 8);
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
            DeleteObject(brush as _);
            DeleteObject(pen as _);
        }

        draw_text(
            hdc,
            &window_text(item.hwndItem),
            RECT {
                left: rect.left + 8,
                top: rect.top + 2,
                right: rect.right - 8,
                bottom: rect.bottom - 2,
            },
            text,
            windows_sys::Win32::Graphics::Gdi::DT_CENTER
                | windows_sys::Win32::Graphics::Gdi::DT_VCENTER
                | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE,
            self.font,
        );
        if item.itemState & ODS_FOCUS != 0 {
            unsafe {
                DrawFocusRect(
                    hdc,
                    &RECT {
                        left: rect.left + 4,
                        top: rect.top + 4,
                        right: rect.right - 4,
                        bottom: rect.bottom - 4,
                    },
                );
            }
        }
    }
}

impl Drop for WindowState {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.font as _);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = unsafe {
            &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
        };
        let result = unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        if result == 0 {
            return 0;
        }
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        return result;
    }
    let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState };
    if pointer.is_null() {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    let state = unsafe { &mut *pointer };
    match message {
        WM_CREATE => {
            state.update_settings_file_timer(hwnd);
            state.rebuild_or_fail(hwnd);
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as u16;
            let notification = ((wparam >> 16) & 0xFFFF) as u16;
            state.handle_command(hwnd, id, notification);
            0
        }
        WM_DRAWITEM => {
            if lparam != 0 {
                let item = unsafe { &*(lparam as *const DRAWITEMSTRUCT) };
                if (u32::from(STEP_CONTROL_BASE)..u32::from(STEP_CONTROL_BASE + 4))
                    .contains(&item.CtlID)
                {
                    state.draw_step_button(item);
                } else {
                    state.draw_button(item);
                }
                1
            } else {
                0
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            let control = lparam as HWND;
            let control_id = if control.is_null() {
                0
            } else {
                unsafe { GetDlgCtrlID(control) }
            };
            unsafe {
                if message == WM_CTLCOLORSTATIC {
                    SetBkMode(hdc, TRANSPARENT as i32);
                } else {
                    SetBkMode(hdc, windows_sys::Win32::Graphics::Gdi::OPAQUE as i32);
                    SetBkColor(hdc, state.theme.input);
                }
                let color = if control_id == i32::from(ID_STATUS) && state.status_is_error {
                    state.theme.error
                } else if control_id == i32::from(ID_SETTINGS_STATUS) {
                    if state.settings_file_found {
                        state.theme.success
                    } else {
                        state.theme.warning
                    }
                } else if control_id == i32::from(ID_GAME_NAME)
                    && (message == WM_CTLCOLORSTATIC
                        || (message == WM_CTLCOLOREDIT
                            && (GetWindowLongPtrW(control, GWL_STYLE) as u32 & ES_READONLY as u32)
                                != 0))
                {
                    state.theme.accent
                } else {
                    state.theme.text
                };
                SetTextColor(hdc, color);
                if message == WM_CTLCOLORSTATIC {
                    state.theme.window_brush as LRESULT
                } else {
                    state.theme.input_brush as LRESULT
                }
            }
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            let result = unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
            state.refresh_appearance(hwnd);
            result
        }
        WM_PAINT => {
            state.paint_shell(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER if wparam == TIMER_SETTINGS_FILE => {
            state.handle_settings_file_timer(hwnd);
            0
        }
        WM_CLOSE => {
            state.sync_inputs();
            state.wizard.persist_on_close();
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn draw_monitor_mark(hdc: HDC, x: i32, y: i32, accent: u32, foreground: u32) {
    let frame = RECT {
        left: x,
        top: y,
        right: x + 46,
        bottom: y + 34,
    };
    let brush = unsafe { CreateSolidBrush(accent) };
    let pen = unsafe { CreatePen(PS_SOLID, 2, foreground) };
    let old_brush = unsafe { SelectObject(hdc, brush as _) };
    let old_pen = unsafe { SelectObject(hdc, pen as _) };
    unsafe {
        RoundRect(hdc, frame.left, frame.top, frame.right, frame.bottom, 6, 6);
        MoveToEx(hdc, x + 23, y + 34, null_mut());
        LineTo(hdc, x + 23, y + 42);
        MoveToEx(hdc, x + 13, y + 43, null_mut());
        LineTo(hdc, x + 33, y + 43);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen as _);
        DeleteObject(brush as _);
    }
    let mark = unsafe { CreatePen(PS_SOLID, 2, foreground) };
    let old = unsafe { SelectObject(hdc, mark as _) };
    unsafe {
        MoveToEx(hdc, x + 20, y + 17, null_mut());
        LineTo(hdc, x + 12, y + 17);
        LineTo(hdc, x + 15, y + 14);
        MoveToEx(hdc, x + 26, y + 17, null_mut());
        LineTo(hdc, x + 34, y + 17);
        LineTo(hdc, x + 31, y + 14);
        SelectObject(hdc, old);
        DeleteObject(mark as _);
    }
}

fn draw_text(hdc: HDC, text: &str, mut rect: RECT, color: u32, format: u32, font: HFONT) {
    let old_font = unsafe { SelectObject(hdc, font as _) };
    draw_text_with_current_font(hdc, text, &mut rect, color, format);
    unsafe {
        SelectObject(hdc, old_font);
    }
}

fn draw_text_with_current_font(hdc: HDC, text: &str, rect: &mut RECT, color: u32, format: u32) {
    let text = wide(text);
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color);
        DrawTextW(hdc, text.as_ptr(), -1, rect, format);
    }
}

fn draw_bold_text(hdc: HDC, text: &str, mut rect: RECT, color: u32, height: i32, base_font: HFONT) {
    let face = wide("Segoe UI");
    let font = unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        )
    };
    let selected_font = if font.is_null() { base_font } else { font };
    let old_font = unsafe { SelectObject(hdc, selected_font as _) };
    draw_text_with_current_font(
        hdc,
        text,
        &mut rect,
        color,
        windows_sys::Win32::Graphics::Gdi::DT_LEFT
            | windows_sys::Win32::Graphics::Gdi::DT_VCENTER
            | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE,
    );
    unsafe {
        SelectObject(hdc, old_font);
        if !font.is_null() {
            DeleteObject(font as _);
        }
    }
}

fn window_text(hwnd: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0_u16; length as usize + 1];
    let written = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..written.max(0) as usize])
}

fn copy_to_clipboard(hwnd: HWND, value: &str) -> Result<(), String> {
    let value = wide(value);
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return Err("Windows could not open the clipboard.".to_owned());
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, value.len() * size_of::<u16>());
        if memory.is_null() {
            CloseClipboard();
            return Err("Windows could not allocate clipboard memory.".to_owned());
        }
        let destination = GlobalLock(memory).cast::<u16>();
        if destination.is_null() {
            GlobalFree(memory);
            CloseClipboard();
            return Err("Windows could not access clipboard memory.".to_owned());
        }
        std::ptr::copy_nonoverlapping(value.as_ptr(), destination, value.len());
        GlobalUnlock(memory);

        if EmptyClipboard() == 0 {
            GlobalFree(memory);
            CloseClipboard();
            return Err("Windows could not clear the clipboard.".to_owned());
        }
        if SetClipboardData(CF_UNICODETEXT as u32, memory as _).is_null() {
            GlobalFree(memory);
            CloseClipboard();
            return Err("Windows could not copy the path to the clipboard.".to_owned());
        }
        CloseClipboard();
    }
    Ok(())
}

fn show_message_box(hwnd: HWND, title: &str, message: &str) {
    let title = wide(title);
    let message = wide(message);
    unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            title.as_ptr(),
            windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
                | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn resource_ordinal(id: u16) -> *const u16 {
    std::ptr::without_provenance::<u16>(usize::from(id))
}
