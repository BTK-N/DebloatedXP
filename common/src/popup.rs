//! Themed modal dialog replacing classic Win32 `MessageBoxW` with a DebloatedXP dark/light card popup.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB},
        WindowsAndMessaging::*,
    },
};
use crate::style::{self, BAD, GOOD, WARN, card, icon_face, mix, on_accent, pal, sans_face};

const CLASS: &str = "DebloatedXPPopup";
const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Info,
    Question,
    Warning,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Buttons {
    Ok,
    YesNo,
    YesNoCancel,
}

#[derive(Clone, Copy)]
struct BtnDef {
    label: &'static str,
    result: i32,
    primary: bool,
}

struct State {
    title: String,
    text: String,
    kind: Kind,
    buttons: Vec<BtnDef>,
    scale: f32,
    focus: usize,
    hover: Option<usize>,
    keys: bool,
    rects: Vec<RECT>,
    result: i32,
    done: bool,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn sc(scale: f32, v: i32) -> i32 {
    (v as f32 * scale).round() as i32
}

fn rr(scale: f32, v: i32) -> i32 {
    if style::style().square() { 0 } else { sc(scale, v) }
}

fn buttons_for(b: Buttons) -> Vec<BtnDef> {
    match b {
        Buttons::Ok => vec![BtnDef { label: crate::t!("ОК", "OK", ja: "OK", pt: "OK", zh: "确定"), result: IDOK, primary: true }],
        Buttons::YesNo => vec![
            BtnDef { label: crate::t!("Да", "Yes", ja: "はい", pt: "Sim", zh: "是"), result: IDYES, primary: true },
            BtnDef { label: crate::t!("Нет", "No", ja: "いいえ", pt: "Não", zh: "否"), result: IDNO, primary: false },
        ],
        Buttons::YesNoCancel => vec![
            BtnDef { label: crate::t!("Да", "Yes", ja: "はい", pt: "Sim", zh: "是"), result: IDYES, primary: true },
            BtnDef { label: crate::t!("Нет", "No", ja: "いいえ", pt: "Não", zh: "否"), result: IDNO, primary: false },
            BtnDef { label: crate::t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), result: IDCANCEL, primary: false },
        ],
    }
}

fn cancel_result(b: Buttons) -> i32 {
    match b {
        Buttons::Ok => IDOK,
        Buttons::YesNo => IDNO,
        Buttons::YesNoCancel => IDCANCEL,
    }
}

fn accent_for(k: Kind) -> (&'static str, u32) {
    match k {
        Kind::Info => ("\u{E946}", pal().accent),
        Kind::Question => ("\u{E9CE}", pal().accent),
        Kind::Warning => ("\u{E7BA}", WARN),
        Kind::Error => ("\u{EA39}", BAD),
    }
}

/// Shows a modal themed popup with the given title and message; returns `IDOK` / `IDYES` / `IDNO` / `IDCANCEL`.
pub fn show(parent: HWND, title: &str, text: &str, kind: Kind, buttons: Buttons, topmost: bool) -> i32 {
    unsafe {
        let dc = GetDC(null_mut());
        let scale = (GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0).max(1.0);
        ReleaseDC(null_mut(), dc);

        let title = if title.trim().is_empty() { "DebloatedXP" } else { title };
        let btns = buttons_for(buttons);
        let fallback = cancel_result(buttons);
        let mut st = State {
            title: title.to_string(),
            text: text.to_string(),
            kind,
            buttons: btns,
            scale,
            focus: 0,
            hover: None,
            keys: false,
            rects: Vec::new(),
            result: fallback,
            done: false,
        };

        let (cw, ch) = measure_client(&st);
        let (hi, cls) = (GetModuleHandleW(null()), wide(CLASS));
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hi,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: cls.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);

        let style_bits = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        let ex_style = if topmost { WS_EX_TOPMOST } else { 0 };
        let mut wr = RECT { left: 0, top: 0, right: cw, bottom: ch };
        AdjustWindowRectEx(&mut wr, style_bits, 0, ex_style);
        let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);

        let area = work_area(parent);
        let x = area.left + (area.right - area.left - ww) / 2;
        let y = area.top + (area.bottom - area.top - wh) / 2;

        let reenable = !parent.is_null() && IsWindow(parent) != 0;
        if reenable {
            EnableWindow(parent, 0);
        }

        let hwnd = CreateWindowExW(
            ex_style,
            cls.as_ptr(),
            wide(&st.title).as_ptr(),
            style_bits,
            x,
            y,
            ww,
            wh,
            if reenable { parent } else { null_mut() },
            null_mut(),
            hi,
            (&mut st as *mut State).cast(),
        );
        if hwnd.is_null() {
            if reenable {
                EnableWindow(parent, 1);
            }
            return fallback;
        }

        apply_frame(hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);

        let mut msg: MSG = zeroed();
        while !st.done && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
                if handle_key(hwnd, &mut st, msg.wParam as u16) {
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if reenable && IsWindow(parent) != 0 {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
        st.result
    }
}

pub fn confirm_yes_no(parent: HWND, title: &str, text: &str) -> bool {
    show(parent, title, text, Kind::Question, Buttons::YesNo, true) == IDYES
}

pub fn alert(parent: HWND, title: &str, text: &str, kind: Kind) {
    let _ = show(parent, title, text, kind, Buttons::Ok, true);
}

/// Drop-in replacement for `MessageBoxW` mapping classic `MB_*` flags onto the themed dialog.
pub fn show_mb(parent: HWND, title: &str, text: &str, flags: u32) -> i32 {
    let kind = if flags & 0xF0 == MB_ICONERROR {
        Kind::Error
    } else if flags & 0xF0 == MB_ICONWARNING {
        Kind::Warning
    } else if flags & 0xF0 == MB_ICONQUESTION {
        Kind::Question
    } else {
        Kind::Info
    };
    let buttons = if flags & 0x0F == MB_YESNOCANCEL {
        Buttons::YesNoCancel
    } else if flags & 0x0F == MB_YESNO {
        Buttons::YesNo
    } else {
        Buttons::Ok
    };
    show(parent, title, text, kind, buttons, flags & MB_TOPMOST != 0 || parent.is_null())
}

unsafe fn work_area(parent: HWND) -> RECT {
    let mut pt: POINT = zeroed();
    let mon = if !parent.is_null() && IsWindow(parent) != 0 {
        MonitorFromWindow(parent, MONITOR_DEFAULTTOPRIMARY)
    } else if GetCursorPos(&mut pt) != 0 {
        MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY)
    } else {
        MonitorFromWindow(null_mut(), MONITOR_DEFAULTTOPRIMARY)
    };
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut mi) != 0 {
        mi.rcWork
    } else {
        let mut r: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut _ as *mut _, 0);
        r
    }
}

unsafe fn apply_frame(h: HWND) {
    let p = pal();
    let s = style::style();
    let set = |attr: u32, v: u32| DwmSetWindowAttribute(h, attr, &v as *const u32 as _, 4);
    let _ = set(20, !s.light() as u32);
    let _ = set(35, mix(p.bg, p.text, 0.03));
    let _ = set(36, p.text);
    let _ = set(34, p.line);
    let _ = set(33, if s.square() { 1 } else { 2 });
}

unsafe fn measure_client(st: &State) -> (i32, i32) {
    let s = st.scale;
    let dc = GetDC(null_mut());
    let f = CreateFontW(-sc(s, 14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr());
    let old = SelectObject(dc, f as _);
    let max_text_w = sc(s, 360);
    let mut rc = RECT { left: 0, top: 0, right: max_text_w, bottom: 0 };
    DrawTextW(dc, wide(&st.text).as_ptr(), -1, &mut rc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(f as _);
    ReleaseDC(null_mut(), dc);

    let min_btns_w = st.buttons.len() as i32 * sc(s, 108) + sc(s, 56);
    let cw = (sc(s, 22 + 44 + 16 + 22) + rc.right.max(sc(s, 230))).max(min_btns_w).min(sc(s, 520));
    let body_h = rc.bottom.max(sc(s, 44)) + sc(s, 44);
    let foot_h = sc(s, 62);
    (cw, body_h + foot_h)
}

unsafe fn fill_round(dc: HDC, r: RECT, bg: u32, border: u32, rad: i32) {
    let br = CreateSolidBrush(bg);
    if rad > 0 || border != bg {
        let pen = CreatePen(PS_SOLID as i32, 1, border);
        let ob = SelectObject(dc, br as _);
        let op = SelectObject(dc, pen as _);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, rad, rad);
        SelectObject(dc, op);
        SelectObject(dc, ob);
        DeleteObject(pen as _);
    } else {
        FillRect(dc, &r, br);
    }
    DeleteObject(br as _);
}

unsafe fn draw_text(dc: HDC, font: HFONT, text: &str, mut r: RECT, color: u32, flags: u32) {
    let of = SelectObject(dc, font as _);
    SetTextColor(dc, color);
    DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
    SelectObject(dc, of);
}

unsafe fn paint(h: HWND, st: &mut State) {
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let mut cr: RECT = zeroed();
    GetClientRect(h, &mut cr);
    let (cw, ch) = (cr.right, cr.bottom);
    let (dc, bmp) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, cw, ch));
    let old = SelectObject(dc, bmp as _);
    SetBkMode(dc, TRANSPARENT as i32);

    let s = st.scale;
    let p = pal();
    let c_card = card();
    let foot_bg = mix(p.bg, p.text, 0.035);
    let foot_h = sc(s, 62);
    let foot_top = ch - foot_h;

    let f_body = CreateFontW(-sc(s, 14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr());
    let f_btn = CreateFontW(-sc(s, 13), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr());
    let f_glyph = CreateFontW(-sc(s, 20), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(icon_face()).as_ptr());

    // Body surface + footer band
    fill_round(dc, RECT { left: 0, top: 0, right: cw, bottom: foot_top }, p.bg, p.bg, 0);
    fill_round(dc, RECT { left: 0, top: foot_top, right: cw, bottom: ch }, foot_bg, foot_bg, 0);
    fill_round(dc, RECT { left: 0, top: foot_top, right: cw, bottom: foot_top + 1 }, p.line, p.line, 0);

    // Status icon badge
    let (glyph, badge_c) = accent_for(st.kind);
    let pad = sc(s, 22);
    let icon_sz = sc(s, 44);
    let badge_top = ((foot_top - icon_sz) / 2).min(pad + sc(s, 2));
    let badge = RECT { left: pad, top: badge_top, right: pad + icon_sz, bottom: badge_top + icon_sz };
    fill_round(dc, badge, mix(p.bg, badge_c, 0.16), mix(p.bg, badge_c, 0.42), rr(s, 22));
    draw_text(dc, f_glyph, glyph, badge, badge_c, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    // Message body, vertically centered in body area
    let tx = badge.right + sc(s, 16);
    let tw = cw - tx - pad;
    let mut calc = RECT { left: 0, top: 0, right: tw, bottom: 0 };
    let of = SelectObject(dc, f_body as _);
    DrawTextW(dc, wide(&st.text).as_ptr(), -1, &mut calc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(dc, of);
    let th = calc.bottom.max(sc(s, 20));
    let ty = ((foot_top - th) / 2).max(pad);
    draw_text(dc, f_body, &st.text, RECT { left: tx, top: ty, right: cw - pad, bottom: foot_top - sc(s, 12) }, p.text, DT_LEFT | DT_WORDBREAK);

    // Action buttons right-aligned in footer
    st.rects.clear();
    let bw = sc(s, 96);
    let bh = sc(s, 34);
    let gap = sc(s, 10);
    let by = foot_top + (foot_h - bh) / 2;
    let total_w = st.buttons.len() as i32 * bw + (st.buttons.len() as i32 - 1).max(0) * gap;
    let mut bx = cw - pad - total_w;
    for (i, b) in st.buttons.iter().enumerate() {
        let r = RECT { left: bx, top: by, right: bx + bw, bottom: by + bh };
        let hov = st.hover == Some(i);
        let (bg, border, fg) = if b.primary {
            let fill = if hov { mix(p.accent, rgb_white(), 0.14) } else { p.accent };
            (fill, fill, on_accent())
        } else {
            let fill = if hov { mix(c_card, p.text, 0.08) } else { c_card };
            (fill, p.line, p.text)
        };
        if st.keys && st.focus == i {
            let fr = RECT { left: r.left - sc(s, 2), top: r.top - sc(s, 2), right: r.right + sc(s, 2), bottom: r.bottom + sc(s, 2) };
            fill_round(dc, fr, p.bg, p.accent, rr(s, 10));
        }
        fill_round(dc, r, bg, border, rr(s, 8));
        draw_text(dc, f_btn, b.label, r, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        st.rects.push(r);
        bx += bw + gap;
    }

    BitBlt(wdc, 0, 0, cw, ch, dc, 0, 0, SRCCOPY);
    for f in [f_body, f_btn, f_glyph] {
        DeleteObject(f as _);
    }
    SelectObject(dc, old);
    DeleteObject(bmp as _);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

const fn rgb_white() -> u32 {
    style::rgb(255, 255, 255)
}

fn hit_btn(rects: &[RECT], x: i32, y: i32) -> Option<usize> {
    rects.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
}

fn key_action(vk: u16, buttons: &[BtnDef], focus: usize) -> KeyAction {
    match vk {
        VK_ESCAPE => KeyAction::Cancel,
        VK_RETURN | VK_SPACE => KeyAction::Pick(focus.min(buttons.len().saturating_sub(1))),
        VK_TAB | VK_RIGHT => KeyAction::MoveFocus((focus + 1) % buttons.len().max(1)),
        VK_LEFT => KeyAction::MoveFocus(if focus == 0 { buttons.len().saturating_sub(1) } else { focus - 1 }),
        0x59 /* 'Y' */ => buttons.iter().position(|b| b.result == IDYES).map_or(KeyAction::Ignore, KeyAction::Pick),
        0x4E /* 'N' */ => buttons.iter().position(|b| b.result == IDNO).map_or(KeyAction::Ignore, KeyAction::Pick),
        _ => KeyAction::Ignore,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum KeyAction {
    Pick(usize),
    MoveFocus(usize),
    Cancel,
    Ignore,
}

unsafe fn handle_key(h: HWND, st: &mut State, vk: u16) -> bool {
    match key_action(vk, &st.buttons, st.focus) {
        KeyAction::Pick(i) => {
            if let Some(b) = st.buttons.get(i) {
                st.result = b.result;
                st.done = true;
                DestroyWindow(h);
            }
            true
        }
        KeyAction::MoveFocus(i) => {
            st.keys = true;
            st.focus = i;
            InvalidateRect(h, null(), 0);
            true
        }
        KeyAction::Cancel => {
            st.done = true;
            DestroyWindow(h);
            true
        }
        KeyAction::Ignore => false,
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lp as *const CREATESTRUCTW);
        SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 1;
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return DefWindowProcW(h, msg, wp, lp);
    }
    let st = &mut *ptr;
    let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
    match msg {
        WM_PAINT => paint(h, st),
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            let mut te = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut te);
            let now = hit_btn(&st.rects, x, y);
            if st.hover != now {
                st.hover = now;
                InvalidateRect(h, null(), 0);
            }
        }
        WM_MOUSELEAVE => {
            if st.hover.take().is_some() {
                InvalidateRect(h, null(), 0);
            }
        }
        WM_LBUTTONDOWN => {
            st.keys = false;
            if let Some(i) = hit_btn(&st.rects, x, y) {
                if let Some(b) = st.buttons.get(i) {
                    st.result = b.result;
                    st.done = true;
                    DestroyWindow(h);
                }
            }
        }
        WM_KEYDOWN => {
            let _ = handle_key(h, st, wp as u16);
        }
        WM_CLOSE => {
            st.done = true;
            DestroyWindow(h);
        }
        WM_DESTROY => {
            st.done = true;
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        }
        m if m == style::msg() => {
            style::reload();
            apply_frame(h);
            InvalidateRect(h, null(), 0);
        }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}

// Keep unused-warning clean while keeping GOOD/WARN/BAD palette imports ready for future confirmation kinds.
const _: u32 = GOOD;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yes_no_keys_pick_right_button_and_cycle_focus() {
        let btns = buttons_for(Buttons::YesNo);
        assert_eq!(btns.len(), 2);
        assert_eq!(key_action(0x59, &btns, 0), KeyAction::Pick(0));
        assert_eq!(key_action(0x4E, &btns, 0), KeyAction::Pick(1));
        assert_eq!(key_action(VK_TAB, &btns, 0), KeyAction::MoveFocus(1));
        assert_eq!(key_action(VK_LEFT, &btns, 0), KeyAction::MoveFocus(1));
        assert_eq!(key_action(VK_RETURN, &btns, 1), KeyAction::Pick(1));
        assert_eq!(key_action(VK_ESCAPE, &btns, 0), KeyAction::Cancel);
        assert_eq!(cancel_result(Buttons::YesNo), IDNO);
        assert_eq!(cancel_result(Buttons::Ok), IDOK);
    }

    #[test]
    fn hit_btn_matches_inside_bounds_only() {
        let rects = [
            RECT { left: 100, top: 20, right: 190, bottom: 50 },
            RECT { left: 200, top: 20, right: 290, bottom: 50 },
        ];
        assert_eq!(hit_btn(&rects, 150, 35), Some(0));
        assert_eq!(hit_btn(&rects, 200, 20), Some(1));
        assert_eq!(hit_btn(&rects, 195, 35), None);
        assert_eq!(hit_btn(&rects, 190, 35), None);
    }
}
