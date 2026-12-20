//! wiztree, photoview, rust-settings, debloat, purge: small stand-alone tools, one exe each in its own Program Files folder.
use crate::*;

// ---------- wiztree, photoview, debloat: small stand-alone tools, one exe each in its own Program Files folder ----------

pub(crate) fn wz_dir() -> PathBuf {
    program_files().join("wiztree")
}

pub(crate) fn pv_dir() -> PathBuf {
    program_files().join("photoview")
}

pub(crate) fn st_dir() -> PathBuf {
    program_files().join("rust-settings")
}

pub(crate) fn pu_dir() -> PathBuf {
    program_files().join("purge")
}

pub(crate) fn db_dir() -> PathBuf {
    program_files().join("debloat")
}

pub(crate) fn dbl_dir() -> PathBuf {
    program_files().join("debloater")
}

pub(crate) fn dbl_install() -> Result<(), String> {
    tool_install("debloater.exe", &dbl_dir(), Some("DebloatedXP Debloater"))
}

pub(crate) fn dbl_uninstall() -> Result<(), String> {
    tool_remove("debloater.exe", &dbl_dir(), Some("DebloatedXP Debloater"));
    Ok(())
}

// ---------- Startup Apps & Microsoft Services Installer Options (all checked by default, customizable) ----------

pub(crate) static STARTUP_PICK: Mutex<Option<Vec<(winrust_common::startup_ms::StartupEntry, bool)>>> = Mutex::new(None);
pub(crate) static MS_SVC_PICK: Mutex<Option<Vec<(winrust_common::startup_ms::MsServiceState, bool)>>> = Mutex::new(None);

pub(crate) fn startup_undo_file() -> PathBuf {
    program_data().join(r"DebloatedXP\undo-startup.txt")
}

pub(crate) fn ms_svc_undo_file() -> PathBuf {
    program_data().join(r"DebloatedXP\undo-ms-services.txt")
}

pub(crate) fn ensure_startup_pick() {
    let mut g = STARTUP_PICK.lock().unwrap();
    if g.is_none() {
        let items: Vec<_> = winrust_common::startup_ms::list_all_startup()
            .into_iter()
            .map(|e| (e, true))
            .collect();
        *g = Some(items);
    }
}

pub(crate) fn ensure_ms_svc_pick() {
    let mut g = MS_SVC_PICK.lock().unwrap();
    if g.is_none() {
        let items: Vec<_> = winrust_common::startup_ms::list_ms_services()
            .into_iter()
            .map(|s| (s, true))
            .collect();
        *g = Some(items);
    }
}

pub(crate) fn startup_install() -> Result<(), String> {
    winrust_common::startup_ms::heal_own_run_approvals();
    ensure_startup_pick();
    let list = STARTUP_PICK.lock().unwrap().clone().unwrap_or_default();
    let targets: Vec<&winrust_common::startup_ms::StartupEntry> = list.iter().filter(|(_, on)| *on).map(|(e, _)| e).collect();
    let (ok, errs) = winrust_common::startup_ms::disable_startup_selection(&targets, Some(&startup_undo_file()));
    for e in errs {
        soft("disable-startup", Err(e));
    }
    if ok == 0 && targets.iter().any(|t| t.enabled) {
        return Err("Failed to disable any selected startup items".into());
    }
    Ok(())
}

pub(crate) fn startup_uninstall() -> Result<(), String> {
    winrust_common::startup_ms::restore_startup_selection(&startup_undo_file())?;
    *STARTUP_PICK.lock().unwrap() = None;
    Ok(())
}

pub(crate) fn ms_svc_install() -> Result<(), String> {
    ensure_ms_svc_pick();
    let list = MS_SVC_PICK.lock().unwrap().clone().unwrap_or_default();
    let names: Vec<&str> = list.iter().filter(|(_, on)| *on).map(|(s, _)| s.name).collect();
    let (_, errs) = winrust_common::startup_ms::disable_ms_services_selection(&names, Some(&ms_svc_undo_file()));
    for e in errs {
        soft("disable-ms-services", Err(e));
    }
    Ok(())
}

pub(crate) fn ms_svc_uninstall() -> Result<(), String> {
    winrust_common::startup_ms::restore_ms_services_selection(&ms_svc_undo_file())?;
    *MS_SVC_PICK.lock().unwrap() = None;
    Ok(())
}

/// Copies `exe` out of the payload into `dir` (an update: the running copy is killed first) and adds the Start Menu shortcut `lnk`.
pub(crate) fn tool_install(exe: &str, dir: &Path, lnk: Option<&str>) -> Result<(), String> {
    with_payload(&[exe], |d| {
        let _ = run("taskkill", &["/f", "/im", exe]);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let dst = dir.join(exe);
        put(&d.join(exe), &dst)?;
        if let Some(n) = lnk {
            soft(&tf!("ярлык «{n}» в меню Пуск не создан, поиск его не увидит", "Start menu shortcut '{n}' was not created, search will not find it", ja: "スタート メニューのショートカット '{n}' を作成できませんでした。検索で見つかりません", pt: "O atalho '{n}' do menu Iniciar não foi criado; a pesquisa não o encontrará", zh: "开始菜单快捷方式「{n}」未创建，搜索将找不到它"), shortcut(&start_lnk(n), &dst, ""));
        }
        Ok(())
    })
}

pub(crate) fn tool_remove(exe: &str, dir: &Path, lnk: Option<&str>) {
    if let Some(n) = lnk {
        let _ = fs::remove_file(start_lnk(n));
    }
    let _ = run("taskkill", &["/f", "/im", exe]);
    let _ = fs::remove_dir_all(dir);
}

pub(crate) fn st_install() -> Result<(), String> {
    tool_install("rust-settings.exe", &st_dir(), Some("DebloatedXP Settings"))
}

pub(crate) fn st_uninstall() -> Result<(), String> {
    tool_remove("rust-settings.exe", &st_dir(), Some("DebloatedXP Settings")); // also ends the night-light helper (same exe)
    // what the night-light switch left for the user: its autostart value and its setting
    let _ = run("reg", &["delete", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "WinRustNightLight", "/f"]);
    let _ = run("reg", &["delete", r"HKCU\Software\WinRust\NightLight", "/f"]);
    // right-click menu entries turned off in Settings (data "WinRust") come back; the user's own blocks stay
    let blocked = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
    if let Ok(list) = out("reg", &["query", blocked, "/f", "WinRust", "/d", "/e"]) {
        for id in list.lines().filter_map(|l| l.split_whitespace().next()).filter(|id| id.starts_with('{')) {
            let _ = run("reg", &["delete", blocked, "/v", id, "/f"]);
        }
    }
    Ok(())
}

pub(crate) fn wz_install() -> Result<(), String> {
    tool_install("wiztree.exe", &wz_dir(), Some("DebloatedXP Disk"))
}

pub(crate) fn wz_uninstall() -> Result<(), String> {
    tool_remove("wiztree.exe", &wz_dir(), Some("DebloatedXP Disk"));
    Ok(())
}

pub(crate) const PV_EXTS: [&str; 11] = ["jpg", "jpeg", "jfif", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "avif"]; // keep in step with photoview's EXTS
pub(crate) const PV_PROG: &str = "WinRustPhoto";
pub(crate) const PV_APP: &str = "DebloatedXP Photo Viewer";

/// "Open with" entry and a Default apps entry; the default itself stays the user's choice (Windows does not allow setting it from code).
pub(crate) fn pv_install() -> Result<(), String> {
    tool_install("photoview.exe", &pv_dir(), Some("Photo viewer"))?;
    let exe = pv_dir().join("photoview.exe").display().to_string().replace('\\', r"\\");
    let mut reg = format!(
        "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Classes\\{PV_PROG}]\r\n@=\"Picture\"\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Classes\\{PV_PROG}\\shell\\open\\command]\r\n@=\"\\\"{exe}\\\" \\\"%1\\\"\"\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\SOFTWARE\\WinRust\\PhotoView\\Capabilities]\r\n\"ApplicationName\"=\"{PV_APP}\"\r\n\"ApplicationDescription\"=\"Fast picture viewer\"\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\WinRust\\PhotoView\\Capabilities\\FileAssociations]\r\n"
    );
    for e in PV_EXTS {
        reg += &format!("\".{e}\"=\"{PV_PROG}\"\r\n");
    }
    reg += &format!("\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\RegisteredApplications]\r\n\"{PV_APP}\"=\"SOFTWARE\\\\WinRust\\\\PhotoView\\\\Capabilities\"\r\n");
    for e in PV_EXTS {
        reg += &format!("\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Classes\\.{e}\\OpenWithProgids]\r\n\"{PV_PROG}\"=hex(0):\r\n");
    }
    // the .reg lives in Program Files (admin-only), not %TEMP%
    let f = pv_dir().join("register.reg");
    fs::write(&f, reg).map_err(|e| format!("{}: {e}", f.display()))?;
    let r = run("reg", &["import", &f.display().to_string()]);
    let _ = fs::remove_file(&f);
    r
}

pub(crate) fn pv_uninstall() -> Result<(), String> {
    for e in PV_EXTS {
        let _ = run("reg", &["delete", &format!(r"HKLM\SOFTWARE\Classes\.{e}\OpenWithProgids"), "/v", PV_PROG, "/f"]);
    }
    for app in ["WinRust Photo Viewer", PV_APP] {
        let _ = run("reg", &["delete", r"HKLM\SOFTWARE\RegisteredApplications", "/v", app, "/f"]);
    }
    let _ = run("reg", &["delete", &format!(r"HKLM\SOFTWARE\Classes\{PV_PROG}"), "/f"]);
    let _ = run("reg", &["delete", r"HKLM\SOFTWARE\WinRust\PhotoView", "/f"]);
    tool_remove("photoview.exe", &pv_dir(), Some("Photo viewer"));
    Ok(())
}

/// Installing = applying: debloat.exe --apply writes an undo file first, uninstalling plays it back.
pub(crate) fn db_install() -> Result<(), String> {
    tool_install("debloat.exe", &db_dir(), None)?;
    out(&db_dir().join("debloat.exe").display().to_string(), &["--apply"]).map(|_| ())
}

pub(crate) fn db_uninstall() -> Result<(), String> {
    let exe = db_dir().join("debloat.exe");
    if exe.is_file() {
        out(&exe.display().to_string(), &["--undo"])?; // on failure the exe and the undo file stay, so it can be repeated
    }
    tool_remove("debloat.exe", &db_dir(), None);
    Ok(())
}

/// Installing = removing: purge.exe --apply deletes the bundled apps and telemetry tasks FOR GOOD. Uninstalling only deletes
/// purge.exe itself; there is nothing to put back. OneDrive and Edge are not part of it (`purge.exe --apply --onedrive --edge`).
pub(crate) fn pu_install() -> Result<(), String> {
    tool_install("purge.exe", &pu_dir(), None)?;
    // Windows refuses some apps on some builds (#296). What is gone is gone: a rollback would only take purge.exe away
    soft("purge", out(&pu_dir().join("purge.exe").display().to_string(), &["--apply"]).map(|_| ()));
    Ok(())
}

pub(crate) fn pu_uninstall() -> Result<(), String> {
    tool_remove("purge.exe", &pu_dir(), None);
    Ok(())
}
