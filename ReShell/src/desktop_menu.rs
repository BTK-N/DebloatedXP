//! Custom rust-explorer-style desktop right-click menu on Windows Explorer's desktop (with Refresh at the top).
#![allow(unsafe_op_in_unsafe_fn)]
use crate::menu;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicI32, AtomicIsize, AtomicU8, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::ScreenToClient,
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory},
        LibraryLoader::GetModuleHandleW,
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx},
        Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        Threading::{AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE},
    },
    UI::{
        Controls::{LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_EDITLABELW, LVM_GETITEMSTATE, LVM_GETITEMTEXTW, LVM_SETITEMSTATE},
        Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, SetFocus, VK_CONTROL, VK_DELETE, VK_F10, VK_MENU, VK_RETURN, VK_SHIFT},
        Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::*,
    },
};
use winrust_common::t;

const WM_SHOW_MENU: u32 = WM_APP + 1;
const WM_SHOW_ICON_MENU: u32 = WM_APP + 2;
const LVM_HITTEST: u32 = 0x1012;
const LVM_GETEXTENDEDLISTVIEWSTYLE: u32 = 0x1037;
const LVS_AUTOARRANGE_STYLE: u32 = 0x0100;
const LVS_EX_SNAPTOGRID_STYLE: u32 = 0x0008_0000;

static HOOK: AtomicIsize = AtomicIsize::new(0);
static OWNER: AtomicIsize = AtomicIsize::new(0);
static SWALLOW_MODE: AtomicU8 = AtomicU8::new(0); // 0 = none, 1 = empty desktop, 2 = desktop icon
static SWALLOW_ITEM: AtomicI32 = AtomicI32::new(-1);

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

unsafe fn with_lv_remote<R>(lv: HWND, bytes: usize, f: impl FnOnce(HANDLE, *mut std::ffi::c_void) -> R) -> Option<R> {
    let mut pid = 0u32;
    GetWindowThreadProcessId(lv, &mut pid);
    if pid == 0 {
        return None;
    }
    let proc = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE, 0, pid);
    if proc.is_null() {
        return None;
    }
    let mem = VirtualAllocEx(proc, std::ptr::null(), bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    let out = if mem.is_null() { None } else { Some(f(proc, mem)) };
    if !mem.is_null() {
        VirtualFreeEx(proc, mem, 0, MEM_RELEASE);
    }
    CloseHandle(proc);
    out
}

/// Returns the clicked SysListView32 item index, or `-1` when `pt` lands on empty desktop space.
unsafe fn hit_desktop_listview(lv: HWND, pt: POINT) -> i32 {
    let mut client = pt;
    ScreenToClient(lv, &mut client);
    with_lv_remote(lv, size_of::<LvHitTestInfo>(), |proc, mem| {
        let info = LvHitTestInfo { pt: client, flags: 0, item: -1, sub_item: 0, group: 0 };
        if WriteProcessMemory(proc, mem, &info as *const _ as *const _, size_of::<LvHitTestInfo>(), std::ptr::null_mut()) != 0 {
            let mut res = 0usize;
            if SendMessageTimeoutW(lv, LVM_HITTEST, 0, mem as LPARAM, SMTO_ABORTIFHUNG, 150, &mut res) != 0 {
                let mut out: LvHitTestInfo = std::mem::zeroed();
                if ReadProcessMemory(proc, mem, &mut out as *mut _ as *mut _, size_of::<LvHitTestInfo>(), std::ptr::null_mut()) != 0 {
                    return out.item;
                }
            }
        }
        -1
    })
    .unwrap_or(-1)
}

unsafe fn select_lv_item(lv: HWND, item: i32) {
    let mut st = 0usize;
    let _ = SendMessageTimeoutW(lv, LVM_GETITEMSTATE, item as usize, LVIS_SELECTED as LPARAM, SMTO_ABORTIFHUNG, 150, &mut st);
    let already_selected = (st as u32 & LVIS_SELECTED) != 0;
    with_lv_remote(lv, size_of::<LVITEMW>(), |proc, mem| {
        let write_state = |target: i32, state: u32, mask: u32| {
            let lvi = LVITEMW { state, stateMask: mask, ..Default::default() };
            if WriteProcessMemory(proc, mem, &lvi as *const _ as *const _, size_of::<LVITEMW>(), std::ptr::null_mut()) != 0 {
                let mut res = 0usize;
                let _ = SendMessageTimeoutW(lv, LVM_SETITEMSTATE, target as usize, mem as LPARAM, SMTO_ABORTIFHUNG, 150, &mut res);
            }
        };
        if !already_selected {
            write_state(-1, 0, LVIS_SELECTED | LVIS_FOCUSED);
        }
        write_state(item, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    });
}

unsafe fn lv_item_text(lv: HWND, item: i32) -> Option<String> {
    const MAX_CHARS: usize = 260;
    let lvi_sz = size_of::<LVITEMW>();
    with_lv_remote(lv, lvi_sz + MAX_CHARS * 2, |proc, mem| {
        let remote_buf = (mem as usize + lvi_sz) as *mut u16;
        let lvi = LVITEMW { iSubItem: 0, cchTextMax: MAX_CHARS as i32, pszText: remote_buf, ..Default::default() };
        if WriteProcessMemory(proc, mem, &lvi as *const _ as *const _, lvi_sz, std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut len = 0usize;
        if SendMessageTimeoutW(lv, LVM_GETITEMTEXTW, item as usize, mem as LPARAM, SMTO_ABORTIFHUNG, 150, &mut len) == 0 {
            return None;
        }
        let take = len.min(MAX_CHARS - 1);
        let mut buf = vec![0u16; take + 1];
        if ReadProcessMemory(proc, remote_buf as *const _, buf.as_mut_ptr().cast(), take * 2, std::ptr::null_mut()) == 0 {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(take);
        Some(String::from_utf16_lossy(&buf[..n]))
    })
    .flatten()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DesktopHit {
    Outside,
    Empty,
    Icon(i32),
}

pub(crate) fn is_desktop_host_class(cls: &str, same_root_or_parent: bool) -> bool {
    same_root_or_parent && matches!(cls, "WorkerW" | "DxpWallpaperHost" | "QuietWallProductionHost")
}

unsafe fn desktop_hit(pt: POINT) -> DesktopHit {
    let Some((host, dv, lv)) = desktop_hwnds() else { return DesktopHit::Outside };
    let target = WindowFromPoint(pt);
    if target.is_null() {
        return DesktopHit::Outside;
    }
    if target == lv && IsWindowVisible(lv) != 0 {
        let item = hit_desktop_listview(lv, pt);
        return if item >= 0 { DesktopHit::Icon(item) } else { DesktopHit::Empty };
    }
    if target == dv || target == host {
        return DesktopHit::Empty;
    }
    let cls = class_name(target);
    let root = GetAncestor(target, GA_ROOT);
    let attached = GetParent(target) == host || root == host || cls == "WorkerW";
    if is_desktop_host_class(&cls, attached) { DesktopHit::Empty } else { DesktopHit::Outside }
}

unsafe extern "system" fn mouse_hook(n: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if n >= 0 {
        let m = &*(lp as *const MSLLHOOKSTRUCT);
        if wp == WM_RBUTTONDOWN as usize {
            match unsafe { desktop_hit(m.pt) } {
                DesktopHit::Empty => {
                    SWALLOW_MODE.store(1, Relaxed);
                    return 1;
                }
                DesktopHit::Icon(item) => {
                    SWALLOW_ITEM.store(item, Relaxed);
                    SWALLOW_MODE.store(2, Relaxed);
                    return 1;
                }
                DesktopHit::Outside => {
                    SWALLOW_MODE.store(0, Relaxed);
                }
            }
        }
        if wp == WM_RBUTTONUP as usize {
            let mode = SWALLOW_MODE.swap(0, Relaxed);
            if mode != 0 {
                let owner = OWNER.load(Relaxed) as HWND;
                if !owner.is_null() {
                    if mode == 2 {
                        PostMessageW(owner, WM_SHOW_ICON_MENU, SWALLOW_ITEM.load(Relaxed) as usize, 0);
                    } else {
                        PostMessageW(owner, WM_SHOW_MENU, 0, 0);
                    }
                }
                return 1;
            }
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
        5 => { std::thread::spawn(move || unsafe { shell_verb(&dir, "properties") }); }
        _ => {}
    }
}

fn public_desktop_dir() -> PathBuf {
    env::var_os("PUBLIC").map(|p| PathBuf::from(p).join("Desktop")).unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\Desktop"))
}

fn resolve_in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    for d in dirs {
        for cand in [d.join(name), d.join(format!("{name}.lnk")), d.join(format!("{name}.url"))] {
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    // Hidden known file extensions: match unique stem case-insensitively across Desktop folders.
    let mut stem_match = None;
    for d in dirs {
        let Ok(rd) = fs::read_dir(d) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case(name)) {
                if stem_match.is_some() {
                    return None;
                }
                stem_match = Some(p);
            }
        }
    }
    stem_match
}

fn is_runnable(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "exe" | "lnk" | "bat" | "cmd" | "msi" | "ps1"))
}

unsafe fn focus_lv(host: HWND, lv: HWND) {
    let target = if !lv.is_null() { lv } else { host };
    let root = GetAncestor(target, GA_ROOT);
    let fg_wnd = if !root.is_null() { root } else { target };
    let me = GetCurrentThreadId();
    let tid = GetWindowThreadProcessId(fg_wnd, std::ptr::null_mut());
    if tid != 0 && tid != me {
        AttachThreadInput(me, tid, 1);
    }
    SetForegroundWindow(fg_wnd);
    SetFocus(target);
    if tid != 0 && tid != me {
        AttachThreadInput(me, tid, 0);
    }
}

unsafe fn send_chord(keys: &[u16]) {
    let mut seq = Vec::with_capacity(keys.len() * 2);
    for &vk in keys {
        seq.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: 0, time: 0, dwExtraInfo: 0 } } });
    }
    for &vk in keys.iter().rev() {
        seq.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: KEYEVENTF_KEYUP, time: 0, dwExtraInfo: 0 } } });
    }
    SendInput(seq.len() as u32, seq.as_ptr(), size_of::<INPUT>() as i32);
}

unsafe fn copy_text(s: &str) {
    if OpenClipboard(std::ptr::null_mut()) == 0 {
        return;
    }
    let _ = EmptyClipboard();
    let wide = w(s);
    let bytes = wide.len() * 2;
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if !hmem.is_null() {
        let dst = GlobalLock(hmem) as *mut u16;
        if !dst.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            GlobalUnlock(hmem);
            SetClipboardData(13 /* CF_UNICODETEXT */, hmem);
        }
    }
    CloseClipboard();
}

unsafe fn shell_verb(p: &Path, verb: &str) {
    let (f, v) = (w(&p.to_string_lossy()), w(verb));
    let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = 0x0C; // SEE_MASK_INVOKEIDLIST
    sei.lpVerb = v.as_ptr();
    sei.lpFile = f.as_ptr();
    sei.nShow = SW_SHOW;
    ShellExecuteExW(&mut sei);
}

unsafe fn show_icon_menu(owner: HWND, item: i32) {
    let Some((host, _dv, lv)) = desktop_hwnds() else { return };
    if lv.is_null() {
        return;
    }
    select_lv_item(lv, item);
    let name = lv_item_text(lv, item).unwrap_or_default();
    let resolved = resolve_in_dirs(&name, &[desktop_dir(), public_desktop_dir()]);

    let m = CreatePopupMenu();
    menu::item(m, 101, "\u{E8E5}", t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开"), false);
    if resolved.as_deref().is_some_and(is_runnable) {
        menu::item(m, 102, "\u{E7EF}", t!("Запуск от имени администратора", "Run as administrator", ja: "管理者として実行", pt: "Executar como administrador", zh: "以管理员身份运行"), false);
    }
    if resolved.is_some() && winrust_common::file_manager().is_some() {
        menu::item(m, 103, "\u{E838}", t!("Показать в DebloatedXP Files", "Show in DebloatedXP Files", ja: "DebloatedXP Files で表示", pt: "Mostrar no DebloatedXP Files", zh: "在 DebloatedXP Files 中显示"), false);
    }
    menu::sep(m);
    menu::item(m, 104, "\u{E8C6}", t!("Вырезать", "Cut", ja: "切り取り", pt: "Recortar", zh: "剪切"), false);
    menu::item(m, 105, "\u{E8C8}", t!("Копировать", "Copy", ja: "コピー", pt: "Copiar", zh: "复制"), false);
    if resolved.is_some() {
        menu::item(m, 106, "\u{E71B}", t!("Копировать как путь", "Copy as path", ja: "パスのコピー", pt: "Copiar como caminho", zh: "复制文件地址"), false);
    }
    menu::sep(m);
    menu::item(m, 107, "\u{E8AC}", t!("Переименовать", "Rename", ja: "名前の変更", pt: "Renomear", zh: "重命名"), false);
    menu::item(m, 108, "\u{E74D}", t!("Удалить", "Delete", ja: "削除", pt: "Excluir", zh: "删除"), false);
    menu::sep(m);
    menu::item(m, 109, "\u{E946}", t!("Свойства", "Properties", ja: "プロパティ", pt: "Propriedades", zh: "属性"), false);
    menu::item(m, 110, "\u{E712}", t!("Другие параметры (Windows)", "More options (Windows)", ja: "その他のオプション (Windows)", pt: "Mais opções (Windows)", zh: "显示更多选项 (Windows)"), false);

    SetForegroundWindow(owner);
    let id = menu::track(owner, m);
    PostMessageW(owner, WM_NULL, 0, 0);

    match id {
        101 => {
            focus_lv(host, lv);
            send_chord(&[VK_RETURN]);
        }
        102 => {
            if let Some(p) = resolved {
                std::thread::spawn(move || shell_verb(&p, "runas"));
            }
        }
        103 => {
            if let Some(p) = resolved {
                winrust_common::reveal(&p.to_string_lossy());
            }
        }
        104 => {
            focus_lv(host, lv);
            send_chord(&[VK_CONTROL, b'X' as u16]);
        }
        105 => {
            focus_lv(host, lv);
            send_chord(&[VK_CONTROL, b'C' as u16]);
        }
        106 => {
            if let Some(p) = resolved {
                copy_text(&format!("\"{}\"", p.display()));
            }
        }
        107 => {
            focus_lv(host, lv);
            let mut res = 0usize;
            let _ = SendMessageTimeoutW(lv, LVM_EDITLABELW, item as usize, 0, SMTO_ABORTIFHUNG, 150, &mut res);
        }
        108 => {
            focus_lv(host, lv);
            send_chord(&[VK_DELETE]);
        }
        109 => {
            if let Some(p) = resolved {
                std::thread::spawn(move || shell_verb(&p, "properties"));
            } else {
                focus_lv(host, lv);
                send_chord(&[VK_MENU, VK_RETURN]);
            }
        }
        110 => {
            focus_lv(host, lv);
            send_chord(&[VK_SHIFT, VK_F10]);
        }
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
        WM_SHOW_ICON_MENU => {
            show_icon_menu(h, wp as i32);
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
    use super::{is_desktop_host_class, is_runnable, resolve_in_dirs};
    use std::{fs, path::Path, time::{SystemTime, UNIX_EPOCH}};

    #[test]
    fn recognizes_desktop_host_windows() {
        assert!(is_desktop_host_class("DxpWallpaperHost", true));
        assert!(is_desktop_host_class("QuietWallProductionHost", true));
        assert!(is_desktop_host_class("WorkerW", true));
        assert!(!is_desktop_host_class("DxpWallpaperHost", false));
        assert!(!is_desktop_host_class("Chrome_WidgetWin_1", true));
    }

    #[test]
    fn resolves_desktop_items_and_runnables() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("reshell-desk-test-{stamp}"));
        fs::create_dir_all(&d).unwrap();
        let lnk = d.join("My App.lnk");
        let txt = d.join("readme.txt");
        fs::write(&lnk, b"").unwrap();
        fs::write(&txt, b"").unwrap();

        let dirs = [d.clone()];
        assert_eq!(resolve_in_dirs("My App", &dirs).as_deref(), Some(lnk.as_path()));
        assert_eq!(resolve_in_dirs("readme", &dirs).as_deref(), Some(txt.as_path()));
        assert_eq!(resolve_in_dirs("missing", &dirs), None);
        assert!(is_runnable(Path::new("C:\\app.EXE")));
        assert!(is_runnable(&lnk));
        assert!(!is_runnable(&txt));

        let _ = fs::remove_dir_all(&d);
    }
}
