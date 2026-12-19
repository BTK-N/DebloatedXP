//! DebloatedXP Debloater — live monitor & manager for Win11Debloat tweaks/AI bloat, bloatware Store apps, startup items, and non-essential Microsoft services.
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
extern crate winrust_common;
mod catalog;
use catalog::*;
use std::{
    cell::Cell,
    collections::HashSet,
    mem::{size_of, zeroed},
    path::Path,
    ptr::{null, null_mut},
    sync::Mutex,
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::DwmSetWindowAttribute,
        Gdi::*,
        GdiPlus::{
            FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath,
            GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipFillPath,
            GdiplusStartup, GdiplusStartupInput, GpBrush, GpGraphics, GpPath, GpSolidFill,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::startup_ms::{self, MsServiceState, StartupEntry};

const BG: u32 = rgb(24, 24, 26);
const HEAD: u32 = rgb(16, 16, 18);
const PANEL: u32 = rgb(34, 34, 37);
const HOVER_BG: u32 = rgb(46, 46, 50);
const BORDER: u32 = rgb(62, 62, 66);
const TEXT: u32 = rgb(240, 240, 242);
const DIM: u32 = rgb(162, 162, 168);
const ACCENT: u32 = rgb(118, 185, 0);
const ON_ACCENT: u32 = rgb(14, 14, 14);
const GOOD: u32 = winrust_common::style::GOOD;
const WARN_C: u32 = rgb(245, 175, 45);
const BAD: u32 = winrust_common::style::BAD;

const WM_REFRESHED: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;

const WIN_W: f32 = 960.0;
const WIN_H: f32 = 680.0;
const HEAD_H: f32 = 62.0;
const TAB_Y: f32 = 72.0;
const TAB_H: f32 = 34.0;
const TOOL_Y: f32 = 116.0;
const LIST_TOP: f32 = 158.0;
const LIST_BOT: f32 = WIN_H - 92.0;
const ROW_H: f32 = 38.0;
const PAD: f32 = 24.0;

const ID_SEARCH: usize = 500;
const ID_TAB_0: usize = 10;
const ID_BTN_REFRESH: usize = 20;
const ID_BTN_REC: usize = 21;
const ID_BTN_ALL: usize = 22;
const ID_BTN_ACT1: usize = 23; // Apply/Disable
const ID_BTN_ACT2: usize = 24; // Restore/Enable
const ID_BTN_DEL: usize = 25;  // Delete (Startup only)
const ID_PRESET_BASE: usize = 40;
const ID_ROW_BASE: usize = 1000;
const SEARCH_RIGHT: f32 = 260.0;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

const fn argb(c: u32, a: u8) -> u32 {
    (a as u32) << 24 | (c & 255) << 16 | (c >> 8 & 255) << 8 | (c >> 16 & 255)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

type Box4 = [f32; 4];

struct Draw {
    dc: HDC,
    g: *mut GpGraphics,
    s: f32,
}

impl Draw {
    fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }
    unsafe fn round(&self, b: Box4, rad: f32, fill: u32, line: u32) {
        let shape = |bx: Box4, r: f32, col: u32| {
            let mut path = null_mut::<GpPath>();
            let (x, y, w, h) = (bx[0] * self.s, bx[1] * self.s, (bx[2] - bx[0]) * self.s, (bx[3] - bx[1]) * self.s);
            let d = (r * 2.0 * self.s).min(h).min(w).max(0.01);
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            let mut br = null_mut::<GpSolidFill>();
            GdipCreateSolidFill(col, &mut br);
            GdipFillPath(self.g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
            GdipDeletePath(path);
        };
        if line != fill {
            shape(b, rad, argb(line, 255));
            let i = 1.0 / self.s;
            shape([b[0] + i, b[1] + i, b[2] - i, b[3] - i], rad - i, argb(fill, 255));
        } else {
            shape(b, rad, argb(fill, 255));
        }
    }
    unsafe fn font(&self, sz: f32, wt: i32, face: &str) -> HFONT {
        CreateFontW(-self.px(sz), 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr())
    }
    unsafe fn text(&self, s: &str, b: Box4, sz: f32, wt: i32, col: u32, flags: u32, face: &str) {
        let f = self.font(sz, wt, face);
        let of = SelectObject(self.dc, f);
        SetTextColor(self.dc, col);
        SetBkMode(self.dc, TRANSPARENT as i32);
        let mut r = RECT { left: self.px(b[0]), top: self.px(b[1]), right: self.px(b[2]), bottom: self.px(b[3]) };
        DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
        SelectObject(self.dc, of);
        DeleteObject(f);
    }
}

#[derive(Clone, Default)]
struct Snapshot {
    tweak_done: Vec<bool>,
    apps: Vec<BloatApp>,
    apps_loaded: bool,
    startup: Vec<StartupEntry>,
    ms_svcs: Vec<MsServiceState>,
}

struct AppState {
    tab: usize, // 0 = Tweaks & AI, 1 = Bloat Apps, 2 = Startup, 3 = MS Services
    filter: String,
    scroll: f32,
    snap: Snapshot,
    sel_tweaks: HashSet<&'static str>,
    sel_apps: HashSet<String>,
    sel_startup: HashSet<String>,
    sel_svcs: HashSet<&'static str>,
    status: String,
    busy: bool,
    hover: Option<usize>,
    edit_hwnd: isize,
    edit_brush: isize,
}

static STATE: Mutex<Option<AppState>> = Mutex::new(None);
thread_local! {
    static DPI_SCALE: Cell<f32> = const { Cell::new(1.0) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
}

fn load_snapshot(include_apps: bool, existing_apps: Vec<BloatApp>, had_apps: bool) -> Snapshot {
    let tweak_done = TWEAKS.iter().map(tweak_is_applied).collect();
    let startup = startup_ms::list_all_startup();
    let ms_svcs = startup_ms::list_ms_services();
    let (apps, apps_loaded) = if include_apps {
        (scan_bloat_apps(), true)
    } else {
        (existing_apps, had_apps)
    };
    Snapshot { tweak_done, apps, apps_loaded, startup, ms_svcs }
}

fn spawn_refresh(hwnd: HWND, scan_apps: bool, auto_pick_bloat: bool) {
    {
        let mut g = STATE.lock().unwrap();
        if let Some(st) = g.as_mut() {
            st.busy = true;
            st.status = if scan_apps { "Scanning bloatware apps, tweaks, startup items and services…".into() } else { "Refreshing system state…".into() };
        }
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    let h = hwnd as isize;
    thread::spawn(move || {
        let (prev_apps, prev_loaded) = {
            let g = STATE.lock().unwrap();
            g.as_ref().map(|s| (s.snap.apps.clone(), s.snap.apps_loaded)).unwrap_or_default()
        };
        let snap = load_snapshot(scan_apps, prev_apps, prev_loaded);
        let mut g = STATE.lock().unwrap();
        if let Some(st) = g.as_mut() {
            if auto_pick_bloat && st.sel_apps.is_empty() {
                for a in &snap.apps {
                    if a.recommended {
                        st.sel_apps.insert(a.id.clone());
                    }
                }
            }
            if st.sel_startup.is_empty() {
                for s in &snap.startup {
                    if s.enabled {
                        st.sel_startup.insert(s.key());
                    }
                }
            }
            if st.sel_svcs.is_empty() {
                for s in &snap.ms_svcs {
                    if s.mode != "disabled" {
                        st.sel_svcs.insert(s.name);
                    }
                }
            }
            st.snap = snap;
            st.busy = false;
            st.status = "Ready. Check items below and click Disable / Apply, Enable / Restore, or Delete.".into();
        }
        unsafe { PostMessageW(h as HWND, WM_REFRESHED, 0, 0) };
    });
}

struct ViewRow {
    id_key: String,
    title: String,
    sub: String,
    badge: String,
    badge_col: u32,
    checked: bool,
}

fn build_view_rows(st: &AppState) -> Vec<ViewRow> {
    let q = st.filter.trim().to_lowercase();
    let has = |a: &str, b: &str| q.is_empty() || a.to_lowercase().contains(&q) || b.to_lowercase().contains(&q);
    match st.tab {
        0 => TWEAKS
            .iter()
            .enumerate()
            .filter(|(_, t)| has(t.title, t.desc) || t.cat.to_lowercase().contains(&q))
            .map(|(i, t)| {
                let done = st.snap.tweak_done.get(i).copied().unwrap_or(false);
                ViewRow {
                    id_key: t.id.into(),
                    title: format!("[{}] {}", t.cat, t.title),
                    sub: t.desc.into(),
                    badge: if done { "Applied (Blocked)".into() } else { "Active (Default)".into() },
                    badge_col: if done { GOOD } else { WARN_C },
                    checked: st.sel_tweaks.contains(t.id),
                }
            })
            .collect(),
        1 => st
            .snap
            .apps
            .iter()
            .filter(|a| has(&a.label, &a.full_name))
            .map(|a| ViewRow {
                id_key: a.id.clone(),
                title: a.label.clone(),
                sub: format!("{} · {}", a.kind, a.full_name),
                badge: if a.kind == "Win32" {
                    "OEM Bloat (Win32)".into()
                } else if a.recommended {
                    "Bloat (Installed)".into()
                } else {
                    "Installed (Opt-in)".into()
                },
                badge_col: if a.recommended { BAD } else { WARN_C },
                checked: st.sel_apps.contains(&a.id),
            })
            .collect(),
        2 => st
            .snap
            .startup
            .iter()
            .filter(|s| has(&s.display, &s.command) || s.source_kind_label().to_lowercase().contains(&q))
            .map(|s| ViewRow {
                id_key: s.key(),
                title: format!("{}  [{}]", s.display, s.source_kind_label()),
                sub: s.command.clone(),
                badge: if s.enabled { "Enabled".into() } else { "Disabled".into() },
                badge_col: if s.enabled { WARN_C } else { GOOD },
                checked: st.sel_startup.contains(&s.key()),
            })
            .collect(),
        _ => st
            .snap
            .ms_svcs
            .iter()
            .filter(|s| has(s.name, s.desc) || s.display.to_lowercase().contains(&q))
            .map(|s| {
                let is_dis = s.mode == "disabled";
                let badge = if is_dis {
                    "Disabled".into()
                } else if s.running {
                    format!("Running ({})", s.mode)
                } else {
                    format!("Stopped ({})", s.mode)
                };
                ViewRow {
                    id_key: s.name.into(),
                    title: format!("{} ({})", s.display, s.name),
                    sub: s.desc.into(),
                    badge,
                    badge_col: if is_dis { GOOD } else if s.running { BAD } else { WARN_C },
                    checked: st.sel_svcs.contains(s.name),
                }
            })
            .collect(),
    }
}

fn tab_box(i: usize) -> Box4 {
    let w = 152.0;
    let x = PAD + i as f32 * (w + 8.0);
    [x, TAB_Y, x + w, TAB_Y + TAB_H]
}

fn btn_boxes(tab: usize) -> Vec<(usize, &'static str, Box4, u8)> {
    // action buttons bottom-right + select controls top-right
    let mut v = vec![
        (ID_BTN_REFRESH, "Refresh", [WIN_W - PAD - 92.0, TOOL_Y, WIN_W - PAD, TOOL_Y + 28.0], 1),
        (ID_BTN_ALL, "All / None", [WIN_W - PAD - 196.0, TOOL_Y, WIN_W - PAD - 100.0, TOOL_Y + 28.0], 1),
    ];
    if tab == 0 {
        for (i, p) in PRESETS.iter().enumerate() {
            let x = SEARCH_RIGHT + 8.0 + i as f32 * 87.0;
            v.push((ID_PRESET_BASE + i, p.label, [x, TOOL_Y, x + 81.0, TOOL_Y + 28.0], 1));
        }
    }
    if tab == 0 || tab == 1 {
        v.push((ID_BTN_REC, "Recommended", [WIN_W - PAD - 318.0, TOOL_Y, WIN_W - PAD - 204.0, TOOL_Y + 28.0], 1));
    }
    let by = WIN_H - 54.0;
    match tab {
        0 => {
            v.push((ID_BTN_ACT2, "Restore Selected", [WIN_W - PAD - 306.0, by, WIN_W - PAD - 156.0, by + 34.0], 1));
            v.push((ID_BTN_ACT1, "Apply Selected", [WIN_W - PAD - 146.0, by, WIN_W - PAD, by + 34.0], 0));
        }
        1 => {
            v.push((ID_BTN_ACT1, "Delete Selected", [WIN_W - PAD - 156.0, by, WIN_W - PAD, by + 34.0], 2));
        }
        2 => {
            v.push((ID_BTN_DEL, "Delete Selected", [WIN_W - PAD - 460.0, by, WIN_W - PAD - 318.0, by + 34.0], 2));
            v.push((ID_BTN_ACT2, "Enable Selected", [WIN_W - PAD - 308.0, by, WIN_W - PAD - 160.0, by + 34.0], 1));
            v.push((ID_BTN_ACT1, "Disable Selected", [WIN_W - PAD - 150.0, by, WIN_W - PAD, by + 34.0], 0));
        }
        _ => {
            v.push((ID_BTN_ACT2, "Restore Selected", [WIN_W - PAD - 308.0, by, WIN_W - PAD - 160.0, by + 34.0], 1));
            v.push((ID_BTN_ACT1, "Disable Selected", [WIN_W - PAD - 150.0, by, WIN_W - PAD, by + 34.0], 0));
        }
    }
    v
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    let (cw, ch) = (rc.right, rc.bottom);
    if cw <= 0 || ch <= 0 {
        EndPaint(hwnd, &ps);
        return;
    }
    let s = DPI_SCALE.get();
    let mem = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, cw, ch);
    let ob = SelectObject(mem, bmp as *mut _);
    let mut g = null_mut::<GpGraphics>();
    GdipCreateFromHDC(mem, &mut g);
    let d = Draw { dc: mem, g, s };

    let sans = winrust_common::style::sans_face();
    let icons = winrust_common::style::icon_face();

    // background & header
    d.round([0.0, 0.0, WIN_W, WIN_H], 0.0, BG, BG);
    d.round([0.0, 0.0, WIN_W, HEAD_H], 0.0, HEAD, HEAD);
    d.round([0.0, HEAD_H, WIN_W, HEAD_H + 2.0], 0.0, ACCENT, ACCENT);
    d.text("DebloatedXP Debloater", [PAD, 10.0, 420.0, 38.0], 18.0, 700, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE, sans);
    d.text("Monitor & disable Windows AI/telemetry bloat, Store bloatware, startup items, and Microsoft services", [PAD, 36.0, 700.0, 56.0], 11.5, 400, DIM, DT_LEFT | DT_VCENTER | DT_SINGLELINE, sans);

    let g_st = STATE.lock().unwrap();
    if let Some(st) = g_st.as_ref() {
        // live monitor counters top-right
        let active_tw = st.snap.tweak_done.iter().filter(|&&b| !b).count();
        let active_st = st.snap.startup.iter().filter(|x| x.enabled).count();
        let run_ms = st.snap.ms_svcs.iter().filter(|x| x.running).count();
        let summary = format!("Bloat tweaks active: {active_tw}  ·  Startup enabled: {active_st}  ·  MS running: {run_ms}");
        d.text(&summary, [520.0, 14.0, WIN_W - PAD, 48.0], 11.5, 600, ACCENT, DT_RIGHT | DT_VCENTER | DT_SINGLELINE, sans);

        // tabs
        let tabs = [
            format!("Tweaks & AI ({})", TWEAKS.len()),
            if st.snap.apps_loaded { format!("Bloat Apps ({})", st.snap.apps.len()) } else { "Bloat Apps (…)".into() },
            format!("Startup ({})", st.snap.startup.len()),
            format!("MS Services ({})", st.snap.ms_svcs.len()),
        ];
        for (i, label) in tabs.iter().enumerate() {
            let b = tab_box(i);
            let sel = st.tab == i;
            let hot = st.hover == Some(ID_TAB_0 + i);
            let fill = if sel { ACCENT } else if hot { HOVER_BG } else { PANEL };
            let fg = if sel { ON_ACCENT } else { TEXT };
            d.round(b, 4.0, fill, if sel { ACCENT } else { BORDER });
            d.text(label, b, 12.5, if sel { 700 } else { 500 }, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, sans);
        }

        // search frame + buttons
        d.round([PAD, TOOL_Y, SEARCH_RIGHT, TOOL_Y + 28.0], 4.0, PANEL, BORDER);
        for &(id, label, bx, kind) in &btn_boxes(st.tab) {
            let hot = st.hover == Some(id);
            let (fill, col, fg) = match kind {
                0 => (ACCENT, ACCENT, ON_ACCENT),
                2 => (BAD, BAD, rgb(255, 255, 255)),
                _ => (if hot { HOVER_BG } else { PANEL }, BORDER, TEXT),
            };
            d.round(bx, 4.0, fill, col);
            d.text(label, bx, 12.0, 600, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, sans);
        }

        // list area
        let list_b = [PAD, LIST_TOP, WIN_W - PAD, LIST_BOT];
        d.round(list_b, 4.0, PANEL, BORDER);

        let rows = build_view_rows(st);
        let clip = CreateRectRgn(d.px(list_b[0] + 1.0), d.px(list_b[1] + 1.0), d.px(list_b[2] - 1.0), d.px(list_b[3] - 1.0));
        SelectClipRgn(mem, clip);

        if rows.is_empty() {
            let empty_msg = if st.busy {
                "Scanning…"
            } else if st.tab == 1 && st.snap.apps_loaded {
                "No remaining bloat apps found!"
            } else {
                "No matching items."
            };
            d.text(empty_msg, list_b, 13.5, 400, DIM, DT_CENTER | DT_VCENTER | DT_SINGLELINE, sans);
        } else {
            for (k, r) in rows.iter().enumerate() {
                let top = LIST_TOP + 2.0 + k as f32 * ROW_H - st.scroll;
                let bot = top + ROW_H;
                if bot < LIST_TOP || top > LIST_BOT {
                    continue;
                }
                let row_b = [list_b[0] + 2.0, top, list_b[2] - 2.0, bot];
                if st.hover == Some(ID_ROW_BASE + k) {
                    d.round(row_b, 2.0, HOVER_BG, HOVER_BG);
                }
                let mid = (top + bot) / 2.0;
                let cb = [list_b[0] + 12.0, mid - 9.0, list_b[0] + 30.0, mid + 9.0];
                if r.checked {
                    d.round(cb, 3.0, ACCENT, ACCENT);
                    d.text("\u{E73E}", cb, 10.5, 700, ON_ACCENT, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
                } else {
                    d.round(cb, 3.0, BG, BORDER);
                }
                d.text(&r.title, [list_b[0] + 42.0, top + 3.0, list_b[2] - 180.0, top + 20.0], 12.5, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS, sans);
                d.text(&r.sub, [list_b[0] + 42.0, top + 19.0, list_b[2] - 180.0, bot - 2.0], 11.0, 400, DIM, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS, sans);
                d.text(&r.badge, [list_b[2] - 175.0, top, list_b[2] - 12.0, bot], 11.5, 600, r.badge_col, DT_RIGHT | DT_VCENTER | DT_SINGLELINE, sans);
                d.round([list_b[0] + 8.0, bot - 1.0 / s, list_b[2] - 8.0, bot], 0.0, BORDER, BORDER);
            }
        }
        SelectClipRgn(mem, null_mut());
        DeleteObject(clip as _);

        // bottom status bar
        d.text(&st.status, [PAD, WIN_H - 54.0, WIN_W - 480.0, WIN_H - 20.0], 12.0, 400, if st.busy { ACCENT } else { DIM }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS, sans);
    }

    GdipDeleteGraphics(g);
    BitBlt(hdc, 0, 0, cw, ch, mem, 0, 0, SRCCOPY);
    SelectObject(mem, ob);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(hwnd, &ps);
}

fn hit_test(st: &AppState, x: f32, y: f32) -> Option<usize> {
    let inside = |b: Box4| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3];
    for i in 0..4 {
        if inside(tab_box(i)) {
            return Some(ID_TAB_0 + i);
        }
    }
    for &(id, _, bx, _) in &btn_boxes(st.tab) {
        if inside(bx) {
            return Some(id);
        }
    }
    if x >= PAD && x <= WIN_W - PAD && y >= LIST_TOP && y <= LIST_BOT {
        let rel = y - LIST_TOP - 2.0 + st.scroll;
        if rel >= 0.0 {
            let idx = (rel / ROW_H) as usize;
            let count = build_view_rows(st).len();
            if idx < count {
                return Some(ID_ROW_BASE + idx);
            }
        }
    }
    None
}

fn run_action(hwnd: HWND, act: usize) {
    enum Job {
        Tweaks(Vec<&'static Tweak>, bool),
        RemoveApps(Vec<BloatApp>),
        Startup(Vec<StartupEntry>, u8), // 0=disable, 1=enable, 2=delete
        Services(Vec<&'static str>, bool),
    }
    let job = {
        let mut g = STATE.lock().unwrap();
        let Some(st) = g.as_mut() else { return };
        if st.busy {
            return;
        }
        let j = match st.tab {
            0 => {
                let list: Vec<&'static Tweak> = TWEAKS.iter().filter(|t| st.sel_tweaks.contains(t.id)).collect();
                if list.is_empty() { None } else { Some(Job::Tweaks(list, act == ID_BTN_ACT1)) }
            }
            1 => {
                let list: Vec<BloatApp> = st.snap.apps.iter().filter(|a| st.sel_apps.contains(&a.id)).cloned().collect();
                if list.is_empty() { None } else { Some(Job::RemoveApps(list)) }
            }
            2 => {
                let list: Vec<StartupEntry> = st.snap.startup.iter().filter(|s| st.sel_startup.contains(&s.key())).cloned().collect();
                let mode = if act == ID_BTN_DEL { 2 } else if act == ID_BTN_ACT2 { 1 } else { 0 };
                if list.is_empty() { None } else { Some(Job::Startup(list, mode)) }
            }
            _ => {
                let list: Vec<&'static str> = st.snap.ms_svcs.iter().filter(|s| st.sel_svcs.contains(s.name)).map(|s| s.name).collect();
                if list.is_empty() { None } else { Some(Job::Services(list, act == ID_BTN_ACT1)) }
            }
        };
        if j.is_none() {
            st.status = "Select at least one row first.".into();
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return;
        }
        st.busy = true;
        st.status = "Applying changes…".into();
        unsafe { InvalidateRect(hwnd, null(), 0) };
        j
    };

    let h = hwnd as isize;
    let Some(job) = job else { return };
    thread::spawn(move || {
        let mut rescan_apps = false;
        let msg = match job {
            Job::Tweaks(list, apply) => {
                let mut ok = 0;
                for t in list {
                    let r = if apply { apply_tweak(t) } else { restore_tweak(t) };
                    if r.is_ok() { ok += 1; }
                }
                if apply { format!("Applied {ok} tweak(s).") } else { format!("Restored {ok} tweak(s).") }
            }
            Job::RemoveApps(list) => {
                let refs: Vec<&BloatApp> = list.iter().collect();
                let (cnt, errs) = remove_bloat_apps(&refs);
                rescan_apps = true;
                if errs.is_empty() { format!("Removed {cnt} bloat app(s).") } else { format!("Processed {cnt} app(s) with notes: {}", errs.join("; ")) }
            }
            Job::Startup(list, mode) => {
                let mut ok = 0;
                let mut err = String::new();
                for it in &list {
                    let r = match mode {
                        2 => startup_ms::delete_startup_entry(it),
                        1 => startup_ms::set_startup_enabled(it, true),
                        _ => startup_ms::set_startup_enabled(it, false),
                    };
                    match r {
                        Ok(()) => ok += 1,
                        Err(e) => if err.is_empty() { err = e; },
                    }
                }
                format!("{} {ok}/{} startup item(s).{}", match mode { 2 => "Deleted", 1 => "Enabled", _ => "Disabled" }, list.len(), if err.is_empty() { String::new() } else { format!(" ({err})") })
            }
            Job::Services(list, disable) => {
                if disable {
                    let (ok, errs) = startup_ms::disable_ms_services_selection(&list, Some(ms_undo_file()));
                    format!("Disabled {ok} Microsoft service(s).{}", if errs.is_empty() { String::new() } else { format!(" {}", errs.join("; ")) })
                } else {
                    for &n in &list {
                        if winrust_common::svc::start_mode(n) == Some("disabled") {
                            winrust_common::svc::set_start(n, "demand");
                        }
                    }
                    let _ = startup_ms::restore_ms_services_selection(ms_undo_file());
                    format!("Restored {} Microsoft service(s).", list.len())
                }
            }
        };
        let (prev_apps, prev_loaded) = {
            let g = STATE.lock().unwrap();
            g.as_ref().map(|s| (s.snap.apps.clone(), s.snap.apps_loaded)).unwrap_or_default()
        };
        let snap = load_snapshot(rescan_apps, prev_apps, prev_loaded);
        let mut g = STATE.lock().unwrap();
        if let Some(st) = g.as_mut() {
            st.snap = snap;
            st.busy = false;
            st.status = msg;
        }
        unsafe { PostMessageW(h as HWND, WM_REFRESHED, 0, 0) };
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    let s = DPI_SCALE.get();
    match msg {
        WM_PAINT => { paint(hwnd); return 0; }
        WM_ERASEBKGND => return 1,
        WM_CTLCOLOREDIT => {
            let g = STATE.lock().unwrap();
            if let Some(st) = g.as_ref() {
                SetTextColor(w as HDC, TEXT);
                SetBkColor(w as HDC, PANEL);
                return st.edit_brush as isize;
            }
        }
        WM_COMMAND => {
            let id = w & 0xFFFF;
            let code = (w >> 16) & 0xFFFF;
            if id == ID_SEARCH && code == EN_CHANGE as usize {
                let mut g = STATE.lock().unwrap();
                if let Some(st) = g.as_mut() {
                    let eh = st.edit_hwnd as HWND;
                    let len = GetWindowTextLengthW(eh);
                    let mut buf = vec![0u16; (len.max(0) as usize) + 1];
                    let got = GetWindowTextW(eh, buf.as_mut_ptr(), buf.len() as i32);
                    st.filter = String::from_utf16_lossy(&buf[..got.max(0) as usize]);
                    st.scroll = 0.0;
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
        }
        WM_MOUSEMOVE => {
            if !TRACKING.get() {
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut tme);
                TRACKING.set(true);
            }
            let (x, y) = ((l & 0xFFFF) as i16 as f32 / s, ((l >> 16) & 0xFFFF) as i16 as f32 / s);
            let mut g = STATE.lock().unwrap();
            if let Some(st) = g.as_mut() {
                let h = hit_test(st, x, y);
                if h != st.hover {
                    st.hover = h;
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            TRACKING.set(false);
            let mut g = STATE.lock().unwrap();
            if let Some(st) = g.as_mut() {
                st.hover = None;
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((w >> 16) & 0xFFFF) as i16 as f32;
            let mut g = STATE.lock().unwrap();
            if let Some(st) = g.as_mut() {
                let rows = build_view_rows(st).len();
                let max_sc = ((rows as f32 * ROW_H) - (LIST_BOT - LIST_TOP - 4.0)).max(0.0);
                st.scroll = (st.scroll - (delta / 120.0) * ROW_H * 2.0).clamp(0.0, max_sc);
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_LBUTTONUP => {
            let (x, y) = ((l & 0xFFFF) as i16 as f32 / s, ((l >> 16) & 0xFFFF) as i16 as f32 / s);
            let mut hit_id = None;
            let mut need_apps = false;
            {
                let mut g = STATE.lock().unwrap();
                if let Some(st) = g.as_mut() {
                    hit_id = hit_test(st, x, y);
                    if let Some(id) = hit_id {
                        match id {
                            ID_TAB_0..=30 if id < ID_TAB_0 + 4 => {
                                st.tab = id - ID_TAB_0;
                                st.scroll = 0.0;
                                if st.tab == 1 && !st.snap.apps_loaded && !st.busy {
                                    need_apps = true;
                                }
                            }
                            ID_BTN_REFRESH => {
                                drop(g);
                                spawn_refresh(hwnd, true, false);
                                return 0;
                            }
                            ID_BTN_REC => {
                                match st.tab {
                                    0 => {
                                        st.sel_tweaks.clear();
                                        for t in TWEAKS {
                                            if t.recommended { st.sel_tweaks.insert(t.id); }
                                        }
                                    }
                                    1 => {
                                        st.sel_apps.clear();
                                        for a in &st.snap.apps {
                                            if a.recommended { st.sel_apps.insert(a.id.clone()); }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            ID_BTN_ALL => {
                                let rows = build_view_rows(st);
                                let keys: Vec<String> = rows.iter().map(|r| r.id_key.clone()).collect();
                                let any_off = rows.iter().any(|r| !r.checked);
                                match st.tab {
                                    0 => for k in keys {
                                        if let Some(t) = TWEAKS.iter().find(|x| x.id == k) {
                                            if any_off { st.sel_tweaks.insert(t.id); } else { st.sel_tweaks.remove(t.id); }
                                        }
                                    },
                                    1 => for k in keys { if any_off { st.sel_apps.insert(k); } else { st.sel_apps.remove(&k); } },
                                    2 => for k in keys { if any_off { st.sel_startup.insert(k); } else { st.sel_startup.remove(&k); } },
                                    _ => for k in keys {
                                        if let Some(s) = st.snap.ms_svcs.iter().find(|x| x.name == k) {
                                            if any_off { st.sel_svcs.insert(s.name); } else { st.sel_svcs.remove(s.name); }
                                        }
                                    },
                                }
                            }
                            id if id >= ID_PRESET_BASE && id < ID_PRESET_BASE + PRESETS.len() => {
                                let p = &PRESETS[id - ID_PRESET_BASE];
                                st.sel_tweaks.clear();
                                for &tid in p.tweaks {
                                    st.sel_tweaks.insert(tid);
                                }
                                st.status = format!("Preset '{}': {} ({} selected).", p.label, p.desc, st.sel_tweaks.len());
                            }
                            id if id >= ID_ROW_BASE => {
                                let k_idx = id - ID_ROW_BASE;
                                let rows = build_view_rows(st);
                                if let Some(r) = rows.get(k_idx) {
                                    let key = r.id_key.clone();
                                    match st.tab {
                                        0 => { if let Some(t) = TWEAKS.iter().find(|x| x.id == key) { if !st.sel_tweaks.remove(t.id) { st.sel_tweaks.insert(t.id); } } }
                                        1 => { if !st.sel_apps.remove(&key) { st.sel_apps.insert(key); } }
                                        2 => { if !st.sel_startup.remove(&key) { st.sel_startup.insert(key); } }
                                        _ => { if let Some(s) = st.snap.ms_svcs.iter().find(|x| x.name == key) { if !st.sel_svcs.remove(s.name) { st.sel_svcs.insert(s.name); } } }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if need_apps {
                spawn_refresh(hwnd, true, true);
                return 0;
            }
            if let Some(act) = hit_id.filter(|&id| matches!(id, ID_BTN_ACT1 | ID_BTN_ACT2 | ID_BTN_DEL)) {
                run_action(hwnd, act);
                return 0;
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_REFRESHED => {
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_DESTROY => {
            let mut g = STATE.lock().unwrap();
            if let Some(st) = g.take() {
                DeleteObject(st.edit_brush as _);
            }
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--disable-startup") {
        let all = startup_ms::list_all_startup();
        let filter_path = args.get(i + 1).filter(|s| *s != "all");
        let keep: HashSet<String> = filter_path.and_then(|p| std::fs::read_to_string(p).ok()).map(|s| s.lines().map(str::to_string).collect()).unwrap_or_default();
        let targets: Vec<&StartupEntry> = all.iter().filter(|x| !keep.contains(&x.key())).collect();
        let _ = startup_ms::disable_startup_selection(&targets, Some(Path::new(r"C:\ProgramData\DebloatedXP\undo-startup.txt")));
        return;
    }

    if !winrust_common::proc::elevated()
        && let Ok(exe) = std::env::current_exe()
    {
        unsafe {
            let rc = windows_sys::Win32::UI::Shell::ShellExecuteW(
                null_mut(),
                wide("runas").as_ptr(),
                wide(&exe.to_string_lossy()).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            ) as usize;
            if rc > 32 {
                return;
            }
        }
    }

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());

        let dc = GetDC(null_mut());
        let s = (GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0).max(1.0);
        ReleaseDC(null_mut(), dc);
        let mut wa: RECT = zeroed();
        let s = if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0) != 0 {
            s.min(((wa.bottom - wa.top - 40) as f32 / WIN_H).max(0.6))
        } else {
            s
        };
        DPI_SCALE.set(s);

        let hi = GetModuleHandleW(null());
        let cls = wide("DebloatedXPDebloater");
        let icon = LoadIconW(hi, 1 as *const u16);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hi,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: cls.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT { left: 0, top: 0, right: (WIN_W * s) as i32, bottom: (WIN_H * s) as i32 };
        AdjustWindowRect(&mut r, style, 0);
        let hwnd = CreateWindowExW(0, cls.as_ptr(), wide("DebloatedXP Debloater").as_ptr(), style | WS_VISIBLE, CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, null_mut(), null_mut(), hi, null());
        DwmSetWindowAttribute(hwnd, 20, &1i32 as *const i32 as *const _, 4);
        DwmSetWindowAttribute(hwnd, 35, &HEAD as *const u32 as *const _, 4);

        let font = CreateFontW(-(13.0 * s).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::sans_face()).as_ptr());
        let edit_hwnd = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32 | WS_TABSTOP,
            ((PAD + 8.0) * s).round() as i32,
            ((TOOL_Y + 4.0) * s).round() as i32,
            ((SEARCH_RIGHT - PAD - 16.0) * s).round() as i32,
            (20.0 * s).round() as i32,
            hwnd,
            ID_SEARCH as HMENU,
            hi,
            null(),
        );
        SendMessageW(edit_hwnd, WM_SETFONT, font as usize, 1);
        SendMessageW(edit_hwnd, 0x1501 /*EM_SETCUEBANNER*/, 1, wide("Search tweaks, apps, startup…").as_ptr() as isize);

        let mut init_tweaks = HashSet::new();
        for t in TWEAKS {
            if t.recommended { init_tweaks.insert(t.id); }
        }
        *STATE.lock().unwrap() = Some(AppState {
            tab: 0,
            filter: String::new(),
            scroll: 0.0,
            snap: Snapshot::default(),
            sel_tweaks: init_tweaks,
            sel_apps: HashSet::new(),
            sel_startup: HashSet::new(),
            sel_svcs: HashSet::new(),
            status: "Loading system state…".into(),
            busy: true,
            hover: None,
            edit_hwnd: edit_hwnd as isize,
            edit_brush: CreateSolidBrush(PANEL) as isize,
        });
        spawn_refresh(hwnd, false, true);

        let mut m: MSG = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        DeleteObject(font as _);
    }
}
