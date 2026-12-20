use std::{ffi::c_void, ptr::null_mut, sync::OnceLock};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_SUCCESS, FreeLibrary, HWND, LPARAM},
        Graphics::Gdi::{
            DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW,
        },
        System::{
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
    },
    core::PCWSTR,
    w,
};

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const APPS_USE_LIGHT_THEME: PCWSTR = w!("AppsUseLightTheme");

const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CornerStyle {
    Round = 2,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub window_bg: u32,
    pub sidebar_bg: u32,
    pub surface: u32,
    pub surface_hover: u32,
    pub surface_pressed: u32,
    pub surface_subtle: u32,
    pub border: u32,
    pub border_strong: u32,
    pub text: u32,
    pub text_secondary: u32,
    pub text_disabled: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub accent_soft: u32,
    pub accent_text: u32,
    pub accent_ink: u32,
    pub danger: u32,
    pub danger_soft: u32,
    pub menu_bg: u32,
    pub menu_hover: u32,
    pub menu_border: u32,
    pub track_off: u32,
    pub thumb: u32,
}

impl Theme {
    pub const DARK: Self = Self {
        dark: true,
        window_bg: 0x14171c,
        sidebar_bg: 0x101318,
        surface: 0x1c2028,
        surface_hover: 0x242a34,
        surface_pressed: 0x181c23,
        surface_subtle: 0x161a21,
        border: 0x2a303c,
        border_strong: 0x3b4352,
        text: 0xf2f5f8,
        text_secondary: 0x9aa4b4,
        text_disabled: 0x5d6675,
        accent: 0x4cd99b,
        accent_hover: 0x62e2aa,
        accent_pressed: 0x37bc82,
        accent_soft: 0x1a332a,
        accent_text: 0x0b1f17,
        accent_ink: 0x72e6b3,
        danger: 0xf06a6a,
        danger_soft: 0x331d21,
        menu_bg: 0x1b1f27,
        menu_hover: 0x272d39,
        menu_border: 0x333b4a,
        track_off: 0x38404e,
        thumb: 0xf5f7fa,
    };

    pub const LIGHT: Self = Self {
        dark: false,
        window_bg: 0xf3f5f8,
        sidebar_bg: 0xebeff4,
        surface: 0xffffff,
        surface_hover: 0xf4f7fb,
        surface_pressed: 0xe8edf4,
        surface_subtle: 0xf6f8fb,
        border: 0xdfe5ec,
        border_strong: 0xc8d1dc,
        text: 0x171c24,
        text_secondary: 0x586374,
        text_disabled: 0x99a3b2,
        accent: 0x0f8a5f,
        accent_hover: 0x0c7450,
        accent_pressed: 0x095f41,
        accent_soft: 0xe2f5ed,
        accent_text: 0xffffff,
        accent_ink: 0x0c7450,
        danger: 0xc93737,
        danger_soft: 0xfdeaea,
        menu_bg: 0xfcfdff,
        menu_hover: 0xeef2f7,
        menu_border: 0xd3dce6,
        track_off: 0xcad2dd,
        thumb: 0xffffff,
    };

    pub fn current() -> Self {
        if system_uses_light_theme() {
            Self::LIGHT
        } else {
            Self::DARK
        }
    }
}

pub fn system_uses_light_theme() -> bool {
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE,
            APPS_USE_LIGHT_THEME,
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    status == ERROR_SUCCESS && value != 0
}

pub fn colorref(rgb: u32) -> u32 {
    ((rgb & 0xff0000) >> 16) | (rgb & 0x00ff00) | ((rgb & 0x0000ff) << 16)
}

pub fn blend(base: u32, overlay: u32, alpha: u32) -> u32 {
    let inv = 255 - alpha;
    let channel = |shift: u32| {
        let a = (base >> shift) & 0xff;
        let b = (overlay >> shift) & 0xff;
        ((a * inv + b * alpha + 127) / 255) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Applies Windows 11 dark title bar, rounded corners, and themed border while keeping
/// `dwmapi.dll` out of the idle clock process's static import table.
/// Returns `true` when Windows 11 DWM corner rounding is supported and applied.
pub fn apply_window_chrome(window: HWND, theme: Theme, corners: CornerStyle) -> bool {
    type DwmSetWindowAttribute = unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32;

    let mut rounded = false;
    unsafe {
        let library = LoadLibraryExW(w!("dwmapi.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return false;
        }
        if let Some(entry) = GetProcAddress(library, c"DwmSetWindowAttribute".as_ptr().cast()) {
            let set_attr: DwmSetWindowAttribute = std::mem::transmute(entry);
            let dark: i32 = i32::from(theme.dark);
            if set_attr(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<i32>() as u32,
            ) != 0
            {
                let _ = set_attr(
                    window,
                    DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1,
                    (&raw const dark).cast(),
                    size_of::<i32>() as u32,
                );
            }
            let preference: u32 = corners as u32;
            rounded = set_attr(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const preference).cast(),
                size_of::<u32>() as u32,
            ) == 0;
            let border = colorref(theme.menu_border);
            let _ = set_attr(
                window,
                DWMWA_BORDER_COLOR,
                (&raw const border).cast(),
                size_of::<u32>() as u32,
            );
        }
        FreeLibrary(library);
    }
    rounded
}

/// Returns `"Segoe Fluent Icons"` on Windows 11 and falls back to `"Segoe MDL2 Assets"` on Windows 10.
pub fn icon_font_face() -> PCWSTR {
    static HAS_FLUENT_ICONS: OnceLock<bool> = OnceLock::new();
    let has_fluent = *HAS_FLUENT_ICONS.get_or_init(|| font_installed("Segoe Fluent Icons"));
    if has_fluent {
        w!("Segoe Fluent Icons")
    } else {
        w!("Segoe MDL2 Assets")
    }
}

fn font_installed(name: &str) -> bool {
    let mut filter = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    for (slot, unit) in filter.lfFaceName[..31].iter_mut().zip(name.encode_utf16()) {
        *slot = unit;
    }
    let mut found = false;
    unsafe {
        let dc = GetDC(null_mut());
        if !dc.is_null() {
            EnumFontFamiliesExW(
                dc,
                &filter,
                Some(check_font_cb),
                (&raw mut found) as LPARAM,
                0,
            );
            ReleaseDC(null_mut(), dc);
        }
    }
    found
}

unsafe extern "system" fn check_font_cb(
    _: *const LOGFONTW,
    _: *const TEXTMETRICW,
    _: u32,
    data: LPARAM,
) -> i32 {
    unsafe {
        *(data as *mut bool) = true;
    }
    0
}
