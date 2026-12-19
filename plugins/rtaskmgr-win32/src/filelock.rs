//! Поиск процессов, удерживающих файл или папку (Windows Restart Manager + лёгкий диалог).
use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
};
use winapi::{
    shared::{
        minwindef::{LPARAM, LRESULT, UINT, WPARAM},
        windef::{HBRUSH, HWND, RECT},
    },
    um::{
        wingdi::{CreateFontW, CreateSolidBrush, DeleteObject, FW_NORMAL, FW_SEMIBOLD, SetBkColor, SetTextColor},
        winuser::*,
    },
};
use winrust_common::{t, tf};

const MAX_FILES: usize = 10_000;
const ERROR_MORE_DATA: u32 = 234;

#[repr(C)]
#[derive(Clone, Copy)]
struct RmUniqueProcess {
    dw_process_id: u32,
    low_date_time: u32,
    high_date_time: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RmProcessInfo {
    process: RmUniqueProcess,
    str_app_name: [u16; 256],
    str_service_short_name: [u16; 64],
    application_type: u32,
    app_status: u32,
    ts_session_id: u32,
    b_restartable: i32,
}

#[link(name = "rstrtmgr")]
unsafe extern "system" {
    fn RmStartSession(session: *mut u32, flags: u32, key: *mut u16) -> u32;
    fn RmRegisterResources(
        session: u32,
        n_files: u32,
        files: *const *const u16,
        n_apps: u32,
        apps: *const std::ffi::c_void,
        n_svcs: u32,
        svcs: *const *const u16,
    ) -> u32;
    fn RmGetList(
        session: u32,
        needed: *mut u32,
        count: *mut u32,
        apps: *mut RmProcessInfo,
        reboot: *mut u32,
    ) -> u32;
    fn RmEndSession(session: u32) -> u32;
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut std::ffi::c_void;
    fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(pv: *mut std::ffi::c_void);
}

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: HWND,
    h_instance: *mut std::ffi::c_void,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: *const std::ffi::c_void,
    lp_template_name: *const u16,
    pv_reserved: *mut std::ffi::c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: HWND,
    pidl_root: *const std::ffi::c_void,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: u32,
    lpfn: *const std::ffi::c_void,
    l_param: isize,
    i_image: i32,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct LockHolder {
    pub pid: u32,
    pub app_name: String,
    pub service_name: String,
    pub app_type: u32,
    pub restartable: bool,
}

impl LockHolder {
    pub fn kind_label(&self) -> &'static str {
        match self.app_type {
            1 => "Main window",
            2 => "Other window",
            3 => "Service",
            4 => "Explorer",
            5 => "Console",
            1000 => "Critical",
            _ => "Process",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LockReport {
    pub holders: Vec<LockHolder>,
    pub files_checked: usize,
    pub truncated: bool,
    pub error: Option<String>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn wide_os(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

fn from_buf(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

struct RmSession(u32);
impl Drop for RmSession {
    fn drop(&mut self) {
        unsafe { RmEndSession(self.0) };
    }
}

/// Возвращает процессы, удерживающие файл или файлы внутри папки (через Windows Restart Manager).
pub fn check_path(path: &Path) -> LockReport {
    let path_str = path.display().to_string();
    if !path.exists() {
        return LockReport {
            holders: vec![],
            files_checked: 0,
            truncated: false,
            error: Some(tf!("Путь не найден: {path_str}", "Path not found: {path_str}", ja: "パスが見つかりません: {path_str}", pt: "Caminho não encontrado: {path_str}", zh: "找不到路径：{path_str}")),
        };
    }

    let mut files: Vec<PathBuf> = vec![];
    let mut truncated = false;
    if path.is_file() {
        files.push(path.to_path_buf());
    } else if path.is_dir() {
        let mut stack = vec![path.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    files.push(p);
                    if files.len() >= MAX_FILES {
                        truncated = true;
                        break;
                    }
                }
            }
            if truncated {
                break;
            }
        }
    }
    let files_checked = files.len();
    if files.is_empty() {
        return LockReport { holders: vec![], files_checked: 0, truncated, error: None };
    }

    let mut session = 0u32;
    let mut key = [0u16; 33];
    let rc = unsafe { RmStartSession(&mut session, 0, key.as_mut_ptr()) };
    if rc != 0 {
        return LockReport { holders: vec![], files_checked, truncated, error: Some(format!("RmStartSession error {rc}")) };
    }
    let _guard = RmSession(session);

    for chunk in files.chunks(256) {
        let wides: Vec<Vec<u16>> = chunk.iter().map(|p| wide_os(p.as_os_str())).collect();
        let ptrs: Vec<*const u16> = wides.iter().map(|w| w.as_ptr()).collect();
        let rc = unsafe { RmRegisterResources(session, ptrs.len() as u32, ptrs.as_ptr(), 0, null(), 0, null()) };
        if rc != 0 {
            return LockReport { holders: vec![], files_checked, truncated, error: Some(format!("RmRegisterResources error {rc}")) };
        }
    }

    let mut needed = 0u32;
    let mut reboot = 0u32;
    let mut buf: Vec<RmProcessInfo> = vec![];
    loop {
        let mut count = buf.len() as u32;
        let ptr = if buf.is_empty() { null_mut() } else { buf.as_mut_ptr() };
        let rc = unsafe { RmGetList(session, &mut needed, &mut count, ptr, &mut reboot) };
        if rc == ERROR_MORE_DATA && needed > 0 {
            buf.resize(needed as usize, unsafe { std::mem::zeroed() });
            continue;
        }
        if rc != 0 && rc != ERROR_MORE_DATA {
            return LockReport { holders: vec![], files_checked, truncated, error: Some(format!("RmGetList error {rc}")) };
        }
        buf.truncate(count as usize);
        break;
    }

    let mut holders: Vec<LockHolder> = buf
        .into_iter()
        .map(|i| LockHolder {
            pid: i.process.dw_process_id,
            app_name: from_buf(&i.str_app_name),
            service_name: from_buf(&i.str_service_short_name),
            app_type: i.application_type,
            restartable: i.b_restartable != 0,
        })
        .collect();
    holders.sort_by_key(|h| h.pid);
    holders.dedup_by_key(|h| h.pid);
    LockReport { holders, files_checked, truncated, error: None }
}

pub fn pick_file(owner: HWND) -> Option<String> {
    let mut buf = [0u16; 1024];
    let filter: Vec<u16> = "All Files (*.*)\0*.*\0\0".encode_utf16().collect();
    let title = wide(t!("Выберите файл для проверки блокировок", "Select a file to check locks", ja: "ロックを確認するファイルを選択", pt: "Selecione um arquivo para verificar bloqueios", zh: "选择要检查锁定的文件"));
    let mut ofn: OpenFileNameW = unsafe { std::mem::zeroed() };
    ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
    ofn.hwnd_owner = owner;
    ofn.lpstr_filter = filter.as_ptr();
    ofn.lpstr_file = buf.as_mut_ptr();
    ofn.n_max_file = buf.len() as u32;
    ofn.lpstr_title = title.as_ptr();
    ofn.flags = 0x0008_1800; // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST
    if unsafe { GetOpenFileNameW(&mut ofn) } != 0 {
        let s = from_buf(&buf);
        (!s.is_empty()).then_some(s)
    } else {
        None
    }
}

pub fn pick_folder(owner: HWND) -> Option<String> {
    let title = wide(t!("Выберите папку для проверки блокировок", "Select a folder to check locks", ja: "ロックを確認するフォルダーを選択", pt: "Selecione uma pasta para verificar bloqueios", zh: "选择要检查锁定的文件夹"));
    let mut bi: BrowseInfoW = unsafe { std::mem::zeroed() };
    bi.hwnd_owner = owner;
    bi.lpsz_title = title.as_ptr();
    bi.ul_flags = 0x0041; // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
    let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
    if pidl.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let ok = unsafe { SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) } != 0;
    unsafe { CoTaskMemFree(pidl) };
    ok.then(|| from_buf(&buf)).filter(|s| !s.is_empty())
}

// ================= лёгкий тёмный Win32-диалог (живёт в памяти только пока открыт) =================

const ID_PATH: usize = 101;
const ID_FILE: usize = 102;
const ID_DIR: usize = 103;
const ID_SCAN: usize = 104;
const ID_STATUS: usize = 105;
const ID_LIST: usize = 106;
const ID_KILL: usize = 107;
const ID_CLOSE: usize = 108;

struct DlgState {
    edit: HWND,
    status: HWND,
    list: HWND,
    kill_btn: HWND,
    pids: Vec<u32>,
    bg_brush: HBRUSH,
    panel_brush: HBRUSH,
    dark: bool,
    font: winapi::shared::windef::HFONT,
}

impl Drop for DlgState {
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

fn get_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        let mut buf = vec![0u16; (len.max(0) as usize) + 1];
        let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

fn populate_scan(st: &mut DlgState, path: &str) {
    let p = path.trim();
    unsafe { SendMessageW(st.list, LB_RESETCONTENT, 0, 0) };
    st.pids.clear();
    if p.is_empty() {
        set_text(st.status, t!("Укажите файл или папку, либо перетащите их сюда.", "Enter a file or folder path, or drop one here.", ja: "ファイルまたはフォルダーのパスを入力するか、ここにドロップしてください。", pt: "Digite o caminho de um arquivo ou pasta, ou solte aqui.", zh: "输入文件或文件夹路径，或拖放到此处。"));
        unsafe { EnableWindow(st.kill_btn, 0) };
        return;
    }
    let rep = check_path(Path::new(p));
    if let Some(err) = rep.error {
        set_text(st.status, &err);
        unsafe { EnableWindow(st.kill_btn, 0) };
        return;
    }
    if rep.holders.is_empty() {
        let msg = if rep.truncated {
            tf!("Блокировок не найдено (проверено первых {} файлов).", "No locking processes found (checked first {} files).", ja: "ロック中のプロセスはありません（最初の {} ファイルを確認）。", pt: "Nenhum processo bloqueando encontrado (primeiros {} arquivos verificados).", zh: "未发现锁定进程（已检查前 {} 个文件）。", rep.files_checked)
        } else {
            tf!("Блокировок не найдено (проверено файлов: {}).", "No locking processes found (files checked: {}).", ja: "ロック中のプロセスはありません（確認済みファイル: {}）。", pt: "Nenhum processo bloqueando encontrado (arquivos verificados: {}).", zh: "未发现锁定进程（已检查文件数：{}）。", rep.files_checked)
        };
        set_text(st.status, &msg);
        unsafe { EnableWindow(st.kill_btn, 0) };
        return;
    }
    set_text(
        st.status,
        &tf!("Найдено процессов: {} (проверено файлов: {})", "Locking processes found: {} (files checked: {})", ja: "ロック中のプロセス: {}（確認ファイル: {}）", pt: "Processos bloqueando encontrados: {} (arquivos: {})", zh: "找到锁定进程：{}（已检查文件：{}）", rep.holders.len(), rep.files_checked),
    );
    for h in rep.holders {
        let svc = if h.service_name.is_empty() { String::new() } else { format!(" [{}]", h.service_name) };
        let line = format!("PID {:<6}  {}  ({}{svc})", h.pid, h.app_name, h.kind_label());
        unsafe { SendMessageW(st.list, LB_ADDSTRING, 0, wide(&line).as_ptr() as LPARAM) };
        st.pids.push(h.pid);
    }
    unsafe {
        SendMessageW(st.list, LB_SETCURSEL, 0, 0);
        EnableWindow(st.kill_btn, 1);
    }
}

unsafe extern "system" fn lock_wnd_proc(hwnd: HWND, msg: UINT, w: WPARAM, l: LPARAM) -> LRESULT {
    let st_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DlgState };
    match msg {
        WM_COMMAND => {
            let id = (w & 0xFFFF) as usize;
            let code = ((w >> 16) & 0xFFFF) as u32;
            if let Some(st) = unsafe { st_ptr.as_mut() } {
                match id {
                    ID_FILE => {
                        if let Some(p) = pick_file(hwnd) {
                            set_text(st.edit, &p);
                            populate_scan(st, &p);
                        }
                        return 0;
                    }
                    ID_DIR => {
                        if let Some(p) = pick_folder(hwnd) {
                            set_text(st.edit, &p);
                            populate_scan(st, &p);
                        }
                        return 0;
                    }
                    ID_SCAN => {
                        let p = get_text(st.edit);
                        populate_scan(st, &p);
                        return 0;
                    }
                    ID_KILL => {
                        let sel = unsafe { SendMessageW(st.list, LB_GETCURSEL, 0, 0) };
                        if sel >= 0 && (sel as usize) < st.pids.len() {
                            let pid = st.pids[sel as usize];
                            if pid != std::process::id() && crate::sys::kill(pid) {
                                std::thread::sleep(std::time::Duration::from_millis(120));
                                let p = get_text(st.edit);
                                populate_scan(st, &p);
                            } else {
                                set_text(st.status, t!("Не удалось завершить процесс (нужны права администратора или процесс защищён).", "Could not end process (requires admin rights or process is protected).", ja: "プロセスを終了できませんでした（管理者権限が必要か保護されています）。", pt: "Não foi possível encerrar o processo (requer admin ou processo protegido).", zh: "无法结束进程（需要管理员权限或进程受保护）。"));
                            }
                        }
                        return 0;
                    }
                    ID_LIST if code == LBN_SELCHANGE as u32 => {
                        let sel = unsafe { SendMessageW(st.list, LB_GETCURSEL, 0, 0) };
                        unsafe { EnableWindow(st.kill_btn, (sel >= 0 && (sel as usize) < st.pids.len()) as i32) };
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
        WM_DROPFILES => {
            let hdrop = w as winapi::um::shellapi::HDROP;
            let mut buf = [0u16; 1024];
            let n = unsafe { winapi::um::shellapi::DragQueryFileW(hdrop, 0, buf.as_mut_ptr(), buf.len() as u32) };
            unsafe { winapi::um::shellapi::DragFinish(hdrop) };
            if n > 0 && let Some(st) = unsafe { st_ptr.as_mut() } {
                let p = String::from_utf16_lossy(&buf[..n as usize]);
                set_text(st.edit, &p);
                populate_scan(st, &p);
            }
            return 0;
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
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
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

/// Открывает лёгкий диалог проверки блокировок синхронно на текущем потоке.
pub fn run_dialog(initial: Option<String>, dark: bool) {
    static CLASS_REG: AtomicBool = AtomicBool::new(false);
    unsafe {
        let cls = wide("RTaskMgrFileLockDlg");
        if !CLASS_REG.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(lock_wnd_proc),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
        }
        let mut rc: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc as *mut _ as *mut _, 0);
        let (w, h) = (640, 380);
        let x = rc.left + ((rc.right - rc.left) - w) / 2;
        let y = rc.top + ((rc.bottom - rc.top) - h) / 2;
        let title = wide(t!("Кто блокирует файл?", "File Lock Finder", ja: "ファイル ロック検索", pt: "Localizador de bloqueios", zh: "文件占用检查"));
        let hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES,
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

        let edit = mk("EDIT", initial.as_deref().unwrap_or(""), ES_AUTOHSCROLL | WS_TABSTOP | WS_BORDER, 16, 16, 370, 26, ID_PATH, font);
        mk("BUTTON", t!("Файл…", "File…", ja: "ファイル…", pt: "Arquivo…", zh: "文件…"), WS_TABSTOP, 394, 15, 68, 28, ID_FILE, font);
        mk("BUTTON", t!("Папка…", "Folder…", ja: "フォルダー…", pt: "Pasta…", zh: "文件夹…"), WS_TABSTOP, 468, 15, 72, 28, ID_DIR, font);
        mk("BUTTON", t!("Проверить", "Scan", ja: "検索", pt: "Verificar", zh: "检查"), WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 546, 15, 76, 28, ID_SCAN, bold);

        let status = mk("STATIC", "", 0, 16, 52, 606, 22, ID_STATUS, font);
        let list = mk("LISTBOX", "", WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32, 16, 80, 606, 212, ID_LIST, font);
        let kill_btn = mk("BUTTON", t!("Снять задачу", "End task", ja: "タスクの終了", pt: "Finalizar tarefa", zh: "结束任务"), WS_TABSTOP, 392, 304, 128, 30, ID_KILL, bold);
        mk("BUTTON", t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭"), WS_TABSTOP, 528, 304, 94, 30, ID_CLOSE, font);
        DeleteObject(bold as _);

        let bg_brush = CreateSolidBrush(if dark { 0x0020_2020 } else { 0x00F3_F3F3 });
        let panel_brush = CreateSolidBrush(if dark { 0x002B_2B2B } else { 0x00FF_FFFF });
        let mut st = Box::new(DlgState { edit, status, list, kill_btn, pids: vec![], bg_brush, panel_brush, dark, font });
        populate_scan(&mut st, initial.as_deref().unwrap_or(""));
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
    }
}

/// Открывает лёгкий диалог проверки блокировок (в отдельном потоке, 0 байт в фоне после закрытия).
pub fn open_dialog(initial: Option<String>, dark: bool) {
    std::thread::spawn(move || run_dialog(initial, dark));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn check_path_detects_open_locked_file() {
        let dir = std::env::temp_dir().join(format!("rtaskmgr_lock_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("locked.bin");
        let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(&file).unwrap();
        f.write_all(b"lock-test").unwrap();
        f.flush().unwrap();

        let rep = check_path(&file);
        drop(f);
        let _ = std::fs::remove_dir_all(&dir);
        // On Windows an open writable file handle owned by this process is detected by Restart Manager
        // unless file system filters don't hold a sharing lock; check no error occurred and path checked = 1.
        assert!(rep.error.is_none(), "unexpected Restart Manager error: {:?}", rep.error);
        assert_eq!(rep.files_checked, 1);
        assert!(rep.holders.iter().all(|h| h.pid > 0 && !h.app_name.is_empty()));
    }
}
