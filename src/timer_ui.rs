use crate::{
    Clock, refresh, reposition, scale,
    settings::FaceName,
    theme::{self, CornerStyle, Theme, colorref},
    timers::*,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HWND, LPARAM, LRESULT, POINT, RECT, SYSTEMTIME, WPARAM},
        Graphics::Gdi::*,
        System::{
            LibraryLoader::{
                GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
            },
            SystemInformation::{GetLocalTime, GetTickCount64},
        },
        UI::{
            Controls::{
                DRAWITEMSTRUCT, Dialogs::*, EM_SETLIMITTEXT, EM_SETSEL, ODS_FOCUS, ODS_SELECTED,
                WM_MOUSELEAVE,
            },
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::{
                EnableWindow, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE,
                VK_RETURN,
            },
            WindowsAndMessaging::*,
        },
    },
    core::PCWSTR,
    w,
};

pub const WATCH_TOGGLE: usize = 100;
pub const COUNT_TOGGLE: usize = 110;
pub const ADD_ALARM: usize = 120;
pub const TOGGLE_ALARM: usize = 130;
pub const REMOVE_ALARM: usize = 150;

const INPUT_CLASS: PCWSTR = w!("MasaustuSaatiFluentInput");
const BUTTON_HOVER_PROP: PCWSTR = w!("MasaustuSaati.InputBtnHover");
const BUTTON_PROC_PROP: PCWSTR = w!("MasaustuSaati.InputBtnProc");
const EDIT_PROC_PROP: PCWSTR = w!("MasaustuSaati.InputEditProc");
const EDIT_ID: usize = 101;
const OK_ID: usize = 1;
const CANCEL_ID: usize = 2;
const DIALOG_W: i32 = 368;
const DIALOG_H: i32 = 196;

pub fn command(window: HWND, clock: &Clock, command: usize) -> bool {
    let mut settings = clock.settings.get();
    let previous = settings;
    let state = &mut settings.timers;
    let mut reset_countdown = false;
    let mut changed_alarm = None;
    let now = unsafe { GetTickCount64() };
    match command {
        WATCH_TOGGLE => {
            let mut stopwatch = clock.stopwatch.get();
            stopwatch.toggle(now);
            clock.stopwatch.set(stopwatch);
        }
        101 => clock.stopwatch.set(Stopwatch::default()),
        COUNT_TOGGLE => {
            let mut timer = clock.countdown.get();
            timer.toggle(now, state.duration);
            clock.countdown.set(timer);
        }
        111 => clock.countdown.set(Countdown::default()),
        102..=104 | 112..=114 => {
            let (panel, action) = if command < COUNT_TOGGLE {
                (&mut state.stopwatch, command - WATCH_TOGGLE)
            } else {
                (&mut state.countdown, command - COUNT_TOGGLE)
            };
            match action {
                2 => {
                    if let Some(font) = choose_font(window, panel.font) {
                        panel.font = font;
                    }
                }
                3 => {
                    if let Some(color) = crate::options::pick_color(window, panel.color) {
                        panel.color = color;
                    }
                }
                _ => panel.visible = !panel.visible,
            }
        }
        115 => {
            if let Some(duration) = edit_duration(window, state.duration) {
                state.duration = duration;
                reset_countdown = true;
            }
        }
        ADD_ALARM => {
            let Some(slot) = state.alarms.iter().position(Option::is_none) else {
                warning(
                    window,
                    w!("Remove an existing alarm before adding another."),
                );
                return true;
            };
            if let Some(minute) = edit_alarm(window, &state.alarms, slot) {
                state.alarms[slot] = Some(Alarm {
                    minute,
                    enabled: true,
                });
                changed_alarm = Some((slot, minute));
            }
        }
        id if (TOGGLE_ALARM..TOGGLE_ALARM + ALARM_LIMIT).contains(&id) => {
            let slot = id - TOGGLE_ALARM;
            if let Some(alarm) = &mut state.alarms[slot] {
                alarm.enabled = !alarm.enabled;
                changed_alarm = Some((slot, alarm.minute));
            }
        }
        id if (REMOVE_ALARM..REMOVE_ALARM + ALARM_LIMIT).contains(&id) => {
            state.alarms[id - REMOVE_ALARM] = None;
        }
        _ => return false,
    }
    if settings.timers != previous.timers {
        settings = crate::settings::Settings {
            timers: settings.timers,
            ..clock.settings.get()
        };
        if settings.save().is_err() {
            warning(window, w!("Could not save the timer settings."));
            return true;
        }
        clock.settings.set(settings);
        if settings.timers.stopwatch.visible != previous.timers.stopwatch.visible
            || settings.timers.countdown.visible != previous.timers.countdown.visible
        {
            reposition(window, clock);
        }
    }
    if reset_countdown {
        clock.countdown.set(Countdown::default());
    }
    if let Some((slot, minute)) = changed_alarm {
        clock
            .alarm_history
            .borrow_mut()
            .changed(slot, &local_time(), minute);
    }
    refresh(window, clock);
    true
}

pub(crate) fn local_time() -> SYSTEMTIME {
    let mut local = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut local);
    }
    local
}

pub(crate) fn warning(window: HWND, text: PCWSTR) {
    unsafe {
        MessageBoxW(window, text, w!("Desktop Clock"), MB_OK | MB_ICONWARNING);
    }
}

pub(crate) fn choose_font(window: HWND, current: FaceName) -> Option<FaceName> {
    let mut font = LOGFONTW {
        lfHeight: -27,
        lfFaceName: current.0,
        ..Default::default()
    };
    let mut dialog = CHOOSEFONTW {
        lStructSize: size_of::<CHOOSEFONTW>() as u32,
        hwndOwner: window,
        lpLogFont: &mut font,
        Flags: CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_NOSIZESEL | CF_NOSTYLESEL,
        ..Default::default()
    };
    unsafe {
        let library = LoadLibraryExW(w!("comdlg32.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return None;
        }
        let accepted =
            GetProcAddress(library, c"ChooseFontW".as_ptr().cast()).is_some_and(|entry| {
                let choose: unsafe extern "system" fn(*mut CHOOSEFONTW) -> i32 =
                    std::mem::transmute(entry);
                choose(&mut dialog) != 0
            });
        FreeLibrary(library);
        accepted.then_some(FaceName(font.lfFaceName))
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Duration,
    Alarm(bool),
}

struct InputDialog {
    kind: Kind,
    title: &'static str,
    hint: &'static str,
    theme: Theme,
    dpi: u32,
    edit: HWND,
    edit_rect: RECT,
    font_title: HFONT,
    font_body: HFONT,
    font_small: HFONT,
    edit_brush: HBRUSH,
    error: RefCell<Option<&'static str>>,
    result: Cell<Option<u32>>,
    closed: Cell<bool>,
}

impl Drop for InputDialog {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.font_title);
            DeleteObject(self.font_body);
            DeleteObject(self.font_small);
            DeleteObject(self.edit_brush);
        }
    }
}

fn input(owner: HWND, kind: Kind, initial: &str) -> Option<u32> {
    let (title, hint) = match kind {
        Kind::Duration => (
            "Set countdown duration",
            "Enter duration as HH:MM:SS (e.g. 00:05:00)",
        ),
        Kind::Alarm(editing) => (
            if editing {
                "Edit daily alarm"
            } else {
                "Add daily alarm"
            },
            "Enter 24-hour local time as HH:MM (e.g. 08:30)",
        ),
    };
    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let theme = Theme::current();
    let s = |v| scale(v, dpi);
    let instance = unsafe { GetModuleHandleW(null()) };
    unsafe {
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: INPUT_CLASS,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpfnWndProc: Some(input_proc),
            ..Default::default()
        };
        RegisterClassW(&class);
    }

    let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: s(DIALOG_W),
        bottom: s(DIALOG_H),
    };
    unsafe {
        AdjustWindowRectExForDpi(&mut outer, style, 0, WS_EX_DLGMODALFRAME, dpi);
    }
    let width = outer.right - outer.left;
    let height = outer.bottom - outer.top;

    let mut owner_rect = RECT::default();
    let center = if !owner.is_null() && unsafe { GetWindowRect(owner, &mut owner_rect) } != 0 {
        POINT {
            x: (owner_rect.left + owner_rect.right) / 2,
            y: (owner_rect.top + owner_rect.bottom) / 2,
        }
    } else {
        let mut cursor = POINT::default();
        unsafe { GetCursorPos(&mut cursor) };
        cursor
    };
    let monitor = unsafe { MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST) };
    let work = crate::work_area(monitor);
    let x =
        (center.x - width / 2).clamp(work.left + 8, (work.right - width - 8).max(work.left + 8));
    let y =
        (center.y - height / 2).clamp(work.top + 8, (work.bottom - height - 8).max(work.top + 8));

    let make_font = |size: i32, weight: u32| unsafe {
        CreateFontW(
            -s(size),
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
            w!("Segoe UI"),
        )
    };

    let edit_rect = RECT {
        left: s(20),
        top: s(68),
        right: s(DIALOG_W - 20),
        bottom: s(106),
    };

    let dialog = Box::new(InputDialog {
        kind,
        title,
        hint,
        theme,
        dpi,
        edit: null_mut(),
        edit_rect,
        font_title: make_font(16, FW_SEMIBOLD),
        font_body: make_font(14, FW_NORMAL),
        font_small: make_font(12, FW_NORMAL),
        edit_brush: unsafe { CreateSolidBrush(colorref(theme.surface_subtle)) },
        error: RefCell::new(None),
        result: Cell::new(None),
        closed: Cell::new(false),
    });
    let raw = Box::into_raw(dialog);
    let title_w = wide(title);
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            INPUT_CLASS,
            title_w.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            owner,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        unsafe { drop(Box::from_raw(raw)) };
        return None;
    }

    unsafe {
        SetWindowLongPtrW(window, GWLP_USERDATA, raw as isize);
        theme::apply_window_chrome(window, theme, CornerStyle::Round);

        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            wide(initial).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            edit_rect.left + s(12),
            edit_rect.top + s(9),
            (edit_rect.right - edit_rect.left) - s(24),
            (edit_rect.bottom - edit_rect.top) - s(16),
            window,
            EDIT_ID as HMENU,
            instance,
            null(),
        );
        (*raw).edit = edit;
        SendMessageW(edit, WM_SETFONT, (*raw).font_body as WPARAM, 1);
        SendMessageW(edit, EM_SETLIMITTEXT, 8, 0);
        SendMessageW(edit, EM_SETSEL, 0, -1);
        let orig_edit = GetWindowLongPtrW(edit, GWLP_WNDPROC);
        if orig_edit != 0 && SetPropW(edit, EDIT_PROC_PROP, orig_edit as _) != 0 {
            SetWindowLongPtrW(edit, GWLP_WNDPROC, input_edit_proc as *const () as isize);
        }

        for (id, label, bx, bw) in [
            (CANCEL_ID, w!("Cancel"), DIALOG_W - 208, 88),
            (OK_ID, w!("Save"), DIALOG_W - 110, 90),
        ] {
            let btn = CreateWindowExW(
                0,
                w!("BUTTON"),
                label,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                s(bx),
                s(DIALOG_H - 48),
                s(bw),
                s(34),
                window,
                id as HMENU,
                instance,
                null(),
            );
            SendMessageW(btn, WM_SETFONT, (*raw).font_body as WPARAM, 1);
            let orig_btn = GetWindowLongPtrW(btn, GWLP_WNDPROC);
            if orig_btn != 0 && SetPropW(btn, BUTTON_PROC_PROP, orig_btn as _) != 0 {
                SetWindowLongPtrW(btn, GWLP_WNDPROC, input_btn_proc as *const () as isize);
            }
        }

        let owner_was_enabled = !owner.is_null() && EnableWindow(owner, 0) == 0;
        ShowWindow(window, SW_SHOWNORMAL);
        SetForegroundWindow(window);
        SetFocus(edit);

        let mut msg = MSG::default();
        while !(*raw).closed.get() {
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if IsDialogMessageW(window, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if owner_was_enabled {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
        if IsWindow(window) != 0 {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            DestroyWindow(window);
        }
        let result = (*raw).result.get();
        drop(Box::from_raw(raw));
        result
    }
}

unsafe extern "system" fn input_edit_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let orig = GetPropW(window, EDIT_PROC_PROP);
        if orig.is_null() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let native: WNDPROC = Some(std::mem::transmute::<
            *mut std::ffi::c_void,
            unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        >(orig));
        if message == WM_KEYDOWN {
            let key = wparam as u16;
            if key == VK_RETURN {
                PostMessageW(GetParent(window), WM_COMMAND, OK_ID, 0);
                return 0;
            }
            if key == VK_ESCAPE {
                PostMessageW(GetParent(window), WM_COMMAND, CANCEL_ID, 0);
                return 0;
            }
        }
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_WNDPROC, orig as isize);
            RemovePropW(window, EDIT_PROC_PROP);
        }
        CallWindowProcW(native, window, message, wparam, lparam)
    }
}

unsafe extern "system" fn input_btn_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let orig = GetPropW(window, BUTTON_PROC_PROP);
        if orig.is_null() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let native: WNDPROC = Some(std::mem::transmute::<
            *mut std::ffi::c_void,
            unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        >(orig));
        match message {
            WM_MOUSEMOVE => {
                if GetPropW(window, BUTTON_HOVER_PROP).is_null() {
                    SetPropW(window, BUTTON_HOVER_PROP, 1 as _);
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
                RemovePropW(window, BUTTON_HOVER_PROP);
                InvalidateRect(window, null(), 0);
            }
            WM_NCDESTROY => {
                RemovePropW(window, BUTTON_HOVER_PROP);
                SetWindowLongPtrW(window, GWLP_WNDPROC, orig as isize);
                RemovePropW(window, BUTTON_PROC_PROP);
            }
            _ => {}
        }
        CallWindowProcW(native, window, message, wparam, lparam)
    }
}

unsafe extern "system" fn input_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *const InputDialog;
        let Some(dlg) = raw.as_ref() else {
            return DefWindowProcW(window, message, wparam, lparam);
        };
        match message {
            WM_ERASEBKGND => return 1,
            WM_CTLCOLOREDIT => {
                let dc = wparam as HDC;
                SetTextColor(dc, colorref(dlg.theme.text));
                SetBkColor(dc, colorref(dlg.theme.surface_subtle));
                return dlg.edit_brush as LRESULT;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut ps);
                dlg.paint(window, dc);
                EndPaint(window, &ps);
            }
            WM_DRAWITEM => {
                dlg.paint_button(&*(lparam as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_COMMAND => {
                let id = wparam & 0xffff;
                let event = (wparam >> 16) as u32;
                match (id, event) {
                    (OK_ID, BN_CLICKED) => dlg.submit(window),
                    (CANCEL_ID, BN_CLICKED) => dlg.closed.set(true),
                    (EDIT_ID, EN_SETFOCUS | EN_KILLFOCUS) => {
                        InvalidateRect(window, &dlg.edit_rect, 0);
                    }
                    _ => {}
                }
            }
            WM_CLOSE => dlg.closed.set(true),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    0
}

impl InputDialog {
    fn submit(&self, window: HWND) {
        let mut text = [0u16; 12];
        let len = unsafe { GetWindowTextW(self.edit, text.as_mut_ptr(), text.len() as i32) };
        let parsed_text = String::from_utf16_lossy(&text[..len.max(0) as usize]);
        let value = match self.kind {
            Kind::Duration => parse_duration(&parsed_text),
            Kind::Alarm(_) => parse_alarm(&parsed_text).map(u32::from),
        };
        if let Some(value) = value {
            self.result.set(Some(value));
            self.closed.set(true);
        } else {
            *self.error.borrow_mut() = Some(match self.kind {
                Kind::Duration => "Enter a valid duration from 00:00:01 to 99:59:59.",
                Kind::Alarm(_) => "Enter a valid 24-hour time from 00:00 to 23:59.",
            });
            unsafe {
                InvalidateRect(window, null(), 0);
                SetFocus(self.edit);
            }
        }
    }

    fn paint(&self, window: HWND, dc: HDC) {
        let mut client = RECT::default();
        unsafe { GetClientRect(window, &mut client) };
        let t = self.theme;
        let s = |v| scale(v, self.dpi);
        let fill_rect = |r: RECT, rgb: u32| unsafe {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, colorref(rgb));
            FillRect(dc, &r, brush);
        };
        fill_rect(client, t.window_bg);
        let footer_top = client.bottom - s(60);
        fill_rect(
            RECT {
                left: 0,
                top: footer_top,
                right: client.right,
                bottom: client.bottom,
            },
            t.surface,
        );
        fill_rect(
            RECT {
                left: 0,
                top: footer_top,
                right: client.right,
                bottom: footer_top + 1,
            },
            t.border,
        );

        let draw_str = |font: HFONT, text: &str, mut rect: RECT, rgb: u32| {
            let encoded = wide(text);
            unsafe {
                let old = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, colorref(rgb));
                DrawTextW(
                    dc,
                    encoded.as_ptr(),
                    (encoded.len() - 1) as i32,
                    &mut rect,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                SelectObject(dc, old);
            }
        };

        draw_str(
            self.font_title,
            self.title,
            RECT {
                left: s(20),
                top: s(14),
                right: client.right - s(20),
                bottom: s(38),
            },
            t.text,
        );
        draw_str(
            self.font_small,
            self.hint,
            RECT {
                left: s(20),
                top: s(40),
                right: client.right - s(20),
                bottom: s(58),
            },
            t.text_secondary,
        );

        let has_error = self.error.borrow().is_some();
        let border = if has_error { t.danger } else { t.accent };
        unsafe {
            let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCBrushColor(dc, colorref(t.surface_subtle));
            SetDCPenColor(dc, colorref(border));
            RoundRect(
                dc,
                self.edit_rect.left,
                self.edit_rect.top,
                self.edit_rect.right,
                self.edit_rect.bottom,
                s(10),
                s(10),
            );
            SelectObject(dc, brush);
            SelectObject(dc, pen);
        }

        if let Some(err) = *self.error.borrow() {
            draw_str(
                self.font_small,
                err,
                RECT {
                    left: s(20),
                    top: s(112),
                    right: client.right - s(20),
                    bottom: s(130),
                },
                t.danger,
            );
        }
    }

    fn paint_button(&self, item: &DRAWITEMSTRUCT) {
        let dc = item.hDC;
        let bounds = item.rcItem;
        let t = self.theme;
        let s = |v| scale(v, self.dpi);
        let pressed = item.itemState & ODS_SELECTED != 0;
        let focused = item.itemState & ODS_FOCUS != 0;
        let hovered = unsafe { !GetPropW(item.hwndItem, BUTTON_HOVER_PROP).is_null() };
        let primary = item.CtlID as usize == OK_ID;

        unsafe {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, colorref(t.surface));
            FillRect(dc, &bounds, brush);
        }

        let (bg, border, fg) = if primary {
            let fill = if pressed {
                t.accent_pressed
            } else if hovered {
                t.accent_hover
            } else {
                t.accent
            };
            (fill, if focused { t.text } else { fill }, t.accent_text)
        } else {
            let fill = if pressed {
                t.surface_pressed
            } else if hovered {
                t.surface_hover
            } else {
                t.surface_subtle
            };
            (
                fill,
                if focused { t.accent } else { t.border_strong },
                t.text,
            )
        };

        unsafe {
            let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCBrushColor(dc, colorref(bg));
            SetDCPenColor(dc, colorref(border));
            RoundRect(
                dc,
                bounds.left,
                bounds.top,
                bounds.right,
                bounds.bottom,
                s(9),
                s(9),
            );
            SelectObject(dc, brush);
            SelectObject(dc, pen);
        }

        let label = if primary { "Save" } else { "Cancel" };
        let encoded = wide(label);
        let mut r = bounds;
        unsafe {
            let old = SelectObject(dc, self.font_body);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, colorref(fg));
            DrawTextW(
                dc,
                encoded.as_ptr(),
                (encoded.len() - 1) as i32,
                &mut r,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(dc, old);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(crate) fn edit_duration(window: HWND, duration: u32) -> Option<u32> {
    let initial = String::from_utf16_lossy(&duration_label(u64::from(duration)));
    input(window, Kind::Duration, &initial)
}

pub(crate) fn edit_alarm(
    window: HWND,
    alarms: &[Option<Alarm>; ALARM_LIMIT],
    slot: usize,
) -> Option<u16> {
    let existing = alarms[slot];
    let local = local_time();
    let initial = existing.map_or(local.wHour * 60 + local.wMinute, |alarm| alarm.minute);
    let text = format!("{:02}:{:02}", initial / 60, initial % 60);
    let minute = input(window, Kind::Alarm(existing.is_some()), &text)? as u16;
    if alarms
        .iter()
        .enumerate()
        .any(|(index, alarm)| index != slot && alarm.is_some_and(|alarm| alarm.minute == minute))
    {
        warning(window, w!("An alarm is already set for that time."));
        return None;
    }
    Some(minute)
}
