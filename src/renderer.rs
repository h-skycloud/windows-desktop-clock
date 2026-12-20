use crate::settings::{FaceName, Settings};
use crate::timers::PanelStyle;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HANDLE, HWND, POINT, RECT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
};

const FONT: &[u8] = include_bytes!("../assets/SpaceMono-Bold.ttf");
const BLEND: BLENDFUNCTION = BLENDFUNCTION {
    BlendOp: AC_SRC_OVER as u8,
    BlendFlags: 0,
    SourceConstantAlpha: 255,
    AlphaFormat: AC_SRC_ALPHA as u8,
};
const PANEL_WIDTH: i32 = 220;
const PANEL_HEIGHT: i32 = 68;
const PANEL_GAP: i32 = 10;

pub struct ClockFont(HANDLE);

impl ClockFont {
    pub fn load() -> Option<Self> {
        let mut count = 0;
        let handle = unsafe {
            AddFontMemResourceEx(
                FONT.as_ptr().cast(),
                FONT.len() as u32,
                null(),
                &raw mut count,
            )
        };
        (!handle.is_null()).then_some(Self(handle))
    }
}

impl Drop for ClockFont {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { RemoveFontMemResourceEx(self.0) };
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PanelState {
    Idle,
    Running,
    Paused,
    Finished,
}

pub struct Panel<'a> {
    pub title: &'a str,
    pub digits: [u16; 8],
    pub style: PanelStyle,
    pub state: PanelState,
    pub hovered: bool,
}

/// Reuses offscreen DIB surfaces and GDI font handles across clock ticks to avoid
/// per-second kernel GDI allocations while keeping memory minimal when panels are hidden.
#[derive(Default)]
pub struct Renderer {
    base: Option<Surface>,
    rotated: Option<Surface>,
    stack: Option<Surface>,
    panel: Option<Surface>,
    fonts: FontCache,
}

impl Renderer {
    pub fn present(
        &mut self,
        window: HWND,
        dpi: u32,
        label: &[u16],
        settings: Settings,
        panels: [Panel<'_>; 2],
    ) -> bool {
        let has_panels = panels.iter().any(|panel| panel.style.visible);
        if !has_panels {
            self.stack = None;
            self.panel = None;
        }
        let Some(clock_size) = render_clock(
            &mut self.base,
            &mut self.rotated,
            &mut self.fonts,
            settings,
            dpi,
            label,
        ) else {
            return false;
        };
        let clock_surface = if settings.placement.angle.rem_euclid(360) == 0 {
            self.rotated = None;
            self.base.as_ref()
        } else {
            self.rotated.as_ref()
        };
        let Some(clock_surface) = clock_surface else {
            return false;
        };
        if !has_panels {
            return submit(window, clock_surface);
        }
        let target_size = stack_size(settings, dpi);
        let Some(stack) = Surface::ensure(&mut self.stack, target_size) else {
            return false;
        };
        stack.pixels_mut().fill(0);
        copy_into(stack, clock_surface, 0);
        let mut top = clock_size.cy;
        for panel in panels.into_iter().filter(|panel| panel.style.visible) {
            let Some(card) = render_panel(&mut self.panel, &mut self.fonts, settings, dpi, panel)
            else {
                return false;
            };
            copy_into(stack, card, top + panel_gap(dpi));
            top += panel_stride(dpi);
        }
        submit(window, stack)
    }
}

pub fn size(settings: Settings, dpi: u32) -> SIZE {
    rotated_size(base_size(settings, dpi), settings.placement.angle)
}

pub fn stack_size(settings: Settings, dpi: u32) -> SIZE {
    let mut stack = size(settings, dpi);
    for visible in [
        settings.timers.stopwatch.visible,
        settings.timers.countdown.visible,
    ] {
        if visible {
            stack.cx = stack.cx.max(super::scale(PANEL_WIDTH, dpi));
            stack.cy += panel_stride(dpi);
        }
    }
    stack
}

pub fn panel_gap(dpi: u32) -> i32 {
    super::scale(PANEL_GAP, dpi)
}

pub fn panel_stride(dpi: u32) -> i32 {
    panel_gap(dpi) + super::scale(PANEL_HEIGHT, dpi)
}

fn base_size(settings: Settings, dpi: u32) -> SIZE {
    let sizes = &settings.appearance.sizes[..groups(settings)];
    let total: i32 = sizes.iter().map(|&size| digit_cell(size)).sum();
    let separators: i32 = sizes
        .windows(2)
        .map(|pair| colon_cell(pair[0].min(pair[1])))
        .sum();
    let width = (total + separators + 24).max(if settings.seconds { 270 } else { 200 });
    let height = (i32::from(*sizes.iter().max().unwrap_or(&44)) * 11 / 8 + 22).max(82);
    SIZE {
        cx: super::scale(width, dpi),
        cy: super::scale(height, dpi),
    }
}

fn groups(settings: Settings) -> usize {
    if settings.seconds { 3 } else { 2 }
}

fn digit_cell(size: u16) -> i32 {
    i32::from(size) * 14 / 10
}

fn colon_cell(size: u16) -> i32 {
    i32::from(size) * 63 / 100
}

fn rotated_size(size: SIZE, angle: i16) -> SIZE {
    match angle.rem_euclid(180) {
        0 => size,
        90 => SIZE {
            cx: size.cy,
            cy: size.cx,
        },
        _ => {
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            SIZE {
                cx: (f64::from(size.cx) * cos.abs() + f64::from(size.cy) * sin.abs()).ceil() as i32,
                cy: (f64::from(size.cx) * sin.abs() + f64::from(size.cy) * cos.abs()).ceil() as i32,
            }
        }
    }
}

fn copy_into(stack: &mut Surface, source: &Surface, top: i32) {
    let width = stack.size.cx as usize;
    let stride = source.size.cx as usize;
    let left = (width.saturating_sub(stride)) / 2;
    let copy_len = stride.min(width.saturating_sub(left));
    for (row, pixels) in source.pixels().chunks_exact(stride).enumerate() {
        let start = (top as usize + row) * width + left;
        if start + copy_len <= stack.pixels().len() {
            stack.pixels_mut()[start..start + copy_len].copy_from_slice(&pixels[..copy_len]);
        }
    }
}

fn render_panel<'a>(
    slot: &'a mut Option<Surface>,
    fonts: &mut FontCache,
    mut settings: Settings,
    dpi: u32,
    panel: Panel<'_>,
) -> Option<&'a Surface> {
    let size = SIZE {
        cx: super::scale(PANEL_WIDTH, dpi),
        cy: super::scale(PANEL_HEIGHT, dpi),
    };
    let surface = Surface::ensure(slot, size)?;
    let dc = surface.dc;
    unsafe {
        PatBlt(dc, 0, 0, size.cx, size.cy, BLACKNESS);
        SetBkMode(dc, TRANSPARENT as i32);
    }

    let mut title = [0u16; 32];
    let mut count = 0;
    for (unit_slot, unit) in title.iter_mut().zip(panel.title.encode_utf16()) {
        *unit_slot = unit;
        count += 1;
    }

    let caption_font = fonts.get(
        FaceName::new("Segoe UI"),
        -super::scale(12, dpi),
        FW_SEMIBOLD as i32,
    );
    let dot_diameter = super::scale(6, dpi).max(4);
    let dot_gap = super::scale(7, dpi);
    let title_width = measure_width(dc, caption_font, &title[..count]);
    let header_width = dot_diameter + dot_gap + title_width;
    let header_left = ((size.cx - header_width) / 2).max(super::scale(12, dpi));
    let title_left = header_left + dot_diameter + dot_gap;
    let title_top = super::scale(7, dpi);
    let title_bottom = super::scale(24, dpi);

    // Draw the caption at ~68% intensity so the digits clearly lead the visual hierarchy.
    unsafe { SetTextColor(dc, 0x00ad_adad) };
    draw_with_font(
        dc,
        caption_font,
        &title[..count],
        RECT {
            left: title_left,
            right: size.cx - super::scale(10, dpi),
            top: title_top,
            bottom: title_bottom,
        },
        DT_LEFT,
    );

    settings.appearance.font = panel.style.font;
    settings.appearance.ink = panel.style.color;
    let mut background = panel
        .style
        .background
        .unwrap_or(settings.appearance.background);
    if panel.hovered && panel.style.transparency < 100 {
        let lift = if is_dark(background) {
            0xffffff
        } else {
            0x000000
        };
        background = crate::theme::blend(background, lift, 18);
    }
    settings.appearance.background = background;
    settings.transparency = panel.style.transparency;

    let digits_font = fonts.get(panel.style.font, -super::scale(27, dpi), FW_BOLD as i32);
    unsafe { SetTextColor(dc, 0x00ff_ffff) };
    draw_with_font(
        dc,
        digits_font,
        &panel.digits,
        RECT {
            left: 0,
            right: size.cx,
            top: super::scale(24, dpi),
            bottom: size.cy - super::scale(5, dpi),
        },
        DT_CENTER,
    );
    unsafe { GdiFlush() };

    let bg_alpha = (100 - u32::from(settings.transparency)) * 255 / 100;
    let colors = palette(settings);
    let pixels = surface.pixels_mut();
    for pixel in &mut *pixels {
        *pixel = colors[(*pixel & 0xff) as usize];
    }

    let (dot_rgb, dot_alpha) = match panel.state {
        PanelState::Running => (0x4cd99b, 255),
        PanelState::Paused => (0xf2b866, 255),
        PanelState::Finished => (0xf06a6a, 255),
        PanelState::Idle => (panel.style.color, 130),
    };
    draw_status_dot(
        pixels,
        size.cx as usize,
        size.cy as usize,
        header_left as f32 + dot_diameter as f32 * 0.5,
        (title_top + title_bottom) as f32 * 0.5,
        dot_diameter as f32 * 0.5,
        dot_rgb,
        dot_alpha,
    );

    apply_card_shape(
        pixels,
        size.cx as usize,
        size.cy as usize,
        super::scale(12, dpi) as usize,
        bg_alpha,
        background,
        panel.hovered,
    );
    Some(&*surface)
}

fn submit(window: HWND, surface: &Surface) -> bool {
    unsafe {
        UpdateLayeredWindow(
            window,
            null_mut(),
            null(),
            &surface.size,
            surface.dc,
            &POINT::default(),
            0,
            &BLEND,
            ULW_ALPHA,
        ) != 0
    }
}

pub fn preview(dc: HDC, bounds: RECT, dpi: u32, settings: Settings) {
    // 02:02:42 sample showcases varied digit shapes & seconds hierarchy clearly.
    let sample = [48, 50, 58, 48, 50, 58, 52, 50];
    let mut base = None;
    let mut rotated = None;
    let mut fonts = FontCache::default();
    if render_clock(
        &mut base,
        &mut rotated,
        &mut fonts,
        settings,
        dpi,
        &sample[..groups(settings) * 3 - 1],
    )
    .is_none()
    {
        return;
    }
    let layer = if settings.placement.angle.rem_euclid(360) == 0 {
        base.as_ref()
    } else {
        rotated.as_ref()
    };
    if let Some(layer) = layer {
        blend_preview(dc, bounds, layer);
    }
}

pub fn preview_panel(dc: HDC, bounds: RECT, dpi: u32, settings: Settings, panel: Panel<'_>) {
    let mut slot = None;
    let mut fonts = FontCache::default();
    if let Some(layer) = render_panel(&mut slot, &mut fonts, settings, dpi, panel) {
        blend_preview(dc, bounds, layer);
    }
}

fn blend_preview(dc: HDC, bounds: RECT, layer: &Surface) {
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    if width <= 0 || height <= 0 || layer.size.cx <= 0 || layer.size.cy <= 0 {
        return;
    }
    let factor = (f64::from(width) / f64::from(layer.size.cx))
        .min(f64::from(height) / f64::from(layer.size.cy))
        .min(1.0);
    let cx = (f64::from(layer.size.cx) * factor).round().max(1.0) as i32;
    let cy = (f64::from(layer.size.cy) * factor).round().max(1.0) as i32;
    unsafe {
        GdiAlphaBlend(
            dc,
            bounds.left + (width - cx) / 2,
            bounds.top + (height - cy) / 2,
            cx,
            cy,
            layer.dc,
            0,
            0,
            layer.size.cx,
            layer.size.cy,
            BLEND,
        );
    }
}

fn render_clock(
    base_slot: &mut Option<Surface>,
    rotated_slot: &mut Option<Surface>,
    fonts: &mut FontCache,
    settings: Settings,
    dpi: u32,
    label: &[u16],
) -> Option<SIZE> {
    let dimensions = base_size(settings, dpi);
    let surface = Surface::ensure(base_slot, dimensions)?;
    let dc = surface.dc;
    unsafe {
        PatBlt(dc, 0, 0, dimensions.cx, dimensions.cy, BLACKNESS);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ff_ffff);
    }
    let sizes = &settings.appearance.sizes[..groups(settings)];
    if sizes.iter().all(|&size| size == sizes[0]) {
        let font = fonts.get(
            settings.appearance.font,
            -super::scale(i32::from(sizes[0]), dpi),
            FW_BOLD as i32,
        );
        draw_with_font(
            dc,
            font,
            label,
            RECT {
                right: dimensions.cx,
                bottom: dimensions.cy,
                ..Default::default()
            },
            DT_CENTER,
        );
    } else {
        let mut parts = [(0u16, 0i32); 5];
        for (index, &size) in sizes.iter().enumerate() {
            parts[index * 2] = (size, super::scale(digit_cell(size), dpi));
            if let Some(next) = sizes.get(index + 1) {
                let small = size.min(*next);
                parts[index * 2 + 1] = (small, super::scale(colon_cell(small), dpi));
            }
        }
        let mut x = (dimensions.cx - parts.iter().map(|&(_, width)| width).sum::<i32>()) / 2;
        let mut offset = 0;
        for (index, &(size, width)) in parts[..sizes.len() * 2 - 1].iter().enumerate() {
            let len = if index % 2 == 0 { 2 } else { 1 };
            let font = fonts.get(
                settings.appearance.font,
                -super::scale(i32::from(size), dpi),
                FW_BOLD as i32,
            );
            draw_with_font(
                dc,
                font,
                &label[offset..offset + len],
                RECT {
                    left: x,
                    right: x + width,
                    bottom: dimensions.cy,
                    ..Default::default()
                },
                DT_CENTER,
            );
            x += width;
            offset += len;
        }
    }
    unsafe { GdiFlush() };
    let bg_alpha = (100 - u32::from(settings.transparency)) * 255 / 100;
    let colors = palette(settings);
    let pixels = surface.pixels_mut();
    for pixel in &mut *pixels {
        *pixel = colors[(*pixel & 0xff) as usize];
    }
    apply_card_shape(
        pixels,
        dimensions.cx as usize,
        dimensions.cy as usize,
        super::scale(14, dpi) as usize,
        bg_alpha,
        settings.appearance.background,
        false,
    );
    let angle = settings.placement.angle.rem_euclid(360);
    if angle == 0 {
        Some(dimensions)
    } else {
        let rotated = rotate_into(surface, rotated_slot, settings.placement.angle)?;
        Some(rotated.size)
    }
}

fn measure_width(dc: HDC, font: HFONT, text: &[u16]) -> i32 {
    if font.is_null() || text.is_empty() {
        return 0;
    }
    let mut extent = SIZE::default();
    unsafe {
        let old = SelectObject(dc, font);
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut extent);
        SelectObject(dc, old);
    }
    extent.cx
}

fn draw_with_font(dc: HDC, font: HFONT, label: &[u16], mut bounds: RECT, align: u32) {
    if font.is_null() || label.is_empty() {
        return;
    }
    unsafe {
        let old_font = SelectObject(dc, font);
        DrawTextW(
            dc,
            label.as_ptr(),
            label.len() as i32,
            &mut bounds,
            DT_SINGLELINE | align | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP,
        );
        SelectObject(dc, old_font);
    }
}

fn palette(settings: Settings) -> [u32; 256] {
    let background_alpha = (100 - u32::from(settings.transparency)) * 255 / 100;
    std::array::from_fn(|coverage| {
        let ink = coverage as u32;
        let backdrop = ((255 - ink) * background_alpha + 127) / 255;
        let channel = |shift: u32| {
            let color = |rgb: u32| (rgb >> shift) & 255;
            ((color(settings.appearance.ink) * ink
                + color(settings.appearance.background) * backdrop
                + 127)
                / 255)
                << shift
        };
        ((ink + backdrop) << 24) | channel(16) | channel(8) | channel(0)
    })
}

fn rotate_into<'a>(
    source: &Surface,
    target_slot: &'a mut Option<Surface>,
    angle: i16,
) -> Option<&'a Surface> {
    let target_size = rotated_size(source.size, angle);
    let rotated = Surface::ensure(target_slot, target_size)?;
    let pixels = source.pixels();
    let sw = source.size.cx as usize;
    let sh = source.size.cy as usize;
    let dw = target_size.cx as usize;
    let dh = target_size.cy as usize;
    match angle.rem_euclid(360) {
        90 => {
            let dst = rotated.pixels_mut();
            for y in 0..dh {
                for x in 0..dw {
                    let sx = y;
                    let sy = sh - 1 - x;
                    dst[y * dw + x] = pixels[sy * sw + sx];
                }
            }
            return Some(&*rotated);
        }
        180 => {
            let dst = rotated.pixels_mut();
            for y in 0..dh {
                for x in 0..dw {
                    dst[y * dw + x] = pixels[(sh - 1 - y) * sw + (sw - 1 - x)];
                }
            }
            return Some(&*rotated);
        }
        270 => {
            let dst = rotated.pixels_mut();
            for y in 0..dh {
                for x in 0..dw {
                    let sx = sw - 1 - y;
                    let sy = x;
                    dst[y * dw + x] = pixels[sy * sw + sx];
                }
            }
            return Some(&*rotated);
        }
        _ => {}
    }

    let source_width = source.size.cx;
    let source_height = source.size.cy;
    let (sin, cos) = f64::from(angle).to_radians().sin_cos();
    let half_width = f64::from(target_size.cx - 1) * 0.5;
    let half_height = f64::from(target_size.cy - 1) * 0.5;
    let source_x = f64::from(source_width - 1) * 0.5;
    let source_y = f64::from(source_height - 1) * 0.5;

    let sample = |x: i32, y: i32| -> u32 {
        if (0..source_width).contains(&x) && (0..source_height).contains(&y) {
            pixels[(y * source_width + x) as usize]
        } else {
            0
        }
    };

    for (row, target) in rotated.pixels_mut().chunks_exact_mut(dw).enumerate() {
        let y = row as f64 - half_height;
        let left_x = -half_width * cos + y * sin + source_x;
        let left_y = half_width * sin + y * cos + source_y;
        for (column, pixel) in target.iter_mut().enumerate() {
            let fx = left_x + column as f64 * cos;
            let fy = left_y - column as f64 * sin;
            if fx < -1.0
                || fy < -1.0
                || fx > f64::from(source_width)
                || fy > f64::from(source_height)
            {
                *pixel = 0;
                continue;
            }
            let x0 = fx.floor() as i32;
            let y0 = fy.floor() as i32;
            let wx = ((fx - f64::from(x0)) * 256.0 + 0.5).clamp(0.0, 256.0) as u32;
            let wy = ((fy - f64::from(y0)) * 256.0 + 0.5).clamp(0.0, 256.0) as u32;
            let ix = 256 - wx;
            let iy = 256 - wy;
            let w00 = ix * iy;
            let w10 = wx * iy;
            let w01 = ix * wy;
            let w11 = wx * wy;

            let p00 = sample(x0, y0);
            let p10 = sample(x0 + 1, y0);
            let p01 = sample(x0, y0 + 1);
            let p11 = sample(x0 + 1, y0 + 1);
            if (p00 | p10 | p01 | p11) == 0 {
                *pixel = 0;
                continue;
            }
            let ch = |shift: u32| -> u32 {
                let sum = ((p00 >> shift) & 0xff) * w00
                    + ((p10 >> shift) & 0xff) * w10
                    + ((p01 >> shift) & 0xff) * w01
                    + ((p11 >> shift) & 0xff) * w11;
                ((sum + 32768) >> 16) << shift
            };
            *pixel = ch(24) | ch(16) | ch(8) | ch(0);
        }
    }
    Some(&*rotated)
}

fn is_dark(rgb: u32) -> bool {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    r * 30 + g * 59 + b * 11 < 14_000
}

/// Applies analytical SDF anti-aliased rounded corners and, when background opacity > 0,
/// a crisp 1px adaptive glass hairline rim without touching interior pixels.
fn apply_card_shape(
    pixels: &mut [u32],
    width: usize,
    height: usize,
    radius: usize,
    bg_alpha: u32,
    bg_rgb: u32,
    hovered: bool,
) {
    if width < 2 || height < 2 {
        return;
    }
    let radius = radius.min(width / 2).min(height / 2);
    let r = radius as f32;
    let hx = width as f32 * 0.5;
    let hy = height as f32 * 0.5;
    let ix = hx - r;
    let iy = hy - r;

    let dark_card = is_dark(bg_rgb);
    let rim_rgb: u32 = if dark_card { 0xffffff } else { 0x101820 };
    let rim_r = (rim_rgb >> 16) & 0xff;
    let rim_g = (rim_rgb >> 8) & 0xff;
    let rim_b = rim_rgb & 0xff;
    let rim_base: u32 = if bg_alpha == 0 {
        0
    } else if hovered {
        76
    } else if dark_card {
        44
    } else {
        34
    };
    let rim_max_a = (rim_base * bg_alpha + 127) / 255;

    let corner_y = (radius + 2).min(height / 2);
    let corner_x = (radius + 2).min(width / 2);
    let edge_band = if rim_max_a > 0 { 2 } else { 0 };

    let process = |pixel: &mut u32, x: usize, y: usize| {
        let ax = (x as f32 + 0.5 - hx).abs();
        let ay = (y as f32 + 0.5 - hy).abs();
        let qx = ax - ix;
        let qy = ay - iy;
        let sdf = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
        let shape_cov = (0.5 - sdf).clamp(0.0, 1.0);
        if shape_cov <= 0.0 {
            *pixel = 0;
            return;
        }
        let mut p = *pixel;
        if rim_max_a > 0 && sdf > -1.75 {
            let rim_w = (1.0 - (sdf + 0.75).abs() / 0.9).clamp(0.0, 1.0);
            let rim_a = (rim_w * rim_max_a as f32 + 0.5) as u32;
            if rim_a > 0 {
                p = blend_premul(p, rim_r, rim_g, rim_b, rim_a);
            }
        }
        if shape_cov < 1.0 {
            let scale = (shape_cov * 255.0 + 0.5) as u32;
            p = scale_premul(p, scale);
        }
        *pixel = p;
    };

    for y in 0..height {
        let row = y * width;
        let in_corner_band = y < corner_y || y >= height - corner_y;
        let in_top_bottom_rim = rim_max_a > 0 && (y < 2 || y >= height - 2);
        if in_top_bottom_rim {
            for x in 0..width {
                process(&mut pixels[row + x], x, y);
            }
        } else if in_corner_band {
            for x in 0..corner_x {
                process(&mut pixels[row + x], x, y);
            }
            for x in (width - corner_x)..width {
                process(&mut pixels[row + x], x, y);
            }
        } else if edge_band > 0 {
            for x in 0..edge_band.min(width) {
                process(&mut pixels[row + x], x, y);
            }
            for x in width.saturating_sub(edge_band)..width {
                process(&mut pixels[row + x], x, y);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_status_dot(
    pixels: &mut [u32],
    width: usize,
    height: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    rgb: u32,
    alpha: u32,
) {
    let x0 = ((cx - radius - 1.0).floor().max(0.0) as usize).min(width);
    let x1 = ((cx + radius + 1.0).ceil().max(0.0) as usize).min(width);
    let y0 = ((cy - radius - 1.0).floor().max(0.0) as usize).min(height);
    let y1 = ((cy + radius + 1.0).ceil().max(0.0) as usize).min(height);
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        let row = y * width;
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let cov = (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
            if cov > 0.0 {
                let src_a = (cov * alpha as f32 + 0.5) as u32;
                if src_a > 0 {
                    pixels[row + x] = blend_premul(pixels[row + x], r, g, b, src_a);
                }
            }
        }
    }
}

fn blend_premul(dst: u32, sr: u32, sg: u32, sb: u32, sa: u32) -> u32 {
    let inv = 255 - sa;
    let da = (dst >> 24) & 0xff;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let oa = (sa + (da * inv + 127) / 255).min(255);
    let or = ((sr * sa + dr * inv + 127) / 255).min(oa);
    let og = ((sg * sa + dg * inv + 127) / 255).min(oa);
    let ob = ((sb * sa + db * inv + 127) / 255).min(oa);
    (oa << 24) | (or << 16) | (og << 8) | ob
}

fn scale_premul(pixel: u32, factor: u32) -> u32 {
    let a = (((pixel >> 24) & 0xff) * factor + 127) / 255;
    let r = ((((pixel >> 16) & 0xff) * factor + 127) / 255).min(a);
    let g = ((((pixel >> 8) & 0xff) * factor + 127) / 255).min(a);
    let b = (((pixel & 0xff) * factor + 127) / 255).min(a);
    (a << 24) | (r << 16) | (g << 8) | b
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FontKey {
    face: FaceName,
    height: i32,
    weight: i32,
}

#[derive(Default)]
struct FontCache {
    entries: Vec<(FontKey, HFONT)>,
}

impl FontCache {
    fn get(&mut self, face: FaceName, height: i32, weight: i32) -> HFONT {
        let key = FontKey {
            face,
            height,
            weight,
        };
        if let Some((_, handle)) = self.entries.iter().find(|(entry, _)| *entry == key) {
            return *handle;
        }
        let handle = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_TT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                ANTIALIASED_QUALITY.into(),
                FF_MODERN.into(),
                face.0.as_ptr(),
            )
        };
        if !handle.is_null() {
            if self.entries.len() >= 6 {
                let (_, oldest) = self.entries.remove(0);
                unsafe { DeleteObject(oldest) };
            }
            self.entries.push((key, handle));
        }
        handle
    }
}

impl Drop for FontCache {
    fn drop(&mut self) {
        for (_, handle) in self.entries.drain(..) {
            unsafe { DeleteObject(handle) };
        }
    }
}

struct Surface {
    size: SIZE,
    dc: HDC,
    bitmap: HBITMAP,
    previous_bitmap: HGDIOBJ,
    bits: *mut u32,
}

impl Surface {
    fn ensure(slot: &mut Option<Self>, size: SIZE) -> Option<&mut Self> {
        let matches = slot
            .as_ref()
            .is_some_and(|surface| surface.size.cx == size.cx && surface.size.cy == size.cy);
        if !matches {
            *slot = Self::new(size);
        }
        slot.as_mut()
    }

    fn new(size: SIZE) -> Option<Self> {
        let bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bitmap =
                CreateDIBSection(dc, &bitmap_info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                size,
                dc,
                bitmap,
                previous_bitmap: SelectObject(dc, bitmap),
                bits: bits.cast(),
            })
        }
    }

    fn pixels(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.size.cx * self.size.cy) as usize) }
    }

    fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.size.cx * self.size.cy) as usize) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous_bitmap);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
