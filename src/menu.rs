use crate::{
    CLOSE_COMMAND, Clock, OPTIONS_COMMAND, POSITION_COMMAND, SECONDS_COMMAND, TRANSPARENCY_COMMAND,
    scale,
    settings::{Position, TRANSPARENCY_LEVELS},
    theme::{self, CornerStyle, Theme, colorref},
    timer_ui, timers,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount64},
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_LEFT,
                VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
            },
            WindowsAndMessaging::*,
        },
    },
    core::PCWSTR,
    w,
};

const MENU_CLASS: PCWSTR = w!("MasaustuSaatiFluentMenu");
const SUBMENU_CLASS: PCWSTR = w!("MasaustuSaatiFluentSubmenu");

const MAIN_WIDTH: i32 = 278;
const SUB_WIDTH: i32 = 232;
const PAD: i32 = 6;
const HEADER_H: i32 = 36;
const STRIP_H: i32 = 54;
const ROW_H: i32 = 34;
const SEP_H: i32 = 9;

#[derive(Clone, Copy)]
enum Glyph {
    Clock = 0xe917,
    Eye = 0xe890,
    Display = 0xe7f4,
    Stopwatch = 0xe916,
    Timer = 0xe823,
    Alarm = 0xea8f,
    Settings = 0xe713,
    Close = 0xe711,
    Play = 0xe768,
    Pause = 0xe769,
    Refresh = 0xe72c,
    Font = 0xe8d2,
    Palette = 0xe790,
    Add = 0xe710,
    Check = 0xe73e,
    Chevron = 0xe76c,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubKind {
    Position,
    Stopwatch,
    Countdown,
    Alarms,
}

#[derive(Clone)]
enum MainRow {
    Header {
        badge: String,
    },
    TransparencyStrip {
        active: usize,
    },
    Toggle {
        icon: Glyph,
        label: &'static str,
        checked: bool,
        command: usize,
    },
    Submenu {
        icon: Glyph,
        label: &'static str,
        badge: String,
        dot_color: Option<u32>,
        kind: SubKind,
    },
    Separator,
    Action {
        icon: Glyph,
        label: &'static str,
        command: usize,
        accent: bool,
        danger: bool,
    },
}

#[derive(Clone)]
enum SubRow {
    Action {
        icon: Option<Glyph>,
        swatch: Option<u32>,
        label: String,
        badge: Option<String>,
        command: usize,
        checked: bool,
        accent: bool,
        disabled: bool,
    },
    Toggle {
        icon: Glyph,
        label: &'static str,
        checked: bool,
        command: usize,
    },
    AlarmEntry {
        label: String,
        enabled: bool,
        toggle_command: usize,
        remove_command: usize,
    },
    Separator,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainHit {
    None,
    Row(usize),
    Transparency(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubHit {
    None,
    Row(usize),
    AlarmRemove(usize),
}

struct MenuFonts {
    body: HFONT,
    semibold: HFONT,
    small: HFONT,
    icon: HFONT,
    icon_small: HFONT,
}

impl MenuFonts {
    fn new(dpi: u32) -> Self {
        let icon_face = theme::icon_font_face();
        Self {
            body: make_font(w!("Segoe UI"), 14, FW_NORMAL, dpi),
            semibold: make_font(w!("Segoe UI"), 14, FW_SEMIBOLD, dpi),
            small: make_font(w!("Segoe UI"), 11, FW_SEMIBOLD, dpi),
            icon: make_font(icon_face, 14, FW_NORMAL, dpi),
            icon_small: make_font(icon_face, 10, FW_NORMAL, dpi),
        }
    }
}

impl Drop for MenuFonts {
    fn drop(&mut self) {
        for font in [
            self.body,
            self.semibold,
            self.small,
            self.icon,
            self.icon_small,
        ] {
            unsafe { DeleteObject(font) };
        }
    }
}

fn make_font(face: PCWSTR, size: i32, weight: u32, dpi: u32) -> HFONT {
    unsafe {
        CreateFontW(
            -scale(size, dpi),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            CLEARTYPE_QUALITY.into(),
            FF_SWISS.into(),
            face,
        )
    }
}

struct MenuState {
    theme: Theme,
    dpi: u32,
    work_area: RECT,
    fonts: MenuFonts,
    main_hwnd: Cell<HWND>,
    sub_hwnd: Cell<HWND>,
    main_rows: Vec<MainRow>,
    main_rects: Vec<RECT>,
    strip_rects: [RECT; 5],
    main_hover: Cell<MainHit>,
    main_pressed: Cell<MainHit>,
    main_tracking: Cell<bool>,
    open_sub: Cell<Option<(usize, SubKind)>>,
    sub_rows: RefCell<Vec<SubRow>>,
    sub_rects: RefCell<Vec<RECT>>,
    sub_hover: Cell<SubHit>,
    sub_pressed: Cell<SubHit>,
    sub_tracking: Cell<bool>,
    // Cached snapshot data for dynamically building submenus
    position: Position,
    stopwatch_running: bool,
    stopwatch_visible: bool,
    stopwatch_color: u32,
    countdown_running: bool,
    countdown_visible: bool,
    countdown_color: u32,
    countdown_duration: u32,
    alarms: [Option<timers::Alarm>; timers::ALARM_LIMIT],
    dwm_rounded: Cell<bool>,
    result: Cell<Option<usize>>,
    closed: Cell<bool>,
}

pub fn show(owner: HWND, clock: &Clock) -> Option<usize> {
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) } == 0 {
        return None;
    }
    let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
    let work_area = crate::work_area(monitor);
    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let theme = Theme::current();
    let settings = clock.settings.get();
    let tick = unsafe { GetTickCount64() };
    let stopwatch = clock.stopwatch.get();
    let countdown = clock.countdown.get();
    let watched = stopwatch.elapsed(tick);
    let remaining = countdown.remaining(tick, settings.timers.duration);

    let active_transparency = TRANSPARENCY_LEVELS
        .iter()
        .position(|&level| level == settings.transparency)
        .unwrap_or(usize::MAX);

    let header_badge = format!(
        "{}% · {}",
        settings.transparency,
        if settings.seconds {
            "HH:MM:SS"
        } else {
            "HH:MM"
        }
    );

    let pos_badge = match settings.position {
        Position::TopCenter => "Top center",
        Position::TopLeft => "Top left",
        Position::TopRight => "Top right",
        Position::BottomCenter => "Bottom center",
        Position::BottomLeft => "Bottom left",
        Position::BottomRight => "Bottom right",
        Position::Last => "Last",
        Position::Custom => "Custom",
    }
    .to_string();

    let (watch_badge, watch_dot) = if stopwatch.running() {
        (short_duration(watched / 1000), Some(0x4cd99b))
    } else if watched > 0 {
        (short_duration(watched / 1000), Some(0xf2b866))
    } else if settings.timers.stopwatch.visible {
        ("Ready".to_string(), None)
    } else {
        ("Hidden".to_string(), None)
    };

    let (count_badge, count_dot) = if countdown.running() {
        (short_duration(remaining.div_ceil(1000)), Some(0x4cd99b))
    } else if countdown.finished() {
        ("Done".to_string(), Some(0xf06a6a))
    } else if settings.timers.countdown.visible {
        (short_duration(remaining.div_ceil(1000)), None)
    } else {
        ("Hidden".to_string(), None)
    };

    let enabled_alarms = settings
        .timers
        .alarms
        .into_iter()
        .flatten()
        .filter(|alarm| alarm.enabled)
        .count();
    let total_alarms = settings.timers.alarms.into_iter().flatten().count();
    let (alarm_badge, alarm_dot) = if enabled_alarms > 0 {
        (format!("{enabled_alarms} on"), Some(0x4cd99b))
    } else if total_alarms > 0 {
        (format!("{total_alarms} off"), None)
    } else {
        ("None".to_string(), None)
    };

    let main_rows = vec![
        MainRow::Header {
            badge: header_badge,
        },
        MainRow::TransparencyStrip {
            active: active_transparency,
        },
        MainRow::Toggle {
            icon: Glyph::Clock,
            label: "Show seconds",
            checked: settings.seconds,
            command: SECONDS_COMMAND,
        },
        MainRow::Submenu {
            icon: Glyph::Display,
            label: "Startup position",
            badge: pos_badge,
            dot_color: None,
            kind: SubKind::Position,
        },
        MainRow::Separator,
        MainRow::Submenu {
            icon: Glyph::Stopwatch,
            label: "Stopwatch",
            badge: watch_badge,
            dot_color: watch_dot,
            kind: SubKind::Stopwatch,
        },
        MainRow::Submenu {
            icon: Glyph::Timer,
            label: "Countdown",
            badge: count_badge,
            dot_color: count_dot,
            kind: SubKind::Countdown,
        },
        MainRow::Submenu {
            icon: Glyph::Alarm,
            label: "Alarms",
            badge: alarm_badge,
            dot_color: alarm_dot,
            kind: SubKind::Alarms,
        },
        MainRow::Separator,
        MainRow::Action {
            icon: Glyph::Settings,
            label: "Options…",
            command: OPTIONS_COMMAND,
            accent: true,
            danger: false,
        },
        MainRow::Action {
            icon: Glyph::Close,
            label: "Close",
            command: CLOSE_COMMAND,
            accent: false,
            danger: true,
        },
    ];

    let (width, height, main_rects, strip_rects) = layout_main(&main_rows, dpi);

    register_classes();

    let origin = clamp_popup(cursor.x, cursor.y, width, height, work_area);
    let state = Box::new(MenuState {
        theme,
        dpi,
        work_area,
        fonts: MenuFonts::new(dpi),
        main_hwnd: Cell::new(null_mut()),
        sub_hwnd: Cell::new(null_mut()),
        main_rows,
        main_rects,
        strip_rects,
        main_hover: Cell::new(MainHit::None),
        main_pressed: Cell::new(MainHit::None),
        main_tracking: Cell::new(false),
        open_sub: Cell::new(None),
        sub_rows: RefCell::new(Vec::new()),
        sub_rects: RefCell::new(Vec::new()),
        sub_hover: Cell::new(SubHit::None),
        sub_pressed: Cell::new(SubHit::None),
        sub_tracking: Cell::new(false),
        position: settings.position,
        stopwatch_running: stopwatch.running(),
        stopwatch_visible: settings.timers.stopwatch.visible,
        stopwatch_color: settings.timers.stopwatch.color,
        countdown_running: countdown.running(),
        countdown_visible: settings.timers.countdown.visible,
        countdown_color: settings.timers.countdown.color,
        countdown_duration: settings.timers.duration,
        alarms: settings.timers.alarms,
        dwm_rounded: Cell::new(false),
        result: Cell::new(None),
        closed: Cell::new(false),
    });

    let raw = Box::into_raw(state);
    let instance = unsafe { GetModuleHandleW(null()) };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            MENU_CLASS,
            w!("Desktop Clock Menu"),
            WS_POPUP | WS_CLIPCHILDREN,
            origin.x,
            origin.y,
            width,
            height,
            owner,
            null_mut(),
            instance,
            null(),
        )
    };
    if hwnd.is_null() {
        unsafe { drop(Box::from_raw(raw)) };
        return None;
    }

    unsafe {
        (*raw).main_hwnd.set(hwnd);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        let rounded = theme::apply_window_chrome(hwnd, theme, CornerStyle::Round);
        (*raw).dwm_rounded.set(rounded);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);

        let mut msg = MSG::default();
        while !(*raw).closed.get() {
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        (*raw).close_submenu();
        if IsWindow(hwnd) != 0 {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DestroyWindow(hwnd);
        }
        let result = (*raw).result.get();
        drop(Box::from_raw(raw));
        result
    }
}

fn register_classes() {
    unsafe {
        let instance = GetModuleHandleW(null());
        let cursor = LoadCursorW(null_mut(), IDC_ARROW);
        let main_class = WNDCLASSW {
            style: CS_DROPSHADOW,
            hInstance: instance,
            lpszClassName: MENU_CLASS,
            hCursor: cursor,
            lpfnWndProc: Some(main_proc),
            ..Default::default()
        };
        RegisterClassW(&main_class);
        let sub_class = WNDCLASSW {
            style: CS_DROPSHADOW,
            hInstance: instance,
            lpszClassName: SUBMENU_CLASS,
            hCursor: cursor,
            lpfnWndProc: Some(sub_proc),
            ..Default::default()
        };
        RegisterClassW(&sub_class);
    }
}

fn layout_main(rows: &[MainRow], dpi: u32) -> (i32, i32, Vec<RECT>, [RECT; 5]) {
    let s = |v| scale(v, dpi);
    let width = s(MAIN_WIDTH);
    let pad = s(PAD);
    let mut y = pad;
    let mut rects = Vec::with_capacity(rows.len());
    let mut strip_rects = [RECT::default(); 5];
    for row in rows {
        let h = match row {
            MainRow::Header { .. } => s(HEADER_H),
            MainRow::TransparencyStrip { .. } => s(STRIP_H),
            MainRow::Separator => s(SEP_H),
            _ => s(ROW_H),
        };
        let rect = RECT {
            left: pad,
            top: y,
            right: width - pad,
            bottom: y + h,
        };
        if matches!(row, MainRow::TransparencyStrip { .. }) {
            let bar_left = rect.left + s(8);
            let bar_right = rect.right - s(8);
            let bar_top = rect.top + s(22);
            let bar_bottom = rect.bottom - s(4);
            let gap = s(4);
            let count = 5;
            let total_w = bar_right - bar_left - gap * (count - 1);
            let seg_w = total_w / count;
            for (i, slot) in strip_rects.iter_mut().enumerate() {
                let left = bar_left + i as i32 * (seg_w + gap);
                let right = if i == 4 { bar_right } else { left + seg_w };
                *slot = RECT {
                    left,
                    top: bar_top,
                    right,
                    bottom: bar_bottom,
                };
            }
        }
        rects.push(rect);
        y += h;
    }
    (width, y + pad, rects, strip_rects)
}

fn layout_sub(rows: &[SubRow], dpi: u32) -> (i32, i32, Vec<RECT>) {
    let s = |v| scale(v, dpi);
    let width = s(SUB_WIDTH);
    let pad = s(PAD);
    let mut y = pad;
    let mut rects = Vec::with_capacity(rows.len());
    for row in rows {
        let h = match row {
            SubRow::Separator => s(SEP_H),
            _ => s(ROW_H),
        };
        rects.push(RECT {
            left: pad,
            top: y,
            right: width - pad,
            bottom: y + h,
        });
        y += h;
    }
    (width, y + pad, rects)
}

fn clamp_popup(x: i32, y: i32, width: i32, height: i32, work: RECT) -> POINT {
    let px = if x + width <= work.right {
        x
    } else {
        x - width
    };
    let py = if y + height <= work.bottom {
        y
    } else {
        y - height
    };
    POINT {
        x: px.clamp(work.left + 4, (work.right - width - 4).max(work.left + 4)),
        y: py.clamp(work.top + 4, (work.bottom - height - 4).max(work.top + 4)),
    }
}

unsafe extern "system" fn main_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *const MenuState;
        let Some(state) = raw.as_ref() else {
            return DefWindowProcW(window, message, wparam, lparam);
        };
        match message {
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut ps);
                state.paint_main(window, dc);
                EndPaint(window, &ps);
            }
            WM_MOUSEMOVE => {
                if !state.main_tracking.replace(true) {
                    track_leave(window);
                }
                let pt = lparam_point(lparam);
                let hit = state.hit_main(pt);
                if hit != state.main_hover.get() {
                    state.main_hover.set(hit);
                    match hit {
                        MainHit::Row(idx) => {
                            if let Some(MainRow::Submenu { kind, .. }) = state.main_rows.get(idx) {
                                state.open_submenu(idx, *kind);
                            } else {
                                state.close_submenu();
                            }
                        }
                        MainHit::Transparency(_) => state.close_submenu(),
                        MainHit::None => {}
                    }
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_MOUSELEAVE => {
                state.main_tracking.set(false);
                if state.open_sub.get().is_none() {
                    state.main_hover.set(MainHit::None);
                    state.main_pressed.set(MainHit::None);
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_LBUTTONDOWN => {
                let hit = state.hit_main(lparam_point(lparam));
                state.main_pressed.set(hit);
                InvalidateRect(window, null(), 0);
            }
            WM_LBUTTONUP => {
                let pressed = state.main_pressed.replace(MainHit::None);
                let hit = state.hit_main(lparam_point(lparam));
                if hit == pressed {
                    state.activate_main(hit);
                } else {
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_KEYDOWN => {
                state.handle_key(wparam as u16);
            }
            WM_ACTIVATE => {
                let active = (wparam & 0xffff) as u32;
                if active == WA_INACTIVE {
                    state.closed.set(true);
                }
            }
            WM_CLOSE | WM_CANCELMODE => {
                state.closed.set(true);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    0
}

unsafe extern "system" fn sub_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *const MenuState;
        let Some(state) = raw.as_ref() else {
            return DefWindowProcW(window, message, wparam, lparam);
        };
        match message {
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut ps);
                state.paint_sub(window, dc);
                EndPaint(window, &ps);
            }
            WM_MOUSEMOVE => {
                if !state.sub_tracking.replace(true) {
                    track_leave(window);
                }
                let hit = state.hit_sub(lparam_point(lparam));
                if hit != state.sub_hover.get() {
                    state.sub_hover.set(hit);
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_MOUSELEAVE => {
                state.sub_tracking.set(false);
                state.sub_hover.set(SubHit::None);
                state.sub_pressed.set(SubHit::None);
                InvalidateRect(window, null(), 0);
            }
            WM_LBUTTONDOWN => {
                let hit = state.hit_sub(lparam_point(lparam));
                state.sub_pressed.set(hit);
                InvalidateRect(window, null(), 0);
            }
            WM_LBUTTONUP => {
                let pressed = state.sub_pressed.replace(SubHit::None);
                let hit = state.hit_sub(lparam_point(lparam));
                if hit == pressed {
                    state.activate_sub(hit);
                } else {
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    0
}

impl MenuState {
    fn hit_main(&self, pt: POINT) -> MainHit {
        for (i, rect) in self.strip_rects.iter().enumerate() {
            if pt_in(*rect, pt) {
                return MainHit::Transparency(i);
            }
        }
        for (i, (row, rect)) in self.main_rows.iter().zip(&self.main_rects).enumerate() {
            if matches!(
                row,
                MainRow::Header { .. } | MainRow::Separator | MainRow::TransparencyStrip { .. }
            ) {
                continue;
            }
            if pt_in(*rect, pt) {
                return MainHit::Row(i);
            }
        }
        MainHit::None
    }

    fn hit_sub(&self, pt: POINT) -> SubHit {
        let rows = self.sub_rows.borrow();
        let rects = self.sub_rects.borrow();
        let s = |v| scale(v, self.dpi);
        for (i, (row, rect)) in rows.iter().zip(rects.iter()).enumerate() {
            if !pt_in(*rect, pt) {
                continue;
            }
            match row {
                SubRow::Separator => return SubHit::None,
                SubRow::Action { disabled: true, .. } => return SubHit::None,
                SubRow::AlarmEntry { .. } => {
                    let remove_rect = alarm_remove_rect(*rect, s(26));
                    if pt_in(remove_rect, pt) {
                        return SubHit::AlarmRemove(i);
                    }
                    return SubHit::Row(i);
                }
                _ => return SubHit::Row(i),
            }
        }
        SubHit::None
    }

    fn activate_main(&self, hit: MainHit) {
        match hit {
            MainHit::Transparency(idx) => {
                self.result.set(Some(TRANSPARENCY_COMMAND + idx));
                self.closed.set(true);
            }
            MainHit::Row(idx) => match self.main_rows.get(idx) {
                Some(MainRow::Toggle { command, .. } | MainRow::Action { command, .. }) => {
                    self.result.set(Some(*command));
                    self.closed.set(true);
                }
                Some(MainRow::Submenu { kind, .. }) => {
                    self.open_submenu(idx, *kind);
                }
                _ => {}
            },
            MainHit::None => {}
        }
    }

    fn activate_sub(&self, hit: SubHit) {
        let rows = self.sub_rows.borrow();
        let cmd = match hit {
            SubHit::Row(idx) => match rows.get(idx) {
                Some(SubRow::Action {
                    command,
                    disabled: false,
                    ..
                }) => Some(*command),
                Some(SubRow::Toggle { command, .. }) => Some(*command),
                Some(SubRow::AlarmEntry { toggle_command, .. }) => Some(*toggle_command),
                _ => None,
            },
            SubHit::AlarmRemove(idx) => match rows.get(idx) {
                Some(SubRow::AlarmEntry { remove_command, .. }) => Some(*remove_command),
                _ => None,
            },
            SubHit::None => None,
        };
        if let Some(cmd) = cmd {
            self.result.set(Some(cmd));
            self.closed.set(true);
        }
    }

    fn handle_key(&self, key: u16) {
        match key {
            VK_ESCAPE => {
                if self.open_sub.get().is_some() {
                    self.close_submenu();
                } else {
                    self.closed.set(true);
                }
            }
            VK_DOWN | VK_UP => {
                let forward = key == VK_DOWN;
                if self.open_sub.get().is_some() {
                    self.step_sub_hover(forward);
                } else {
                    self.step_main_hover(forward);
                }
            }
            VK_RIGHT => {
                if let MainHit::Row(idx) = self.main_hover.get()
                    && let Some(MainRow::Submenu { kind, .. }) = self.main_rows.get(idx)
                {
                    self.open_submenu(idx, *kind);
                    self.step_sub_hover(true);
                }
            }
            VK_LEFT => {
                if self.open_sub.get().is_some() {
                    self.close_submenu();
                }
            }
            VK_RETURN | VK_SPACE => {
                if self.open_sub.get().is_some() && self.sub_hover.get() != SubHit::None {
                    self.activate_sub(self.sub_hover.get());
                } else {
                    self.activate_main(self.main_hover.get());
                }
            }
            _ => {}
        }
    }

    fn step_main_hover(&self, forward: bool) {
        let interactive: Vec<usize> = self
            .main_rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                matches!(
                    row,
                    MainRow::Toggle { .. } | MainRow::Submenu { .. } | MainRow::Action { .. }
                )
                .then_some(i)
            })
            .collect();
        if interactive.is_empty() {
            return;
        }
        let current = match self.main_hover.get() {
            MainHit::Row(idx) => interactive.iter().position(|&i| i == idx),
            _ => None,
        };
        let next = match (current, forward) {
            (None, true) => 0,
            (None, false) => interactive.len() - 1,
            (Some(pos), true) => (pos + 1) % interactive.len(),
            (Some(pos), false) => (pos + interactive.len() - 1) % interactive.len(),
        };
        self.main_hover.set(MainHit::Row(interactive[next]));
        unsafe { InvalidateRect(self.main_hwnd.get(), null(), 0) };
    }

    fn step_sub_hover(&self, forward: bool) {
        let rows = self.sub_rows.borrow();
        let interactive: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| match row {
                SubRow::Separator | SubRow::Action { disabled: true, .. } => None,
                _ => Some(i),
            })
            .collect();
        if interactive.is_empty() {
            return;
        }
        let current = match self.sub_hover.get() {
            SubHit::Row(idx) | SubHit::AlarmRemove(idx) => {
                interactive.iter().position(|&i| i == idx)
            }
            SubHit::None => None,
        };
        let next = match (current, forward) {
            (None, true) => 0,
            (None, false) => interactive.len() - 1,
            (Some(pos), true) => (pos + 1) % interactive.len(),
            (Some(pos), false) => (pos + interactive.len() - 1) % interactive.len(),
        };
        self.sub_hover.set(SubHit::Row(interactive[next]));
        let sub = self.sub_hwnd.get();
        if !sub.is_null() {
            unsafe { InvalidateRect(sub, null(), 0) };
        }
    }

    fn build_sub_rows(&self, kind: SubKind) -> Vec<SubRow> {
        match kind {
            SubKind::Position => {
                let labels = [
                    "Top center",
                    "Top left",
                    "Top right",
                    "Bottom center",
                    "Bottom left",
                    "Bottom right",
                    "Last position",
                ];
                Position::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(idx, pos)| SubRow::Action {
                        icon: None,
                        swatch: None,
                        label: labels[idx].to_string(),
                        badge: None,
                        command: POSITION_COMMAND + idx,
                        checked: pos == self.position,
                        accent: false,
                        disabled: false,
                    })
                    .collect()
            }
            SubKind::Stopwatch => vec![
                SubRow::Action {
                    icon: Some(if self.stopwatch_running {
                        Glyph::Pause
                    } else {
                        Glyph::Play
                    }),
                    swatch: None,
                    label: if self.stopwatch_running {
                        "Pause"
                    } else {
                        "Start / Resume"
                    }
                    .to_string(),
                    badge: None,
                    command: timer_ui::WATCH_TOGGLE,
                    checked: false,
                    accent: true,
                    disabled: false,
                },
                SubRow::Action {
                    icon: Some(Glyph::Refresh),
                    swatch: None,
                    label: "Reset".to_string(),
                    badge: None,
                    command: timer_ui::WATCH_TOGGLE + 1,
                    checked: false,
                    accent: false,
                    disabled: false,
                },
                SubRow::Separator,
                SubRow::Toggle {
                    icon: Glyph::Eye,
                    label: "Show panel",
                    checked: self.stopwatch_visible,
                    command: timer_ui::WATCH_TOGGLE + 4,
                },
                SubRow::Action {
                    icon: Some(Glyph::Font),
                    swatch: None,
                    label: "Change font…".to_string(),
                    badge: None,
                    command: timer_ui::WATCH_TOGGLE + 2,
                    checked: false,
                    accent: false,
                    disabled: false,
                },
                SubRow::Action {
                    icon: Some(Glyph::Palette),
                    swatch: Some(self.stopwatch_color),
                    label: "Change color…".to_string(),
                    badge: None,
                    command: timer_ui::WATCH_TOGGLE + 3,
                    checked: false,
                    accent: false,
                    disabled: false,
                },
            ],
            SubKind::Countdown => vec![
                SubRow::Action {
                    icon: Some(if self.countdown_running {
                        Glyph::Pause
                    } else {
                        Glyph::Play
                    }),
                    swatch: None,
                    label: if self.countdown_running {
                        "Pause"
                    } else {
                        "Start / Resume"
                    }
                    .to_string(),
                    badge: None,
                    command: timer_ui::COUNT_TOGGLE,
                    checked: false,
                    accent: true,
                    disabled: false,
                },
                SubRow::Action {
                    icon: Some(Glyph::Refresh),
                    swatch: None,
                    label: "Reset".to_string(),
                    badge: None,
                    command: timer_ui::COUNT_TOGGLE + 1,
                    checked: false,
                    accent: false,
                    disabled: false,
                },
                SubRow::Action {
                    icon: Some(Glyph::Timer),
                    swatch: None,
                    label: "Set duration…".to_string(),
                    badge: Some(short_duration(u64::from(self.countdown_duration))),
                    command: timer_ui::COUNT_TOGGLE + 5,
                    checked: false,
                    accent: false,
                    disabled: false,
                },
                SubRow::Separator,
                SubRow::Toggle {
                    icon: Glyph::Eye,
                    label: "Show panel",
                    checked: self.countdown_visible,
                    command: timer_ui::COUNT_TOGGLE + 4,
                },
                SubRow::Action {
                    icon: Some(Glyph::Font),
                    swatch: None,
                    label: "Change font…".to_string(),
                    badge: None,
                    command: timer_ui::COUNT_TOGGLE + 2,
                    checked: false,
                    accent: false,
                    disabled: false,
                },
                SubRow::Action {
                    icon: Some(Glyph::Palette),
                    swatch: Some(self.countdown_color),
                    label: "Change color…".to_string(),
                    badge: None,
                    command: timer_ui::COUNT_TOGGLE + 3,
                    checked: false,
                    accent: false,
                    disabled: false,
                },
            ],
            SubKind::Alarms => {
                let mut rows = vec![SubRow::Action {
                    icon: Some(Glyph::Add),
                    swatch: None,
                    label: "Add daily alarm…".to_string(),
                    badge: None,
                    command: timer_ui::ADD_ALARM,
                    checked: false,
                    accent: true,
                    disabled: self.alarms.iter().all(Option::is_some),
                }];
                let mut active: Vec<(usize, timers::Alarm)> = self
                    .alarms
                    .into_iter()
                    .enumerate()
                    .filter_map(|(slot, alarm)| Some((slot, alarm?)))
                    .collect();
                active.sort_by_key(|(_, alarm)| alarm.minute);
                rows.push(SubRow::Separator);
                if active.is_empty() {
                    rows.push(SubRow::Action {
                        icon: None,
                        swatch: None,
                        label: "No alarms set".to_string(),
                        badge: None,
                        command: 0,
                        checked: false,
                        accent: false,
                        disabled: true,
                    });
                } else {
                    for (slot, alarm) in active {
                        rows.push(SubRow::AlarmEntry {
                            label: format!("{:02}:{:02}", alarm.minute / 60, alarm.minute % 60),
                            enabled: alarm.enabled,
                            toggle_command: timer_ui::TOGGLE_ALARM + slot,
                            remove_command: timer_ui::REMOVE_ALARM + slot,
                        });
                    }
                }
                rows
            }
        }
    }

    fn open_submenu(&self, row_idx: usize, kind: SubKind) {
        if self.open_sub.get() == Some((row_idx, kind)) {
            return;
        }
        self.close_submenu();
        let rows = self.build_sub_rows(kind);
        let (width, height, rects) = layout_sub(&rows, self.dpi);
        self.sub_rows.replace(rows);
        self.sub_rects.replace(rects);
        self.sub_hover.set(SubHit::None);
        self.sub_pressed.set(SubHit::None);
        self.sub_tracking.set(false);
        self.open_sub.set(Some((row_idx, kind)));

        let main = self.main_hwnd.get();
        let mut main_rect = RECT::default();
        unsafe { GetWindowRect(main, &mut main_rect) };
        let row_rect = self.main_rects[row_idx];
        let gap = scale(4, self.dpi);
        let work = self.work_area;
        let x = if main_rect.right + gap + width <= work.right {
            main_rect.right + gap
        } else {
            (main_rect.left - gap - width).max(work.left + 4)
        };
        let y = (main_rect.top + row_rect.top - scale(PAD, self.dpi))
            .clamp(work.top + 4, (work.bottom - height - 4).max(work.top + 4));

        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                SUBMENU_CLASS,
                w!("Desktop Clock Submenu"),
                WS_POPUP | WS_CLIPCHILDREN,
                x,
                y,
                width,
                height,
                main,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if !hwnd.is_null() {
                self.sub_hwnd.set(hwnd);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (self as *const Self) as isize);
                theme::apply_window_chrome(hwnd, self.theme, CornerStyle::Round);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
            }
            InvalidateRect(main, null(), 0);
        }
    }

    fn close_submenu(&self) {
        let sub = self.sub_hwnd.replace(null_mut());
        let had = self.open_sub.take().is_some();
        if !sub.is_null() {
            unsafe {
                SetWindowLongPtrW(sub, GWLP_USERDATA, 0);
                if IsWindow(sub) != 0 {
                    DestroyWindow(sub);
                }
            }
        }
        if had {
            let main = self.main_hwnd.get();
            if !main.is_null() {
                unsafe { InvalidateRect(main, null(), 0) };
            }
        }
    }

    fn paint_main(&self, window: HWND, target_dc: HDC) {
        let mut client = RECT::default();
        unsafe { GetClientRect(window, &mut client) };
        with_double_buffer(target_dc, client, |dc| {
            let t = self.theme;
            let s = |v| scale(v, self.dpi);
            fill_rect(dc, client, t.menu_bg);
            if !self.dwm_rounded.get() {
                draw_frame_border(dc, client, t.menu_border);
            }

            let hover = self.main_hover.get();
            let pressed = self.main_pressed.get();
            let open_row = self.open_sub.get().map(|(idx, _)| idx);

            for (i, (row, &rect)) in self.main_rows.iter().zip(&self.main_rects).enumerate() {
                match row {
                    MainRow::Header { badge } => {
                        let icon_box = RECT {
                            left: rect.left + s(6),
                            top: rect.top + s(6),
                            right: rect.left + s(28),
                            bottom: rect.bottom - s(6),
                        };
                        draw_round_rect(dc, icon_box, s(7), t.accent_soft, t.accent_soft);
                        draw_glyph(dc, self.fonts.icon, Glyph::Clock, icon_box, t.accent_ink);
                        draw_text(
                            dc,
                            self.fonts.semibold,
                            "Desktop Clock",
                            RECT {
                                left: rect.left + s(35),
                                top: rect.top,
                                right: rect.right - s(92),
                                bottom: rect.bottom,
                            },
                            t.text,
                            DT_LEFT,
                        );
                        let badge_rect = RECT {
                            left: rect.right - s(106),
                            top: rect.top + s(8),
                            right: rect.right - s(6),
                            bottom: rect.bottom - s(8),
                        };
                        draw_text(
                            dc,
                            self.fonts.small,
                            badge,
                            badge_rect,
                            t.text_secondary,
                            DT_RIGHT,
                        );
                        fill_rect(
                            dc,
                            RECT {
                                left: rect.left + s(6),
                                top: rect.bottom - 1,
                                right: rect.right - s(6),
                                bottom: rect.bottom,
                            },
                            t.border,
                        );
                    }
                    MainRow::TransparencyStrip { active } => {
                        draw_text(
                            dc,
                            self.fonts.small,
                            "Background transparency",
                            RECT {
                                left: rect.left + s(8),
                                top: rect.top + s(3),
                                right: rect.right - s(8),
                                bottom: rect.top + s(19),
                            },
                            t.text_secondary,
                            DT_LEFT,
                        );
                        let labels = ["0%", "25%", "50%", "75%", "100%"];
                        for (idx, &seg) in self.strip_rects.iter().enumerate() {
                            let is_active = *active == idx;
                            let is_hover = hover == MainHit::Transparency(idx);
                            let is_pressed = pressed == MainHit::Transparency(idx);
                            let (bg, border, fg) = if is_active {
                                (
                                    if is_pressed {
                                        t.accent_pressed
                                    } else if is_hover {
                                        t.accent_hover
                                    } else {
                                        t.accent
                                    },
                                    t.accent,
                                    t.accent_text,
                                )
                            } else if is_pressed {
                                (t.surface_pressed, t.border_strong, t.text)
                            } else if is_hover {
                                (t.menu_hover, t.border_strong, t.text)
                            } else {
                                (t.surface_subtle, t.border, t.text_secondary)
                            };
                            draw_round_rect(dc, seg, s(7), bg, border);
                            draw_text(dc, self.fonts.small, labels[idx], seg, fg, DT_CENTER);
                        }
                    }
                    MainRow::Toggle {
                        icon,
                        label,
                        checked,
                        ..
                    } => {
                        let is_hover = hover == MainHit::Row(i);
                        let is_pressed = pressed == MainHit::Row(i);
                        if is_hover || is_pressed {
                            let bg = if is_pressed {
                                t.surface_pressed
                            } else {
                                t.menu_hover
                            };
                            draw_round_rect(dc, rect, s(7), bg, bg);
                        }
                        draw_glyph(
                            dc,
                            self.fonts.icon,
                            *icon,
                            RECT {
                                left: rect.left + s(8),
                                right: rect.left + s(28),
                                ..rect
                            },
                            if *checked {
                                t.accent_ink
                            } else {
                                t.text_secondary
                            },
                        );
                        draw_text(
                            dc,
                            self.fonts.body,
                            label,
                            RECT {
                                left: rect.left + s(34),
                                right: rect.right - s(48),
                                ..rect
                            },
                            t.text,
                            DT_LEFT,
                        );
                        draw_mini_toggle(
                            dc,
                            rect.right - s(40),
                            (rect.top + rect.bottom) / 2,
                            self.dpi,
                            t,
                            *checked,
                        );
                    }
                    MainRow::Submenu {
                        icon,
                        label,
                        badge,
                        dot_color,
                        ..
                    } => {
                        let is_hover = hover == MainHit::Row(i) || open_row == Some(i);
                        if is_hover {
                            draw_round_rect(dc, rect, s(7), t.menu_hover, t.menu_hover);
                        }
                        draw_glyph(
                            dc,
                            self.fonts.icon,
                            *icon,
                            RECT {
                                left: rect.left + s(8),
                                right: rect.left + s(28),
                                ..rect
                            },
                            if open_row == Some(i) {
                                t.accent_ink
                            } else {
                                t.text_secondary
                            },
                        );
                        draw_text(
                            dc,
                            self.fonts.body,
                            label,
                            RECT {
                                left: rect.left + s(34),
                                right: rect.right - s(92),
                                ..rect
                            },
                            t.text,
                            DT_LEFT,
                        );
                        if let Some(dot) = dot_color {
                            let cy = (rect.top + rect.bottom) / 2;
                            let r = s(3).max(2);
                            let dot_x =
                                rect.right - s(26) - text_width(dc, self.fonts.small, badge) - s(9);
                            draw_circle(dc, dot_x, cy, r, *dot);
                        }
                        draw_text(
                            dc,
                            self.fonts.small,
                            badge,
                            RECT {
                                left: rect.right - s(106),
                                right: rect.right - s(24),
                                ..rect
                            },
                            t.text_secondary,
                            DT_RIGHT,
                        );
                        draw_glyph(
                            dc,
                            self.fonts.icon_small,
                            Glyph::Chevron,
                            RECT {
                                left: rect.right - s(20),
                                right: rect.right - s(6),
                                ..rect
                            },
                            t.text_secondary,
                        );
                    }
                    MainRow::Separator => {
                        let mid = (rect.top + rect.bottom) / 2;
                        fill_rect(
                            dc,
                            RECT {
                                left: rect.left + s(6),
                                top: mid,
                                right: rect.right - s(6),
                                bottom: mid + 1,
                            },
                            t.border,
                        );
                    }
                    MainRow::Action {
                        icon,
                        label,
                        accent,
                        danger,
                        ..
                    } => {
                        let is_hover = hover == MainHit::Row(i);
                        let is_pressed = pressed == MainHit::Row(i);
                        if is_hover || is_pressed {
                            let bg = if *danger {
                                t.danger_soft
                            } else if is_pressed {
                                t.surface_pressed
                            } else {
                                t.menu_hover
                            };
                            draw_round_rect(dc, rect, s(7), bg, bg);
                        }
                        let icon_color = if *danger && is_hover {
                            t.danger
                        } else if *accent {
                            t.accent_ink
                        } else {
                            t.text_secondary
                        };
                        let text_color = if *danger && is_hover {
                            t.danger
                        } else {
                            t.text
                        };
                        draw_glyph(
                            dc,
                            self.fonts.icon,
                            *icon,
                            RECT {
                                left: rect.left + s(8),
                                right: rect.left + s(28),
                                ..rect
                            },
                            icon_color,
                        );
                        draw_text(
                            dc,
                            if *accent {
                                self.fonts.semibold
                            } else {
                                self.fonts.body
                            },
                            label,
                            RECT {
                                left: rect.left + s(34),
                                right: rect.right - s(10),
                                ..rect
                            },
                            text_color,
                            DT_LEFT,
                        );
                    }
                }
            }
        });
    }

    fn paint_sub(&self, window: HWND, target_dc: HDC) {
        let mut client = RECT::default();
        unsafe { GetClientRect(window, &mut client) };
        with_double_buffer(target_dc, client, |dc| {
            let t = self.theme;
            let s = |v| scale(v, self.dpi);
            fill_rect(dc, client, t.menu_bg);
            if !self.dwm_rounded.get() {
                draw_frame_border(dc, client, t.menu_border);
            }

            let rows = self.sub_rows.borrow();
            let rects = self.sub_rects.borrow();
            let hover = self.sub_hover.get();
            let pressed = self.sub_pressed.get();

            for (i, (row, &rect)) in rows.iter().zip(rects.iter()).enumerate() {
                match row {
                    SubRow::Separator => {
                        let mid = (rect.top + rect.bottom) / 2;
                        fill_rect(
                            dc,
                            RECT {
                                left: rect.left + s(6),
                                top: mid,
                                right: rect.right - s(6),
                                bottom: mid + 1,
                            },
                            t.border,
                        );
                    }
                    SubRow::Action {
                        icon,
                        swatch,
                        label,
                        badge,
                        checked,
                        accent,
                        disabled,
                        ..
                    } => {
                        let is_hover = !*disabled && hover == SubHit::Row(i);
                        let is_pressed = !*disabled && pressed == SubHit::Row(i);
                        if is_hover || is_pressed {
                            let bg = if is_pressed {
                                t.surface_pressed
                            } else {
                                t.menu_hover
                            };
                            draw_round_rect(dc, rect, s(7), bg, bg);
                        } else if *checked {
                            draw_round_rect(dc, rect, s(7), t.accent_soft, t.accent_soft);
                        }
                        if *checked {
                            draw_glyph(
                                dc,
                                self.fonts.icon,
                                Glyph::Check,
                                RECT {
                                    left: rect.left + s(8),
                                    right: rect.left + s(28),
                                    ..rect
                                },
                                t.accent_ink,
                            );
                        } else if let Some(icon) = icon {
                            draw_glyph(
                                dc,
                                self.fonts.icon,
                                *icon,
                                RECT {
                                    left: rect.left + s(8),
                                    right: rect.left + s(28),
                                    ..rect
                                },
                                if *disabled {
                                    t.text_disabled
                                } else if *accent {
                                    t.accent_ink
                                } else {
                                    t.text_secondary
                                },
                            );
                        }
                        let right_pad = if badge.is_some() {
                            s(64)
                        } else if swatch.is_some() {
                            s(32)
                        } else {
                            s(10)
                        };
                        draw_text(
                            dc,
                            if *checked || *accent {
                                self.fonts.semibold
                            } else {
                                self.fonts.body
                            },
                            label,
                            RECT {
                                left: rect.left + s(34),
                                right: rect.right - right_pad,
                                ..rect
                            },
                            if *disabled {
                                t.text_disabled
                            } else if *checked {
                                t.accent_ink
                            } else {
                                t.text
                            },
                            DT_LEFT,
                        );
                        if let Some(color) = swatch {
                            let cy = (rect.top + rect.bottom) / 2;
                            draw_circle_bordered(
                                dc,
                                rect.right - s(17),
                                cy,
                                s(7),
                                *color,
                                t.border_strong,
                            );
                        }
                        if let Some(badge) = badge {
                            draw_text(
                                dc,
                                self.fonts.small,
                                badge,
                                RECT {
                                    left: rect.right - s(66),
                                    right: rect.right - s(10),
                                    ..rect
                                },
                                t.text_secondary,
                                DT_RIGHT,
                            );
                        }
                    }
                    SubRow::Toggle {
                        icon,
                        label,
                        checked,
                        ..
                    } => {
                        let is_hover = hover == SubHit::Row(i);
                        let is_pressed = pressed == SubHit::Row(i);
                        if is_hover || is_pressed {
                            let bg = if is_pressed {
                                t.surface_pressed
                            } else {
                                t.menu_hover
                            };
                            draw_round_rect(dc, rect, s(7), bg, bg);
                        }
                        draw_glyph(
                            dc,
                            self.fonts.icon,
                            *icon,
                            RECT {
                                left: rect.left + s(8),
                                right: rect.left + s(28),
                                ..rect
                            },
                            if *checked {
                                t.accent_ink
                            } else {
                                t.text_secondary
                            },
                        );
                        draw_text(
                            dc,
                            self.fonts.body,
                            label,
                            RECT {
                                left: rect.left + s(34),
                                right: rect.right - s(46),
                                ..rect
                            },
                            t.text,
                            DT_LEFT,
                        );
                        draw_mini_toggle(
                            dc,
                            rect.right - s(38),
                            (rect.top + rect.bottom) / 2,
                            self.dpi,
                            t,
                            *checked,
                        );
                    }
                    SubRow::AlarmEntry { label, enabled, .. } => {
                        let row_hover = hover == SubHit::Row(i);
                        let remove_hover = hover == SubHit::AlarmRemove(i);
                        if row_hover || remove_hover {
                            draw_round_rect(dc, rect, s(7), t.menu_hover, t.menu_hover);
                        }
                        let cy = (rect.top + rect.bottom) / 2;
                        draw_circle(
                            dc,
                            rect.left + s(16),
                            cy,
                            s(3).max(2),
                            if *enabled { 0x4cd99b } else { t.text_disabled },
                        );
                        draw_text(
                            dc,
                            self.fonts.semibold,
                            label,
                            RECT {
                                left: rect.left + s(30),
                                right: rect.right - s(76),
                                ..rect
                            },
                            if *enabled { t.text } else { t.text_secondary },
                            DT_LEFT,
                        );
                        draw_text(
                            dc,
                            self.fonts.small,
                            if *enabled { "On" } else { "Off" },
                            RECT {
                                left: rect.right - s(74),
                                right: rect.right - s(36),
                                ..rect
                            },
                            if *enabled {
                                t.accent_ink
                            } else {
                                t.text_secondary
                            },
                            DT_RIGHT,
                        );
                        let rem = alarm_remove_rect(rect, s(26));
                        if remove_hover {
                            draw_round_rect(dc, rem, s(6), t.danger_soft, t.danger_soft);
                        }
                        draw_glyph(
                            dc,
                            self.fonts.icon_small,
                            Glyph::Close,
                            rem,
                            if remove_hover {
                                t.danger
                            } else {
                                t.text_secondary
                            },
                        );
                    }
                }
            }
        });
    }
}

fn alarm_remove_rect(row: RECT, size: i32) -> RECT {
    let mid = (row.top + row.bottom) / 2;
    RECT {
        left: row.right - size - 3,
        top: mid - size / 2,
        right: row.right - 3,
        bottom: mid + size / 2,
    }
}

fn short_duration(seconds: u64) -> String {
    let h = seconds / 3600;
    let m = (seconds / 60) % 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn track_leave(window: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    unsafe { TrackMouseEvent(&mut tme) };
}

fn lparam_point(lparam: LPARAM) -> POINT {
    POINT {
        x: i32::from(lparam as i16),
        y: i32::from((lparam >> 16) as i16),
    }
}

fn pt_in(rect: RECT, pt: POINT) -> bool {
    pt.x >= rect.left && pt.x < rect.right && pt.y >= rect.top && pt.y < rect.bottom
}

fn with_double_buffer(target_dc: HDC, bounds: RECT, draw: impl FnOnce(HDC)) {
    let w = (bounds.right - bounds.left).max(1);
    let h = (bounds.bottom - bounds.top).max(1);
    unsafe {
        let mem_dc = CreateCompatibleDC(target_dc);
        if mem_dc.is_null() {
            draw(target_dc);
            return;
        }
        let bmp = CreateCompatibleBitmap(target_dc, w, h);
        if bmp.is_null() {
            DeleteDC(mem_dc);
            draw(target_dc);
            return;
        }
        let old = SelectObject(mem_dc, bmp);
        draw(mem_dc);
        BitBlt(target_dc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
    }
}

fn fill_rect(dc: HDC, bounds: RECT, rgb: u32) {
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, colorref(rgb));
        FillRect(dc, &bounds, brush);
    }
}

fn draw_frame_border(dc: HDC, bounds: RECT, rgb: u32) {
    unsafe {
        let brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(dc, colorref(rgb));
        Rectangle(dc, bounds.left, bounds.top, bounds.right, bounds.bottom);
        SelectObject(dc, brush);
        SelectObject(dc, pen);
    }
}

fn draw_round_rect(dc: HDC, bounds: RECT, radius: i32, fill: u32, border: u32) {
    unsafe {
        let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, colorref(fill));
        SetDCPenColor(dc, colorref(border));
        RoundRect(
            dc,
            bounds.left,
            bounds.top,
            bounds.right,
            bounds.bottom,
            radius,
            radius,
        );
        SelectObject(dc, brush);
        SelectObject(dc, pen);
    }
}

fn draw_circle(dc: HDC, cx: i32, cy: i32, r: i32, fill: u32) {
    draw_circle_bordered(dc, cx, cy, r, fill, fill);
}

fn draw_circle_bordered(dc: HDC, cx: i32, cy: i32, r: i32, fill: u32, border: u32) {
    unsafe {
        let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, colorref(fill));
        SetDCPenColor(dc, colorref(border));
        Ellipse(dc, cx - r, cy - r, cx + r, cy + r);
        SelectObject(dc, brush);
        SelectObject(dc, pen);
    }
}

fn draw_mini_toggle(dc: HDC, left: i32, cy: i32, dpi: u32, theme: Theme, on: bool) {
    let s = |v| scale(v, dpi);
    let w = s(32);
    let h = s(18);
    let top = cy - h / 2;
    let track = if on { theme.accent } else { theme.track_off };
    draw_round_rect(
        dc,
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        },
        h,
        track,
        track,
    );
    let pad = s(3).max(2);
    let d = h - pad * 2;
    let tx = if on { left + w - pad - d } else { left + pad };
    let thumb = if on { theme.accent_text } else { theme.thumb };
    draw_round_rect(
        dc,
        RECT {
            left: tx,
            top: top + pad,
            right: tx + d,
            bottom: top + pad + d,
        },
        d,
        thumb,
        thumb,
    );
}

fn text_width(dc: HDC, font: HFONT, label: &str) -> i32 {
    let wide: Vec<u16> = label.encode_utf16().collect();
    let mut extent = windows_sys::Win32::Foundation::SIZE::default();
    unsafe {
        let old = SelectObject(dc, font);
        GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut extent);
        SelectObject(dc, old);
    }
    extent.cx
}

fn draw_text(dc: HDC, font: HFONT, label: &str, mut bounds: RECT, rgb: u32, align: u32) {
    let wide: Vec<u16> = label.encode_utf16().collect();
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colorref(rgb));
        DrawTextW(
            dc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut bounds,
            align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(dc, old);
    }
}

fn draw_glyph(dc: HDC, font: HFONT, icon: Glyph, mut bounds: RECT, rgb: u32) {
    let unit = [icon as u16];
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colorref(rgb));
        DrawTextW(
            dc,
            unit.as_ptr(),
            1,
            &mut bounds,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
}
