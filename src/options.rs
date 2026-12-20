mod timer_page;
mod view;
use timer_page::*;

use crate::{
    displays::{self, Display, Map},
    renderer, scale,
    settings::{Appearance, FaceName, MAX_DIGIT_SIZE, MIN_DIGIT_SIZE, Position, Settings},
    startup,
    theme::{self, CornerStyle, Theme, colorref},
    timers::TimerSettings,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::{
            GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        },
        UI::{
            Controls::{DRAWITEMSTRUCT, Dialogs::*, EM_SETLIMITTEXT, WM_MOUSELEAVE},
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::{
                EnableWindow, GetFocus, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
                TRACKMOUSEEVENT, TrackMouseEvent,
            },
            WindowsAndMessaging::*,
        },
    },
    core::PCWSTR,
    w,
};

const WIDTH: i32 = 940;
const HEIGHT: i32 = 620;
const NAV: usize = 100;
const STARTUP: usize = 110;
const SECONDS: usize = 111;
const FONT: usize = 120;
const SIZE_H: usize = 121;
const SIZE_M: usize = 122;
const SIZE_S: usize = 123;
const TRANSPARENCY: usize = 124;
const INK: usize = 125;
const BACKGROUND: usize = 126;
const SCREEN: usize = 130;
const DOCK: usize = 131;
const INSET: usize = 132;
const ANGLE: usize = 133;
const ANGLE_0: usize = 134;
const ANGLE_45: usize = 135;
const ANGLE_90: usize = 136;
const PRESET_0: usize = 160;
const PRESET_3: usize = 163;
const PREVIEW_DARK: usize = 166;
const PREVIEW_LIGHT: usize = 167;
const PREVIEW_GRID: usize = 168;
const APPLY: usize = 1;
const CANCEL: usize = 2;
const RESET_DEFAULTS: usize = 3;

const COMBO_PROC: PCWSTR = w!("MasaustuSaati.NativeComboProc");
const BUTTON_PROC: PCWSTR = w!("MasaustuSaati.NativeButtonProc");
pub(super) const HOVER_PROP: PCWSTR = w!("MasaustuSaati.ControlHover");

const TABS: [PCWSTR; 4] = [
    w!("General"),
    w!("Appearance"),
    w!("Position"),
    w!("Timers & Alarms"),
];
const DOCKS: [(PCWSTR, u16, u16); 9] = [
    (w!("Top left"), 0, 0),
    (w!("Top center"), 500, 0),
    (w!("Top right"), 1000, 0),
    (w!("Left edge"), 0, 500),
    (w!("Center"), 500, 500),
    (w!("Right edge"), 1000, 500),
    (w!("Bottom left"), 0, 1000),
    (w!("Bottom center"), 500, 1000),
    (w!("Bottom right"), 1000, 1000),
];

#[derive(Clone, Copy)]
pub(super) struct StylePreset {
    pub name: &'static str,
    pub ink: u32,
    pub background: u32,
    pub transparency: u8,
    pub sizes: [u16; 3],
}

pub(super) const PRESETS: [StylePreset; 4] = [
    StylePreset {
        name: "Minimal Mint",
        ink: 0xe5f8e5,
        background: 0x171e25,
        transparency: 100,
        sizes: [56, 56, 38],
    },
    StylePreset {
        name: "Obsidian Glass",
        ink: 0xe5f8e5,
        background: 0x141921,
        transparency: 15,
        sizes: [44, 44, 32],
    },
    StylePreset {
        name: "Warm Amber",
        ink: 0xffd29d,
        background: 0x1d1714,
        transparency: 15,
        sizes: [44, 44, 32],
    },
    StylePreset {
        name: "Pure White",
        ink: 0xf8fafc,
        background: 0x11151c,
        transparency: 100,
        sizes: [52, 52, 36],
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PreviewBackdrop {
    Dark,
    Light,
    Grid,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragKind {
    None,
    Map,
    MainTransparency,
    WatchTransparency,
    CountTransparency,
}

struct Child {
    handle: HWND,
    id: usize,
    page: Option<usize>,
    rect: RECT,
}

struct ThemeBrushes {
    edit: HBRUSH,
    list: HBRUSH,
}

impl ThemeBrushes {
    fn new(theme: Theme) -> Self {
        unsafe {
            Self {
                edit: CreateSolidBrush(colorref(theme.surface_subtle)),
                list: CreateSolidBrush(colorref(theme.surface)),
            }
        }
    }
}

impl Drop for ThemeBrushes {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.edit);
            DeleteObject(self.list);
        }
    }
}

struct Options {
    clock: HWND,
    draft: Cell<Settings>,
    original_timers: TimerSettings,
    page: Cell<usize>,
    loading: Cell<bool>,
    startup: Cell<Option<bool>>,
    original_startup: Option<bool>,
    density: Cell<u32>,
    theme: Cell<Theme>,
    brushes: RefCell<ThemeBrushes>,
    preview_backdrop: Cell<PreviewBackdrop>,
    fonts: RefCell<view::Fonts>,
    faces: Vec<FaceName>,
    screens: RefCell<Vec<Display>>,
    controls: RefCell<Vec<Child>>,
    drag: Cell<DragKind>,
}

pub fn open(clock: HWND, mut draft: Settings) -> HWND {
    let screens = displays::connected();
    if draft.position != Position::Custom {
        super::record_placement(clock, &mut draft);
    }
    let startup = startup::enabled().ok();
    let faces = installed_faces(draft.appearance.font);
    let theme = Theme::current();
    unsafe {
        let instance = GetModuleHandleW(null());
        let name = w!("MasaustuSaatiOptions");
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: name,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpfnWndProc: Some(proc),
            ..Default::default()
        };
        RegisterClassW(&class);
        let monitor = MonitorFromWindow(clock, MONITOR_DEFAULTTONEAREST);
        let area = super::work_area(monitor);
        let density = fit_density(GetDpiForWindow(clock), area);
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut outer = view::rect(0, 0, scale(WIDTH, density), scale(HEIGHT, density));
        AdjustWindowRectExForDpi(
            &mut outer,
            style,
            0,
            WS_EX_APPWINDOW,
            GetDpiForWindow(clock),
        );
        let width = outer.right - outer.left;
        let height = outer.bottom - outer.top;
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            name,
            w!("Desktop Clock — Options"),
            style,
            area.left + (area.right - area.left - width) / 2,
            area.top + (area.bottom - area.top - height) / 2,
            width,
            height,
            clock,
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return window;
        }
        theme::apply_window_chrome(window, theme, CornerStyle::Round);
        let options = Box::new(Options {
            clock,
            draft: Cell::new(draft),
            original_timers: draft.timers,
            page: Cell::new(0),
            loading: Cell::new(false),
            startup: Cell::new(startup),
            original_startup: startup,
            density: Cell::new(density),
            theme: Cell::new(theme),
            brushes: RefCell::new(ThemeBrushes::new(theme)),
            preview_backdrop: Cell::new(PreviewBackdrop::Dark),
            fonts: RefCell::new(view::Fonts::new(density)),
            faces,
            screens: RefCell::new(screens),
            controls: RefCell::new(Vec::new()),
            drag: Cell::new(DragKind::None),
        });
        let raw = Box::into_raw(options);
        SetWindowLongPtrW(window, GWLP_USERDATA, raw as isize);
        (*raw).create_controls(window);
        (*raw).sync_values();
        (*raw).change_page(window, 0, false);
        ShowWindow(window, SW_SHOWNORMAL);
        SetForegroundWindow(window);
        SetFocus((*raw).control(NAV));
        window
    }
}

fn fit_density(dpi: u32, area: RECT) -> u32 {
    let width = (area.right - area.left - 32).max(1) as u32;
    let height = (area.bottom - area.top - 86).max(1) as u32;
    dpi.min(width * 96 / WIDTH as u32)
        .min(height * 96 / HEIGHT as u32)
        .max(64)
}

unsafe extern "system" fn proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Options;
        let Some(options) = raw.as_ref() else {
            return DefWindowProcW(window, message, wparam, lparam);
        };
        match message {
            WM_ERASEBKGND => return 1,
            WM_CTLCOLOREDIT => {
                let dc = wparam as HDC;
                let t = options.theme.get();
                SetTextColor(dc, colorref(t.text));
                SetBkColor(dc, colorref(t.surface_subtle));
                return options.brushes.borrow().edit as LRESULT;
            }
            WM_CTLCOLORLISTBOX => {
                let dc = wparam as HDC;
                let t = options.theme.get();
                SetTextColor(dc, colorref(t.text));
                SetBkColor(dc, colorref(t.surface));
                return options.brushes.borrow().list as LRESULT;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut ps);
                options.paint_buffered(window, dc, ps.rcPaint);
                EndPaint(window, &ps);
            }
            WM_PRINTCLIENT => {
                let mut area = RECT::default();
                GetClientRect(window, &mut area);
                options.paint(wparam as HDC, area);
            }
            WM_DRAWITEM => {
                options.paint_button(&*(lparam as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_COMMAND if !options.loading.get() => {
                options.command(window, wparam & 0xffff, (wparam >> 16) as u32);
            }
            WM_LBUTTONDOWN => {
                let pt = point(lparam);
                if let Some(kind) = options.begin_drag(window, pt) {
                    options.drag.set(kind);
                    SetCapture(window);
                }
            }
            WM_MOUSEMOVE if options.drag.get() != DragKind::None => {
                options.update_drag(window, options.drag.get(), point(lparam));
            }
            WM_LBUTTONUP if options.drag.get() != DragKind::None => {
                let kind = options.drag.replace(DragKind::None);
                options.update_drag(window, kind, point(lparam));
                ReleaseCapture();
            }
            WM_CAPTURECHANGED => options.drag.set(DragKind::None),
            WM_DISPLAYCHANGE => {
                options.screens.replace(displays::connected());
                options.sync_screens();
                InvalidateRect(window, null(), 0);
            }
            WM_SETTINGCHANGE => {
                let next = Theme::current();
                if next.dark != options.theme.get().dark {
                    options.theme.set(next);
                    options.brushes.replace(ThemeBrushes::new(next));
                    theme::apply_window_chrome(window, next, CornerStyle::Round);
                    InvalidateRect(window, null(), 1);
                    for child in options.controls.borrow().iter() {
                        InvalidateRect(child.handle, null(), 1);
                    }
                }
            }
            WM_DPICHANGED => {
                let offered = &*(lparam as *const RECT);
                let monitor = MonitorFromRect(offered, MONITOR_DEFAULTTONEAREST);
                let dpi = (wparam & 0xffff) as u32;
                let density = fit_density(dpi, super::work_area(monitor));
                options.density.set(density);
                let old_fonts = options.fonts.replace(view::Fonts::new(density));
                options.layout_controls();
                drop(old_fonts);
                let mut outer = view::rect(0, 0, scale(WIDTH, density), scale(HEIGHT, density));
                AdjustWindowRectExForDpi(
                    &mut outer,
                    WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
                    0,
                    WS_EX_APPWINDOW,
                    dpi,
                );
                SetWindowPos(
                    window,
                    null_mut(),
                    offered.left,
                    offered.top,
                    outer.right - outer.left,
                    outer.bottom - outer.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                InvalidateRect(window, null(), 0);
            }
            WM_CLOSE => {
                DestroyWindow(window);
            }
            WM_NCDESTROY => {
                super::close_options(options.clock, window);
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                drop(Box::from_raw(raw));
                return DefWindowProcW(window, message, wparam, lparam);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    0
}

impl Options {
    fn create_controls(&self, window: HWND) {
        let button = w!("BUTTON");
        let edit = w!("EDIT");
        let combo = w!("COMBOBOX");
        let button_style = BS_OWNERDRAW as u32;
        let edit_style = ES_AUTOHSCROLL as u32;
        let combo_style = CBS_DROPDOWNLIST as u32 | WS_VSCROLL;

        // Sidebar navigation rail
        for (index, label) in TABS.into_iter().enumerate() {
            self.add(
                window,
                NAV + index,
                None,
                button,
                label,
                button_style,
                view::rect(14, 84 + index as i32 * 48, 184, 42),
            );
        }

        // Page 0: General
        self.add(
            window,
            STARTUP,
            Some(0),
            button,
            w!("Start with Windows"),
            button_style,
            view::rect(254, 102, 646, 66),
        );
        self.add(
            window,
            SECONDS,
            Some(0),
            button,
            w!("Show seconds"),
            button_style,
            view::rect(254, 176, 646, 66),
        );

        // Page 1: Appearance — Presets
        for (index, preset) in PRESETS.iter().enumerate() {
            let label = wide(preset.name);
            self.add(
                window,
                PRESET_0 + index,
                Some(1),
                button,
                label.as_ptr(),
                button_style,
                view::rect(326 + index as i32 * 144, 106, 138, 34),
            );
        }
        // Page 1: Appearance — Preview backdrop switcher
        for (index, (id, label)) in [
            (PREVIEW_DARK, w!("Dark")),
            (PREVIEW_LIGHT, w!("Light")),
            (PREVIEW_GRID, w!("Grid")),
        ]
        .into_iter()
        .enumerate()
        {
            self.add(
                window,
                id,
                Some(1),
                button,
                label,
                button_style,
                view::rect(752 + index as i32 * 49, 177, 46, 24),
            );
        }

        // Page 1: Appearance — Controls
        self.add(
            window,
            FONT,
            Some(1),
            combo,
            null(),
            combo_style,
            view::rect(258, 204, 294, 240),
        );
        for (index, id) in [SIZE_H, SIZE_M, SIZE_S].into_iter().enumerate() {
            self.add(
                window,
                id,
                Some(1),
                edit,
                null(),
                edit_style,
                view::rect(258 + index as i32 * 103, 292, 88, 32),
            );
        }
        self.add(
            window,
            TRANSPARENCY,
            Some(1),
            edit,
            null(),
            edit_style,
            view::rect(482, 364, 70, 32),
        );
        self.add(
            window,
            INK,
            Some(1),
            button,
            w!("Digit color"),
            button_style,
            view::rect(258, 438, 141, 44),
        );
        self.add(
            window,
            BACKGROUND,
            Some(1),
            button,
            w!("Background color"),
            button_style,
            view::rect(411, 438, 141, 44),
        );

        // Page 2: Position
        self.add(
            window,
            SCREEN,
            Some(2),
            combo,
            null(),
            combo_style,
            view::rect(258, 442, 166, 200),
        );
        self.add(
            window,
            DOCK,
            Some(2),
            combo,
            null(),
            combo_style,
            view::rect(436, 442, 148, 250),
        );
        self.add(
            window,
            INSET,
            Some(2),
            edit,
            null(),
            edit_style,
            view::rect(596, 442, 82, 32),
        );
        self.add(
            window,
            ANGLE,
            Some(2),
            edit,
            null(),
            edit_style,
            view::rect(690, 442, 78, 32),
        );
        for (index, (id, label)) in [
            (ANGLE_0, w!("0°")),
            (ANGLE_45, w!("45°")),
            (ANGLE_90, w!("90°")),
        ]
        .into_iter()
        .enumerate()
        {
            self.add(
                window,
                id,
                Some(2),
                button,
                label,
                button_style,
                view::rect(780 + index as i32 * 40, 442, 36, 32),
            );
        }

        // Footer actions
        self.add(
            window,
            RESET_DEFAULTS,
            None,
            button,
            w!("Reset defaults"),
            button_style,
            view::rect(242, 572, 136, 34),
        );
        self.add(
            window,
            CANCEL,
            None,
            button,
            w!("Cancel"),
            button_style,
            view::rect(690, 572, 96, 34),
        );
        self.add(
            window,
            APPLY,
            None,
            button,
            w!("Save"),
            button_style,
            view::rect(796, 572, 116, 34),
        );

        self.create_timer_controls(window);
        self.layout_controls();
        unsafe {
            for face in &self.faces {
                SendMessageW(
                    self.control(FONT),
                    CB_ADDSTRING,
                    0,
                    face.0.as_ptr() as LPARAM,
                );
            }
            SendMessageW(
                self.control(DOCK),
                CB_ADDSTRING,
                0,
                w!("Free placement") as LPARAM,
            );
            for (label, _, _) in DOCKS {
                SendMessageW(self.control(DOCK), CB_ADDSTRING, 0, label as LPARAM);
            }
            EnableWindow(self.control(STARTUP), self.startup.get().is_some() as i32);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &self,
        parent: HWND,
        id: usize,
        page: Option<usize>,
        class: PCWSTR,
        text: PCWSTR,
        style: u32,
        rect: RECT,
    ) {
        let handle = unsafe {
            CreateWindowExW(
                0,
                class,
                text,
                style | WS_CHILD | WS_TABSTOP,
                0,
                0,
                1,
                1,
                parent,
                id as HMENU,
                GetModuleHandleW(null()),
                null(),
            )
        };
        if !handle.is_null() {
            if matches!(id, FONT | SCREEN | DOCK | ALARM_LIST) {
                unsafe {
                    let original = GetWindowLongPtrW(handle, GWLP_WNDPROC);
                    if original != 0 && SetPropW(handle, COMBO_PROC, original as _) != 0 {
                        SetWindowLongPtrW(handle, GWLP_WNDPROC, combo_proc as *const () as isize);
                    }
                }
            } else if style & (BS_OWNERDRAW as u32) != 0 {
                unsafe {
                    let original = GetWindowLongPtrW(handle, GWLP_WNDPROC);
                    if original != 0 && SetPropW(handle, BUTTON_PROC, original as _) != 0 {
                        SetWindowLongPtrW(handle, GWLP_WNDPROC, button_proc as *const () as isize);
                    }
                }
            }
        }
        self.controls.borrow_mut().push(Child {
            handle,
            id,
            page,
            rect,
        });
    }

    fn layout_controls(&self) {
        let density = self.density.get();
        let font = self.fonts.borrow().body;
        for child in self.controls.borrow().iter() {
            let numeric = numeric_field(child.id);
            let mut bounds = view::scaled(child.rect, density);
            if numeric {
                let padding = if matches!(child.id, WATCH_TRANSPARENCY | COUNT_TRANSPARENCY) {
                    8
                } else {
                    10
                };
                bounds.left += scale(padding, density);
                bounds.right -= scale(padding, density);
                bounds.top += scale(7, density);
                bounds.bottom -= scale(6, density);
            }
            unsafe {
                SetWindowPos(
                    child.handle,
                    null_mut(),
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                SendMessageW(child.handle, WM_SETFONT, font as WPARAM, 1);
                if numeric {
                    SendMessageW(child.handle, EM_SETLIMITTEXT, 4, 0);
                }
                if matches!(child.id, FONT | SCREEN | DOCK | ALARM_LIST) {
                    SendMessageW(
                        child.handle,
                        CB_SETITEMHEIGHT,
                        usize::MAX,
                        scale(26, density) as LPARAM,
                    );
                }
            }
        }
    }

    fn control(&self, id: usize) -> HWND {
        self.controls
            .borrow()
            .iter()
            .find(|child| child.id == id)
            .map_or(null_mut(), |child| child.handle)
    }

    fn change_page(&self, window: HWND, page: usize, focus: bool) {
        self.page.set(page);
        for child in self.controls.borrow().iter() {
            let show = child.page.is_none_or(|child_page| child_page == page);
            unsafe {
                ShowWindow(child.handle, if show { SW_SHOWNA } else { SW_HIDE });
            }
        }
        if focus {
            unsafe {
                SetFocus(self.control(NAV + page));
            }
        }
        for nav_id in NAV..=NAV + 3 {
            unsafe { InvalidateRect(self.control(nav_id), null(), 0) };
        }
        unsafe { InvalidateRect(window, null(), 0) };
    }

    fn sync_values(&self) {
        self.loading.set(true);
        let draft = self.draft.get();
        self.set_number(SIZE_H, draft.appearance.sizes[0].into());
        self.set_number(SIZE_M, draft.appearance.sizes[1].into());
        self.set_number(SIZE_S, draft.appearance.sizes[2].into());
        self.set_number(TRANSPARENCY, draft.transparency.into());
        self.set_number(
            WATCH_TRANSPARENCY,
            draft.timers.stopwatch.transparency.into(),
        );
        self.set_number(
            COUNT_TRANSPARENCY,
            draft.timers.countdown.transparency.into(),
        );
        self.set_number(INSET, draft.placement.inset.into());
        self.set_number(ANGLE, draft.placement.angle.into());
        self.set_combo(
            FONT,
            self.faces
                .iter()
                .position(|&face| face == draft.appearance.font)
                .unwrap_or(0),
        );
        self.sync_screens();
        self.sync_dock();
        self.sync_timer_controls(None);
        self.loading.set(false);
    }

    fn set_number(&self, id: usize, value: i32) {
        let value = wide(&value.to_string());
        unsafe {
            SetWindowTextW(self.control(id), value.as_ptr());
        }
    }

    fn set_combo(&self, id: usize, index: usize) {
        unsafe {
            SendMessageW(self.control(id), CB_SETCURSEL, index, 0);
            InvalidateRect(self.control(id), null(), 0);
        }
    }

    fn combo_index(&self, id: usize) -> usize {
        unsafe { SendMessageW(self.control(id), CB_GETCURSEL, 0, 0) as usize }
    }

    fn sync_screens(&self) {
        let control = self.control(SCREEN);
        let screens = self.screens.borrow();
        unsafe {
            SendMessageW(control, CB_RESETCONTENT, 0, 0);
            for screen in &*screens {
                let mut label = screen_name(screen);
                if screen.main {
                    label.push_str(" · Primary");
                }
                let label = wide(&label);
                SendMessageW(control, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
            }
        }
        self.set_combo(
            SCREEN,
            screens
                .iter()
                .position(|screen| screen.id == self.draft.get().placement.monitor)
                .unwrap_or(0),
        );
    }

    fn sync_dock(&self) {
        let draft = self.draft.get();
        let placement = draft.placement;
        let index = DOCKS
            .iter()
            .position(|&(_, x, y)| x == placement.x && y == placement.y)
            .map_or(0, |index| index + 1);
        self.set_combo(DOCK, index);
    }

    fn number(&self, id: usize) -> Option<i32> {
        let mut text = [0; 8];
        let count =
            unsafe { GetWindowTextW(self.control(id), text.as_mut_ptr(), text.len() as i32) };
        let value: i32 = String::from_utf16_lossy(&text[..count as usize])
            .parse()
            .ok()?;
        let (min, max) = match id {
            SIZE_H | SIZE_M | SIZE_S => (i32::from(MIN_DIGIT_SIZE), i32::from(MAX_DIGIT_SIZE)),
            TRANSPARENCY | WATCH_TRANSPARENCY | COUNT_TRANSPARENCY => (0, 100),
            INSET => (0, 120),
            ANGLE => (-180, 180),
            _ => return None,
        };
        (min..=max).contains(&value).then_some(value)
    }

    fn number_changed(&self, window: HWND, id: usize) {
        let Some(value) = self.number(id) else { return };
        let mut settings = self.draft.get();
        match id {
            SIZE_H | SIZE_M | SIZE_S => settings.appearance.sizes[id - SIZE_H] = value as u16,
            TRANSPARENCY => {
                settings.transparency = value as u8;
                self.invalidate_logical(window, view::MAIN_SLIDER_AREA);
            }
            WATCH_TRANSPARENCY => {
                settings.timers.stopwatch.transparency = value as u8;
                self.invalidate_logical(window, view::WATCH_SLIDER);
            }
            COUNT_TRANSPARENCY => {
                settings.timers.countdown.transparency = value as u8;
                self.invalidate_logical(window, view::COUNT_SLIDER);
            }
            INSET => {
                settings.placement.inset = value as u16;
                settings.position = Position::Custom;
            }
            ANGLE => settings.placement.angle = value as i16,
            _ => return,
        }
        self.draft.set(settings);
        self.invalidate_presets();
    }

    fn invalidate_logical(&self, window: HWND, area: RECT) {
        let bounds = view::scaled(area, self.density.get());
        unsafe { InvalidateRect(window, &bounds, 0) };
    }

    fn invalidate_presets(&self) {
        for id in PRESET_0..=PRESET_3 {
            unsafe { InvalidateRect(self.control(id), null(), 0) };
        }
    }

    fn begin_drag(&self, window: HWND, cursor: POINT) -> Option<DragKind> {
        let dpi = self.density.get();
        match self.page.get() {
            1 if displays::contains(view::scaled(view::MAIN_SLIDER, dpi), cursor) => {
                self.update_slider(window, DragKind::MainTransparency, cursor.x);
                Some(DragKind::MainTransparency)
            }
            2 if self.map_select(window, cursor) => Some(DragKind::Map),
            TIMER_PAGE if displays::contains(view::scaled(view::WATCH_SLIDER, dpi), cursor) => {
                self.update_slider(window, DragKind::WatchTransparency, cursor.x);
                Some(DragKind::WatchTransparency)
            }
            TIMER_PAGE if displays::contains(view::scaled(view::COUNT_SLIDER, dpi), cursor) => {
                self.update_slider(window, DragKind::CountTransparency, cursor.x);
                Some(DragKind::CountTransparency)
            }
            _ => None,
        }
    }

    fn update_drag(&self, window: HWND, kind: DragKind, cursor: POINT) {
        match kind {
            DragKind::Map => {
                self.map_select(window, cursor);
            }
            DragKind::MainTransparency
            | DragKind::WatchTransparency
            | DragKind::CountTransparency => {
                self.update_slider(window, kind, cursor.x);
            }
            DragKind::None => {}
        }
    }

    fn update_slider(&self, window: HWND, kind: DragKind, cursor_x: i32) {
        let dpi = self.density.get();
        let track = match kind {
            DragKind::MainTransparency => view::MAIN_SLIDER,
            DragKind::WatchTransparency => view::WATCH_SLIDER,
            DragKind::CountTransparency => view::COUNT_SLIDER,
            _ => return,
        };
        let bounds = view::scaled(track, dpi);
        let pad = scale(8, dpi);
        let left = bounds.left + pad;
        let right = (bounds.right - pad).max(left + 1);
        let pct = (((cursor_x - left).clamp(0, right - left) * 100 + (right - left) / 2)
            / (right - left)) as u8;

        let mut draft = self.draft.get();
        let (edit_id, changed) = match kind {
            DragKind::MainTransparency => {
                let c = draft.transparency != pct;
                draft.transparency = pct;
                (TRANSPARENCY, c)
            }
            DragKind::WatchTransparency => {
                let c = draft.timers.stopwatch.transparency != pct;
                draft.timers.stopwatch.transparency = pct;
                (WATCH_TRANSPARENCY, c)
            }
            DragKind::CountTransparency => {
                let c = draft.timers.countdown.transparency != pct;
                draft.timers.countdown.transparency = pct;
                (COUNT_TRANSPARENCY, c)
            }
            _ => return,
        };
        if !changed {
            return;
        }
        self.draft.set(draft);
        self.loading.set(true);
        self.set_number(edit_id, i32::from(pct));
        self.loading.set(false);
        match kind {
            DragKind::MainTransparency => {
                self.invalidate_logical(window, view::MAIN_SLIDER_AREA);
                self.invalidate_logical(window, view::PREVIEW_CARD);
                self.invalidate_presets();
            }
            DragKind::WatchTransparency | DragKind::CountTransparency => {
                self.invalidate_logical(window, view::TIMER_CARDS);
            }
            _ => {}
        }
    }

    fn command(&self, window: HWND, id: usize, event: u32) {
        if self.timer_command(window, id, event) {
            return;
        }
        if numeric_field(id) && matches!(event, EN_SETFOCUS | EN_KILLFOCUS) {
            if let Some(child) = self.controls.borrow().iter().find(|child| child.id == id) {
                self.invalidate_logical(window, child.rect);
            }
            return;
        }
        let mut draft = self.draft.get();
        match (id, event) {
            (NAV..=103, BN_CLICKED) => {
                self.change_page(window, id - NAV, true);
                return;
            }
            (STARTUP, BN_CLICKED) => self.startup.set(self.startup.get().map(|value| !value)),
            (SECONDS, BN_CLICKED) => {
                draft.seconds = !draft.seconds;
                self.draft.set(draft);
            }
            (PRESET_0..=PRESET_3, BN_CLICKED) => {
                let preset = PRESETS[id - PRESET_0];
                draft.appearance = Appearance {
                    font: FaceName::new("Space Mono"),
                    ink: preset.ink,
                    background: preset.background,
                    sizes: preset.sizes,
                };
                draft.transparency = preset.transparency;
                self.draft.set(draft);
                self.sync_values();
                for btn in [
                    INK,
                    BACKGROUND,
                    PRESET_0,
                    PRESET_0 + 1,
                    PRESET_0 + 2,
                    PRESET_3,
                ] {
                    unsafe { InvalidateRect(self.control(btn), null(), 0) };
                }
                unsafe { InvalidateRect(window, null(), 0) };
                return;
            }
            (PREVIEW_DARK | PREVIEW_LIGHT | PREVIEW_GRID, BN_CLICKED) => {
                let mode = match id {
                    PREVIEW_LIGHT => PreviewBackdrop::Light,
                    PREVIEW_GRID => PreviewBackdrop::Grid,
                    _ => PreviewBackdrop::Dark,
                };
                self.preview_backdrop.set(mode);
                for btn in [PREVIEW_DARK, PREVIEW_LIGHT, PREVIEW_GRID] {
                    unsafe { InvalidateRect(self.control(btn), null(), 0) };
                }
                self.invalidate_logical(window, view::PREVIEW_CARD);
                return;
            }
            (FONT, CBN_SELCHANGE) => {
                if let Some(&face) = self.faces.get(self.combo_index(FONT)) {
                    draft.appearance.font = face;
                    self.draft.set(draft);
                    self.invalidate_presets();
                }
            }
            (SCREEN, CBN_SELCHANGE) => {
                if let Some(screen) = self.screens.borrow().get(self.combo_index(SCREEN)) {
                    draft.placement.monitor = screen.id;
                    draft.position = Position::Custom;
                    self.draft.set(draft);
                }
            }
            (DOCK, CBN_SELCHANGE) => {
                let index = self.combo_index(DOCK);
                if let Some(&(_, x, y)) = index.checked_sub(1).and_then(|index| DOCKS.get(index)) {
                    draft.placement.x = x;
                    draft.placement.y = y;
                }
                draft.position = Position::Custom;
                self.draft.set(draft);
            }
            (id, EN_CHANGE) if numeric_field(id) => self.number_changed(window, id),
            (ANGLE_0, BN_CLICKED) => self.set_number(ANGLE, 0),
            (ANGLE_45, BN_CLICKED) => self.set_number(ANGLE, 45),
            (ANGLE_90, BN_CLICKED) => self.set_number(ANGLE, 90),
            (INK | BACKGROUND, BN_CLICKED) => {
                let color = if id == INK {
                    &mut draft.appearance.ink
                } else {
                    &mut draft.appearance.background
                };
                if let Some(result) = pick_color(window, *color) {
                    *color = result;
                    self.draft.set(draft);
                    self.invalidate_presets();
                }
            }
            (RESET_DEFAULTS, BN_CLICKED) => {
                let defaults = Settings::default();
                let mut reset = self.draft.get();
                match self.page.get() {
                    0 => {
                        reset.seconds = defaults.seconds;
                    }
                    1 => {
                        reset.appearance = defaults.appearance;
                        reset.transparency = defaults.transparency;
                    }
                    2 => {
                        reset.position = defaults.position;
                        reset.placement = defaults.placement;
                    }
                    _ => {
                        reset.timers.stopwatch = defaults.timers.stopwatch;
                        reset.timers.countdown = defaults.timers.countdown;
                        reset.timers.duration = defaults.timers.duration;
                    }
                }
                self.draft.set(reset);
                self.sync_values();
                for child in self.controls.borrow().iter() {
                    unsafe { InvalidateRect(child.handle, null(), 0) };
                }
                unsafe { InvalidateRect(window, null(), 0) };
                return;
            }
            (APPLY, BN_CLICKED) => {
                self.save(window);
                return;
            }
            (CANCEL, BN_CLICKED) => {
                unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
                return;
            }
            _ => return,
        }
        let affected = match self.page.get() {
            1 => Some(view::PREVIEW_CARD),
            2 => Some(view::MAP_CARD),
            TIMER_PAGE => Some(view::TIMER_CARDS),
            _ => None,
        };
        if let Some(area) = affected {
            self.invalidate_logical(window, area);
        }
        unsafe { InvalidateRect(self.control(id), null(), 0) };
    }

    fn save(&self, window: HWND) {
        for (page, ids) in [
            (1, &[SIZE_H, SIZE_M, SIZE_S, TRANSPARENCY][..]),
            (2, &[INSET, ANGLE][..]),
            (TIMER_PAGE, &[WATCH_TRANSPARENCY, COUNT_TRANSPARENCY][..]),
        ] {
            if let Some(&id) = ids.iter().find(|&&id| self.number(id).is_none()) {
                self.change_page(window, page, false);
                unsafe {
                    MessageBoxW(
                        window,
                        w!("A value is outside the allowed range. Correct the highlighted field."),
                        w!("Options"),
                        MB_OK | MB_ICONWARNING,
                    );
                    SetFocus(self.control(id));
                }
                return;
            }
        }
        let enabled = self
            .startup
            .get()
            .filter(|&value| Some(value) != self.original_startup);
        match super::apply_options(self.clock, self.draft.get(), self.original_timers, enabled) {
            Ok(()) => unsafe {
                PostMessageW(window, WM_CLOSE, 0, 0);
            },
            Err(error) => {
                let message = wide(&format!("Could not save settings. {error}"));
                unsafe {
                    MessageBoxW(
                        window,
                        message.as_ptr(),
                        w!("Options"),
                        MB_OK | MB_ICONWARNING,
                    );
                }
            }
        }
    }

    fn map_select(&self, window: HWND, cursor: POINT) -> bool {
        let screens = self.screens.borrow();
        let viewport = view::scaled(view::MAP_VIEW, self.density.get());
        let Some(map) = Map::new(&screens, viewport) else {
            return false;
        };
        let desktop = map.desktop(cursor);
        let Some(display) = screens
            .iter()
            .find(|display| displays::contains(display.area, desktop))
        else {
            return false;
        };
        let mut draft = self.draft.get();
        draft.placement.monitor = display.id;
        draft.position = Position::Custom;
        let size = renderer::stack_size(draft, 96);
        let origin = POINT {
            x: desktop.x - size.cx / 2,
            y: desktop.y - size.cy / 2,
        };
        (draft.placement.x, draft.placement.y) =
            displays::between(display.work, size, draft.placement, origin, 96);
        self.draft.set(draft);
        let index = screens
            .iter()
            .position(|screen| screen.id == display.id)
            .unwrap_or(0);
        drop(screens);
        self.set_combo(SCREEN, index);
        self.sync_dock();
        self.invalidate_logical(window, view::MAP_CARD);
        true
    }
}

fn numeric_field(id: usize) -> bool {
    matches!(
        id,
        SIZE_H
            | SIZE_M
            | SIZE_S
            | TRANSPARENCY
            | INSET
            | ANGLE
            | WATCH_TRANSPARENCY
            | COUNT_TRANSPARENCY
    )
}

unsafe extern "system" fn button_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let original = GetPropW(window, BUTTON_PROC);
        if original.is_null() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let native: WNDPROC = Some(std::mem::transmute::<
            *mut std::ffi::c_void,
            unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        >(original));
        match message {
            WM_MOUSEMOVE => {
                if GetPropW(window, HOVER_PROP).is_null() {
                    SetPropW(window, HOVER_PROP, 1 as _);
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_MOUSELEAVE => {
                RemovePropW(window, HOVER_PROP);
                InvalidateRect(window, null(), 0);
            }
            WM_NCDESTROY => {
                RemovePropW(window, HOVER_PROP);
                SetWindowLongPtrW(window, GWLP_WNDPROC, original as isize);
                RemovePropW(window, BUTTON_PROC);
            }
            _ => {}
        }
        CallWindowProcW(native, window, message, wparam, lparam)
    }
}

unsafe extern "system" fn combo_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let original = GetPropW(window, COMBO_PROC);
        if original.is_null() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let native: WNDPROC = Some(std::mem::transmute::<
            *mut std::ffi::c_void,
            unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        >(original));
        match message {
            WM_MOUSEMOVE => {
                if GetPropW(window, HOVER_PROP).is_null() {
                    SetPropW(window, HOVER_PROP, 1 as _);
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_MOUSELEAVE => {
                RemovePropW(window, HOVER_PROP);
                InvalidateRect(window, null(), 0);
            }
            WM_PAINT | WM_PRINTCLIENT | WM_ERASEBKGND => {
                let parent = GetParent(window);
                if let Some(options) =
                    (GetWindowLongPtrW(parent, GWLP_USERDATA) as *const Options).as_ref()
                {
                    match message {
                        WM_ERASEBKGND => return 1,
                        WM_PRINTCLIENT => options.paint_combo(window, wparam as HDC),
                        _ => {
                            let mut paint = PAINTSTRUCT::default();
                            let dc = BeginPaint(window, &mut paint);
                            options.paint_combo(window, dc);
                            EndPaint(window, &paint);
                        }
                    }
                    return 0;
                }
            }
            WM_NCDESTROY => {
                RemovePropW(window, HOVER_PROP);
                SetWindowLongPtrW(window, GWLP_WNDPROC, original as isize);
                RemovePropW(window, COMBO_PROC);
            }
            _ => {}
        }
        let result = CallWindowProcW(native, window, message, wparam, lparam);
        if matches!(
            message,
            WM_SETFOCUS | WM_KILLFOCUS | CB_SETCURSEL | CB_SHOWDROPDOWN
        ) {
            InvalidateRect(window, null(), 0);
        }
        result
    }
}

fn installed_faces(selected: FaceName) -> Vec<FaceName> {
    let space_mono = FaceName::new("Space Mono");
    let mut faces = vec![space_mono, selected];
    let filters = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    unsafe {
        let dc = GetDC(null_mut());
        if !dc.is_null() {
            EnumFontFamiliesExW(
                dc,
                &filters,
                Some(collect_faces),
                (&raw mut faces) as LPARAM,
                0,
            );
            ReleaseDC(null_mut(), dc);
        }
    }
    let mut named: Vec<_> = faces
        .into_iter()
        .map(|face| (face.name().to_lowercase(), face))
        .collect();
    named.sort_by(|first, second| first.0.cmp(&second.0));
    named.dedup_by(|first, second| first.0 == second.0);
    named.into_iter().map(|(_, face)| face).collect()
}

unsafe extern "system" fn collect_faces(
    font: *const LOGFONTW,
    _: *const TEXTMETRICW,
    kind: u32,
    data: LPARAM,
) -> i32 {
    unsafe {
        if kind & TRUETYPE_FONTTYPE != 0 && (*font).lfFaceName[0] != u16::from(b'@') {
            (&mut *(data as *mut Vec<FaceName>)).push(FaceName((*font).lfFaceName));
        }
    }
    1
}

pub(crate) fn pick_color(window: HWND, current: u32) -> Option<u32> {
    let mut swatches = [0x00ff_ffff; 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: window,
        rgbResult: colorref(current),
        lpCustColors: swatches.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    unsafe {
        // The native dialog brings in the shell DLLs. Keep them off the idle clock's import path.
        let library = LoadLibraryExW(w!("comdlg32.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return None;
        }
        let result =
            GetProcAddress(library, c"ChooseColorW".as_ptr().cast()).is_some_and(|entry| {
                let choose: unsafe extern "system" fn(*mut CHOOSECOLORW) -> i32 =
                    std::mem::transmute(entry);
                choose(&mut dialog) != 0
            });
        FreeLibrary(library);
        result.then(|| colorref(dialog.rgbResult))
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn screen_name(screen: &Display) -> String {
    let name = screen.id.name();
    format!("Display {}", name.rsplit("DISPLAY").next().unwrap_or(&name))
}

fn point(value: LPARAM) -> POINT {
    POINT {
        x: i32::from(value as i16),
        y: i32::from((value >> 16) as i16),
    }
}
