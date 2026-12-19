use crate::canvas::Canvas;
use crate::layout::{Rect, Scene, INSPECTOR_TAB_ADJUST, LIBRARY_ROW_HEIGHT, PAGE_WALLPAPER};
use litewall_core::speed::speed_fraction;
use litewall_win::imaging::Still;
use std::sync::Arc;

use crate::social_links::{SocialLink, SocialPlatform, WallpaperSource};

pub struct View {
    pub page: i32,
    pub inspector_tab: i32,
    pub library_count: i32,
    pub library_total: i32,
    pub running: bool,
    pub playing: bool,
    pub paused: bool,
    pub busy: bool,
    pub playlist_count: i32,
    pub playlist_items: i32,
    pub playlist_open: bool,
    pub playlist_title: String,
    pub playlist_seconds: u32,
    pub fit: String,
    pub error: String,
    pub brand: Option<Arc<Still>>,
    pub preview: Option<Arc<Still>>,
    pub filename: String,
    pub resolution: String,
    pub rate: String,
    pub duration: String,
    pub size: String,
    pub codec: String,
    pub compatibility: String,
    pub has_meta: bool,
    pub telemetry: String,
    pub automation_summary: String,
    pub update_version: String,
    pub update_glow: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            page: 0,
            inspector_tab: 0,
            library_count: 0,
            library_total: 0,
            running: false,
            playing: false,
            paused: false,
            busy: false,
            playlist_count: 0,
            playlist_items: 0,
            playlist_open: false,
            playlist_title: String::new(),
            playlist_seconds: 0,
            fit: "fill".into(),
            error: String::new(),
            brand: None,
            preview: None,
            filename: String::new(),
            resolution: String::new(),
            rate: String::new(),
            duration: String::new(),
            size: String::new(),
            codec: String::new(),
            compatibility: String::new(),
            has_meta: false,
            telemetry: String::new(),
            automation_summary: String::new(),
            update_version: String::new(),
            update_glow: 0.85,
        }
    }
}

#[derive(Default)]
pub struct Component {
    pub label: String,
    pub id: i32,
    pub enabled: bool,
    pub selected: bool,
    pub hover: bool,
    pub pressed: bool,
    pub focus: bool,
    pub primary: bool,
    pub toggle: bool,
    pub value: i32,
    pub low: i32,
    pub high: i32,
    pub image: Option<Arc<Still>>,
}

// Strict pure monochrome black & white palette (R == G == B for every constant).
pub(crate) const PURE_BLACK: u32 = 0x000000;
pub(crate) const BG: u32 = 0x050505;
pub(crate) const SIDEBAR_BG: u32 = 0x080808;
pub(crate) const WELL: u32 = 0x0A0A0A;
pub(crate) const SURFACE_LO: u32 = 0x0D0D0D;
pub(crate) const SURFACE: u32 = 0x111111;
pub(crate) const SURFACE_TOP: u32 = 0x171717;
pub(crate) const SURFACE_HI: u32 = 0x1C1C1C;
pub(crate) const SURFACE_ACTIVE: u32 = 0x222222;
pub(crate) const LINE_SOFT: u32 = 0x181818;
pub(crate) const LINE: u32 = 0x282828;
pub(crate) const LINE_LIT: u32 = 0x454545;
pub(crate) const FAINT: u32 = 0x3D3D3D;
pub(crate) const MUTED: u32 = 0x727272;
pub(crate) const TEXT2: u32 = 0xA6A6A6;
pub(crate) const TEXT: u32 = 0xF5F5F5;
pub(crate) const WHITE: u32 = 0xFFFFFF;
pub(crate) const WHITE_HI: u32 = 0xE6E6E6;
pub(crate) const WHITE_PRESS: u32 = 0xCCCCCC;
pub(crate) const INK_DARK: u32 = 0x080808;

#[derive(Clone, Copy)]
pub(crate) struct DxPalette {
    pub bg: u32,
    pub sidebar: u32,
    pub well: u32,
    pub card_lo: u32,
    pub card_top: u32,
    pub line: u32,
    pub accent: u32,
    pub accent_hi: u32,
    pub accent_press: u32,
    pub on_accent: u32,
    pub text: u32,
    pub dim: u32,
}

fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let ch = |sh: u32| {
        let av = ((a >> sh) & 255) as f32;
        let bv = ((b >> sh) & 255) as f32;
        (av * (1.0 - t) + bv * t).round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn luma_rgb(c: u32) -> u32 {
    (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000
}

static DX_CACHE: std::sync::Mutex<Option<(std::time::Instant, DxPalette)>> =
    std::sync::Mutex::new(None);

pub(crate) fn invalidate_dx_palette() {
    if let Ok(mut g) = DX_CACHE.lock() {
        *g = None;
    }
}

pub(crate) fn dx_palette() -> DxPalette {
    if let Ok(g) = DX_CACHE.lock() {
        if let Some((at, p)) = &*g {
            if at.elapsed() < std::time::Duration::from_millis(500) {
                return *p;
            }
        }
    }
    let dir = std::env::var_os("ProgramData")
        .map(|p| std::path::PathBuf::from(p).join("WinRust"))
        .unwrap_or_default();
    let style = std::fs::read_to_string(dir.join("style.txt"))
        .ok()
        .unwrap_or_default();
    // Base (bg, line, accent, text, dim) matching winrust_common::style in 0xRRGGBB
    let (mut bg, mut line, mut accent, mut text, mut dim) = match style.trim() {
        "terminal" => (0x080B09, 0x1E3023, 0x4ADE80, 0xCCE8D4, 0x62846C),
        "dock" => (0x111219, 0x282A38, 0x7C86FF, 0xF0F1F6, 0x8A8EA0),
        "tiling" => (0x101114, 0x26282E, 0xF5B652, 0xE0E2E7, 0x787D8A),
        "whiteroad" => (0x141311, 0x2E2A22, 0xD4A245, 0xF2EFE9, 0x9E9688),
        "ruby" => (0x1A070D, 0x481624, 0xE83454, 0xFCEEF1, 0xB27E8B),
        "win7" => (0x101D30, 0x2E4B70, 0x78BEFF, 0xFFFFFF, 0xB0C6E2),
        "sukuna" => (0x080506, 0x380A0E, 0xDC0C18, 0xF8ECEE, 0x9C686E),
        "normal" => (0x121214, 0x2A2A2E, 0x0A84FF, 0xF5F5F7, 0x8E8E93),
        _ => (BG, LINE, WHITE, TEXT, MUTED),
    };
    if let Ok(raw) = std::fs::read_to_string(dir.join("colors.txt")) {
        for part in raw.split(['\n', ';']) {
            if let Some((k, v)) = part.split_once('=') {
                if let Ok(c) = u32::from_str_radix(v.trim(), 16) {
                    if c <= 0xFF_FFFF {
                        match k.trim() {
                            "bg" => bg = c,
                            "line" => line = c,
                            "accent" => accent = c,
                            "text" => text = c,
                            "dim" => dim = c,
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    // Keep LiteWallpaper's dark studio contrast readable even if style has light bg
    if luma_rgb(bg) > 128 {
        bg = mix_rgb(BG, accent, 0.08);
        line = mix_rgb(LINE, accent, 0.22);
        text = TEXT;
        dim = TEXT2;
    }
    let pal = DxPalette {
        bg,
        sidebar: mix_rgb(bg, line, 0.20),
        well: mix_rgb(bg, PURE_BLACK, 0.28),
        card_lo: mix_rgb(bg, WHITE, 0.045),
        card_top: mix_rgb(bg, WHITE, 0.075),
        line,
        accent,
        accent_hi: mix_rgb(accent, WHITE, 0.14),
        accent_press: mix_rgb(accent, PURE_BLACK, 0.18),
        on_accent: if luma_rgb(accent) > 155 { INK_DARK } else { WHITE },
        text,
        dim,
    };
    if let Ok(mut g) = DX_CACHE.lock() {
        *g = Some((std::time::Instant::now(), pal));
    }
    pal
}

#[cfg(test)]
const PALETTE: &[(&str, u32)] = &[
    ("PURE_BLACK", PURE_BLACK),
    ("BG", BG),
    ("SIDEBAR_BG", SIDEBAR_BG),
    ("WELL", WELL),
    ("SURFACE_LO", SURFACE_LO),
    ("SURFACE", SURFACE),
    ("SURFACE_TOP", SURFACE_TOP),
    ("SURFACE_HI", SURFACE_HI),
    ("SURFACE_ACTIVE", SURFACE_ACTIVE),
    ("LINE_SOFT", LINE_SOFT),
    ("LINE", LINE),
    ("LINE_LIT", LINE_LIT),
    ("FAINT", FAINT),
    ("MUTED", MUTED),
    ("TEXT2", TEXT2),
    ("TEXT", TEXT),
    ("WHITE", WHITE),
    ("WHITE_HI", WHITE_HI),
    ("WHITE_PRESS", WHITE_PRESS),
    ("INK_DARK", INK_DARK),
];

fn sunlit_card(c: &mut Canvas, r: Rect, title: &str) {
    let dx = dx_palette();
    // Grounded subtle drop shadow opposite the top-left key light
    c.fill_rgba(
        Rect::new(r.x + 1.5, r.y + 3.0, r.w, r.h),
        PURE_BLACK,
        0.38,
        10.0,
    );
    // Angled DebloatedXP surface fill
    c.fill_linear(r, 10.0, (dx.card_top, 1.0), (dx.card_lo, 1.0));
    // Sunlit diagonal catch-light rim with subtle accent tint
    c.border_sunlit(
        r,
        10.0,
        1.0,
        (dx.accent, 0.28),
        (dx.line, 0.55),
        (WHITE, 0.04),
    );
    // Razor-thin top specular sheen
    c.top_highlight(r, 10.0, 0.14);
    if !title.is_empty() {
        c.label(
            title,
            Rect::new(r.x + 18.0, r.y + 12.0, r.w - 36.0, 22.0),
            13.0,
            dx.text,
            true,
            false,
        );
    }
}

fn recessed_well(c: &mut Canvas, r: Rect, radius: f32) {
    let dx = dx_palette();
    c.fill(r, dx.well, radius);
    c.border_sunlit(
        r,
        radius,
        1.0,
        (dx.line, 0.35),
        (dx.line, 0.65),
        (WHITE, 0.10),
    );
}

fn eyebrow(c: &mut Canvas, value: &str, r: Rect) {
    c.label(value, r, 9.5, MUTED, true, false);
}

fn chevron(c: &mut Canvas, x: f32, y: f32, color: u32) {
    c.line(x, y, x + 4.0, y + 4.0, color, 1.4);
    c.line(x + 4.0, y + 4.0, x + 8.0, y, color, 1.4);
}

fn plus_icon(c: &mut Canvas, x: f32, y: f32, size: f32, color: u32) {
    c.line(x, y + size / 2.0, x + size, y + size / 2.0, color, 1.5);
    c.line(x + size / 2.0, y, x + size / 2.0, y + size, color, 1.5);
}

fn close_icon(c: &mut Canvas, cx: f32, cy: f32, r: f32, color: u32) {
    c.line(cx - r, cy - r, cx + r, cy + r, color, 1.4);
    c.line(cx + r, cy - r, cx - r, cy + r, color, 1.4);
}

fn refresh_icon(c: &mut Canvas, cx: f32, cy: f32, r: f32, color: u32) {
    let pi = std::f32::consts::PI;
    let start = -pi * 0.65;
    let end = pi * 0.92;
    let steps = 14;
    let mut px = 0.0;
    let mut py = 0.0;
    for i in 0..=steps {
        let a = start + (end - start) * (i as f32 / steps as f32);
        let x = cx + a.cos() * r;
        let y = cy + a.sin() * r;
        if i > 0 {
            c.line(px, py, x, y, color, 1.5);
        }
        px = x;
        py = y;
    }
    // Crisp arrow head at start of open clockwise arc (pointing up-right)
    let tip_x = cx + start.cos() * r;
    let tip_y = cy + start.sin() * r;
    c.line(tip_x, tip_y, tip_x - 3.8, tip_y - 1.2, color, 1.5);
    c.line(tip_x, tip_y, tip_x - 0.8, tip_y + 3.8, color, 1.5);
}

fn play_icon(c: &mut Canvas, x: f32, y: f32, size: f32, color: u32) {
    c.line(x, y, x, y + size, color, 1.8);
    c.line(x, y, x + size * 0.82, y + size / 2.0, color, 1.8);
    c.line(x + size * 0.82, y + size / 2.0, x, y + size, color, 1.8);
}

fn film_icon(c: &mut Canvas, cx: f32, cy: f32, size: f32, color: u32) {
    let frame = Rect::new(cx - size / 2.0, cy - size * 0.34, size, size * 0.68);
    c.border(frame, color, 1.3, 4.0);
    for index in 0..3 {
        c.line(
            frame.x + 6.0,
            frame.y + 8.0 + index as f32 * 7.0,
            frame.x + 6.0,
            frame.y + 9.0 + index as f32 * 7.0,
            color,
            1.2,
        );
        c.line(
            frame.right() - 6.0,
            frame.y + 8.0 + index as f32 * 7.0,
            frame.right() - 6.0,
            frame.y + 9.0 + index as f32 * 7.0,
            color,
            1.2,
        );
    }
    play_icon(
        c,
        frame.x + frame.w * 0.38,
        frame.y + frame.h * 0.33,
        frame.h * 0.34,
        color,
    );
}

fn star_icon(c: &mut Canvas, cx: f32, cy: f32, r: f32, color: u32) {
    let pi = std::f32::consts::PI;
    let mut px = 0.0;
    let mut py = 0.0;
    for index in 0..=10 {
        let angle = -pi / 2.0 + index as f32 * pi / 5.0;
        let radius = if index % 2 != 0 { r * 0.42 } else { r };
        let x = cx + angle.cos() * radius;
        let y = cy + angle.sin() * radius;
        if index > 0 {
            c.line(px, py, x, y, color, 1.2);
        }
        px = x;
        py = y;
    }
}

fn pin_icon(c: &mut Canvas, cx: f32, cy: f32, r: f32, color: u32) {
    c.dot(cx, cy - r * 0.45, r * 0.48, color);
    c.line(cx, cy - r * 0.05, cx, cy + r * 0.55, color, 1.3);
    c.line(
        cx - r * 0.40,
        cy + r * 0.62,
        cx + r * 0.40,
        cy + r * 0.62,
        color,
        1.3,
    );
}

fn nav_icon(c: &mut Canvas, kind: i32, x: f32, y: f32, size: f32, color: u32) {
    if kind == 0 {
        // Minimal display frame + sunlit horizon crest
        c.border(Rect::new(x, y + 1.5, size, size - 4.5), color, 1.3, 2.5);
        c.dot(x + size * 0.30, y + size * 0.35, 1.4, color);
        c.line(
            x + 2.5,
            y + size - 5.5,
            x + size * 0.50,
            y + size * 0.48,
            color,
            1.2,
        );
        c.line(
            x + size * 0.50,
            y + size * 0.48,
            x + size - 2.5,
            y + size - 5.5,
            color,
            1.2,
        );
    } else if kind == 1 {
        for index in 0..3 {
            let yy = y + 3.5 + index as f32 * (size - 7.0) / 2.0;
            c.dot(x + 2.0, yy, 1.3, color);
            c.line(x + 6.5, yy, x + size, yy, color, 1.3);
        }
    } else {
        c.line(x, y + 3.0, x + size, y + 3.0, color, 1.3);
        c.line(x, y + size * 0.5, x + size, y + size * 0.5, color, 1.3);
        c.line(x, y + size - 3.0, x + size, y + size - 3.0, color, 1.3);
        c.dot(x + size * 0.30, y + 3.0, 2.2, color);
        c.dot(x + size * 0.70, y + size * 0.5, 2.2, color);
        c.dot(x + size * 0.40, y + size - 3.0, 2.2, color);
    }
}

fn fit_glyph(c: &mut Canvas, r: Rect, label: &str, selected: bool, color: u32) {
    let w = 32.0f32.min(r.w - 14.0);
    let h = w * 0.52;
    let x = r.x + (r.w - w) / 2.0;
    let y = r.y + 7.0;
    let ink = if selected { WHITE } else { color };
    c.border(
        Rect::new(x, y, w, h),
        if selected { WHITE } else { MUTED },
        1.1,
        2.0,
    );
    if label == "Fill" {
        c.fill(Rect::new(x + 2.5, y + 2.5, w - 5.0, h - 5.0), ink, 1.0);
    } else if label == "Fit" {
        c.fill(Rect::new(x + 6.0, y + 4.0, w - 12.0, h - 8.0), ink, 1.0);
    } else if label == "Center" {
        c.fill(
            Rect::new(x + w * 0.25, y + h * 0.25, w * 0.50, h * 0.50),
            ink,
            1.0,
        );
    } else {
        c.fill(Rect::new(x + 2.5, y + 3.5, w - 5.0, h - 7.0), ink, 1.0);
        c.line(
            x - w * 0.08 + 2.0,
            y + h / 2.0,
            x + w * 0.04 + 2.0,
            y + h / 2.0,
            ink,
            1.1,
        );
    }
}

fn switch_control(c: &mut Canvas, r: Rect, on: bool, enabled: bool) {
    let dx = dx_palette();
    let track_w = 36.0;
    let track_h = 20.0;
    let track = Rect::new(
        r.x + r.w - track_w - 10.0,
        r.y + (r.h - track_h) / 2.0,
        track_w,
        track_h,
    );
    let fill = if !enabled {
        SURFACE_HI
    } else if on {
        dx.accent
    } else {
        dx.card_top
    };
    let edge = if !enabled {
        LINE_SOFT
    } else if on {
        dx.accent
    } else {
        dx.line
    };
    c.fill(track, fill, track_h / 2.0);
    c.border(track, edge, 1.0, track_h / 2.0);
    c.dot(
        track.x
            + if on {
                track_w - track_h / 2.0
            } else {
                track_h / 2.0
            },
        track.y + track_h / 2.0,
        7.0,
        if !enabled {
            FAINT
        } else if on {
            dx.on_accent
        } else {
            dx.dim
        },
    );
}

pub fn shell(c: &mut Canvas, s: &Scene, v: &View) {
    let dx = dx_palette();
    // DebloatedXP canvas + subtle top-left radiance
    c.fill(Rect::new(0.0, 0.0, s.width, s.height), dx.bg, 0.0);
    c.fill_radial_light(
        Rect::new(0.0, 0.0, s.width, s.footer_y),
        140.0,
        24.0,
        s.width * 0.72,
        s.footer_y * 0.85,
        (dx.accent, 0.08),
        (WHITE, 0.018),
        (WHITE, 0.0),
    );

    // Sidebar field with subtle radiance
    c.fill_rgba(
        Rect::new(0.0, 0.0, s.sidebar.w, s.footer_y),
        dx.sidebar,
        0.94,
        0.0,
    );
    c.fill_radial_light(
        Rect::new(0.0, 0.0, s.sidebar.w, 220.0),
        28.0,
        22.0,
        s.sidebar.w * 0.95,
        190.0,
        (dx.accent, 0.08),
        (WHITE, 0.02),
        (WHITE, 0.0),
    );
    c.line(s.sidebar.w, 0.0, s.sidebar.w, s.footer_y, dx.line, 1.0);

    // DebloatedXP brand lockup
    if let Some(brand) = &v.brand {
        c.image(brand, Rect::new(14.0, 14.0, 30.0, 30.0), false, false);
    }
    c.label(
        "DebloatedXP",
        Rect::new(50.0, 14.0, s.sidebar.w - 112.0, 30.0),
        14.5,
        dx.text,
        true,
        false,
    );
    c.label(
        "Wallpaper",
        Rect::new(s.sidebar.w - 64.0, 15.0, 50.0, 28.0),
        9.5,
        dx.accent,
        false,
        true,
    );

    // Subtle hairline above Library
    c.line(
        14.0,
        s.library_title_y - 12.0,
        s.sidebar.w - 14.0,
        s.library_title_y - 12.0,
        LINE_SOFT,
        1.0,
    );
    c.label(
        "LIBRARY",
        Rect::new(14.0, s.library_title_y, s.sidebar.w - 64.0, 18.0),
        9.5,
        MUTED,
        true,
        false,
    );
    c.label(
        &v.library_count.to_string(),
        Rect::new(s.sidebar.w - 50.0, s.library_title_y, 36.0, 18.0),
        10.0,
        TEXT2,
        false,
        true,
    );

    // Recessed container behind the 3-way filter segmented rail
    let filter_rail = Rect::new(14.0, s.search_y + 38.0, s.sidebar.w - 28.0, 28.0);
    recessed_well(c, filter_rail, 7.0);

    // Library empty state
    if v.library_count == 0 {
        let empty = Rect::new(14.0, s.list_y, s.sidebar.w - 28.0, s.list_h);
        recessed_well(c, empty, 8.0);
        let (head, sub) = if v.library_total > 0 {
            ("No matches", "Clear search or switch filter")
        } else {
            ("Empty library", "Drop a file or click Add")
        };
        let mid = empty.y + empty.h * 0.5;
        if empty.h >= 120.0 {
            film_icon(c, empty.x + empty.w / 2.0, mid - 20.0, 28.0, FAINT);
            c.label(
                head,
                Rect::new(empty.x + 10.0, mid + 2.0, empty.w - 20.0, 20.0),
                11.5,
                TEXT2,
                false,
                true,
            );
            c.label(
                sub,
                Rect::new(empty.x + 10.0, mid + 22.0, empty.w - 20.0, 18.0),
                9.5,
                MUTED,
                false,
                true,
            );
        } else {
            c.label(
                head,
                Rect::new(empty.x + 10.0, mid - 16.0, empty.w - 20.0, 18.0),
                11.0,
                TEXT2,
                false,
                true,
            );
            c.label(
                sub,
                Rect::new(empty.x + 10.0, mid + 2.0, empty.w - 20.0, 16.0),
                9.5,
                MUTED,
                false,
                true,
            );
        }
    }

    // Bottom transport footer bar tinted with DebloatedXP theme
    c.fill(
        Rect::new(0.0, s.footer_y, s.width, s.footer.h),
        dx.sidebar,
        0.0,
    );
    c.line(0.0, s.footer_y, s.width, s.footer_y, dx.line, 1.0);
    c.top_highlight(
        Rect::new(0.0, s.footer_y, s.width * 0.65, 2.0),
        0.0,
        0.16,
    );

    let thumb = Rect::new(16.0, s.footer_y + 16.0, 56.0, 40.0);
    recessed_well(c, thumb, 7.0);
    if let Some(preview) = &v.preview {
        c.image(
            preview,
            Rect::new(thumb.x + 1.5, thumb.y + 1.5, thumb.w - 3.0, thumb.h - 3.0),
            true,
            false,
        );
    } else {
        film_icon(
            c,
            thumb.x + thumb.w / 2.0,
            thumb.y + thumb.h / 2.0,
            24.0,
            FAINT,
        );
    }
    c.dot(
        86.0,
        s.footer_y + 25.0,
        3.5,
        if v.busy || v.playing || !v.error.is_empty() {
            WHITE
        } else if v.running {
            if v.paused { MUTED } else { TEXT2 }
        } else {
            FAINT
        },
    );

    // Unified page header spanning cleanly above both Center and Right columns
    let title = if v.page == 0 {
        "Wallpaper"
    } else if v.page == 1 {
        "Playlists"
    } else {
        "Preferences"
    };
    let header_right = s.right.right();
    let pill_w = telemetry_pill_w(&v.telemetry, s, header_right);
    let update_reserve = if v.update_version.is_empty() {
        0.0
    } else {
        update_pill_w(&v.update_version) + 12.0
    };
    c.label(
        title,
        Rect::new(
            s.center.x,
            14.0,
            (header_right - s.center.x - pill_w - update_reserve - 12.0).max(100.0),
            34.0,
        ),
        21.0,
        TEXT,
        true,
        false,
    );
    if !v.telemetry.is_empty() {
        let pill = Rect::new(header_right - pill_w, 17.0, pill_w, 26.0);
        recessed_well(c, pill, 7.0);
        c.dot(
            pill.x + 12.0,
            pill.y + pill.h * 0.5,
            2.6,
            if v.playing {
                dx.accent
            } else if v.running {
                dx.text
            } else {
                FAINT
            },
        );
        c.label(
            &v.telemetry,
            Rect::new(pill.x + 21.0, pill.y + 1.0, pill.w - 30.0, pill.h - 2.0),
            9.5,
            if v.running { TEXT } else { MUTED },
            false,
            false,
        );
    }
}

pub fn telemetry_pill_w(telemetry: &str, s: &Scene, header_right: f32) -> f32 {
    if telemetry.is_empty() {
        0.0
    } else {
        (telemetry.len() as f32 * 5.6 + 28.0).clamp(
            180.0,
            (header_right - s.center.x - 290.0).max(180.0),
        )
    }
}

pub fn update_pill_w(version_short: &str) -> f32 {
    (version_short.len() as f32 * 6.8 + 86.0).clamp(112.0, 152.0)
}

pub fn update_pill(c: &mut Canvas, r: Rect, v: &Component, glow: f32) {
    let hover = v.hover || v.pressed;
    let g = glow.clamp(0.0, 1.0);
    let halo = Rect::new(r.x - 18.0, r.y - 10.0, r.w + 36.0, r.h + 20.0);
    c.fill_radial_light(
        halo,
        r.x + r.w * 0.5,
        r.y + r.h * 0.5,
        r.w * 0.62,
        r.h * 0.92,
        (WHITE, if hover { 0.34 } else { 0.14 + g * 0.18 }),
        (WHITE, if hover { 0.15 } else { 0.05 + g * 0.09 }),
        (WHITE, 0.0),
    );
    c.fill_linear(
        r,
        13.0,
        (if hover { SURFACE_ACTIVE } else { SURFACE_HI }, 0.96),
        (SURFACE, 0.98),
    );
    c.fill_radial_light(
        r,
        r.x + r.w * 0.5,
        r.y + 3.0,
        r.w * 0.52,
        r.h * 0.65,
        (WHITE, 0.12 + g * 0.08),
        (WHITE, 0.04),
        (WHITE, 0.0),
    );
    c.border_sunlit(
        r,
        13.0,
        if v.focus { 1.8 } else { 1.3 },
        (WHITE, if hover { 0.96 } else { 0.48 + g * 0.44 }),
        (WHITE, if hover { 0.52 } else { 0.24 + g * 0.22 }),
        (WHITE, 0.10 + g * 0.10),
    );
    let dot_x = r.x + 13.0;
    let dot_y = r.y + r.h * 0.5;
    c.fill_radial_light(
        Rect::new(dot_x - 9.0, dot_y - 9.0, 18.0, 18.0),
        dot_x,
        dot_y,
        8.5,
        8.5,
        (WHITE, 0.35 + g * 0.45),
        (WHITE, 0.12 + g * 0.20),
        (WHITE, 0.0),
    );
    c.dot(dot_x, dot_y, 2.7, WHITE);
    let text = if v.label.is_empty() {
        "Update ↗".to_string()
    } else {
        format!("Update {} ↗", v.label)
    };
    c.label(
        &text,
        Rect::new(r.x + 21.0, r.y, r.w - 27.0, r.h),
        10.5,
        WHITE,
        true,
        true,
    );
}

pub fn content(c: &mut Canvas, s: &Scene, v: &View, right: bool) {
    let w = if right { s.right.w } else { s.center.w };
    let card_w = w - 2.0;
    let panel_h = (if right { s.right.h } else { s.center.h }) - 4.0;

    if right && v.page == PAGE_WALLPAPER {
        // Unified full-height inspector card aligned pixel-for-pixel with left column
        sunlit_card(c, Rect::new(0.0, 0.0, card_w, panel_h), "");
        let pad = 16.0;
        let iw = card_w - 2.0 * pad;
        recessed_well(c, Rect::new(pad, 14.0, iw, 32.0), 8.0);
        c.line(pad, 58.0, pad + iw, 58.0, LINE_SOFT, 1.0);

        if v.inspector_tab == INSPECTOR_TAB_ADJUST {
            c.label(
                "Picture",
                Rect::new(pad, 68.0, iw, 20.0),
                12.5,
                TEXT,
                true,
                false,
            );
            let names = ["Brightness", "Contrast", "Saturation", "Hue", "Sharpness"];
            for (index, name) in names.iter().enumerate() {
                c.label(
                    name,
                    Rect::new(pad, 99.0 + index as f32 * 34.0, 76.0, 20.0),
                    11.0,
                    TEXT2,
                    false,
                    false,
                );
            }
            c.line(pad, 314.0, pad + iw, 314.0, LINE_SOFT, 1.0);
            c.label(
                "Audio",
                Rect::new(pad, 326.0, iw, 20.0),
                12.5,
                TEXT,
                true,
                false,
            );
            eyebrow(c, "VOLUME", Rect::new(pad, 392.0, iw - 60.0, 12.0));
        } else {
            c.label(
                "Display",
                Rect::new(pad, 68.0, iw, 20.0),
                12.5,
                TEXT,
                true,
                false,
            );
            eyebrow(c, "TARGET", Rect::new(pad, 94.0, iw, 12.0));
            eyebrow(c, "MONITOR MODE", Rect::new(pad, 152.0, iw, 12.0));
            eyebrow(c, "FRAMING", Rect::new(pad, 210.0, iw, 12.0));

            c.line(pad, 294.0, pad + iw, 294.0, LINE_SOFT, 1.0);
            c.label(
                "Motion",
                Rect::new(pad, 306.0, iw, 20.0),
                12.5,
                TEXT,
                true,
                false,
            );
            eyebrow(c, "SPEED", Rect::new(pad, 338.0, iw - 116.0, 12.0));
            c.label(
                "0.1×",
                Rect::new(pad, 390.0, 44.0, 14.0),
                9.5,
                MUTED,
                false,
                false,
            );
            c.label(
                "1×",
                Rect::new(pad + iw / 2.0 - 16.0, 390.0, 32.0, 14.0),
                9.5,
                MUTED,
                false,
                true,
            );
            c.label(
                "4×",
                Rect::new(pad + iw - 28.0, 390.0, 28.0, 14.0),
                9.5,
                MUTED,
                false,
                true,
            );
            eyebrow(c, "FRAME RATE CAP", Rect::new(pad, 412.0, iw, 12.0));
            c.line(pad, 464.0, pad + iw, 464.0, LINE_SOFT, 1.0);
            eyebrow(c, "DOWNLOAD LIVE WALLPAPERS", Rect::new(pad, 470.0, iw, 12.0));
        }
    } else if right && v.page == 2 {
        sunlit_card(c, Rect::new(0.0, 0.0, card_w, 218.0), "Offline Optimizer");
        let pad = 18.0;
        let iw = card_w - 2.0 * pad;
        eyebrow(c, "QUALITY PROFILE", Rect::new(pad, 40.0, iw, 12.0));
        sunlit_card(c, Rect::new(0.0, 230.0, card_w, 182.0), "Creator Links");
        sunlit_card(
            c,
            Rect::new(0.0, 422.0, card_w, 88.0),
            "Download Live Wallpapers",
        );
    } else if right {
        sunlit_card(c, Rect::new(0.0, 0.0, card_w, panel_h), "Playback & Rotation");
        let pad = 18.0;
        let iw = card_w - 2.0 * pad;
        if v.playlist_open {
            eyebrow(c, "ACTIVE PLAYLIST", Rect::new(pad, 46.0, iw, 12.0));
            c.label(
                if v.playlist_title.is_empty() {
                    "Untitled"
                } else {
                    &v.playlist_title
                },
                Rect::new(pad, 62.0, iw, 22.0),
                14.0,
                TEXT,
                true,
                false,
            );
            let cadence = if v.playlist_seconds == 0 {
                "Manual advance".to_string()
            } else {
                format!("Every {} s", v.playlist_seconds)
            };
            c.label(
                &format!(
                    "{} wallpaper{}  ·  {}",
                    v.playlist_items,
                    if v.playlist_items == 1 { "" } else { "s" },
                    cadence
                ),
                Rect::new(pad, 88.0, iw, 18.0),
                11.0,
                TEXT2,
                false,
                false,
            );
            c.label(
                "Only the active wallpaper stays loaded.",
                Rect::new(pad, 110.0, iw, 18.0),
                10.0,
                MUTED,
                false,
                false,
            );
        } else {
            c.label(
                "No playlist selected",
                Rect::new(pad, 56.0, iw, 22.0),
                13.0,
                TEXT2,
                true,
                false,
            );
            c.label(
                "Create or choose a playlist on the left to configure rotation and playback.",
                Rect::new(pad, 80.0, iw, 42.0),
                10.5,
                MUTED,
                false,
                false,
            );
        }
        c.line(pad, 138.0, pad + iw, 138.0, LINE_SOFT, 1.0);
        eyebrow(
            c,
            "ROTATION SECONDS (0 = MANUAL, MIN 10)",
            Rect::new(pad, 152.0, iw, 12.0),
        );
        eyebrow(c, "ORDER", Rect::new(pad, 214.0, iw, 12.0));
        let sep_y = panel_h - 50.0 - 46.0 - 16.0;
        c.line(pad, sep_y, pad + iw, sep_y, LINE_SOFT, 1.0);
    } else if v.page == 0 {
        // Hero preview stage with sunlit rim bezel
        sunlit_card(c, s.preview, "");
        let image = Rect::new(
            s.preview.x + 12.0,
            s.preview.y + 12.0,
            (s.preview.w - 24.0).max(80.0),
            (s.preview.h - 24.0).max(80.0),
        );
        recessed_well(c, image, 7.0);
        if let Some(preview) = &v.preview {
            c.image_fit(preview, image, &v.fit);
        } else {
            let no_selection = (v.filename == "No file selected"
                || v.filename == "No wallpaper selected"
                || v.filename.is_empty())
                && v.error.is_empty();
            film_icon(
                c,
                image.x + image.w / 2.0,
                image.y + image.h * 0.42,
                46.0,
                FAINT,
            );
            c.label(
                if no_selection {
                    "No wallpaper selected"
                } else {
                    "Wallpaper unavailable"
                },
                Rect::new(
                    image.x + 20.0,
                    image.y + image.h * 0.56,
                    image.w - 40.0,
                    24.0,
                ),
                15.5,
                TEXT,
                false,
                true,
            );
            let detail = if no_selection {
                "Drop a video, GIF, or image here — or click Add wallpaper."
            } else if v.error.is_empty() {
                "The file is missing, moved, or unsupported."
            } else {
                &v.error
            };
            c.label(
                detail,
                Rect::new(
                    image.x + 20.0,
                    image.y + image.h * 0.56 + 24.0,
                    image.w - 40.0,
                    30.0,
                ),
                11.0,
                MUTED,
                false,
                true,
            );
        }

        // Clean single-bar file & specs summary
        sunlit_card(c, s.information, "");
        let ix = s.information.x + 18.0;
        let iw = s.information.w - 36.0;
        c.label(
            &v.filename,
            Rect::new(ix, s.information.y + 12.0, iw, 22.0),
            13.0,
            TEXT,
            true,
            false,
        );
        let spec_line = if v.has_meta {
            format!(
                "{}   ·   {}   ·   {}   ·   {}   ·   {}   ·   {}",
                v.resolution, v.rate, v.duration, v.size, v.codec, v.compatibility
            )
        } else if !v.error.is_empty() {
            v.error.clone()
        } else {
            "Select a wallpaper from your library to inspect specs.".into()
        };
        c.label(
            &spec_line,
            Rect::new(ix, s.information.y + 36.0, iw, 20.0),
            11.0,
            TEXT2,
            false,
            false,
        );
    } else if v.page == 1 {
        let pad = 18.0;
        let iw = card_w - 2.0 * pad;
        sunlit_card(c, Rect::new(0.0, 0.0, card_w, panel_h), "Playlist");
        eyebrow(c, "PLAYLIST", Rect::new(pad, 44.0, iw * 0.54 - 4.0, 12.0));
        eyebrow(
            c,
            "NAME",
            Rect::new(pad + iw * 0.54 + 4.0, 44.0, iw * 0.46 - 4.0, 12.0),
        );
        let list_rect = s.playlist_list_rect;
        recessed_well(c, list_rect, 8.0);
        if v.playlist_items == 0 {
            let mid = list_rect.y + list_rect.h * 0.5;
            film_icon(c, list_rect.x + list_rect.w / 2.0, mid - 20.0, 28.0, FAINT);
            c.label(
                if v.playlist_open {
                    "This playlist is empty"
                } else if v.playlist_count > 0 {
                    "Choose a playlist above"
                } else {
                    "No playlists yet"
                },
                Rect::new(pad + 12.0, mid + 2.0, iw - 24.0, 20.0),
                12.0,
                TEXT2,
                false,
                true,
            );
            c.label(
                if v.playlist_open {
                    "Select a library wallpaper and click Add."
                } else {
                    "Enter a name above and click Create."
                },
                Rect::new(pad + 12.0, mid + 22.0, iw - 24.0, 18.0),
                10.0,
                MUTED,
                false,
                true,
            );
        }
    } else {
        let pad = 18.0;
        let iw = card_w - 2.0 * pad;
        let chalf = (iw - 10.0) / 2.0;
        sunlit_card(c, Rect::new(0.0, 0.0, card_w, 240.0), "Behavior & Startup");
        eyebrow(c, "PRESET", Rect::new(pad, 36.0, chalf, 12.0));
        eyebrow(
            c,
            "WINDOWS STARTUP",
            Rect::new(pad + chalf + 10.0, 36.0, chalf, 12.0),
        );
        eyebrow(c, "FULLSCREEN APP", Rect::new(pad, 84.0, chalf, 12.0));
        eyebrow(
            c,
            "FOCUSED APP",
            Rect::new(pad + chalf + 10.0, 84.0, chalf, 12.0),
        );
        eyebrow(c, "COVERED DESKTOP", Rect::new(pad, 132.0, chalf, 12.0));
        eyebrow(
            c,
            "ENERGY SAVER",
            Rect::new(pad + chalf + 10.0, 132.0, chalf, 12.0),
        );
        c.line(pad, 180.0, pad + iw, 180.0, LINE_SOFT, 1.0);
        let hk_w = ((iw - 8.0) * 0.58).round();
        let scheme_w = iw - 8.0 - hk_w;
        eyebrow(c, "GLOBAL HOTKEYS (P / M / ← / →)", Rect::new(pad, 188.0, hk_w, 12.0));
        eyebrow(
            c,
            "SHORTCUT MODIFIERS",
            Rect::new(pad + hk_w + 8.0, 188.0, scheme_w, 12.0),
        );

        sunlit_card(c, Rect::new(0.0, 250.0, card_w, 264.0), "Smart Automation");
        eyebrow(
            c,
            "PER-APP PAUSE RULES (COMMA-SEPARATED EXE)",
            Rect::new(pad, 287.0, iw, 12.0),
        );
        let mode_w = ((iw - 16.0) * 0.46).round();
        let hour_w = (iw - mode_w - 16.0) / 2.0;
        eyebrow(c, "AUTO-SWITCH MODE", Rect::new(pad, 338.0, mode_w, 12.0));
        eyebrow(
            c,
            "DAY START",
            Rect::new(pad + mode_w + 8.0, 338.0, hour_w, 12.0),
        );
        eyebrow(
            c,
            "NIGHT START",
            Rect::new(pad + mode_w + 16.0 + hour_w, 338.0, hour_w, 12.0),
        );
        eyebrow(
            c,
            "DAY / LIGHT WALLPAPER",
            Rect::new(pad, 389.0, chalf, 12.0),
        );
        eyebrow(
            c,
            "NIGHT / DARK WALLPAPER",
            Rect::new(pad + chalf + 10.0, 389.0, chalf, 12.0),
        );
        if !v.automation_summary.is_empty() {
            c.label(
                &v.automation_summary,
                Rect::new(pad, 440.0, iw, 64.0),
                10.0,
                TEXT2,
                false,
                false,
            );
        }
    }
}

fn social_icon(c: &mut Canvas, platform: SocialPlatform, tile: Rect, color: u32) {
    recessed_well(c, tile, 6.0);
    let x = tile.x;
    let y = tile.y;
    match platform {
        SocialPlatform::Github => c.label("GH", tile, 8.0, color, true, true),
        SocialPlatform::Telegram => {
            c.line(x + 6.0, y + 12.0, x + 18.0, y + 7.0, color, 1.2);
            c.line(x + 18.0, y + 7.0, x + 11.0, y + 19.0, color, 1.2);
            c.line(x + 11.0, y + 19.0, x + 9.0, y + 13.0, color, 1.2);
            c.line(x + 9.0, y + 13.0, x + 6.0, y + 12.0, color, 1.2);
        }
        SocialPlatform::X => {
            c.line(x + 7.0, y + 7.0, x + 17.0, y + 17.0, color, 1.3);
            c.line(x + 17.0, y + 7.0, x + 7.0, y + 17.0, color, 1.3);
        }
        SocialPlatform::Instagram => {
            c.border(Rect::new(x + 6.0, y + 6.0, 12.0, 12.0), color, 1.1, 3.5);
            c.dot(x + 12.0, y + 12.0, 2.0, color);
            c.dot(x + 15.8, y + 8.2, 0.9, color);
        }
        SocialPlatform::Tiktok => c.label("♪", tile, 12.0, color, true, true),
        SocialPlatform::Facebook => c.label("f", tile, 12.5, color, true, true),
    }
}

pub fn social_row(c: &mut Canvas, r: Rect, v: &Component, link: &SocialLink) {
    let hover = v.hover || v.pressed;
    c.fill_linear(
        r,
        7.0,
        (if hover { SURFACE_ACTIVE } else { SURFACE_TOP }, 1.0),
        (if hover { SURFACE } else { SURFACE_LO }, 1.0),
    );
    c.border_sunlit(
        r,
        7.0,
        if v.focus { 1.6 } else { 1.0 },
        (WHITE, if v.focus { 0.85 } else if hover { 0.35 } else { 0.14 }),
        (WHITE, if v.focus { 0.65 } else if hover { 0.18 } else { 0.06 }),
        (WHITE, 0.03),
    );
    social_icon(
        c,
        link.platform,
        Rect::new(r.x + 10.0, r.y + (r.h - 24.0) / 2.0, 24.0, 24.0),
        if hover { WHITE } else { TEXT2 },
    );
    let y_top = r.y + ((r.h - 32.0) * 0.5).max(3.0);
    c.label(
        link.name,
        Rect::new(r.x + 42.0, y_top, r.w - 60.0, 17.0),
        11.0,
        if v.enabled { TEXT } else { MUTED },
        true,
        false,
    );
    c.label(
        link.subtitle,
        Rect::new(r.x + 42.0, y_top + 16.0, r.w - 60.0, 15.0),
        9.5,
        MUTED,
        false,
        false,
    );
    c.label(
        "↗",
        Rect::new(r.x + r.w - 22.0, r.y + (r.h - 18.0) / 2.0, 14.0, 18.0),
        10.0,
        if hover { WHITE } else { MUTED },
        false,
        true,
    );
}

pub fn source_row(c: &mut Canvas, r: Rect, v: &Component, source: &WallpaperSource) {
    let hover = v.hover || v.pressed;
    c.fill_linear(
        r,
        7.0,
        (if hover { SURFACE_ACTIVE } else { SURFACE_TOP }, 1.0),
        (if hover { SURFACE } else { SURFACE_LO }, 1.0),
    );
    c.border_sunlit(
        r,
        7.0,
        if v.focus { 1.6 } else { 1.0 },
        (WHITE, if v.focus { 0.85 } else if hover { 0.35 } else { 0.14 }),
        (WHITE, if v.focus { 0.65 } else if hover { 0.18 } else { 0.06 }),
        (WHITE, 0.03),
    );
    if r.h <= 30.0 {
        c.label(
            &format!("{} ↗", source.name),
            Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h),
            10.5,
            if hover { WHITE } else { TEXT },
            true,
            true,
        );
    } else {
        let tile = Rect::new(r.x + 10.0, r.y + (r.h - 24.0) / 2.0, 24.0, 24.0);
        recessed_well(c, tile, 6.0);
        c.label(
            "↓",
            tile,
            11.0,
            if hover { WHITE } else { TEXT2 },
            true,
            true,
        );
        let y_top = r.y + ((r.h - 32.0) * 0.5).max(3.0);
        c.label(
            source.name,
            Rect::new(r.x + 42.0, y_top, r.w - 60.0, 17.0),
            11.0,
            if v.enabled { TEXT } else { MUTED },
            true,
            false,
        );
        c.label(
            source.subtitle,
            Rect::new(r.x + 42.0, y_top + 16.0, r.w - 60.0, 15.0),
            9.5,
            MUTED,
            false,
            false,
        );
        c.label(
            "↗",
            Rect::new(r.x + r.w - 22.0, r.y + (r.h - 18.0) / 2.0, 14.0, 18.0),
            10.0,
            if hover { WHITE } else { MUTED },
            false,
            true,
        );
    }
}

pub fn button(c: &mut Canvas, r: Rect, v: &Component) {
    let nav = (180..=182).contains(&v.id);
    let fit_segment = (245..=247).contains(&v.id) || v.id == 254;
    let segmented_pill =
        (196..=198).contains(&v.id) || (256..=259).contains(&v.id) || (270..=271).contains(&v.id);

    let dx = dx_palette();
    if nav {
        if v.selected {
            c.fill_linear(r, 7.0, (dx.card_top, 1.0), (dx.card_lo, 1.0));
            c.border_sunlit(
                r,
                7.0,
                1.0,
                (dx.accent, 0.45),
                (dx.line, 0.40),
                (WHITE, 0.04),
            );
            c.fill(Rect::new(r.x + 1.0, r.y + 7.0, 2.5, r.h - 14.0), dx.accent, 1.2);
        } else if v.hover {
            c.fill(r, dx.card_top, 7.0);
        }
        if v.focus {
            c.border(r, WHITE, 1.2, 7.0);
        }
        let fg = if !v.enabled {
            FAINT
        } else if v.selected {
            WHITE
        } else if v.hover {
            TEXT
        } else {
            TEXT2
        };
        nav_icon(
            c,
            v.id - 180,
            r.x + 14.0,
            r.y + (r.h - 15.0) / 2.0,
            15.0,
            if v.selected {
                WHITE
            } else if v.hover {
                TEXT
            } else {
                MUTED
            },
        );
        c.label(
            &v.label,
            Rect::new(r.x + 40.0, r.y, r.w - 48.0, r.h),
            12.0,
            fg,
            v.selected,
            false,
        );
        return;
    }

    if segmented_pill {
        let in_well = (256..=259).contains(&v.id);
        let fill = if !v.enabled {
            dx.well
        } else if v.selected {
            if v.pressed { dx.accent_press } else { dx.accent }
        } else if v.hover {
            dx.card_top
        } else if in_well {
            dx.well
        } else {
            0
        };
        if fill != 0 {
            c.fill(r, fill, 6.0);
        }
        if in_well && !v.selected {
            c.border(r, if v.hover { dx.accent } else { dx.line }, 1.0, 6.0);
        }
        if v.focus {
            c.border(r, if v.selected { MUTED } else { dx.accent }, 1.4, 6.0);
        }
        let label_color = if !v.enabled {
            FAINT
        } else if v.selected {
            dx.on_accent
        } else if v.hover {
            dx.text
        } else {
            dx.dim
        };
        c.label(&v.label, r, 10.5, label_color, v.selected, true);
        return;
    }

    if fit_segment {
        if v.selected {
            c.fill_linear(r, 7.0, (SURFACE_ACTIVE, 1.0), (SURFACE, 1.0));
            c.border_sunlit(
                r,
                7.0,
                if v.focus { 1.6 } else { 1.2 },
                (WHITE, 0.72),
                (WHITE, 0.35),
                (WHITE, 0.14),
            );
        } else {
            c.fill(r, if v.hover { SURFACE_HI } else { WELL }, 7.0);
            c.border(
                r,
                if v.focus {
                    WHITE
                } else if v.hover {
                    LINE_LIT
                } else {
                    LINE
                },
                1.0,
                7.0,
            );
        }
        fit_glyph(
            c,
            r,
            &v.label,
            v.selected,
            if v.enabled { TEXT2 } else { FAINT },
        );
        c.label(
            &v.label,
            Rect::new(r.x + 2.0, r.y + 30.0, r.w - 4.0, r.h - 32.0),
            9.5,
            if !v.enabled {
                FAINT
            } else if v.selected {
                WHITE
            } else {
                TEXT2
            },
            v.selected,
            true,
        );
        return;
    }

    if v.toggle {
        c.fill(r, if v.hover { SURFACE } else { WELL }, 7.0);
        c.border(
            r,
            if v.focus {
                WHITE
            } else if v.hover {
                LINE_LIT
            } else {
                LINE_SOFT
            },
            if v.focus { 1.4 } else { 1.0 },
            7.0,
        );
        c.label(
            &v.label,
            Rect::new(r.x + 12.0, r.y, r.w - 64.0, r.h),
            11.5,
            if v.enabled { TEXT } else { MUTED },
            false,
            false,
        );
        switch_control(c, r, v.selected, v.enabled);
        return;
    }

    // Standard, primary white, or selected button with directional sunlit rim
    let mut fg = if v.enabled {
        if v.hover || v.selected { WHITE } else { TEXT }
    } else {
        FAINT
    };

    if v.primary {
        let fill = if !v.enabled {
            dx.card_lo
        } else if v.pressed {
            dx.accent_press
        } else if v.hover {
            dx.accent_hi
        } else {
            dx.accent
        };
        if v.enabled {
            c.fill_rgba(
                Rect::new(r.x, r.y + 2.0, r.w, r.h),
                dx.accent,
                0.16,
                8.0,
            );
        }
        c.fill(r, fill, 7.0);
        if !v.enabled {
            c.border(r, dx.line, 1.0, 7.0);
        } else if v.focus {
            c.border(r, dx.text, 1.5, 7.0);
        }
        fg = if v.enabled { dx.on_accent } else { FAINT };
    } else if !v.enabled {
        c.fill(r, dx.well, 7.0);
        c.border(r, dx.line, 1.0, 7.0);
    } else {
        let top = if v.selected || v.pressed {
            dx.card_top
        } else if v.hover {
            dx.card_top
        } else {
            dx.card_lo
        };
        let bot = dx.card_lo;
        c.fill_linear(r, 7.0, (top, 1.0), (bot, 1.0));
        c.border_sunlit(
            r,
            7.0,
            if v.focus { 1.5 } else { 1.0 },
            (
                dx.accent,
                if v.focus {
                    0.90
                } else if v.selected || v.hover {
                    0.48
                } else {
                    0.18
                },
            ),
            (dx.line, 0.70),
            (WHITE, 0.04),
        );
        c.top_highlight(r, 7.0, if v.hover { 0.22 } else { 0.12 });
    }

    if v.id == 100 {
        let pair_x = (r.x + 14.0).max(r.x + r.w / 2.0 - 54.0);
        plus_icon(c, pair_x, r.y + r.h / 2.0 - 5.5, 11.0, fg);
        c.label(
            &v.label,
            Rect::new(pair_x + 17.0, r.y, r.x + r.w - (pair_x + 24.0), r.h),
            11.5,
            fg,
            false,
            false,
        );
    } else if v.id == 175 {
        refresh_icon(c, r.x + r.w / 2.0, r.y + r.h / 2.0, 6.5, fg);
    } else if v.id == 111 {
        close_icon(c, r.x + r.w / 2.0, r.y + r.h / 2.0, 4.5, fg);
    } else if v.id == 144 || v.id == 145 {
        let up = v.id == 144;
        let cx = r.x + r.w / 2.0;
        let cy = r.y + r.h / 2.0;
        c.line(
            cx - 4.0,
            cy + if up { 2.5 } else { -2.5 },
            cx,
            cy - if up { 2.5 } else { -2.5 },
            fg,
            1.5,
        );
        c.line(
            cx,
            cy - if up { 2.5 } else { -2.5 },
            cx + 4.0,
            cy + if up { 2.5 } else { -2.5 },
            fg,
            1.5,
        );
    } else if v.id == 156 || v.id == 157 {
        let up = v.id == 156;
        let ax = r.x + 11.0;
        let ay = r.y + r.h / 2.0;
        c.line(
            ax - 3.5,
            ay + if up { 2.5 } else { -2.5 },
            ax,
            ay - if up { 2.5 } else { -2.5 },
            fg,
            1.4,
        );
        c.line(
            ax,
            ay - if up { 2.5 } else { -2.5 },
            ax + 3.5,
            ay + if up { 2.5 } else { -2.5 },
            fg,
            1.4,
        );
        c.label(
            &v.label,
            Rect::new(ax + 8.0, r.y, r.w - (ax - r.x + 14.0), r.h),
            if r.w < 100.0 { 10.5 } else { 11.5 },
            fg,
            false,
            false,
        );
    } else if v.id == 142 {
        star_icon(
            c,
            r.x + r.w / 2.0,
            r.y + r.h / 2.0 - 0.5,
            6.5,
            if v.selected { WHITE } else { fg },
        );
    } else if v.id == 143 {
        pin_icon(
            c,
            r.x + r.w / 2.0,
            r.y + r.h / 2.0,
            7.5,
            if v.selected { WHITE } else { fg },
        );
    } else if v.id == 162 {
        let pair_x = (r.x + 14.0).max(r.x + r.w / 2.0 - 48.0);
        play_icon(c, pair_x, r.y + r.h / 2.0 - 5.0, 10.0, fg);
        c.label(
            &v.label,
            Rect::new(pair_x + 16.0, r.y, r.x + r.w - (pair_x + 22.0), r.h),
            12.0,
            fg,
            true,
            false,
        );
    } else {
        let inset = if r.w < 96.0 { 4.0 } else { 6.0 };
        let font_size = if v.primary {
            12.0
        } else if r.w < 96.0 {
            10.0
        } else {
            11.5
        };
        c.label(
            &v.label,
            Rect::new(r.x + inset, r.y, r.w - 2.0 * inset, r.h),
            font_size,
            fg,
            v.primary,
            true,
        );
    }
}

pub fn dropdown(c: &mut Canvas, r: Rect, v: &Component) {
    c.fill(
        r,
        if !v.enabled {
            WELL
        } else if v.pressed {
            SURFACE_HI
        } else if v.hover {
            SURFACE
        } else {
            WELL
        },
        7.0,
    );
    c.border(
        r,
        if !v.enabled {
            LINE_SOFT
        } else if v.focus || v.pressed {
            WHITE
        } else if v.hover {
            LINE_LIT
        } else {
            LINE
        },
        if v.focus { 1.5 } else { 1.0 },
        7.0,
    );
    c.label(
        &v.label,
        Rect::new(r.x + 11.0, r.y, r.w - 30.0, r.h),
        11.5,
        if v.enabled { TEXT } else { MUTED },
        false,
        false,
    );
    chevron(
        c,
        r.right() - 18.0,
        r.y + r.h / 2.0 - 2.0,
        if v.enabled { TEXT2 } else { FAINT },
    );
}

pub fn slider(c: &mut Canvas, r: Rect, v: &Component) {
    let dx = dx_palette();
    let left = r.x + 6.0;
    let right = r.x + r.w - 6.0;
    let y = r.y + r.h / 2.0;
    let fraction = if v.id == 248 {
        speed_fraction(v.value) as f32
    } else {
        (v.value - v.low) as f32 / (v.high - v.low).max(1) as f32
    };
    let x = left + (right - left) * fraction;
    c.line(left, y, right, y, dx.line, 4.0);
    c.line(
        left,
        y,
        x,
        y,
        if v.enabled { dx.accent } else { FAINT },
        4.0,
    );
    if v.focus {
        c.border(r, dx.accent, 1.0, 5.0);
    }
    c.dot(
        x,
        y,
        if v.pressed { 7.5 } else { 6.5 },
        if v.enabled { dx.accent } else { FAINT },
    );
    c.dot(
        x,
        y,
        if v.pressed { 3.0 } else { 2.5 },
        if v.enabled { dx.on_accent } else { SURFACE_HI },
    );
}

pub fn library_item(c: &mut Canvas, r: Rect, v: &Component, detail: &str, status: &str) {
    let dx = dx_palette();
    let playing = status == "Playing";
    if v.selected {
        c.fill_linear(r, 7.0, (dx.card_top, 1.0), (dx.card_lo, 1.0));
        c.fill(Rect::new(r.x + 1.0, r.y + 10.0, 2.5, r.h - 20.0), dx.accent, 1.25);
        c.border_sunlit(
            r,
            7.0,
            1.0,
            (dx.accent, 0.42),
            (dx.line, 0.45),
            (WHITE, 0.04),
        );
    } else if v.hover {
        c.fill(r, dx.card_top, 7.0);
        c.border(r, dx.line, 1.0, 7.0);
    }
    if v.focus && !v.selected {
        c.border(r, dx.accent, 1.2, 7.0);
    }

    let thumb_h = (LIBRARY_ROW_HEIGHT - 20.0).max(40.0);
    let thumb = Rect::new(r.x + 9.0, r.y + (r.h - thumb_h) / 2.0, 56.0, thumb_h);
    recessed_well(c, thumb, 5.0);
    if let Some(image) = &v.image {
        c.image(
            image,
            Rect::new(thumb.x + 1.0, thumb.y + 1.0, thumb.w - 2.0, thumb.h - 2.0),
            true,
            false,
        );
    } else {
        film_icon(
            c,
            thumb.x + thumb.w / 2.0,
            thumb.y + thumb.h / 2.0,
            20.0,
            FAINT,
        );
    }
    c.label(
        &v.label,
        Rect::new(r.x + 74.0, r.y + 7.0, r.w - 82.0, 18.0),
        12.0,
        if v.selected { WHITE } else { TEXT },
        v.selected,
        false,
    );
    c.label(
        detail,
        Rect::new(r.x + 74.0, r.y + 25.0, r.w - 82.0, 15.0),
        9.5,
        MUTED,
        false,
        false,
    );
    c.dot(
        r.x + 78.0,
        r.y + r.h - 14.0,
        2.3,
        if playing { dx.accent } else { FAINT },
    );
    c.label(
        status,
        Rect::new(r.x + 85.0, r.y + r.h - 22.0, r.w - 93.0, 15.0),
        9.5,
        if playing { TEXT } else { MUTED },
        false,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::PALETTE;

    #[test]
    fn palette_forbids_purple_violet_and_yellow() {
        for &(name, color) in PALETTE {
            let r = (color >> 16) & 0xFF;
            let g = (color >> 8) & 0xFF;
            let b = color & 0xFF;
            let purple_or_violet = (b > r && b - r > 18) || (r > 60 && b > 60 && g + 30 < r.min(b));
            let yellow = r > 150 && g > 120 && b < 90 && (r as i32 - g as i32).abs() < 80;
            assert!(
                !purple_or_violet,
                "{name} (0x{color:06X}) has purple/violet hue"
            );
            assert!(!yellow, "{name} (0x{color:06X}) has yellow hue");
        }
    }

    #[test]
    fn palette_is_strictly_monochrome() {
        for &(name, color) in PALETTE {
            let r = (color >> 16) & 0xFF;
            let g = (color >> 8) & 0xFF;
            let b = color & 0xFF;
            assert!(
                r == g && g == b,
                "{name} (0x{color:06X}) is not pure achromatic black & white"
            );
        }
    }
}
