//! DebloatedXP Explorer (dxp-files): the sole Explorer and folder handler in DebloatedXP.
use crate::*;

pub(crate) fn rf_dir() -> PathBuf {
    program_files().join("DXPFiles")
}

const RF_FILES: [&str; 5] = [
    "dxp-files.exe",
    "dxp-look.exe",
    "dxp-files-elevated.exe",
    "dxp-files-shellguard.exe",
    "dxp_files_dialog.dll",
];

const RF_PROCS: [&str; 8] = [
    "dxp-files.exe",
    "dxp-look.exe",
    "dxp-files-shellguard.exe",
    "dxp-files-elevated.exe",
    "rustyfiles.exe",
    "directlook.exe",
    "rustyfiles-shellguard.exe",
    "rustyfiles-elevated.exe",
];

const RF_VERBS: [&str; 4] = [
    r"HKCU\Software\Classes\Directory\shell\open",
    r"HKCU\Software\Classes\Folder\shell\open",
    r"HKCU\Software\Classes\Folder\shell\explore",
    r"HKCU\Software\Classes\Drive\shell\open",
];

const RF_CLSID_WINE: &str = r"HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\open";
const RF_CLSID_WINE_NEW: &str = r"HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow";
const RF_CLSID_BIN: &str = r"HKCU\Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell\open";
const RF_CLSID_PC: &str = r"HKCU\Software\Classes\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell\open";
const RF_DIALOG_CLSIDS: [&str; 2] = [
    r"HKCU\Software\Classes\CLSID\{DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7}",
    r"HKCU\Software\Classes\CLSID\{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}",
];

pub(crate) fn rf_installed() -> bool {
    rf_dir().join("dxp-files.exe").is_file()
}

fn set_verb(key: &str, command: &str) -> Result<(), String> {
    let cmd_key = format!(r"{key}\command");
    run("reg", &["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", command, "/f"])?;
    run("reg", &["add", &cmd_key, "/v", "DelegateExecute", "/t", "REG_SZ", "/d", "", "/f"])
}

fn clear_if_ours(key: &str) {
    let cmd_key = format!(r"{key}\command");
    if reg_str(&cmd_key, "").is_some_and(|v| {
        let l = v.to_ascii_lowercase();
        l.contains("dxp-files") || l.contains("rustyfiles")
    }) {
        let _ = run("reg", &["delete", key, "/f"]);
    }
}

pub(crate) fn rf_install() -> Result<(), String> {
    with_payload(&RF_FILES, |d| {
        for p in RF_PROCS {
            let _ = run("taskkill", &["/f", "/im", p]);
        }
        // Remove previous unbranded install dirs so renamed binaries replace them cleanly.
        for legacy in ["rustyfiles", "rustyfiles-helper"] {
            let _ = fs::remove_dir_all(program_files().join(legacy));
        }
        fs::create_dir_all(rf_dir()).map_err(|e| e.to_string())?;
        for f in RF_FILES {
            put(&d.join(f), &rf_dir().join(f))?;
        }
        let exe = rf_dir().join("dxp-files.exe");
        let open_arg = format!("\"{}\" \"%1\"", exe.display());
        let plain = format!("\"{}\"", exe.display());
        let bin_arg = format!("\"{}\" \"shell:RecycleBinFolder\"", exe.display());
        for k in RF_VERBS {
            set_verb(k, &open_arg)?;
        }
        set_verb(RF_CLSID_WINE, &plain)?;
        set_verb(RF_CLSID_WINE_NEW, &plain)?;
        set_verb(RF_CLSID_PC, &plain)?;
        set_verb(RF_CLSID_BIN, &bin_arg)?;
        let dll = rf_dir().join("dxp_files_dialog.dll");
        let dll_str = dll.to_string_lossy();
        for clsid in RF_DIALOG_CLSIDS {
            let srv = format!(r"{clsid}\InprocServer32");
            run("reg", &["add", &srv, "/ve", "/t", "REG_SZ", "/d", &dll_str, "/f"])?;
            run("reg", &["add", &srv, "/v", "ThreadingModel", "/t", "REG_SZ", "/d", "Apartment", "/f"])?;
        }
        soft(
            t!("ярлык «DebloatedXP Explorer» в меню Пуск не создан", "Start menu shortcut 'DebloatedXP Explorer' was not created", ja: "スタート メニューのショートカット 'DebloatedXP Explorer' を作成できませんでした", pt: "O atalho 'DebloatedXP Explorer' do menu Iniciar não foi criado", zh: "开始菜单快捷方式「DebloatedXP Explorer」未创建"),
            shortcut(&start_lnk("DebloatedXP Explorer"), &exe, ""),
        );
        Ok(())
    })
}

pub(crate) fn rf_uninstall() -> Result<(), String> {
    let _ = fs::remove_file(start_lnk("DebloatedXP Explorer"));
    for k in RF_VERBS {
        clear_if_ours(k);
    }
    for k in [RF_CLSID_WINE, RF_CLSID_WINE_NEW, RF_CLSID_BIN, RF_CLSID_PC] {
        clear_if_ours(k);
    }
    for clsid in RF_DIALOG_CLSIDS {
        let srv = format!(r"{clsid}\InprocServer32");
        if reg_str(&srv, "").is_some_and(|v| {
            let l = v.to_ascii_lowercase();
            l.ends_with("dxp_files_dialog.dll") || l.ends_with("rustyfiles_dialog.dll")
        }) {
            let _ = run("reg", &["delete", clsid, "/f"]);
        }
    }
    for p in RF_PROCS {
        let _ = run("taskkill", &["/f", "/im", p]);
    }
    let _ = fs::remove_dir_all(rf_dir());
    let _ = fs::remove_dir_all(program_files().join("DXPFilesHelper"));
    Ok(())
}
