use std::f32::consts::{FRAC_PI_2, TAU};

use crate::config::IconStyle;
use crate::device::{BatteryDevice, BatterySeverity, DeviceType};

pub const ICON_SIZES: [u32; 2] = [32, 64];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconSpec {
    pub percentage: Option<u8>,
    pub severity: BatterySeverity,
    pub charging: bool,
    pub full: bool,
}

impl IconSpec {
    pub fn from_device(
        device: Option<&BatteryDevice>,
        low_threshold: u8,
        critical_threshold: u8,
    ) -> Self {
        match device {
            Some(dev) => Self {
                percentage: Some(dev.percentage_u8()),
                severity: dev.severity(low_threshold, critical_threshold),
                charging: dev.state.is_charging(),
                full: dev.state.is_full(),
            },
            None => Self {
                percentage: None,
                severity: BatterySeverity::Empty,
                charging: false,
                full: false,
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedIcons {
    pub icon_name: String,
    pub icon_pixmap: Vec<ksni::Icon>,
    pub overlay_icon_name: String,
    pub attention_icon_name: String,
    pub attention_icon_pixmap: Vec<ksni::Icon>,
    pub tooltip_icon_name: String,
    pub tooltip_icon_pixmap: Vec<ksni::Icon>,
}

pub fn battery_icon_name(device: Option<&BatteryDevice>) -> &'static str {
    let Some(dev) = device else {
        return "battery-missing-symbolic";
    };

    let pct = dev.percentage_u8();
    if dev.state.is_charging() {
        return match pct {
            95..=100 => "battery-full-charging-symbolic",
            60..=94 => "battery-good-charging-symbolic",
            25..=59 => "battery-low-charging-symbolic",
            10..=24 => "battery-caution-charging-symbolic",
            _ => "battery-empty-charging-symbolic",
        };
    }

    if dev.state.is_full() {
        return "battery-full-symbolic";
    }

    match pct {
        90..=100 => "battery-full-symbolic",
        55..=89 => "battery-good-symbolic",
        25..=54 => "battery-low-symbolic",
        10..=24 => "battery-caution-symbolic",
        _ => "battery-empty-symbolic",
    }
}

pub fn device_class_icon_name(device: Option<&BatteryDevice>) -> &'static str {
    let Some(dev) = device else {
        return "battery-missing-symbolic";
    };

    match dev.device_type {
        DeviceType::Mouse => "input-mouse-symbolic",
        DeviceType::Keyboard => "input-keyboard-symbolic",
        DeviceType::GamingInput => "input-gamepad-symbolic",
        DeviceType::Headset => "audio-headset-symbolic",
        DeviceType::Headphones => "audio-headphones-symbolic",
        DeviceType::Speakers | DeviceType::OtherAudio => "audio-speakers-symbolic",
        DeviceType::Touchpad => "input-touchpad-symbolic",
        DeviceType::Tablet | DeviceType::Pen => "input-tablet-symbolic",
        DeviceType::Phone | DeviceType::Pda => "phone-symbolic",
        DeviceType::RemoteControl => "input-tvremote-symbolic",
        DeviceType::Ups => "battery-ups-symbolic",
        DeviceType::BluetoothGeneric => "network-bluetooth-symbolic",
        _ => battery_icon_name(Some(dev)),
    }
}

pub fn overlay_icon_name(style: IconStyle, severity: BatterySeverity) -> &'static str {
    if style != IconStyle::Device {
        return "";
    }
    match severity {
        BatterySeverity::Charging => "battery-full-charging-symbolic",
        BatterySeverity::Low => "emblem-warning",
        BatterySeverity::Critical => "emblem-error",
        BatterySeverity::Normal | BatterySeverity::Empty => "",
    }
}

pub fn render_pixmaps(style: IconStyle, spec: IconSpec) -> Vec<ksni::Icon> {
    if matches!(style, IconStyle::Theme | IconStyle::Device) {
        return Vec::new();
    }
    ICON_SIZES
        .iter()
        .map(|&size| render_pixmap(style, spec, size))
        .collect()
}

pub fn render_pixmap(style: IconStyle, spec: IconSpec, size: u32) -> ksni::Icon {
    let mut canvas = Canvas::new(size);
    match style {
        IconStyle::Badge => draw_badge(&mut canvas, spec),
        IconStyle::Number => draw_number(&mut canvas, spec),
        IconStyle::Ring => draw_ring(&mut canvas, spec),
        IconStyle::Device | IconStyle::Theme => draw_badge(&mut canvas, spec),
    }
    canvas.into_ksni_icon()
}

pub fn resolve_tray_icons(
    style: IconStyle,
    device: Option<&BatteryDevice>,
    low_threshold: u8,
    critical_threshold: u8,
) -> ResolvedIcons {
    let spec = IconSpec::from_device(device, low_threshold, critical_threshold);
    let needs_attention = matches!(
        spec.severity,
        BatterySeverity::Low | BatterySeverity::Critical
    );

    match style {
        IconStyle::Theme | IconStyle::Device => {
            let icon_name = match style {
                IconStyle::Theme => battery_icon_name(device),
                IconStyle::Device => device_class_icon_name(device),
                _ => unreachable!(),
            };
            let overlay = overlay_icon_name(style, spec.severity);
            let attention = if needs_attention { icon_name } else { "" };

            ResolvedIcons {
                icon_name: icon_name.to_owned(),
                icon_pixmap: Vec::new(),
                overlay_icon_name: overlay.to_owned(),
                attention_icon_name: attention.to_owned(),
                attention_icon_pixmap: Vec::new(),
                tooltip_icon_name: icon_name.to_owned(),
                tooltip_icon_pixmap: Vec::new(),
            }
        }
        IconStyle::Badge | IconStyle::Number | IconStyle::Ring => {
            let pixmaps = render_pixmaps(style, spec);
            let attention_pixmaps = if needs_attention {
                pixmaps.clone()
            } else {
                Vec::new()
            };

            ResolvedIcons {
                icon_name: String::new(),
                icon_pixmap: pixmaps.clone(),
                overlay_icon_name: String::new(),
                attention_icon_name: String::new(),
                attention_icon_pixmap: attention_pixmaps,
                tooltip_icon_name: String::new(),
                tooltip_icon_pixmap: pixmaps,
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Rgba {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Rgba {
    const fn from_hex(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    fn with_alpha(self, alpha_scale: f32) -> Self {
        Self {
            a: (self.a * alpha_scale).clamp(0.0, 1.0),
            ..self
        }
    }
}

const COLOR_BACKDROP: Rgba = Rgba::from_hex(20, 24, 30, 224);
const COLOR_TRACK: Rgba = Rgba::from_hex(58, 66, 78, 235);
const COLOR_SHADOW: Rgba = Rgba::from_hex(10, 13, 18, 225);
const COLOR_WHITE: Rgba = Rgba::from_hex(245, 248, 252, 255);
const COLOR_NORMAL_ACCENT: Rgba = Rgba::from_hex(92, 200, 255, 255);
const COLOR_CHARGING: Rgba = Rgba::from_hex(56, 217, 108, 255);
const COLOR_LOW: Rgba = Rgba::from_hex(255, 176, 32, 255);
const COLOR_CRITICAL: Rgba = Rgba::from_hex(255, 69, 58, 255);
const COLOR_EMPTY: Rgba = Rgba::from_hex(142, 153, 168, 255);

fn accent_color(severity: BatterySeverity) -> Rgba {
    match severity {
        BatterySeverity::Normal => COLOR_NORMAL_ACCENT,
        BatterySeverity::Charging => COLOR_CHARGING,
        BatterySeverity::Low => COLOR_LOW,
        BatterySeverity::Critical => COLOR_CRITICAL,
        BatterySeverity::Empty => COLOR_EMPTY,
    }
}

fn text_color(severity: BatterySeverity) -> Rgba {
    match severity {
        BatterySeverity::Normal => COLOR_WHITE,
        BatterySeverity::Charging => Rgba::from_hex(225, 255, 235, 255),
        BatterySeverity::Low => Rgba::from_hex(255, 232, 180, 255),
        BatterySeverity::Critical => Rgba::from_hex(255, 215, 212, 255),
        BatterySeverity::Empty => COLOR_EMPTY,
    }
}

struct Canvas {
    size: u32,
    pixels: Vec<Rgba>,
}

impl Canvas {
    fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![
                Rgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                };
                (size * size) as usize
            ],
        }
    }

    fn scale(&self) -> f32 {
        self.size as f32 / 32.0
    }

    fn blend_pixel(&mut self, x: i32, y: i32, src: Rgba) {
        if x < 0 || y < 0 || x >= self.size as i32 || y >= self.size as i32 || src.a <= 0.0 {
            return;
        }
        let idx = (y as u32 * self.size + x as u32) as usize;
        let dst = self.pixels[idx];
        let inv_src_a = 1.0 - src.a;
        let out_a = src.a + dst.a * inv_src_a;
        if out_a <= 1e-6 {
            return;
        }
        self.pixels[idx] = Rgba {
            r: (src.r * src.a + dst.r * dst.a * inv_src_a) / out_a,
            g: (src.g * src.a + dst.g * dst.a * inv_src_a) / out_a,
            b: (src.b * src.a + dst.b * dst.a * inv_src_a) / out_a,
            a: out_a.clamp(0.0, 1.0),
        };
    }

    fn fill_rounded_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, color: Rgba) {
        let s = self.scale();
        let x0 = x0 * s;
        let y0 = y0 * s;
        let x1 = x1 * s;
        let y1 = y1 * s;
        let r = (radius * s).min((x1 - x0) * 0.5).min((y1 - y0) * 0.5);

        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = (x1 - x0) * 0.5 - r;
        let hy = (y1 - y0) * 0.5 - r;

        let min_x = (x0.floor() as i32 - 1).max(0);
        let max_x = (x1.ceil() as i32 + 1).min(self.size as i32 - 1);
        let min_y = (y0.floor() as i32 - 1).max(0);
        let max_y = (y1.ceil() as i32 + 1).min(self.size as i32 - 1);

        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let dist = sd_rounded_box(fx - cx, fy - cy, hx, hy, r);
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(px, py, color.with_alpha(cov));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_rounded_rect(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        thickness: f32,
        color: Rgba,
    ) {
        let s = self.scale();
        let x0 = x0 * s;
        let y0 = y0 * s;
        let x1 = x1 * s;
        let y1 = y1 * s;
        let r = (radius * s).min((x1 - x0) * 0.5).min((y1 - y0) * 0.5);
        let half_t = (thickness * s) * 0.5;

        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = (x1 - x0) * 0.5 - r;
        let hy = (y1 - y0) * 0.5 - r;

        let pad = half_t.ceil() as i32 + 2;
        let min_x = (x0.floor() as i32 - pad).max(0);
        let max_x = (x1.ceil() as i32 + pad).min(self.size as i32 - 1);
        let min_y = (y0.floor() as i32 - pad).max(0);
        let max_y = (y1.ceil() as i32 + pad).min(self.size as i32 - 1);

        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let dist = sd_rounded_box(fx - cx, fy - cy, hx, hy, r).abs() - half_t;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(px, py, color.with_alpha(cov));
                }
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        let s = self.scale();
        let cx = cx * s;
        let cy = cy * s;
        let r = radius * s;

        let min_x = ((cx - r).floor() as i32 - 1).max(0);
        let max_x = ((cx + r).ceil() as i32 + 1).min(self.size as i32 - 1);
        let min_y = ((cy - r).floor() as i32 - 1).max(0);
        let max_y = ((cy + r).ceil() as i32 + 1).min(self.size as i32 - 1);

        for py in min_y..=max_y {
            let fy = py as f32 + 0.5 - cy;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5 - cx;
                let dist = (fx * fx + fy * fy).sqrt() - r;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(px, py, color.with_alpha(cov));
                }
            }
        }
    }

    fn draw_ring_arc(
        &mut self,
        cx: f32,
        cy: f32,
        inner_r: f32,
        outer_r: f32,
        fraction: f32,
        color: Rgba,
    ) {
        let fraction = fraction.clamp(0.0, 1.0);
        if fraction <= 0.0 {
            return;
        }

        let s = self.scale();
        let cx = cx * s;
        let cy = cy * s;
        let r_in = inner_r * s;
        let r_out = outer_r * s;
        let mid_r = (r_in + r_out) * 0.5;
        let half_w = (r_out - r_in) * 0.5;
        let sweep = fraction * TAU;

        let start_angle = -FRAC_PI_2;
        let end_angle = start_angle + sweep;
        let start_cap = (
            cx + mid_r * start_angle.cos(),
            cy + mid_r * start_angle.sin(),
        );
        let end_cap = (cx + mid_r * end_angle.cos(), cy + mid_r * end_angle.sin());

        let min_x = ((cx - r_out).floor() as i32 - 2).max(0);
        let max_x = ((cx + r_out).ceil() as i32 + 2).min(self.size as i32 - 1);
        let min_y = ((cy - r_out).floor() as i32 - 2).max(0);
        let max_y = ((cy + r_out).ceil() as i32 + 2).min(self.size as i32 - 1);

        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            let dy = fy - cy;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let dx = fx - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let ring_d = (dist - mid_r).abs() - half_w;

                let d = if fraction >= 0.999 {
                    ring_d
                } else {
                    let mut theta = dy.atan2(dx) - start_angle;
                    if theta < 0.0 {
                        theta += TAU;
                    }
                    if theta <= sweep {
                        ring_d
                    } else {
                        let ds = ((fx - start_cap.0).powi(2) + (fy - start_cap.1).powi(2)).sqrt()
                            - half_w;
                        let de =
                            ((fx - end_cap.0).powi(2) + (fy - end_cap.1).powi(2)).sqrt() - half_w;
                        ds.min(de)
                    }
                };

                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(px, py, color.with_alpha(cov));
                }
            }
        }
    }

    fn fill_rect_px(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        for py in y..(y + h) {
            for px in x..(x + w) {
                self.blend_pixel(px, py, color);
            }
        }
    }

    fn draw_bitmap(
        &mut self,
        rows: &[u8],
        cols: i32,
        origin_x: i32,
        origin_y: i32,
        cell: i32,
        color: Rgba,
    ) {
        for (r_idx, &bits) in rows.iter().enumerate() {
            for c_idx in 0..cols {
                let shift = (cols - 1 - c_idx) as u8;
                if (bits >> shift) & 1 != 0 {
                    self.fill_rect_px(
                        origin_x + c_idx * cell,
                        origin_y + (r_idx as i32) * cell,
                        cell,
                        cell,
                        color,
                    );
                }
            }
        }
    }

    fn into_ksni_icon(self) -> ksni::Icon {
        let mut data = Vec::with_capacity(self.pixels.len() * 4);
        for px in self.pixels {
            // ARGB32 in network byte order (big-endian): [A, R, G, B]
            data.push(to_u8(px.a));
            data.push(to_u8(px.r));
            data.push(to_u8(px.g));
            data.push(to_u8(px.b));
        }
        ksni::Icon {
            width: self.size as i32,
            height: self.size as i32,
            data,
        }
    }
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - hx;
    let qy = py.abs() - hy;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

fn draw_badge(canvas: &mut Canvas, spec: IconSpec) {
    let accent = accent_color(spec.severity);
    let pct = spec.percentage.unwrap_or(0);

    canvas.fill_rounded_rect(1.5, 5.0, 27.5, 27.0, 3.5, COLOR_BACKDROP);
    canvas.fill_rounded_rect(27.5, 11.5, 30.8, 20.5, 1.4, accent);

    if spec.percentage.is_some() && pct > 0 {
        let inner_w = 22.0 * (pct as f32 / 100.0);
        canvas.fill_rounded_rect(3.5, 7.0, 3.5 + inner_w, 25.0, 1.5, accent.with_alpha(0.20));
        canvas.fill_rounded_rect(3.5, 22.2, 3.5 + inner_w, 25.0, 1.2, accent);
    }

    canvas.stroke_rounded_rect(1.5, 5.0, 27.5, 27.0, 3.5, 1.9, accent);

    let label = format_percentage_label(spec.percentage);
    draw_label_centered(
        canvas,
        &label,
        14.5,
        14.2,
        text_color(spec.severity),
        LabelFit::Compact,
    );

    if spec.charging {
        draw_bolt_badge(canvas, 25.0, 6.5);
    }
}

fn draw_number(canvas: &mut Canvas, spec: IconSpec) {
    let accent = accent_color(spec.severity);
    let pct = spec.percentage.unwrap_or(0);

    canvas.fill_rounded_rect(1.0, 1.0, 31.0, 31.0, 5.0, COLOR_BACKDROP);
    canvas.stroke_rounded_rect(1.0, 1.0, 31.0, 31.0, 5.0, 1.2, COLOR_TRACK.with_alpha(0.7));

    let label = format_percentage_label(spec.percentage);
    let fg = match spec.severity {
        BatterySeverity::Normal => COLOR_WHITE,
        BatterySeverity::Charging => COLOR_CHARGING,
        BatterySeverity::Low => COLOR_LOW,
        BatterySeverity::Critical => COLOR_CRITICAL,
        BatterySeverity::Empty => COLOR_EMPTY,
    };
    draw_label_centered(canvas, &label, 16.0, 12.0, fg, LabelFit::Full);

    canvas.fill_rounded_rect(3.5, 23.2, 28.5, 28.2, 2.2, COLOR_TRACK);
    if spec.percentage.is_some() && pct > 0 {
        let bar_w = (25.0 * (pct as f32 / 100.0)).max(3.5);
        canvas.fill_rounded_rect(3.5, 23.2, 3.5 + bar_w, 28.2, 2.2, accent);
    }

    if spec.charging {
        draw_bolt_badge(canvas, 26.5, 6.0);
    }
}

fn draw_ring(canvas: &mut Canvas, spec: IconSpec) {
    let accent = accent_color(spec.severity);
    let pct = spec.percentage.unwrap_or(0);

    canvas.fill_circle(16.0, 16.0, 15.2, COLOR_BACKDROP);
    canvas.draw_ring_arc(16.0, 16.0, 11.7, 15.0, 1.0, COLOR_TRACK);
    if spec.percentage.is_some() && pct > 0 {
        canvas.draw_ring_arc(16.0, 16.0, 11.7, 15.0, pct as f32 / 100.0, accent);
    }

    let label = format_percentage_label(spec.percentage);
    draw_label_centered(
        canvas,
        &label,
        16.0,
        16.0,
        text_color(spec.severity),
        LabelFit::Compact,
    );

    if spec.charging {
        draw_bolt_badge(canvas, 16.0, 26.5);
    }
}

fn format_percentage_label(percentage: Option<u8>) -> String {
    match percentage {
        Some(pct) => pct.min(100).to_string(),
        None => "--".to_owned(),
    }
}

fn draw_bolt_badge(canvas: &mut Canvas, cx: f32, cy: f32) {
    const BOLT_5X7: [u8; 7] = [
        0b00110, 0b01100, 0b11111, 0b00110, 0b01100, 0b11000, 0b10000,
    ];

    canvas.fill_circle(cx, cy, 5.2, COLOR_SHADOW);
    let cell = (canvas.size / 32).max(1) as i32;
    let w = 5 * cell;
    let h = 7 * cell;
    let ox = (cx * canvas.scale()).round() as i32 - w / 2;
    let oy = (cy * canvas.scale()).round() as i32 - h / 2;
    canvas.draw_bitmap(&BOLT_5X7, 5, ox, oy, cell, COLOR_CHARGING);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LabelFit {
    Full,
    Compact,
}

struct GlyphSpec {
    rows: &'static [u8],
    cols: i32,
}

fn draw_label_centered(
    canvas: &mut Canvas,
    label: &str,
    center_x: f32,
    center_y: f32,
    color: Rgba,
    fit: LabelFit,
) {
    let base_unit = (canvas.size / 32).max(1) as i32;
    let cell = base_unit * 2;
    let gap = if label.len() >= 3 {
        base_unit
    } else {
        base_unit * 2
    };

    let glyphs: Vec<GlyphSpec> = label
        .chars()
        .map(|ch| match (fit, label.len() >= 3) {
            (LabelFit::Compact, true) => glyph_3x5(ch),
            (LabelFit::Compact, false) | (LabelFit::Full, true) => glyph_4x7(ch),
            (LabelFit::Full, false) => glyph_5x7(ch),
        })
        .collect();

    if glyphs.is_empty() {
        return;
    }

    let glyph_h = glyphs[0].rows.len() as i32 * cell;
    let total_w: i32 = glyphs.iter().map(|g| g.cols * cell).sum::<i32>()
        + gap * (glyphs.len().saturating_sub(1) as i32);

    let start_x = (center_x * canvas.scale()).round() as i32 - total_w / 2;
    let start_y = (center_y * canvas.scale()).round() as i32 - glyph_h / 2;

    let mut cursor_x = start_x;
    for glyph in &glyphs {
        canvas.draw_bitmap(
            glyph.rows,
            glyph.cols,
            cursor_x + base_unit,
            start_y + base_unit,
            cell,
            COLOR_SHADOW,
        );
        cursor_x += glyph.cols * cell + gap;
    }

    let mut cursor_x = start_x;
    for glyph in &glyphs {
        canvas.draw_bitmap(glyph.rows, glyph.cols, cursor_x, start_y, cell, color);
        cursor_x += glyph.cols * cell + gap;
    }
}

fn glyph_5x7(ch: char) -> GlyphSpec {
    const D0: [u8; 7] = [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ];
    const D1: [u8; 7] = [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ];
    const D2: [u8; 7] = [
        0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
    ];
    const D3: [u8; 7] = [
        0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110,
    ];
    const D4: [u8; 7] = [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ];
    const D5: [u8; 7] = [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ];
    const D6: [u8; 7] = [
        0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
    ];
    const D7: [u8; 7] = [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ];
    const D8: [u8; 7] = [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ];
    const D9: [u8; 7] = [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
    ];
    const DASH: [u8; 7] = [
        0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
    ];

    let rows: &'static [u8] = match ch {
        '0' => &D0,
        '1' => &D1,
        '2' => &D2,
        '3' => &D3,
        '4' => &D4,
        '5' => &D5,
        '6' => &D6,
        '7' => &D7,
        '8' => &D8,
        '9' => &D9,
        _ => &DASH,
    };
    GlyphSpec { rows, cols: 5 }
}

fn glyph_4x7(ch: char) -> GlyphSpec {
    const D0: [u8; 7] = [0b0110, 0b1001, 0b1001, 0b1001, 0b1001, 0b1001, 0b0110];
    const D1: [u8; 7] = [0b010, 0b110, 0b010, 0b010, 0b010, 0b010, 0b111];
    const D2: [u8; 7] = [0b0110, 0b1001, 0b0001, 0b0010, 0b0100, 0b1000, 0b1111];
    const D3: [u8; 7] = [0b1110, 0b0001, 0b0001, 0b0110, 0b0001, 0b0001, 0b1110];
    const D4: [u8; 7] = [0b0010, 0b0110, 0b1010, 0b1111, 0b0010, 0b0010, 0b0010];
    const D5: [u8; 7] = [0b1111, 0b1000, 0b1110, 0b0001, 0b0001, 0b1001, 0b0110];
    const D6: [u8; 7] = [0b0110, 0b1000, 0b1110, 0b1001, 0b1001, 0b1001, 0b0110];
    const D7: [u8; 7] = [0b1111, 0b0001, 0b0010, 0b0010, 0b0100, 0b0100, 0b0100];
    const D8: [u8; 7] = [0b0110, 0b1001, 0b1001, 0b0110, 0b1001, 0b1001, 0b0110];
    const D9: [u8; 7] = [0b0110, 0b1001, 0b1001, 0b0111, 0b0001, 0b0001, 0b0110];
    const DASH: [u8; 7] = [0b0000, 0b0000, 0b0000, 0b1111, 0b0000, 0b0000, 0b0000];

    match ch {
        '1' => GlyphSpec { rows: &D1, cols: 3 },
        '0' => GlyphSpec { rows: &D0, cols: 4 },
        '2' => GlyphSpec { rows: &D2, cols: 4 },
        '3' => GlyphSpec { rows: &D3, cols: 4 },
        '4' => GlyphSpec { rows: &D4, cols: 4 },
        '5' => GlyphSpec { rows: &D5, cols: 4 },
        '6' => GlyphSpec { rows: &D6, cols: 4 },
        '7' => GlyphSpec { rows: &D7, cols: 4 },
        '8' => GlyphSpec { rows: &D8, cols: 4 },
        '9' => GlyphSpec { rows: &D9, cols: 4 },
        _ => GlyphSpec {
            rows: &DASH,
            cols: 4,
        },
    }
}

fn glyph_3x5(ch: char) -> GlyphSpec {
    const D0: [u8; 5] = [0b111, 0b101, 0b101, 0b101, 0b111];
    const D1: [u8; 5] = [0b01, 0b11, 0b01, 0b01, 0b01];
    const D2: [u8; 5] = [0b111, 0b001, 0b111, 0b100, 0b111];
    const D3: [u8; 5] = [0b111, 0b001, 0b111, 0b001, 0b111];
    const D4: [u8; 5] = [0b101, 0b101, 0b111, 0b001, 0b001];
    const D5: [u8; 5] = [0b111, 0b100, 0b111, 0b001, 0b111];
    const D6: [u8; 5] = [0b111, 0b100, 0b111, 0b101, 0b111];
    const D7: [u8; 5] = [0b111, 0b001, 0b001, 0b010, 0b010];
    const D8: [u8; 5] = [0b111, 0b101, 0b111, 0b101, 0b111];
    const D9: [u8; 5] = [0b111, 0b101, 0b111, 0b001, 0b111];
    const DASH: [u8; 5] = [0b000, 0b000, 0b111, 0b000, 0b000];

    match ch {
        '1' => GlyphSpec { rows: &D1, cols: 2 },
        '0' => GlyphSpec { rows: &D0, cols: 3 },
        '2' => GlyphSpec { rows: &D2, cols: 3 },
        '3' => GlyphSpec { rows: &D3, cols: 3 },
        '4' => GlyphSpec { rows: &D4, cols: 3 },
        '5' => GlyphSpec { rows: &D5, cols: 3 },
        '6' => GlyphSpec { rows: &D6, cols: 3 },
        '7' => GlyphSpec { rows: &D7, cols: 3 },
        '8' => GlyphSpec { rows: &D8, cols: 3 },
        '9' => GlyphSpec { rows: &D9, cols: 3 },
        _ => GlyphSpec {
            rows: &DASH,
            cols: 3,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{BatteryState, WarningLevel};

    fn sample(device_type: DeviceType, pct: f64, state: BatteryState) -> BatteryDevice {
        BatteryDevice {
            object_path: "/org/freedesktop/UPower/devices/dev".to_owned(),
            id: "dev".to_owned(),
            native_path: "dev".to_owned(),
            vendor: "Acme".to_owned(),
            model: "Device".to_owned(),
            serial: "dev".to_owned(),
            device_type,
            power_supply: false,
            is_present: true,
            is_rechargeable: true,
            percentage: pct,
            state,
            warning_level: WarningLevel::None,
            icon_name: String::new(),
        }
    }

    fn count_opaque_pixels(icon: &ksni::Icon) -> usize {
        icon.data.chunks_exact(4).filter(|px| px[0] > 0).count()
    }

    #[test]
    fn renders_valid_32_and_64_argb32_pixmaps_for_all_custom_styles() {
        let specs = [
            IconSpec {
                percentage: Some(96),
                severity: BatterySeverity::Normal,
                charging: false,
                full: false,
            },
            IconSpec {
                percentage: Some(100),
                severity: BatterySeverity::Charging,
                charging: true,
                full: false,
            },
            IconSpec {
                percentage: Some(18),
                severity: BatterySeverity::Low,
                charging: false,
                full: false,
            },
            IconSpec {
                percentage: Some(5),
                severity: BatterySeverity::Critical,
                charging: false,
                full: false,
            },
            IconSpec {
                percentage: None,
                severity: BatterySeverity::Empty,
                charging: false,
                full: false,
            },
        ];

        for style in [IconStyle::Badge, IconStyle::Number, IconStyle::Ring] {
            for spec in specs {
                let icons = render_pixmaps(style, spec);
                assert_eq!(icons.len(), 2);
                assert_eq!(icons[0].width, 32);
                assert_eq!(icons[0].height, 32);
                assert_eq!(icons[0].data.len(), 32 * 32 * 4);
                assert_eq!(icons[1].width, 64);
                assert_eq!(icons[1].height, 64);
                assert_eq!(icons[1].data.len(), 64 * 64 * 4);
                assert!(count_opaque_pixels(&icons[0]) > 200);
                assert!(count_opaque_pixels(&icons[1]) > 800);
            }
        }

        assert!(render_pixmaps(IconStyle::Theme, specs[0]).is_empty());
        assert!(render_pixmaps(IconStyle::Device, specs[0]).is_empty());
    }

    #[test]
    fn styles_and_severities_produce_distinct_pixmaps() {
        let normal = IconSpec {
            percentage: Some(80),
            severity: BatterySeverity::Normal,
            charging: false,
            full: false,
        };
        let charging = IconSpec {
            percentage: Some(80),
            severity: BatterySeverity::Charging,
            charging: true,
            full: false,
        };
        let critical = IconSpec {
            percentage: Some(8),
            severity: BatterySeverity::Critical,
            charging: false,
            full: false,
        };

        let badge = render_pixmap(IconStyle::Badge, normal, 32);
        let number = render_pixmap(IconStyle::Number, normal, 32);
        let ring = render_pixmap(IconStyle::Ring, normal, 32);
        assert_ne!(badge.data, number.data);
        assert_ne!(badge.data, ring.data);
        assert_ne!(number.data, ring.data);

        let badge_charging = render_pixmap(IconStyle::Badge, charging, 32);
        let badge_critical = render_pixmap(IconStyle::Badge, critical, 32);
        assert_ne!(badge.data, badge_charging.data);
        assert_ne!(badge.data, badge_critical.data);

        let green_dominant = badge_charging
            .data
            .chunks_exact(4)
            .filter(|px| px[0] > 200 && px[2] > px[1].saturating_add(40))
            .count();
        assert!(
            green_dominant > 20,
            "charging icon should have green pixels"
        );

        let red_dominant = badge_critical
            .data
            .chunks_exact(4)
            .filter(|px| px[0] > 200 && px[1] > px[2].saturating_add(60))
            .count();
        assert!(red_dominant > 20, "critical icon should have red pixels");
    }

    #[test]
    fn native_battery_and_device_class_icons_resolve_cleanly() {
        assert_eq!(battery_icon_name(None), "battery-missing-symbolic");
        assert_eq!(device_class_icon_name(None), "battery-missing-symbolic");

        let mouse = sample(DeviceType::Mouse, 96.0, BatteryState::Discharging);
        assert_eq!(battery_icon_name(Some(&mouse)), "battery-full-symbolic");
        assert_eq!(device_class_icon_name(Some(&mouse)), "input-mouse-symbolic");

        let headset = sample(DeviceType::Headset, 15.0, BatteryState::Discharging);
        let resolved = resolve_tray_icons(IconStyle::Device, Some(&headset), 20, 10);
        assert_eq!(resolved.icon_name, "audio-headset-symbolic");
        assert_eq!(resolved.overlay_icon_name, "emblem-warning");
        assert_eq!(resolved.attention_icon_name, "audio-headset-symbolic");
        assert!(resolved.icon_pixmap.is_empty());

        let gamepad = sample(DeviceType::GamingInput, 50.0, BatteryState::Charging);
        let resolved = resolve_tray_icons(IconStyle::Device, Some(&gamepad), 20, 10);
        assert_eq!(resolved.icon_name, "input-gamepad-symbolic");
        assert_eq!(resolved.overlay_icon_name, "battery-full-charging-symbolic");

        let kb = sample(DeviceType::Keyboard, 8.0, BatteryState::Discharging);
        let resolved = resolve_tray_icons(IconStyle::Badge, Some(&kb), 20, 10);
        assert!(resolved.icon_name.is_empty());
        assert_eq!(resolved.icon_pixmap.len(), 2);
        assert_eq!(resolved.attention_icon_pixmap.len(), 2);
    }
}
