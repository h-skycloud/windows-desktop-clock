use super::*;
use crate::theme::{self, Theme, colorref};
use windows_sys::Win32::UI::Controls::{ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};

pub const PREVIEW_CARD: RECT = rect(582, 166, 330, 372);
pub const MAIN_SLIDER: RECT = rect(258, 366, 214, 28);
pub const MAIN_SLIDER_AREA: RECT = rect(254, 336, 304, 66);
pub const MAP_CARD: RECT = rect(242, 92, 670, 298);
pub const MAP_VIEW: RECT = rect(274, 154, 606, 206);
pub const TIMER_CARDS: RECT = rect(242, 92, 670, 294);
pub const WATCH_SLIDER: RECT = rect(350, 230, 134, 28);
pub const COUNT_SLIDER: RECT = rect(692, 230, 134, 28);

#[derive(Clone, Copy)]
enum Icon {
    Settings = 0xe713,
    Palette = 0xe790,
    Display = 0xe7f4,
    Clock = 0xe917,
    Power = 0xe7e8,
    Eye = 0xe890,
    Check = 0xe73e,
    Down = 0xe70d,
    Stopwatch = 0xe916,
    Timer = 0xe823,
    Alarm = 0xea8f,
    Add = 0xe710,
    Refresh = 0xe72c,
    Touch = 0xe815,
    Info = 0xe946,
}

pub struct Fonts {
    pub body: HFONT,
    label: HFONT,
    heading: HFONT,
    small: HFONT,
    small_bold: HFONT,
    icon: HFONT,
    icon_small: HFONT,
}

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        let icon_face = theme::icon_font_face();
        Self {
            body: font(w!("Segoe UI"), 14, FW_NORMAL, dpi),
            label: font(w!("Segoe UI"), 14, FW_SEMIBOLD, dpi),
            heading: font(w!("Segoe UI"), 26, FW_SEMIBOLD, dpi),
            small: font(w!("Segoe UI"), 12, FW_NORMAL, dpi),
            small_bold: font(w!("Segoe UI"), 12, FW_SEMIBOLD, dpi),
            icon: font(icon_face, 15, FW_NORMAL, dpi),
            icon_small: font(icon_face, 12, FW_NORMAL, dpi),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [
            self.body,
            self.label,
            self.heading,
            self.small,
            self.small_bold,
            self.icon,
            self.icon_small,
        ] {
            unsafe { DeleteObject(font) };
        }
    }
}

fn font(face: PCWSTR, size: i32, weight: u32, dpi: u32) -> HFONT {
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

fn is_hovered(hwnd: HWND) -> bool {
    unsafe { !GetPropW(hwnd, HOVER_PROP).is_null() }
}

impl Options {
    pub(super) fn paint_buffered(&self, window: HWND, target_dc: HDC, damage: RECT) {
        let mut client = RECT::default();
        unsafe { GetClientRect(window, &mut client) };
        let w = (client.right - client.left).max(1);
        let h = (client.bottom - client.top).max(1);
        unsafe {
            let mem_dc = CreateCompatibleDC(target_dc);
            if mem_dc.is_null() {
                self.paint(target_dc, damage);
                return;
            }
            let bmp = CreateCompatibleBitmap(target_dc, w, h);
            if bmp.is_null() {
                DeleteDC(mem_dc);
                self.paint(target_dc, damage);
                return;
            }
            let old = SelectObject(mem_dc, bmp);
            self.paint(mem_dc, damage);
            let dx = damage.left.max(0);
            let dy = damage.top.max(0);
            let dw = (damage.right.min(w) - dx).max(0);
            let dh = (damage.bottom.min(h) - dy).max(0);
            if dw > 0 && dh > 0 {
                BitBlt(target_dc, dx, dy, dw, dh, mem_dc, dx, dy, SRCCOPY);
            }
            SelectObject(mem_dc, old);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
        }
    }

    pub(super) fn paint_combo(&self, combo: HWND, dc: HDC) {
        let t = self.theme.get();
        let d = |value| scale(value, self.density.get());
        let mut bounds = RECT::default();
        let mut label = Vec::new();
        let focused = unsafe {
            GetClientRect(combo, &mut bounds);
            let index = SendMessageW(combo, CB_GETCURSEL, 0, 0);
            if index >= 0 {
                let length = SendMessageW(combo, CB_GETLBTEXTLEN, index as usize, 0);
                if length >= 0 {
                    label.resize(length as usize + 1, 0);
                    let count = SendMessageW(
                        combo,
                        CB_GETLBTEXT,
                        index as usize,
                        label.as_mut_ptr() as LPARAM,
                    );
                    label.truncate(count.max(0) as usize);
                }
            }
            GetFocus() == combo || SendMessageW(combo, CB_GETDROPPEDSTATE, 0, 0) != 0
        };
        let hovered = is_hovered(combo);
        let bg = if hovered && !focused {
            t.surface_hover
        } else {
            t.surface_subtle
        };
        let border = if focused {
            t.accent
        } else if hovered {
            t.border_strong
        } else {
            t.border
        };
        fill(dc, bounds, t.surface);
        rounded(dc, bounds, d(9), bg, border);
        let fonts = self.fonts.borrow();
        let arrow = left_cell(bounds, bounds.right - d(28), d(22));
        glyph(
            dc,
            fonts.icon_small,
            Icon::Down,
            arrow,
            if focused {
                t.accent_ink
            } else {
                t.text_secondary
            },
        );
        let label_bounds = RECT {
            left: d(11),
            right: bounds.right - d(32),
            ..bounds
        };
        text_units(dc, fonts.body, &label, label_bounds, t.text, DT_LEFT);
    }

    pub(super) fn paint(&self, dc: HDC, damage: RECT) {
        let dpi = self.density.get();
        let t = self.theme.get();
        let fonts = self.fonts.borrow();
        let canvas = Canvas {
            dc,
            dpi,
            fonts: &fonts,
            theme: t,
        };

        // Base canvas & chrome
        fill(dc, damage, t.window_bg);
        canvas.fill(rect(0, 0, 212, HEIGHT), t.sidebar_bg);
        canvas.fill(rect(212, 0, 1, HEIGHT), t.border);
        canvas.fill(rect(213, 558, WIDTH - 213, HEIGHT - 558), t.surface);
        canvas.fill(rect(213, 558, WIDTH - 213, 1), t.border);

        // Sidebar brand header
        canvas.round(rect(18, 19, 34, 34), 10, t.accent_soft, t.accent_soft);
        canvas.icon(Icon::Clock, rect(18, 19, 34, 34), t.accent_ink);
        canvas.label("Desktop Clock", rect(62, 18, 138, 20), t.text);
        canvas.small(
            concat!("v", env!("CARGO_PKG_VERSION"), " · Native Win32"),
            rect(62, 37, 138, 16),
            t.text_secondary,
        );
        canvas.fill(rect(16, 69, 180, 1), t.border);

        // Sidebar bottom low-power card
        canvas.round(rect(14, 526, 184, 76), 11, t.surface_subtle, t.border);
        circle(
            dc,
            scale(28, dpi),
            scale(545, dpi),
            scale(3, dpi).max(2),
            t.accent,
        );
        canvas.small_bold("Low-Power Engine", rect(38, 536, 148, 18), t.text);
        canvas.small(
            "Coalesced timer · Cached GDI",
            rect(24, 558, 164, 16),
            t.text_secondary,
        );
        canvas.small(
            "Right-click digits for menu",
            rect(24, 576, 164, 16),
            t.text_secondary,
        );

        // Page title header
        let (heading, description) = match self.page.get() {
            0 => ("General", "Windows startup behavior and time precision."),
            1 => (
                "Appearance",
                "Customize typography, colors, presets, and transparency with live preview.",
            ),
            2 => (
                "Position",
                "Arrange placement across monitors, edge inset, and rotation angle.",
            ),
            _ => (
                "Timers & Alarms",
                "Style stopwatch and countdown panels and schedule daily alarms.",
            ),
        };
        canvas.text(
            heading,
            rect(242, 20, 668, 34),
            t.text,
            fonts.heading,
            DT_LEFT,
        );
        canvas.small(description, rect(243, 56, 668, 20), t.text_secondary);

        match self.page.get() {
            0 => self.paint_general(&canvas),
            1 => self.paint_style(&canvas, damage),
            2 => self.paint_placement(&canvas),
            _ => self.paint_timers(&canvas, damage),
        }

        // Draw styled frames around active numeric EDIT controls
        let focused = unsafe { GetFocus() };
        for child in self.controls.borrow().iter() {
            if child.page == Some(self.page.get()) && numeric_field(child.id) {
                let stroke = if child.handle == focused {
                    t.accent
                } else {
                    t.border_strong
                };
                canvas.round(child.rect, 9, t.surface_subtle, stroke);
            }
        }
    }

    fn paint_general(&self, canvas: &Canvas<'_>) {
        let t = canvas.theme;
        canvas.card(rect(242, 92, 670, 160));
        canvas.fill(rect(260, 172, 634, 1), t.border);

        // Quick Controls & Tips card
        canvas.card(rect(242, 268, 670, 178));
        canvas.icon(Icon::Info, rect(258, 282, 18, 22), t.accent_ink);
        canvas.label("Quick controls", rect(284, 282, 300, 22), t.text);
        for (idx, (icon, title, detail)) in [
            (
                Icon::Display,
                "Drag directly on desktop",
                "Grab the clock anywhere to move it across monitors, or dock precisely in Position.",
            ),
            (
                Icon::Touch,
                "100% transparent mode",
                "When the card background is fully transparent, right-click any digit to open the Fluent menu.",
            ),
            (
                Icon::Stopwatch,
                "One-click timers",
                "Click the Stopwatch or Countdown panel beneath the clock to start, pause, or resume.",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 314 + idx as i32 * 40;
            canvas.round(rect(258, y + 3, 28, 28), 8, t.accent_soft, t.accent_soft);
            canvas.icon_small(icon, rect(258, y + 3, 28, 28), t.accent_ink);
            canvas.small_bold(title, rect(296, y + 1, 590, 16), t.text);
            canvas.small(detail, rect(296, y + 17, 594, 16), t.text_secondary);
        }

        // Architecture & Footprint strip
        canvas.card(rect(242, 462, 670, 74));
        for (idx, (metric, sub)) in [
            ("Pure Win32 + Rust", "No WebView2 or Electron runtime"),
            ("Coalesced Timer", "Sleeps between ticks (~0% idle CPU)"),
            ("Local Settings", "%LOCALAPPDATA%\\MasaustuSaati"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 258 + idx as i32 * 218;
            if idx > 0 {
                canvas.fill(rect(x - 10, 478, 1, 42), t.border);
            }
            canvas.label(metric, rect(x, 478, 200, 20), t.accent_ink);
            canvas.small(sub, rect(x, 500, 204, 18), t.text_secondary);
        }
    }

    fn paint_style(&self, canvas: &Canvas<'_>, damage: RECT) {
        let t = canvas.theme;
        let draft = self.draft.get();

        // Top presets card
        canvas.card(rect(242, 92, 670, 62));
        canvas.small_bold("Presets", rect(258, 114, 62, 18), t.text_secondary);

        // Left controls card
        canvas.card(rect(242, 166, 326, 372));
        canvas.small_bold("Font", rect(258, 180, 294, 18), t.text);
        canvas.small_bold("Digit sizes (px)", rect(258, 248, 294, 18), t.text);
        for (index, label) in ["Hours", "Minutes", "Seconds"].into_iter().enumerate() {
            canvas.small(
                label,
                rect(258 + index as i32 * 103, 270, 88, 18),
                t.text_secondary,
            );
        }
        canvas.small_bold("Background transparency", rect(258, 338, 200, 18), t.text);
        canvas.text(
            &format!("{}%", draft.transparency),
            rect(482, 338, 70, 18),
            t.accent_ink,
            canvas.fonts.small_bold,
            DT_RIGHT,
        );
        canvas.slider(MAIN_SLIDER, draft.transparency);
        canvas.small_bold("Colors", rect(258, 412, 294, 18), t.text);
        canvas.small(
            "Sizes accept 14–96 px. At 100%, only digits render.",
            rect(258, 498, 296, 22),
            t.text_secondary,
        );

        // Right Live Preview card
        canvas.card(PREVIEW_CARD);
        canvas.icon(Icon::Eye, rect(598, 178, 18, 22), t.accent_ink);
        canvas.label("Live preview", rect(622, 178, 124, 22), t.text);

        let viewport = rect(598, 214, 298, 254);
        if intersects(scaled(viewport, canvas.dpi), damage) {
            canvas.preview_backdrop(viewport, self.preview_backdrop.get());
            renderer::preview(
                canvas.dc,
                scaled(rect(612, 226, 270, 230), canvas.dpi),
                canvas.dpi,
                draft,
            );
        }

        // Preview footer summary pills
        let style = draft.appearance;
        canvas.round(rect(598, 480, 144, 42), 9, t.surface_subtle, t.border);
        canvas.round(rect(608, 495, 12, 12), 12, style.ink, t.border_strong);
        canvas.small_bold("Digits", rect(628, 484, 108, 16), t.text);
        canvas.small(
            &format!("#{:06X}", style.ink),
            rect(628, 500, 108, 16),
            t.text_secondary,
        );

        canvas.round(rect(752, 480, 144, 42), 9, t.surface_subtle, t.border);
        canvas.round(
            rect(762, 495, 12, 12),
            12,
            style.background,
            t.border_strong,
        );
        canvas.small_bold(
            if draft.transparency == 100 {
                "Transparent"
            } else {
                "Card fill"
            },
            rect(782, 484, 108, 16),
            t.text,
        );
        canvas.small(
            if draft.transparency == 100 {
                "Digits only".to_string()
            } else {
                format!("#{:06X} · {}%", style.background, 100 - draft.transparency)
            }
            .as_str(),
            rect(782, 500, 108, 16),
            t.text_secondary,
        );
    }

    fn paint_placement(&self, canvas: &Canvas<'_>) {
        let t = canvas.theme;
        canvas.card(MAP_CARD);
        canvas.icon(Icon::Display, rect(258, 106, 18, 22), t.accent_ink);
        canvas.label("Display layout", rect(282, 106, 260, 22), t.text);
        canvas.text(
            "Drag the marker to position the clock",
            rect(620, 108, 276, 20),
            t.text_secondary,
            canvas.fonts.small,
            DT_RIGHT,
        );

        let well_bg = if t.dark { 0x0d1016 } else { 0xe9eef4 };
        canvas.round(rect(258, 140, 638, 234), 12, well_bg, t.border);

        let screens = self.screens.borrow();
        let settings = self.draft.get();
        let placement = settings.placement;
        let selected = displays::selected(&screens, placement.monitor);
        if let Some(map) = Map::new(&screens, scaled(MAP_VIEW, canvas.dpi)) {
            for screen in &*screens {
                let bounds = inset(map.project(screen.area), scale(3, canvas.dpi));
                let active = selected.is_some_and(|active| active.id == screen.id);
                let fill_col = if active {
                    if t.dark { 0x182622 } else { t.accent_soft }
                } else {
                    t.surface
                };
                let stroke_col = if active { t.accent } else { t.border_strong };
                rounded(
                    canvas.dc,
                    bounds,
                    scale(10, canvas.dpi),
                    fill_col,
                    stroke_col,
                );

                // Subtle taskbar strip showing work-area boundary
                let work = inset(map.project(screen.work), scale(3, canvas.dpi));
                if work.bottom < bounds.bottom {
                    let bar_h = (bounds.bottom - work.bottom).max(scale(4, canvas.dpi));
                    fill(
                        canvas.dc,
                        RECT {
                            left: bounds.left + scale(4, canvas.dpi),
                            top: bounds.bottom - bar_h,
                            right: bounds.right - scale(4, canvas.dpi),
                            bottom: bounds.bottom - 1,
                        },
                        if active { t.accent_soft } else { t.border },
                    );
                }

                // Subtle center guide crosshair on active display
                if active {
                    let cx = (bounds.left + bounds.right) / 2;
                    let cy = (bounds.top + bounds.bottom) / 2;
                    let guide = theme::blend(fill_col, t.accent, 52);
                    segment(
                        canvas.dc,
                        (cx, bounds.top + scale(8, canvas.dpi)),
                        (cx, bounds.bottom - scale(8, canvas.dpi)),
                        guide,
                    );
                    segment(
                        canvas.dc,
                        (bounds.left + scale(8, canvas.dpi), cy),
                        (bounds.right - scale(8, canvas.dpi), cy),
                        guide,
                    );
                }

                let mut label = screen_name(screen);
                if screen.main {
                    label.push_str(" · Primary");
                }
                let res = format!(
                    "{}×{}",
                    screen.area.right - screen.area.left,
                    screen.area.bottom - screen.area.top
                );
                let mid = (bounds.top + bounds.bottom) / 2;
                text(
                    canvas.dc,
                    canvas.fonts.small_bold,
                    &label,
                    RECT {
                        top: mid - scale(14, canvas.dpi),
                        bottom: mid + scale(2, canvas.dpi),
                        ..bounds
                    },
                    if active {
                        t.accent_ink
                    } else {
                        t.text_secondary
                    },
                    DT_CENTER,
                );
                text(
                    canvas.dc,
                    canvas.fonts.small,
                    &res,
                    RECT {
                        top: mid + scale(2, canvas.dpi),
                        bottom: mid + scale(18, canvas.dpi),
                        ..bounds
                    },
                    t.text_secondary,
                    DT_CENTER,
                );
            }
            if let Some(screen) = selected {
                let size = renderer::stack_size(settings, 96);
                let origin = displays::place(screen.work, size, placement, 96);
                let bounds = map.project(rect(origin.x, origin.y, size.cx, size.cy));
                let display = inset(map.project(screen.area), scale(3, canvas.dpi));
                let width = (bounds.right - bounds.left).max(scale(22, canvas.dpi));
                let height = (bounds.bottom - bounds.top).max(scale(10, canvas.dpi));
                let bounds = fit_marker(bounds, display, width, height);
                rounded(
                    canvas.dc,
                    bounds,
                    scale(6, canvas.dpi),
                    t.accent,
                    t.accent_hover,
                );
                let x = (bounds.left + bounds.right) / 2;
                let y = (bounds.top + bounds.bottom) / 2;
                let (sin, cos) = f64::from(placement.angle).to_radians().sin_cos();
                let length = f64::from(
                    (bounds.right - bounds.left)
                        .min(bounds.bottom - bounds.top)
                        .max(8),
                ) / 2.8;
                let dx = (cos * length).round() as i32;
                let dy = (sin * length).round() as i32;
                segment(canvas.dc, (x - dx, y - dy), (x + dx, y + dy), t.accent_text);
            }
        } else {
            canvas.body(
                "Windows did not report any connected displays.",
                rect(274, 240, 590, 32),
                t.text_secondary,
            );
        }

        // Bottom placement controls card
        canvas.card(rect(242, 404, 670, 134));
        for (x, width, title) in [
            (258, 166, "Display"),
            (436, 148, "Alignment"),
            (596, 82, "Inset (px)"),
            (690, 78, "Angle (°)"),
            (780, 116, "Quick angle"),
        ] {
            canvas.small_bold(title, rect(x, 418, width, 18), t.text);
        }
        canvas.small(
            "Set inset to 0 px to dock flush with the screen edge. Positive angles rotate clockwise.",
            rect(258, 494, 638, 22),
            t.text_secondary,
        );
    }

    fn paint_timers(&self, canvas: &Canvas<'_>, damage: RECT) {
        let t = canvas.theme;
        let settings = self.draft.get();
        for (x, icon, title, style, seconds, slider_rect, state) in [
            (
                242,
                Icon::Stopwatch,
                "Stopwatch",
                settings.timers.stopwatch,
                83u64,
                WATCH_SLIDER,
                renderer::PanelState::Running,
            ),
            (
                584,
                Icon::Timer,
                "Countdown",
                settings.timers.countdown,
                u64::from(settings.timers.duration),
                COUNT_SLIDER,
                renderer::PanelState::Paused,
            ),
        ] {
            canvas.card(rect(x, 92, 328, 294));
            canvas.icon(icon, rect(x + 16, 106, 18, 22), t.accent_ink);
            canvas.label(title, rect(x + 42, 106, 180, 22), t.text);
            canvas.small("Transparency", rect(x + 16, 234, 86, 20), t.text_secondary);
            canvas.slider(slider_rect, style.transparency);

            let viewport = rect(x + 16, 274, 296, 96);
            let preview = scaled(viewport, canvas.dpi);
            if intersects(preview, damage) {
                canvas.preview_backdrop(viewport, PreviewBackdrop::Dark);
                renderer::preview_panel(
                    canvas.dc,
                    scaled(rect(x + 28, 284, 272, 76), canvas.dpi),
                    canvas.dpi,
                    settings,
                    renderer::Panel {
                        title: if state == renderer::PanelState::Running {
                            "Stopwatch · Running"
                        } else {
                            "Countdown · Ready"
                        },
                        digits: crate::timers::duration_label(seconds),
                        style,
                        state,
                        hovered: false,
                    },
                );
            }
        }

        // Daily alarms card
        canvas.card(rect(242, 400, 670, 138));
        canvas.icon(Icon::Alarm, rect(258, 414, 18, 22), t.accent_ink);
        canvas.label("Daily alarms", rect(284, 414, 300, 22), t.text);
        let active_count = settings
            .timers
            .alarms
            .into_iter()
            .flatten()
            .filter(|alarm| alarm.enabled)
            .count();
        let total_count = settings.timers.alarms.into_iter().flatten().count();
        let summary = if active_count > 0 {
            format!("{active_count} active · {total_count}/12 slots")
        } else if total_count > 0 {
            format!("{total_count} paused · {total_count}/12 slots")
        } else {
            "No alarms configured".to_string()
        };
        canvas.text(
            &summary,
            rect(640, 416, 256, 20),
            t.text_secondary,
            canvas.fonts.small,
            DT_RIGHT,
        );
        canvas.small(
            "Alarms repeat daily using local time while Desktop Clock is running and Windows is awake.",
            rect(258, 498, 638, 22),
            t.text_secondary,
        );
    }

    pub(super) fn paint_button(&self, button: &DRAWITEMSTRUCT) {
        let id = button.CtlID as usize;
        let state = button.itemState;
        let dc = button.hDC;
        let bounds = button.rcItem;
        let dpi = self.density.get();
        let t = self.theme.get();
        let fonts = self.fonts.borrow();
        let s = |value| scale(value, dpi);
        let draft = self.draft.get();
        let pressed = state & ODS_SELECTED != 0;
        let focused = state & ODS_FOCUS != 0;
        let disabled = state & ODS_DISABLED != 0;
        let hovered = !disabled && is_hovered(button.hwndItem);

        let nav = (NAV..=103).contains(&id);
        let parent_bg = if nav { t.sidebar_bg } else { t.surface };
        fill(dc, bounds, parent_bg);

        let border = if focused {
            t.accent
        } else if hovered {
            t.border_strong
        } else {
            t.border
        };

        let dynamic = match id {
            WATCH_FONT => Some(draft.timers.stopwatch.font.name()),
            COUNT_FONT => Some(draft.timers.countdown.font.name()),
            COUNT_DURATION => Some(String::from_utf16_lossy(&crate::timers::duration_label(
                u64::from(draft.timers.duration),
            ))),
            _ => None,
        };
        let label = dynamic.as_deref().unwrap_or(match id {
            NAV..=103 => ["General", "Appearance", "Position", "Timers & Alarms"][id - NAV],
            PRESET_0..=PRESET_3 => PRESETS[id - PRESET_0].name,
            PREVIEW_DARK => "Dark",
            PREVIEW_LIGHT => "Light",
            PREVIEW_GRID => "Grid",
            INK => "Digits",
            BACKGROUND => "Background",
            ANGLE_0 => "0°",
            ANGLE_45 => "45°",
            ANGLE_90 => "90°",
            RESET_DEFAULTS => "Reset defaults",
            CANCEL => "Cancel",
            APPLY => "Save",
            WATCH_COLOR | COUNT_COLOR => "Digits",
            WATCH_BACKGROUND | COUNT_BACKGROUND => "Background",
            ALARM_ADD => "Add",
            ALARM_EDIT => "Edit",
            ALARM_TOGGLE => {
                if self.selected_alarm().is_some_and(|alarm| alarm.enabled) {
                    "Disable"
                } else {
                    "Enable"
                }
            }
            ALARM_REMOVE => "Remove",
            _ => "",
        });

        let mut ink = if disabled { t.text_disabled } else { t.text };
        let mut content = bounds;
        let mut align = DT_CENTER;
        let mut use_small_font = false;

        match id {
            NAV..=103 => {
                let active = self.page.get() == id - NAV;
                let background = if active {
                    t.accent_soft
                } else if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.sidebar_bg
                };
                rounded(
                    dc,
                    bounds,
                    s(9),
                    background,
                    if focused { t.accent } else { background },
                );
                if active {
                    ink = t.accent_ink;
                    rounded(
                        dc,
                        rect(bounds.left + s(3), bounds.top + s(10), s(3), s(22)),
                        s(3),
                        t.accent,
                        t.accent,
                    );
                } else {
                    ink = if hovered { t.text } else { t.text_secondary };
                }
                let symbol = [
                    Icon::Settings,
                    Icon::Palette,
                    Icon::Display,
                    Icon::Stopwatch,
                ][id - NAV];
                glyph(
                    dc,
                    fonts.icon,
                    symbol,
                    inset(left_cell(bounds, s(12), s(22)), s(1)),
                    if active {
                        t.accent_ink
                    } else if hovered {
                        t.text
                    } else {
                        t.text_secondary
                    },
                );
                content.left += s(42);
                align = DT_LEFT;
            }
            STARTUP | SECONDS => {
                let (enabled, symbol, title, description) = if id == STARTUP {
                    (
                        self.startup.get().unwrap_or(false),
                        Icon::Power,
                        "Start with Windows",
                        if self.startup.get().is_some() {
                            "Launch Desktop Clock automatically when you sign in to Windows."
                        } else {
                            "Windows startup registry settings are unavailable."
                        },
                    )
                } else {
                    (
                        draft.seconds,
                        Icon::Clock,
                        "Show seconds",
                        "Updates once per second when on, or once per minute when off.",
                    )
                };
                let background = if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface
                };
                rounded(
                    dc,
                    bounds,
                    s(10),
                    background,
                    if focused { t.accent } else { background },
                );
                let middle = (bounds.top + bounds.bottom) / 2;
                let tile = rect(bounds.left + s(10), middle - s(18), s(36), s(36));
                rounded(dc, tile, s(10), t.accent_soft, t.accent_soft);
                glyph(dc, fonts.icon, symbol, tile, t.accent_ink);
                let x = bounds.right - s(56);
                let y = middle - s(12);
                draw_toggle_switch(dc, x, y, dpi, t, enabled);
                let title_ink = if disabled { t.text_disabled } else { t.text };
                text(
                    dc,
                    fonts.label,
                    title,
                    rect(bounds.left + s(58), middle - s(20), s(420), s(22)),
                    title_ink,
                    DT_LEFT,
                );
                text(
                    dc,
                    fonts.small,
                    description,
                    rect(bounds.left + s(58), middle + s(2), s(440), s(18)),
                    t.text_secondary,
                    DT_LEFT,
                );
                text(
                    dc,
                    fonts.small_bold,
                    if enabled { "On" } else { "Off" },
                    rect(x - s(52), middle - s(10), s(42), s(20)),
                    if enabled {
                        t.accent_ink
                    } else {
                        t.text_secondary
                    },
                    DT_RIGHT,
                );
                return;
            }
            WATCH_SHOW | COUNT_SHOW => {
                let enabled = if id == WATCH_SHOW {
                    draft.timers.stopwatch.visible
                } else {
                    draft.timers.countdown.visible
                };
                let bg = if hovered { t.surface_hover } else { t.surface };
                rounded(dc, bounds, s(8), bg, if focused { t.accent } else { bg });
                let middle = (bounds.top + bounds.bottom) / 2;
                text(
                    dc,
                    fonts.small_bold,
                    if enabled { "On" } else { "Off" },
                    rect(bounds.left + s(2), middle - s(10), s(26), s(20)),
                    if enabled {
                        t.accent_ink
                    } else {
                        t.text_secondary
                    },
                    DT_RIGHT,
                );
                draw_compact_toggle(dc, bounds.right - s(40), middle - s(10), dpi, t, enabled);
                return;
            }
            PRESET_0..=PRESET_3 => {
                let preset = PRESETS[id - PRESET_0];
                let active = draft.appearance.ink == preset.ink
                    && draft.transparency == preset.transparency
                    && draft.appearance.sizes == preset.sizes
                    && (preset.transparency == 100
                        || draft.appearance.background == preset.background);
                let bg = if active {
                    t.accent_soft
                } else if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface_subtle
                };
                let stroke = if active || focused {
                    t.accent
                } else if hovered {
                    t.border_strong
                } else {
                    t.border
                };
                rounded(dc, bounds, s(9), bg, stroke);
                let cy = (bounds.top + bounds.bottom) / 2;
                let swatch_fill = if preset.transparency == 100 {
                    0x0d1016
                } else {
                    preset.background
                };
                circle_bordered(
                    dc,
                    bounds.left + s(16),
                    cy,
                    s(8),
                    swatch_fill,
                    t.border_strong,
                );
                circle(dc, bounds.left + s(16), cy, s(4), preset.ink);
                content.left += s(30);
                content.right -= s(6);
                align = DT_LEFT;
                ink = if active { t.accent_ink } else { t.text };
                use_small_font = true;
            }
            PREVIEW_DARK | PREVIEW_LIGHT | PREVIEW_GRID => {
                let mode = match id {
                    PREVIEW_LIGHT => PreviewBackdrop::Light,
                    PREVIEW_GRID => PreviewBackdrop::Grid,
                    _ => PreviewBackdrop::Dark,
                };
                let active = self.preview_backdrop.get() == mode;
                let bg = if active {
                    t.accent_soft
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface_subtle
                };
                let stroke = if active || focused {
                    t.accent
                } else {
                    t.border
                };
                rounded(dc, bounds, s(7), bg, stroke);
                ink = if active {
                    t.accent_ink
                } else {
                    t.text_secondary
                };
                use_small_font = true;
            }
            INK | BACKGROUND => {
                let bg = if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface_subtle
                };
                rounded(dc, bounds, s(9), bg, border);
                let color = if id == INK {
                    draft.appearance.ink
                } else {
                    draft.appearance.background
                };
                let cy = (bounds.top + bounds.bottom) / 2;
                circle_bordered(dc, bounds.left + s(20), cy, s(10), color, t.border_strong);
                text(
                    dc,
                    fonts.small_bold,
                    label,
                    rect(bounds.left + s(38), bounds.top + s(6), s(94), s(16)),
                    t.text,
                    DT_LEFT,
                );
                text(
                    dc,
                    fonts.small,
                    &format!("#{color:06X}"),
                    rect(bounds.left + s(38), bounds.top + s(22), s(94), s(16)),
                    t.text_secondary,
                    DT_LEFT,
                );
                return;
            }
            WATCH_COLOR | COUNT_COLOR | WATCH_BACKGROUND | COUNT_BACKGROUND => {
                let bg = if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface_subtle
                };
                rounded(dc, bounds, s(9), bg, border);
                let color = match id {
                    WATCH_COLOR => draft.timers.stopwatch.color,
                    COUNT_COLOR => draft.timers.countdown.color,
                    WATCH_BACKGROUND => draft
                        .timers
                        .stopwatch
                        .background
                        .unwrap_or(draft.appearance.background),
                    _ => draft
                        .timers
                        .countdown
                        .background
                        .unwrap_or(draft.appearance.background),
                };
                let cy = (bounds.top + bounds.bottom) / 2;
                circle_bordered(dc, bounds.left + s(18), cy, s(8), color, t.border_strong);
                content.left += s(34);
                align = DT_LEFT;
                use_small_font = true;
            }
            WATCH_FONT | COUNT_FONT | COUNT_DURATION => {
                let bg = if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface_subtle
                };
                rounded(dc, bounds, s(9), bg, border);
                glyph(
                    dc,
                    fonts.icon_small,
                    if id == COUNT_DURATION {
                        Icon::Timer
                    } else {
                        Icon::Down
                    },
                    left_cell(bounds, bounds.right - s(24), s(18)),
                    t.text_secondary,
                );
                content.left += s(10);
                content.right -= s(26);
                align = DT_LEFT;
                use_small_font = true;
            }
            APPLY => {
                let fill_col = if pressed {
                    t.accent_pressed
                } else if hovered {
                    t.accent_hover
                } else {
                    t.accent
                };
                rounded(
                    dc,
                    bounds,
                    s(9),
                    fill_col,
                    if focused { t.text } else { fill_col },
                );
                ink = t.accent_text;
                glyph(
                    dc,
                    fonts.icon_small,
                    Icon::Check,
                    left_cell(bounds, s(18), s(18)),
                    t.accent_text,
                );
                content.left += s(16);
            }
            RESET_DEFAULTS => {
                let bg = if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface
                };
                rounded(
                    dc,
                    bounds,
                    s(9),
                    bg,
                    if focused {
                        t.accent
                    } else if hovered {
                        t.border_strong
                    } else {
                        t.border
                    },
                );
                glyph(
                    dc,
                    fonts.icon_small,
                    Icon::Refresh,
                    left_cell(bounds, s(10), s(18)),
                    t.text_secondary,
                );
                content.left += s(20);
                ink = t.text_secondary;
                use_small_font = true;
            }
            ALARM_ADD => {
                let bg = if disabled {
                    t.surface_subtle
                } else if pressed {
                    t.accent_pressed
                } else if hovered {
                    t.accent_hover
                } else {
                    t.accent_soft
                };
                let stroke = if disabled {
                    t.border
                } else if focused || hovered {
                    t.accent
                } else {
                    t.accent_soft
                };
                rounded(dc, bounds, s(9), bg, stroke);
                let fg = if disabled {
                    t.text_disabled
                } else if hovered || pressed {
                    t.accent_text
                } else {
                    t.accent_ink
                };
                glyph(
                    dc,
                    fonts.icon_small,
                    Icon::Add,
                    left_cell(bounds, s(12), s(16)),
                    fg,
                );
                content.left += s(14);
                ink = fg;
                use_small_font = true;
            }
            ALARM_REMOVE => {
                let bg = if disabled {
                    t.surface_subtle
                } else if pressed || hovered {
                    t.danger_soft
                } else {
                    t.surface_subtle
                };
                let stroke = if disabled {
                    t.border
                } else if hovered || pressed {
                    t.danger
                } else if focused {
                    t.accent
                } else {
                    t.border
                };
                rounded(dc, bounds, s(9), bg, stroke);
                ink = if disabled {
                    t.text_disabled
                } else if hovered || pressed {
                    t.danger
                } else {
                    t.text
                };
                use_small_font = true;
            }
            ANGLE_0 | ANGLE_45 | ANGLE_90 => {
                let target = match id {
                    ANGLE_0 => 0,
                    ANGLE_45 => 45,
                    _ => 90,
                };
                let active = draft.placement.angle == target;
                let bg = if active {
                    t.accent_soft
                } else if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface_subtle
                };
                rounded(
                    dc,
                    bounds,
                    s(8),
                    bg,
                    if active || focused { t.accent } else { border },
                );
                ink = if active { t.accent_ink } else { t.text };
                use_small_font = true;
            }
            _ => {
                let bg = if disabled {
                    t.surface_subtle
                } else if pressed {
                    t.surface_pressed
                } else if hovered {
                    t.surface_hover
                } else {
                    t.surface_subtle
                };
                rounded(dc, bounds, s(9), bg, border);
                use_small_font = matches!(id, ALARM_EDIT | ALARM_TOGGLE);
            }
        }
        text(
            dc,
            if use_small_font {
                fonts.small_bold
            } else {
                fonts.label
            },
            label,
            content,
            ink,
            align,
        );
    }
}

fn draw_toggle_switch(dc: HDC, x: i32, y: i32, dpi: u32, t: Theme, enabled: bool) {
    let s = |v| scale(v, dpi);
    let track = if enabled { t.accent } else { t.track_off };
    rounded(dc, rect(x, y, s(44), s(24)), s(24), track, track);
    let thumb_x = if enabled { x + s(23) } else { x + s(3) };
    let thumb_color = if enabled { t.accent_text } else { t.thumb };
    rounded(
        dc,
        rect(thumb_x, y + s(3), s(18), s(18)),
        s(18),
        thumb_color,
        thumb_color,
    );
}

fn draw_compact_toggle(dc: HDC, x: i32, y: i32, dpi: u32, t: Theme, enabled: bool) {
    let s = |v| scale(v, dpi);
    let track = if enabled { t.accent } else { t.track_off };
    rounded(dc, rect(x, y, s(36), s(20)), s(20), track, track);
    let thumb_x = if enabled { x + s(19) } else { x + s(3) };
    let thumb_color = if enabled { t.accent_text } else { t.thumb };
    rounded(
        dc,
        rect(thumb_x, y + s(3), s(14), s(14)),
        s(14),
        thumb_color,
        thumb_color,
    );
}

fn left_cell(bounds: RECT, padding: i32, width: i32) -> RECT {
    rect(
        bounds.left + padding,
        bounds.top,
        width,
        bounds.bottom - bounds.top,
    )
}

fn inset(bounds: RECT, space: i32) -> RECT {
    RECT {
        left: bounds.left + space,
        top: bounds.top + space,
        right: bounds.right - space,
        bottom: bounds.bottom - space,
    }
}

fn fit_marker(marker: RECT, display: RECT, width: i32, height: i32) -> RECT {
    let width = width.min((display.right - display.left).max(1));
    let height = height.min((display.bottom - display.top).max(1));
    let x = marker
        .left
        .clamp(display.left, (display.right - width).max(display.left));
    let y = marker
        .top
        .clamp(display.top, (display.bottom - height).max(display.top));
    rect(x, y, width, height)
}

struct Canvas<'a> {
    dc: HDC,
    dpi: u32,
    fonts: &'a Fonts,
    theme: Theme,
}

impl Canvas<'_> {
    fn preview_backdrop(&self, viewport: RECT, mode: PreviewBackdrop) {
        let s = |v| scale(v, self.dpi);
        let bounds = scaled(viewport, self.dpi);
        match mode {
            PreviewBackdrop::Dark => {
                rounded(self.dc, bounds, s(12), 0x0d1117, self.theme.border);
                // Subtle architectural dot grid to convey live desktop depth
                let step = s(22).max(12);
                let dot_r = s(1).max(1);
                let dot_col = 0x1e2633;
                let mut y = bounds.top + step;
                while y < bounds.bottom - s(8) {
                    let mut x = bounds.left + step;
                    while x < bounds.right - s(8) {
                        fill(self.dc, rect(x, y, dot_r, dot_r), dot_col);
                        x += step;
                    }
                    y += step;
                }
            }
            PreviewBackdrop::Light => {
                rounded(self.dc, bounds, s(12), 0xe6ecf4, self.theme.border);
                let step = s(22).max(12);
                let dot_r = s(1).max(1);
                let dot_col = 0xcfd9e6;
                let mut y = bounds.top + step;
                while y < bounds.bottom - s(8) {
                    let mut x = bounds.left + step;
                    while x < bounds.right - s(8) {
                        fill(self.dc, rect(x, y, dot_r, dot_r), dot_col);
                        x += step;
                    }
                    y += step;
                }
            }
            PreviewBackdrop::Grid => {
                let (c1, c2) = if self.theme.dark {
                    (0x161b23, 0x1f2632)
                } else {
                    (0xf5f6f8, 0xe4e8ee)
                };
                self.fill(viewport, c1);
                let tile = 16;
                for (row, y) in (viewport.top..viewport.bottom)
                    .step_by(tile as usize)
                    .enumerate()
                {
                    for (column, x) in (viewport.left..viewport.right)
                        .step_by(tile as usize)
                        .enumerate()
                    {
                        if (row + column) % 2 == 0 {
                            self.fill(
                                rect(
                                    x,
                                    y,
                                    tile.min(viewport.right - x),
                                    tile.min(viewport.bottom - y),
                                ),
                                c2,
                            );
                        }
                    }
                }
                let frame = scaled(viewport, self.dpi);
                unsafe {
                    let brush = SelectObject(self.dc, GetStockObject(NULL_BRUSH));
                    let pen = SelectObject(self.dc, GetStockObject(DC_PEN));
                    SetDCPenColor(self.dc, colorref(self.theme.border));
                    Rectangle(self.dc, frame.left, frame.top, frame.right, frame.bottom);
                    SelectObject(self.dc, brush);
                    SelectObject(self.dc, pen);
                }
            }
        }
    }

    fn slider(&self, bounds: RECT, percent: u8) {
        let t = self.theme;
        let b = scaled(bounds, self.dpi);
        let s = |v| scale(v, self.dpi);
        let pad = s(8);
        let left = b.left + pad;
        let right = (b.right - pad).max(left + 1);
        let mid = (b.top + b.bottom) / 2;
        let track_h = s(6).max(4);
        let top = mid - track_h / 2;
        rounded(
            self.dc,
            RECT {
                left,
                top,
                right,
                bottom: top + track_h,
            },
            track_h,
            t.track_off,
            t.track_off,
        );
        let knob_x = left + (right - left) * i32::from(percent.min(100)) / 100;
        if knob_x > left {
            rounded(
                self.dc,
                RECT {
                    left,
                    top,
                    right: knob_x,
                    bottom: top + track_h,
                },
                track_h,
                t.accent,
                t.accent,
            );
        }
        let r = s(8).max(6);
        circle_bordered(self.dc, knob_x, mid, r, t.thumb, t.accent);
        circle(self.dc, knob_x, mid, (r / 2).max(2), t.accent);
    }

    fn fill(&self, bounds: RECT, color: u32) {
        fill(self.dc, scaled(bounds, self.dpi), color);
    }

    fn card(&self, bounds: RECT) {
        self.round(bounds, 12, self.theme.surface, self.theme.border);
    }

    fn round(&self, bounds: RECT, radius: i32, color: u32, border: u32) {
        rounded(
            self.dc,
            scaled(bounds, self.dpi),
            scale(radius, self.dpi),
            color,
            border,
        );
    }

    fn icon(&self, symbol: Icon, bounds: RECT, color: u32) {
        glyph(
            self.dc,
            self.fonts.icon,
            symbol,
            scaled(bounds, self.dpi),
            color,
        );
    }

    fn icon_small(&self, symbol: Icon, bounds: RECT, color: u32) {
        glyph(
            self.dc,
            self.fonts.icon_small,
            symbol,
            scaled(bounds, self.dpi),
            color,
        );
    }

    fn body(&self, label: &str, bounds: RECT, color: u32) {
        self.text(label, bounds, color, self.fonts.body, DT_LEFT);
    }

    fn label(&self, label: &str, bounds: RECT, color: u32) {
        self.text(label, bounds, color, self.fonts.label, DT_LEFT);
    }

    fn small(&self, label: &str, bounds: RECT, color: u32) {
        self.text(label, bounds, color, self.fonts.small, DT_LEFT);
    }

    fn small_bold(&self, label: &str, bounds: RECT, color: u32) {
        self.text(label, bounds, color, self.fonts.small_bold, DT_LEFT);
    }

    fn text(&self, label: &str, bounds: RECT, color: u32, font: HFONT, align: u32) {
        text(self.dc, font, label, scaled(bounds, self.dpi), color, align);
    }
}

pub const fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

pub fn scaled(bounds: RECT, dpi: u32) -> RECT {
    RECT {
        left: scale(bounds.left, dpi),
        top: scale(bounds.top, dpi),
        right: scale(bounds.right, dpi),
        bottom: scale(bounds.bottom, dpi),
    }
}

fn intersects(first: RECT, second: RECT) -> bool {
    first.left < second.right
        && second.left < first.right
        && first.top < second.bottom
        && second.top < first.bottom
}

fn fill(dc: HDC, bounds: RECT, rgb: u32) {
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, colorref(rgb));
        FillRect(dc, &bounds, brush);
    }
}

fn rounded(dc: HDC, bounds: RECT, radius: i32, rgb: u32, border: u32) {
    unsafe {
        let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, colorref(rgb));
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

fn circle(dc: HDC, cx: i32, cy: i32, r: i32, rgb: u32) {
    circle_bordered(dc, cx, cy, r, rgb, rgb);
}

fn circle_bordered(dc: HDC, cx: i32, cy: i32, r: i32, rgb: u32, border: u32) {
    unsafe {
        let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, colorref(rgb));
        SetDCPenColor(dc, colorref(border));
        Ellipse(dc, cx - r, cy - r, cx + r, cy + r);
        SelectObject(dc, brush);
        SelectObject(dc, pen);
    }
}

fn segment(dc: HDC, from: (i32, i32), to: (i32, i32), color: u32) {
    unsafe {
        let pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(dc, colorref(color));
        MoveToEx(dc, from.0, from.1, null_mut());
        LineTo(dc, to.0, to.1);
        SelectObject(dc, pen);
    }
}

fn text(dc: HDC, face: HFONT, label: &str, bounds: RECT, rgb: u32, align: u32) {
    let encoded = wide(label);
    text_units(dc, face, &encoded[..encoded.len() - 1], bounds, rgb, align);
}

fn glyph(dc: HDC, face: HFONT, icon: Icon, bounds: RECT, rgb: u32) {
    text_units(dc, face, &[icon as u16], bounds, rgb, DT_CENTER);
}

fn text_units(dc: HDC, face: HFONT, encoded: &[u16], mut bounds: RECT, rgb: u32, align: u32) {
    unsafe {
        let previous = SelectObject(dc, face);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colorref(rgb));
        DrawTextW(
            dc,
            encoded.as_ptr(),
            encoded.len() as i32,
            &mut bounds,
            align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(dc, previous);
    }
}
