//! DebloatedXP Wallpaper: zero-copy native D3D11 + Media Foundation live wallpaper engine.
use crate::*;

pub(crate) fn lw_dir() -> PathBuf {
    program_files().join("DXPWallpaper")
}

const LW_FILES: [&str; 2] = ["dxp-wallpaper.exe", "dxp-wallpaper-runtime.exe"];
const LW_PROCS: [&str; 4] = [
    "dxp-wallpaper.exe",
    "dxp-wallpaper-runtime.exe",
    "LiteWallpaper.exe",
    "LiteWallpaperRuntime.exe",
];
const LW_LNK: &str = "DebloatedXP Wallpaper";
const LW_TASK: &str = "DebloatedXP Wallpaper";

pub(crate) fn lw_installed() -> bool {
    LW_FILES.iter().all(|f| lw_dir().join(f).is_file())
}

pub(crate) fn lw_install() -> Result<(), String> {
    with_payload(&LW_FILES, |d| {
        for f in LW_PROCS {
            let _ = run("taskkill", &["/f", "/im", f]);
        }
        let _ = fs::remove_dir_all(program_files().join("LiteWallpaper"));
        fs::create_dir_all(lw_dir()).map_err(|e| e.to_string())?;
        for f in LW_FILES {
            put(&d.join(f), &lw_dir().join(f))?;
        }
        let ui_exe = lw_dir().join("dxp-wallpaper.exe");
        let rt_exe = lw_dir().join("dxp-wallpaper-runtime.exe");
        if run("reg", &["query", r"HKCU\Software\DebloatedXP", "/v", "AutoColorFromWallpaper"]).is_err() {
            let _ = run("reg", &["add", r"HKCU\Software\DebloatedXP", "/v", "AutoColorFromWallpaper", "/t", "REG_DWORD", "/d", "1", "/f"]);
            let _ = run("reg", &["add", r"HKCU\Control Panel\Desktop", "/v", "AutoColorization", "/t", "REG_DWORD", "/d", "1", "/f"]);
        }
        // Clean legacy startup entries/tasks and register the DebloatedXP Wallpaper logon task.
        let _ = run("schtasks", &["/delete", "/tn", "Lite Wallpaper Startup", "/f"]);
        for name in ["Lite Wallpaper", "LiteWallpaper", "QuietWall"] {
            let _ = run("reg", &["delete", RUN_KEY, "/v", name, "/f"]);
        }
        if !logon_task_args(LW_TASK, &rt_exe, "--autostart") {
            let cmd = format!("\"{}\" --autostart", rt_exe.display());
            soft("dxp-wallpaper autostart", run("reg", &["add", RUN_KEY, "/v", LW_TASK, "/t", "REG_SZ", "/d", &cmd, "/f"]));
        }
        winrust_common::startup_ms::heal_own_run_approvals();
        let _ = winrust_common::launch::program_args(&rt_exe.to_string_lossy(), "--autostart");
        soft(
            t!("ярлык «DebloatedXP Wallpaper» в меню Пуск не создан", "Start menu shortcut 'DebloatedXP Wallpaper' was not created", ja: "スタート メニューのショートカット 'DebloatedXP Wallpaper' を作成できませんでした", pt: "O atalho 'DebloatedXP Wallpaper' do menu Iniciar não foi criado", zh: "开始菜单快捷方式「DebloatedXP Wallpaper」未创建"),
            shortcut(&start_lnk(LW_LNK), &ui_exe, ""),
        );
        Ok(())
    })
}

pub(crate) fn lw_uninstall() -> Result<(), String> {
    let _ = fs::remove_file(start_lnk(LW_LNK));
    let _ = run("schtasks", &["/delete", "/tn", LW_TASK, "/f"]);
    let _ = run("schtasks", &["/delete", "/tn", "Lite Wallpaper Startup", "/f"]);
    for name in [LW_TASK, "Lite Wallpaper", "LiteWallpaper", "QuietWall"] {
        let _ = run("reg", &["delete", RUN_KEY, "/v", name, "/f"]);
    }
    for f in LW_PROCS {
        let _ = run("taskkill", &["/f", "/im", f]);
    }
    let _ = fs::remove_dir_all(lw_dir());
    Ok(())
}
