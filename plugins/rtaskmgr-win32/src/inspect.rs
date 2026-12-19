//! Инспектор процесса по запросу: модули (DLL), потоки и сводка дескрипторов (0 Б в фоне при закрытии).
use std::{
    collections::HashMap,
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use winapi::{
    shared::{
        minwindef::{LPARAM, LRESULT, UINT, WPARAM},
        windef::{HBRUSH, HWND, RECT},
    },
    um::{
        handleapi::{CloseHandle, DuplicateHandle, INVALID_HANDLE_VALUE},
        processthreadsapi::{GetCurrentProcess, GetProcessHandleCount, OpenProcess},
        wingdi::{CreateFontW, CreateSolidBrush, DeleteObject, FW_NORMAL, FW_SEMIBOLD, SetBkColor, SetTextColor},
        winnt::{DUPLICATE_SAME_ACCESS, HANDLE, PROCESS_DUP_HANDLE, PROCESS_QUERY_LIMITED_INFORMATION},
        winuser::*,
    },
};
use winrust_common::{t, tf};

const PROCESS_HANDLE_INFORMATION: u32 = 51;
const OBJECT_TYPE_INFORMATION: u32 = 2;
const STATUS_INFO_LENGTH_MISMATCH: i32 = -1073741820; // 0xC0000004
const TH32CS_SNAPTHREAD: u32 = 0x0000_0004;
const TH32CS_SNAPMODULE: u32 = 0x0000_0008;
const TH32CS_SNAPMODULE32: u32 = 0x0000_0010;

#[repr(C)]
#[allow(non_snake_case)]
struct MODULEENTRY32W {
    dwSize: u32,
    th32ModuleID: u32,
    th32ProcessID: u32,
    GlblcntUsage: u32,
    ProccntUsage: u32,
    modBaseAddr: *mut u8,
    modBaseSize: u32,
    hModule: HANDLE,
    szModule: [u16; 256],
    szExePath: [u16; 260],
}

#[repr(C)]
#[allow(non_snake_case)]
struct THREADENTRY32 {
    dwSize: u32,
    cntUsage: u32,
    th32ThreadID: u32,
    th32OwnerProcessID: u32,
    tpBasePri: i32,
    tpDeltaPri: i32,
    dwFlags: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
    fn Module32FirstW(snap: HANDLE, me: *mut MODULEENTRY32W) -> i32;
    fn Module32NextW(snap: HANDLE, me: *mut MODULEENTRY32W) -> i32;
    fn Thread32First(snap: HANDLE, te: *mut THREADENTRY32) -> i32;
    fn Thread32Next(snap: HANDLE, te: *mut THREADENTRY32) -> i32;
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

#[repr(C)]
struct ProcessHandleSnapshotInfo {
    number_of_handles: usize,
    reserved: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ProcessHandleTableEntryInfo {
    handle_value: usize,
    handle_count: usize,
    pointer_count: usize,
    granted_access: u32,
    object_type_index: u32,
    handle_attributes: u32,
    reserved: u32,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(
        h: HANDLE,
        class: u32,
        info: *mut u8,
        len: u32,
        ret_len: *mut u32,
    ) -> i32;
    fn NtQueryObject(
        h: HANDLE,
        class: u32,
        info: *mut u8,
        len: u32,
        ret_len: *mut u32,
    ) -> i32;
}

#[derive(Clone, Debug)]
pub struct ModuleItem {
    pub name: String,
    pub path: String,
    pub base: usize,
    pub size: u32,
}

#[derive(Clone, Debug)]
pub struct ThreadItem {
    pub tid: u32,
    pub base_prio: i32,
}

#[derive(Clone, Debug)]
pub struct HandleTypeSummary {
    pub type_name: String,
    pub count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct ProcessInspection {
    pub handle_count: u32,
    pub modules: Vec<ModuleItem>,
    pub threads: Vec<ThreadItem>,
    pub handle_types: Vec<HandleTypeSummary>,
    pub timed_out: bool,
    pub note: Option<String>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn from_buf(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// Читает количество дескрипторов процесса без открытия лишних структур (быстрый путь для таблицы/подсказок).
pub fn quick_handle_count(pid: u32) -> Option<u32> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let mut cnt = 0u32;
    let ok = unsafe { GetProcessHandleCount(h, &mut cnt) != 0 };
    unsafe { CloseHandle(h) };
    ok.then_some(cnt)
}

fn query_handle_types(pid: u32) -> Vec<HandleTypeSummary> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_DUP_HANDLE, 0, pid) };
    let h = if h.is_null() {
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }
    } else {
        h
    };
    if h.is_null() {
        return vec![];
    }

    let mut len = 64 * 1024u32;
    let mut buf = vec![0u8; len as usize];
    let mut ok = false;
    for _ in 0..5 {
        let mut ret = 0u32;
        let st = unsafe { NtQueryInformationProcess(h, PROCESS_HANDLE_INFORMATION, buf.as_mut_ptr(), len, &mut ret) };
        if st >= 0 {
            ok = true;
            break;
        }
        if st == STATUS_INFO_LENGTH_MISMATCH {
            len = ret.max(len.saturating_mul(2)).min(32 * 1024 * 1024);
            buf.resize(len as usize, 0);
            continue;
        }
        break;
    }
    if !ok || buf.len() < std::mem::size_of::<ProcessHandleSnapshotInfo>() {
        unsafe { CloseHandle(h) };
        return vec![];
    }

    let hdr = unsafe { std::ptr::read_unaligned(buf.as_ptr() as *const ProcessHandleSnapshotInfo) };
    let hdr_sz = std::mem::size_of::<ProcessHandleSnapshotInfo>();
    let ent_sz = std::mem::size_of::<ProcessHandleTableEntryInfo>();
    let avail = (buf.len() - hdr_sz) / ent_sz;
    let count = hdr.number_of_handles.min(avail);

    let mut by_type: HashMap<u32, (usize, usize)> = HashMap::new(); // type_idx -> (count, sample_handle)
    for i in 0..count {
        let ent = unsafe { std::ptr::read_unaligned(buf.as_ptr().add(hdr_sz + i * ent_sz) as *const ProcessHandleTableEntryInfo) };
        let e = by_type.entry(ent.object_type_index).or_insert((0, ent.handle_value));
        e.0 += 1;
    }

    let cur_proc = unsafe { GetCurrentProcess() };
    let mut out: Vec<HandleTypeSummary> = by_type
        .into_iter()
        .map(|(tidx, (cnt, sample_h))| {
            let mut type_name = format!("Type #{tidx}");
            let mut dup: HANDLE = null_mut();
            if unsafe { DuplicateHandle(h, sample_h as HANDLE, cur_proc, &mut dup, 0, 0, DUPLICATE_SAME_ACCESS) } != 0 {
                let mut tbuf = [0u8; 512];
                let mut ret = 0u32;
                if unsafe { NtQueryObject(dup, OBJECT_TYPE_INFORMATION, tbuf.as_mut_ptr(), tbuf.len() as u32, &mut ret) } >= 0 {
                    let us = unsafe { std::ptr::read_unaligned(tbuf.as_ptr() as *const UnicodeString) };
                    if us.length > 0 && !us.buffer.is_null() {
                        let ptr_off = (us.buffer as usize).saturating_sub(tbuf.as_ptr() as usize);
                        let words = (us.length as usize) / 2;
                        if ptr_off + words * 2 <= tbuf.len() {
                            let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(tbuf.as_ptr().add(ptr_off) as *const u16, words) });
                            if !s.is_empty() {
                                type_name = s;
                            }
                        }
                    }
                }
                unsafe { CloseHandle(dup) };
            }
            HandleTypeSummary { type_name, count: cnt }
        })
        .collect();
    unsafe { CloseHandle(h) };
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.type_name.cmp(&b.type_name)));
    out
}

/// Собирает модули, потоки и дескрипторы процесса (без ограничения по времени).
pub fn inspect_pid_sync(pid: u32) -> ProcessInspection {
    let mut out = ProcessInspection::default();
    out.handle_count = quick_handle_count(pid).unwrap_or(0);

    // Модули
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) };
    if snap != INVALID_HANDLE_VALUE {
        let mut me: MODULEENTRY32W = unsafe { std::mem::zeroed() };
        me.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
        if unsafe { Module32FirstW(snap, &mut me) } != 0 {
            loop {
                out.modules.push(ModuleItem {
                    name: from_buf(&me.szModule),
                    path: from_buf(&me.szExePath),
                    base: me.modBaseAddr as usize,
                    size: me.modBaseSize,
                });
                if unsafe { Module32NextW(snap, &mut me) } == 0 {
                    break;
                }
            }
        }
        unsafe { CloseHandle(snap) };
        out.modules.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    } else {
        out.note = Some(t!(
            "Список модулей недоступен (защищённый процесс или несовпадение разрядности).",
            "Module list unavailable (protected process or access denied).",
            ja: "モジュール一覧を取得できません（保護されたプロセスまたはアクセス拒否）。",
            pt: "Lista de módulos indisponível (processo protegido ou acesso negado).",
            zh: "无法获取模块列表（受保护进程或拒绝访问）。"
        ).into());
    }

    // Потоки
    let tsnap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if tsnap != INVALID_HANDLE_VALUE {
        let mut te: THREADENTRY32 = unsafe { std::mem::zeroed() };
        te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        if unsafe { Thread32First(tsnap, &mut te) } != 0 {
            loop {
                if te.th32OwnerProcessID == pid {
                    out.threads.push(ThreadItem { tid: te.th32ThreadID, base_prio: te.tpBasePri });
                }
                if unsafe { Thread32Next(tsnap, &mut te) } == 0 {
                    break;
                }
            }
        }
        unsafe { CloseHandle(tsnap) };
        out.threads.sort_by_key(|t| t.tid);
    }

    out.handle_types = query_handle_types(pid);
    out
}

/// Собирает снимок процесса с жёстким таймаутом (чтобы зависший процесс не подвесил окно).
pub fn inspect_pid(pid: u32) -> ProcessInspection {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(inspect_pid_sync(pid));
    });
    match rx.recv_timeout(Duration::from_millis(1500)) {
        Ok(res) => res,
        Err(_) => ProcessInspection {
            handle_count: quick_handle_count(pid).unwrap_or(0),
            timed_out: true,
            note: Some(t!("Таймаут опроса процесса (1,5 с).", "Process inspection timed out (1.5 s).", ja: "プロセス調査がタイムアウトしました（1.5 秒）。", pt: "Tempo limite excedido ao inspecionar o processo (1,5 s).", zh: "检查进程超时（1.5 秒）。").into()),
            ..Default::default()
        },
    }
}

// ================= тёмный лёгкий диалог инспектора =================

const ID_TAB_MOD: usize = 201;
const ID_TAB_THR: usize = 202;
const ID_TAB_HDL: usize = 203;
const ID_REFRESH: usize = 204;
const ID_COPY: usize = 205;
const ID_CLOSE: usize = 206;
const ID_SUMMARY: usize = 207;
const ID_LIST: usize = 208;

struct InspState {
    pid: u32,
    tab: u8, // 0 = Modules, 1 = Threads, 2 = Handles
    data: ProcessInspection,
    summary: HWND,
    list: HWND,
    b_mod: HWND,
    b_thr: HWND,
    b_hdl: HWND,
    bg_brush: HBRUSH,
    panel_brush: HBRUSH,
    dark: bool,
    font: winapi::shared::windef::HFONT,
}

impl Drop for InspState {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bg_brush as _);
            DeleteObject(self.panel_brush as _);
            DeleteObject(self.font as _);
        }
    }
}

fn set_text(hwnd: HWND, s: &str) {
    unsafe { SetWindowTextW(hwnd, wide(s).as_ptr()) };
}

fn copy_text(hwnd: HWND, s: &str) {
    let w = wide(s);
    let bytes = w.len() * 2;
    unsafe {
        if OpenClipboard(hwnd) != 0 {
            EmptyClipboard();
            let h = winapi::um::winbase::GlobalAlloc(0x0002 /*GMEM_MOVEABLE*/, bytes);
            if !h.is_null() {
                let p = winapi::um::winbase::GlobalLock(h) as *mut u16;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                    winapi::um::winbase::GlobalUnlock(h);
                    SetClipboardData(13 /*CF_UNICODETEXT*/, h);
                } else {
                    winapi::um::winbase::GlobalFree(h);
                }
            }
            CloseClipboard();
        }
    }
}

fn fill_tab(st: &InspState) {
    set_text(st.b_mod, &tf!("Модули ({})", "Modules ({})", ja: "モジュール ({})", pt: "Módulos ({})", zh: "模块 ({})", st.data.modules.len()));
    set_text(st.b_thr, &tf!("Потоки ({})", "Threads ({})", ja: "スレッド ({})", pt: "Threads ({})", zh: "线程 ({})", st.data.threads.len()));
    set_text(st.b_hdl, &tf!("Дескрипторы ({})", "Handles ({})", ja: "ハンドル ({})", pt: "Identificadores ({})", zh: "句柄 ({})", st.data.handle_count));

    let note = st.data.note.as_deref().unwrap_or("");
    let sum = tf!(
        "PID {}  |  Модулей: {}  |  Потоков: {}  |  Дескрипторов: {}  {}",
        "PID {}  |  Modules: {}  |  Threads: {}  |  Handles: {}  {}",
        ja: "PID {}  |  モジュール: {}  |  スレッド: {}  |  ハンドル: {}  {}",
        pt: "PID {}  |  Módulos: {}  |  Threads: {}  |  Identificadores: {}  {}",
        zh: "PID {}  |  模块: {}  |  线程: {}  |  句柄: {}  {}",
        st.pid, st.data.modules.len(), st.data.threads.len(), st.data.handle_count, note
    );
    set_text(st.summary, &sum);

    unsafe { SendMessageW(st.list, LB_RESETCONTENT, 0, 0) };
    let add = |line: &str| unsafe { SendMessageW(st.list, LB_ADDSTRING, 0, wide(line).as_ptr() as LPARAM) };
    match st.tab {
        0 => {
            if st.data.modules.is_empty() {
                add(note);
            } else {
                for m in &st.data.modules {
                    add(&format!("{:<28}  0x{:012X}  {:>6} KB   {}", m.name, m.base, m.size / 1024, m.path));
                }
            }
        }
        1 => {
            for t in &st.data.threads {
                add(&format!("TID {:<8}   Base priority: {}", t.tid, t.base_prio));
            }
        }
        _ => {
            add(&format!("Total open handles: {}", st.data.handle_count));
            for h in &st.data.handle_types {
                add(&format!("{:<28}  {}", h.type_name, h.count));
            }
        }
    }
}

fn export_text(st: &InspState) -> String {
    let mut s = format!("PID {}\r\nModules: {}\r\nThreads: {}\r\nHandles: {}\r\n\r\n", st.pid, st.data.modules.len(), st.data.threads.len(), st.data.handle_count);
    for m in &st.data.modules {
        s += &format!("[DLL] {}  0x{:X}  {} KB  {}\r\n", m.name, m.base, m.size / 1024, m.path);
    }
    for t in &st.data.threads {
        s += &format!("[TID] {}  prio={}\r\n", t.tid, t.base_prio);
    }
    for h in &st.data.handle_types {
        s += &format!("[HDL] {}  {}\r\n", h.type_name, h.count);
    }
    s
}

unsafe extern "system" fn insp_wnd_proc(hwnd: HWND, msg: UINT, w: WPARAM, l: LPARAM) -> LRESULT {
    let st_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut InspState };
    match msg {
        WM_COMMAND => {
            let id = (w & 0xFFFF) as usize;
            if let Some(st) = unsafe { st_ptr.as_mut() } {
                match id {
                    ID_TAB_MOD => {
                        st.tab = 0;
                        fill_tab(st);
                        return 0;
                    }
                    ID_TAB_THR => {
                        st.tab = 1;
                        fill_tab(st);
                        return 0;
                    }
                    ID_TAB_HDL => {
                        st.tab = 2;
                        fill_tab(st);
                        return 0;
                    }
                    ID_REFRESH => {
                        st.data = inspect_pid(st.pid);
                        fill_tab(st);
                        return 0;
                    }
                    ID_COPY => {
                        copy_text(hwnd, &export_text(st));
                        return 0;
                    }
                    ID_CLOSE => {
                        unsafe { DestroyWindow(hwnd) };
                        return 0;
                    }
                    _ => {}
                }
            }
        }
        WM_CTLCOLORDLG => {
            if let Some(st) = unsafe { st_ptr.as_ref() } {
                return st.bg_brush as LRESULT;
            }
        }
        WM_CTLCOLORSTATIC => {
            if let Some(st) = unsafe { st_ptr.as_ref() } {
                unsafe {
                    SetTextColor(w as _, if st.dark { 0x00EC_ECEC } else { 0x001E_1E1E });
                    SetBkColor(w as _, if st.dark { 0x0020_2020 } else { 0x00F3_F3F3 });
                }
                return st.bg_brush as LRESULT;
            }
        }
        WM_CTLCOLORLISTBOX => {
            if let Some(st) = unsafe { st_ptr.as_ref() } {
                unsafe {
                    SetTextColor(w as _, if st.dark { 0x00EC_ECEC } else { 0x001E_1E1E });
                    SetBkColor(w as _, if st.dark { 0x002B_2B2B } else { 0x00FF_FFFF });
                }
                return st.panel_brush as LRESULT;
            }
        }
        WM_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
            return 0;
        }
        WM_NCDESTROY => {
            if !st_ptr.is_null() {
                unsafe {
                    drop(Box::from_raw(st_ptr));
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
            }
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/// Открывает окно инспектора процесса (в отдельном потоке, память освобождается при закрытии).
pub fn open_dialog(pid: u32, proc_name: String, dark: bool) {
    static CLASS_REG: AtomicBool = AtomicBool::new(false);
    std::thread::spawn(move || unsafe {
        let cls = wide("RTaskMgrProcInspector");
        if !CLASS_REG.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(insp_wnd_proc),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
        }
        let mut rc: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc as *mut _ as *mut _, 0);
        let (w, h) = (760, 480);
        let x = rc.left + ((rc.right - rc.left) - w) / 2;
        let y = rc.top + ((rc.bottom - rc.top) - h) / 2;
        let title = wide(&tf!("Инспектор: {} (PID {})", "Inspector: {} (PID {})", ja: "インスペクター: {} (PID {})", pt: "Inspetor: {} (PID {})", zh: "检查器：{} (PID {})", proc_name, pid));
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        crate::sys::set_dark_titlebar(hwnd, dark);

        let font = CreateFontW(-15, 0, 0, 0, FW_NORMAL, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let bold = CreateFontW(-15, 0, 0, 0, FW_SEMIBOLD, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let mk = |cls_name: &str, text: &str, style: u32, x: i32, y: i32, cw: i32, ch: i32, id: usize, f| {
            let c = CreateWindowExW(0, wide(cls_name).as_ptr(), wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | style, x, y, cw, ch, hwnd, id as _, null_mut(), null_mut());
            SendMessageW(c, WM_SETFONT, f as WPARAM, 1);
            c
        };

        let b_mod = mk("BUTTON", "Modules", WS_TABSTOP, 16, 14, 150, 28, ID_TAB_MOD, bold);
        let b_thr = mk("BUTTON", "Threads", WS_TABSTOP, 174, 14, 140, 28, ID_TAB_THR, font);
        let b_hdl = mk("BUTTON", "Handles", WS_TABSTOP, 322, 14, 150, 28, ID_TAB_HDL, font);
        mk("BUTTON", t!("Обновить", "Refresh", ja: "更新", pt: "Atualizar", zh: "刷新"), WS_TABSTOP, 634, 14, 108, 28, ID_REFRESH, font);

        let summary = mk("STATIC", "", 0, 16, 50, 726, 22, ID_SUMMARY, font);
        let list = mk("LISTBOX", "", WS_TABSTOP | WS_BORDER | WS_VSCROLL | WS_HSCROLL | LBS_NOINTEGRALHEIGHT as u32, 16, 78, 726, 314, ID_LIST, font);
        mk("BUTTON", t!("Копировать всё", "Copy report", ja: "レポートをコピー", pt: "Copiar relatório", zh: "复制报告"), WS_TABSTOP, 506, 404, 130, 30, ID_COPY, font);
        mk("BUTTON", t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭"), WS_TABSTOP, 644, 404, 98, 30, ID_CLOSE, bold);
        DeleteObject(bold as _);

        let bg_brush = CreateSolidBrush(if dark { 0x0020_2020 } else { 0x00F3_F3F3 });
        let panel_brush = CreateSolidBrush(if dark { 0x002B_2B2B } else { 0x00FF_FFFF });
        let st = Box::new(InspState {
            pid,
            tab: 0,
            data: inspect_pid(pid),
            summary,
            list,
            b_mod,
            b_thr,
            b_hdl,
            bg_brush,
            panel_brush,
            dark,
            font,
        });
        fill_tab(&st);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE as WPARAM {
                DestroyWindow(hwnd);
                continue;
            }
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_self_returns_modules_threads_and_handles() {
        let rep = inspect_pid(std::process::id());
        assert!(!rep.timed_out);
        assert!(rep.handle_count > 0, "expected >0 handles");
        assert!(!rep.modules.is_empty(), "expected loaded modules");
        assert!(rep.modules.iter().any(|m| m.name.to_lowercase().ends_with(".exe") || m.name.to_lowercase().contains("ntdll")));
        assert!(!rep.threads.is_empty(), "expected >=1 thread");
    }
}
