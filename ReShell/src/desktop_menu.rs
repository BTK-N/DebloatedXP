//! Custom rust-explorer-style desktop right-click menu on Windows Explorer's desktop (with Refresh at the top).
#![allow(unsafe_op_in_unsafe_fn)]
use crate::menu;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::ScreenToClient,
    System::{
        Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory},
        LibraryLoader::GetModuleHandleW,
        Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx},
        Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        Threading::{OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE},
    },
    UI::{
        Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::*,
    },
};
use winrust_common::t;

const WM_SHOW_MENU: u32 = WM_APP + 1;
const LVM_HITTEST: u32 = 0x1012;
const LVM_GETEXTENDEDLISTVIEWSTYLE: u32 = 0x1037;
const LVS_AUTOARRANGE_STYLE: u32 = 0x0100;
const LVS_EX_SNAPTOGRID_STYLE: u32 = 0x0008_0000;

static HOOK: AtomicIsize = AtomicIsize::new(0);
static OWNER: AtomicIsize = AtomicIsize::new(0);
static SWALLOW_RBUTTON: AtomicBool = AtomicBool::new(false);

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn class_name(h: HWND) -> String {
    if h.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n as usize])
}

/// Finds Explorer's desktop (host_shell, SHELLDLL_DefView, SysListView32).
fn desktop_hwnds() -> Option<(HWND, HWND, HWND)> {
    unsafe {
        let shell = GetShellWindow();
        if !shell.is_null() {
            let dv = FindWindowExW(shell, std::ptr::null_mut(), w("SHELLDLL_DefView").as_ptr(), std::ptr::null());
            if !dv.is_null() {
                let lv = FindWindowExW(dv, std::ptr::null_mut(), w("SysListView32").as_ptr(), std::ptr::null());
                return Some((shell, dv, lv));
            }
        }
        struct Found(HWND, HWND, HWND);
        unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> i32 {
            let dv = FindWindowExW(h, std::ptr::null_mut(), w("SHELLDLL_DefView").as_ptr(), std::ptr::null());
            if !dv.is_null() {
                let lv = FindWindowExW(dv, std::ptr::null_mut(), w("SysListView32").as_ptr(), std::ptr::null());
                *(lp as *mut Found) = Found(h, dv, lv);
                return 0;
            }
            1
        }
        let mut f = Found(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        EnumWindows(Some(cb), &mut f as *mut _ as LPARAM);
        (!f.1.is_null()).then_some((f.0, f.1, f.2))
    }
}

#[repr(C)]
struct LvHitTestInfo {
    pt: POINT,
    flags: u32,
    item: i32,
    sub_item: i32,
    group: i32,
}

/// True if screen `pt` is inside Explorer's SysListView32 and NOT on an icon.
unsafe fn hit_desktop_empty_listview(lv: HWND, pt: POINT) -> bool {
    let mut client = pt;
    ScreenToClient(lv, &mut client);
    let mut pid = 0u32;
    GetWindowThreadProcessId(lv, &mut pid);
    if pid == 0 {
        return false;
    }
    let proc = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE, 0, pid);
    if proc.is_null() {
        return false;
    }
    let mem = VirtualAllocEx(proc, std::ptr::null(), size_of::<LvHitTestInfo>(), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    let mut empty = false;
    if !mem.is_null() {
        let info = LvHitTestInfo { pt: client, flags: 0, item: -1, sub_item: 0, group: 0 };
        if WriteProcessMemory(proc, mem, &info as *const _ as *const _, size_of::<LvHitTestInfo>(), std::ptr::null_mut()) != 0 {
            let mut res = 0usize;
            if SendMessageTimeoutW(lv, LVM_HITTEST, 0, mem as LPARAM, SMTO_ABORTIFHUNG, 150, &mut res) != 0 {
                let mut out: LvHitTestInfo = std::mem::zeroed();
                if ReadProcessMemory(proc, mem, &mut out as *mut _ as *mut _, size_of::<LvHitTestInfo>(), std::ptr::null_mut()) != 0 {
                    empty = out.item < 0;
                }
            }
        }
        VirtualFreeEx(proc, mem, 0, MEM_RELEASE);
    }
    CloseHandle(proc);
    empty
}

pub(crate) fn is_desktop_host_class(cls: &str, same_root_or_parent: bool) -> bool {
    same_root_or_parent && matches!(cls, "WorkerW" | "DxpWallpaperHost" | "QuietWallProductionHost")
}

unsafe fn is_empty_desktop(pt: POINT) -> bool {
    let Some((host, dv, lv)) = desktop_hwnds() else { return false };
    let target = WindowFromPoint(pt);
    if target.is_null() {
        return false;
    }
    if target == lv && IsWindowVisible(lv) != 0 {
        return hit_desktop_empty_listview(lv, pt);
    }
    if target == dv || target == host {
        return true;
    }
    let cls = class_name(target);
    let root = GetAncestor(target, GA_ROOT);
    let attached = GetParent(target) == host || root == host || cls == "WorkerW";
    is_desktop_host_class(&cls, attached)
}

unsafe extern "system" fn mouse_hook(n: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if n >= 0 {
        let m = &*(lp as *const MSLLHOOKSTRUCT);
        if wp == WM_RBUTTONDOWN as usize && unsafe { is_empty_desktop(m.pt) } {
            SWALLOW_RBUTTON.store(true, Relaxed);
            return 1;
        }
        if wp == WM_RBUTTONUP as usize && SWALLOW_RBUTTON.swap(false, Relaxed) {
            let owner = OWNER.load(Relaxed) as HWND;
            if !owner.is_null() {
                PostMessageW(owner, WM_SHOW_MENU, 0, 0);
            }
            return 1;
        }
    }
    CallNextHookEx(HOOK.load(Relaxed) as _, n, wp, lp)
}

fn desktop_dir() -> PathBuf {
    env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Desktop"))
        .unwrap_or_else(|| PathBuf::from(r"C:\"))
}

fn icons_hidden(lv: HWND) -> bool {
    if !lv.is_null() {
        return unsafe { IsWindowVisible(lv) } == 0;
    }
    let key = w(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
    let name = w("HideIcons");
    let mut val = 0u32;
    let mut len = size_of::<u32>() as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut val as *mut _ as *mut _, &mut len) };
    r == 0 && val != 0
}

fn wt() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join(r"Microsoft\WindowsApps\wt.exe")).filter(|p| p.symlink_metadata().is_ok())
}

fn code() -> Option<PathBuf> {
    [("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"), ("ProgramFiles", r"Microsoft VS Code\Code.exe")]
        .into_iter()
        .find_map(|(v, sub)| Some(PathBuf::from(env::var_os(v)?).join(sub)).filter(|p| p.is_file()))
}

fn wiztree() -> Option<PathBuf> {
    env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"wiztree\wiztree.exe")).filter(|p| p.is_file())
}

fn open_cmd(dir: &Path) {
    use std::os::windows::process::CommandExt;
    let comspec = env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
    // CREATE_NEW_CONSOLE (0x10): reshell calls FreeConsole(), so cmd needs its own console window.
    let _ = Command::new(comspec).args(["/K", "cd", "/d", &dir.to_string_lossy()]).creation_flags(0x0000_0010).spawn();
}

fn open_admin(dir: &Path, ps: bool) {
    let (file, args) = if ps {
        ("powershell.exe".to_string(), format!("-NoExit -Command Set-Location -LiteralPath '{}'", dir.display().to_string().replace('\'', "''")))
    } else {
        (env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into()), format!("/K cd /d \"{}\"", dir.display()))
    };
    let (f, a, cwd, verb) = (w(&file), w(&args), w(&dir.to_string_lossy()), w("runas"));
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.lpVerb = verb.as_ptr();
    sei.lpFile = f.as_ptr();
    sei.lpParameters = a.as_ptr();
    sei.lpDirectory = cwd.as_ptr();
    sei.nShow = SW_SHOWNORMAL;
    unsafe { ShellExecuteExW(&mut sei) };
}

fn new_entry(dir: &Path, base: &str, folder: bool) {
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !folder => (s.to_string(), format!(".{e}")),
        _ => (base.to_string(), String::new()),
    };
    if let Some(p) = (1..).map(|n| dir.join(if n == 1 { base.to_string() } else { format!("{stem} ({n}){ext}") })).find(|p| !p.exists()) {
        let _ = if folder { fs::create_dir(&p) } else { fs::File::create(&p).map(drop) };
    }
}

fn properties(dir: &Path) {
    let (f, v) = (w(&dir.to_string_lossy()), w("properties"));
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = 0x0C; // SEE_MASK_INVOKEIDLIST
    sei.lpVerb = v.as_ptr();
    sei.lpFile = f.as_ptr();
    sei.nShow = SW_SHOW;
    unsafe { ShellExecuteExW(&mut sei) };
}

fn refresh_desktop(dv: HWND) {
    unsafe {
        if !dv.is_null() {
            PostMessageW(dv, WM_COMMAND, 0x7103, 0);
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
    }
}

fn auto_arrange_on(lv: HWND) -> bool {
    !lv.is_null() && unsafe { GetWindowLongW(lv, GWL_STYLE) as u32 & LVS_AUTOARRANGE_STYLE != 0 }
}

fn snap_grid_on(lv: HWND) -> bool {
    !lv.is_null() && unsafe { SendMessageW(lv, LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0) as u32 & LVS_EX_SNAPTOGRID_STYLE != 0 }
}

fn icon_size_tier(lv: HWND) -> u8 {
    if lv.is_null() {
        return 1;
    }
    let sp = unsafe { SendMessageW(lv, 0x1033 /*LVM_GETITEMSPACING*/, 0, 0) } as u32;
    let cx = sp & 0xFFFF;
    if cx >= 180 { 0 } else if cx < 100 { 2 } else { 1 }
}

unsafe fn show_menu(owner: HWND) {
    let (_, dv, lv) = desktop_hwnds().unwrap_or((std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()));
    let m = CreatePopupMenu();
    // Refresh moved up to the top
    menu::item(m, 4, "\u{E72C}", t!("Обновить", "Refresh", ja: "最新の情報に更新", pt: "Atualizar", zh: "刷新"), false);
    menu::sep(m);

    let tier = icon_size_tier(lv);
    let view = CreatePopupMenu();
    menu::item(view, 40, "\u{E8A9}", t!("Крупные значки", "Large icons", ja: "大きいアイコン", pt: "Ícones grandes", zh: "大图标"), tier == 0);
    menu::item(view, 41, "\u{E8A9}", t!("Обычные значки", "Medium icons", ja: "中アイコン", pt: "Ícones médios", zh: "中等图标"), tier == 1);
    menu::item(view, 42, "\u{E8A9}", t!("Мелкие значки", "Small icons", ja: "小さいアイコン", pt: "Ícones pequenos", zh: "小图标"), tier == 2);
    menu::sep(view);
    menu::item(view, 43, "\u{E80A}", t!("Автоупорядочивание значков", "Auto arrange icons", ja: "アイコンの自動整列", pt: "Organizar ícones automaticamente", zh: "自动排列图标"), auto_arrange_on(lv));
    menu::item(view, 11, "\u{F0E2}", t!("Выровнять значки по сетке", "Align icons to grid", ja: "アイコンを等間隔に整列", pt: "Alinhar ícones à grade", zh: "将图标与网格对齐"), snap_grid_on(lv));
    menu::sep(view);
    menu::item(view, 7, "\u{E7B3}", t!("Отображать значки рабочего стола", "Show desktop icons", ja: "デスクトップ アイコンの表示", pt: "Mostrar ícones da área de trabalho", zh: "显示桌面图标"), !icons_hidden(lv));
    menu::submenu(m, "\u{E8A9}", t!("Вид", "View", ja: "表示", pt: "Exibir", zh: "查看"), view);

    let sort = CreatePopupMenu();
    menu::item(sort, 8, "\u{E8D2}", t!("Имя", "Name", ja: "名前", pt: "Nome", zh: "名称"), false);
    menu::item(sort, 10, "\u{E9D9}", t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小"), false);
    menu::item(sort, 12, "\u{E8B7}", t!("Тип элемента", "Item type", ja: "項目の種類", pt: "Tipo de item", zh: "项目类型"), false);
    menu::item(sort, 9, "\u{E787}", t!("Дата изменения", "Date modified", ja: "更新日時", pt: "Data de modificação", zh: "修改日期"), false);
    menu::submenu(m, "\u{E8CB}", t!("Сортировка", "Sort by", ja: "並べ替え", pt: "Classificar por", zh: "排序方式"), sort);
    menu::sep(m);
    menu::item(m, 1, "\u{E8F4}", t!("Новая папка", "New folder", ja: "新しいフォルダー", pt: "Nova pasta", zh: "新建文件夹"), false);
    menu::item(m, 2, "\u{E8A5}", t!("Новый текстовый файл", "New text file", ja: "新しいテキスト ドキュメント", pt: "Novo arquivo de texto", zh: "新建文本文件"), false);
    menu::item(m, 3, "\u{E77F}", t!("Вставить", "Paste", ja: "貼り付け", pt: "Colar", zh: "粘贴"), false);
    menu::item(m, 17, "\u{E756}", t!("Открыть командную строку здесь", "Open cmd here", ja: "ここでコマンド プロンプトを開く", pt: "Abrir cmd aqui", zh: "在此处打开命令提示符"), false);
    menu::item(m, 33, "\u{E7EF}", t!("Открыть cmd от имени администратора", "Open cmd as administrator", ja: "管理者としてコマンド プロンプトを開く", pt: "Abrir cmd como administrador", zh: "以管理员身份打开命令提示符"), false);
    menu::item(m, 34, "\u{E7EF}", t!("Открыть PowerShell от имени администратора", "Open PowerShell as administrator", ja: "管理者として PowerShell を開く", pt: "Abrir PowerShell como administrador", zh: "以管理员身份打开 PowerShell"), false);
    if wt().is_some() {
        menu::item(m, 18, "\u{E756}", t!("Открыть в Терминале", "Open in Terminal", ja: "ターミナルで開く", pt: "Abrir no Terminal", zh: "在终端中打开"), false);
    }
    if code().is_some() {
        menu::item(m, 19, "\u{E943}", t!("Открыть в VS Code", "Open in VS Code", ja: "VS Code で開く", pt: "Abrir no VS Code", zh: "在 VS Code 中打开"), false);
    }
    menu::sep(m);
    menu::item(m, 35, "\u{E7F4}", t!("Параметры экрана", "Display settings", ja: "ディスプレイ設定", pt: "Configurações de exibição", zh: "显示设置"), false);
    menu::item(m, 36, "\u{E771}", t!("Персонализация", "Personalize", ja: "個人用設定", pt: "Personalizar", zh: "个性化"), false);
    if wiztree().is_some() {
        menu::sep(m);
        menu::item(m, 6, "\u{EDA2}", t!("Занятое место (DebloatedXP Disk)", "Disk usage (DebloatedXP Disk)", ja: "ディスク使用量 (DebloatedXP Disk)", pt: "Uso do disco (DebloatedXP Disk)", zh: "磁盘占用（DebloatedXP Disk）"), false);
    }
    menu::sep(m);
    menu::item(m, 5, "\u{E946}", t!("Свойства", "Properties", ja: "プロパティ", pt: "Propriedades", zh: "属性"), false);

    SetForegroundWindow(owner);
    let id = menu::track(owner, m);
    PostMessageW(owner, WM_NULL, 0, 0);

    let dir = desktop_dir();
    match id {
        4 => refresh_desktop(dv),
        1 | 2 => {
            let base = if id == 1 {
                t!("Новая папка", "New folder", ja: "新しいフォルダー", pt: "Nova pasta", zh: "新建文件夹")
            } else {
                t!("Новый текстовый документ.txt", "New text document.txt", ja: "新しいテキスト ドキュメント.txt", pt: "Novo documento de texto.txt", zh: "新建文本文档.txt")
            };
            new_entry(&dir, base, id == 1);
            refresh_desktop(dv);
        }
        3 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x701A, 0); }
        17 => open_cmd(&dir),
        33 | 34 => {
            let ps = id == 34;
            std::thread::spawn(move || open_admin(&dir, ps));
        }
        18 => {
            if let Some(exe) = wt() {
                let _ = Command::new(exe)
                    .args(["-d", "."])
                    .current_dir(&dir)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
        }
        19 => {
            if let Some(exe) = code() {
                let _ = Command::new(exe)
                    .arg(&dir)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
        }
        8 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x7602, 0); }
        9 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x7605, 0); }
        10 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x7603, 0); }
        12 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x7604, 0); }
        11 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x7074, 0); }
        43 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x7071, 0); }
        40 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x704D, 0); }
        41 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x704E, 0); }
        42 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x704F, 0); }
        7 if !dv.is_null() => { PostMessageW(dv, WM_COMMAND, 0x7402, 0); }
        35 => { std::thread::spawn(|| winrust_common::settings::open("ms-settings:display")); }
        36 => { std::thread::spawn(|| winrust_common::settings::open("ms-settings:personalization")); }
        6 => {
            if let Some(exe) = wiztree() {
                let drive: String = dir.to_string_lossy().chars().take(2).collect();
                let _ = Command::new(exe)
                    .arg(drive)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
        }
        5 => { std::thread::spawn(move || properties(&dir)); }
        _ => {}
    }
}

unsafe extern "system" fn owner_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_INITMENUPOPUP => 0,
        WM_MEASUREITEM | WM_DRAWITEM if menu::message(h, msg, lp) => 1,
        WM_SHOW_MENU => {
            show_menu(h);
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub fn init() {
    unsafe {
        let hi = GetModuleHandleW(std::ptr::null());
        let cls = w("ReShellDesktopMenuOwner");
        let wc = WNDCLASSW { lpfnWndProc: Some(owner_proc), hInstance: hi, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, cls.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), hi, std::ptr::null());
        OWNER.store(hwnd as isize, Relaxed);
        refresh_hook();
    }
}

pub fn refresh_hook() {
    unsafe {
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), GetModuleHandleW(std::ptr::null()), 0);
        if !h.is_null() {
            let old = HOOK.swap(h as isize, Relaxed);
            if old != 0 {
                UnhookWindowsHookEx(old as _);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_desktop_host_class;

    #[test]
    fn recognizes_desktop_host_windows() {
        assert!(is_desktop_host_class("DxpWallpaperHost", true));
        assert!(is_desktop_host_class("QuietWallProductionHost", true));
        assert!(is_desktop_host_class("WorkerW", true));
        assert!(!is_desktop_host_class("DxpWallpaperHost", false));
        assert!(!is_desktop_host_class("Chrome_WidgetWin_1", true));
    }
}
