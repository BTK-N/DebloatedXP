//! Shared Startup Apps (including UWP AppModel StartupTasks, Run/Run32, Startup folders, Tasks, 3rd-party services)
//! and Safe Non-Essential Microsoft Services catalog for DebloatedXP installer, Task Manager, and Debloater monitor.
use crate::{reg, svc};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

// ========================= Startup Items =========================

pub const SRC_RUN_CU: usize = 0;
pub const SRC_RUN_LM: usize = 1;
pub const SRC_RUN_LM32: usize = 2;
pub const SRC_DIR_CU: usize = 3;
pub const SRC_DIR_ALL: usize = 4;
pub const SRC_TASK: usize = 5;
pub const SRC_SERVICE: usize = 6;
pub const SRC_RUN_CU32: usize = 7;
pub const SRC_UWP: usize = 8;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const UWP_APP_DATA: &str = r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
const SVC_OFF: &str = r"HKLM\SOFTWARE\WinRust\rtaskmgr\StartupSvc";

struct RegSource {
    hklm: bool,
    run_key: Option<&'static str>,
    approved_sub: &'static str,
}

const REG_SOURCES: &[(usize, RegSource)] = &[
    (SRC_RUN_CU, RegSource { hklm: false, run_key: Some(RUN), approved_sub: "Run" }),
    (SRC_RUN_LM, RegSource { hklm: true, run_key: Some(RUN), approved_sub: "Run" }),
    (SRC_RUN_LM32, RegSource { hklm: true, run_key: Some(RUN32), approved_sub: "Run32" }),
    (SRC_DIR_CU, RegSource { hklm: false, run_key: None, approved_sub: "StartupFolder" }),
    (SRC_DIR_ALL, RegSource { hklm: true, run_key: None, approved_sub: "StartupFolder" }),
    (SRC_RUN_CU32, RegSource { hklm: false, run_key: Some(RUN32), approved_sub: "Run32" }),
];

#[derive(Clone, Debug)]
pub struct StartupEntry {
    pub name: String,
    pub display: String,
    pub command: String,
    pub source: usize,
    pub enabled: bool,
    pub extra_key: String, // full UWP registry subkey path when source == SRC_UWP
}

impl StartupEntry {
    pub fn key(&self) -> String {
        if self.source == SRC_UWP {
            format!("{}|{}|{}", self.source, self.extra_key, self.name)
        } else {
            format!("{}|{}", self.source, self.name)
        }
    }

    pub fn needs_admin(&self) -> bool {
        matches!(self.source, SRC_RUN_LM | SRC_RUN_LM32 | SRC_DIR_ALL | SRC_TASK | SRC_SERVICE)
    }

    pub fn source_kind_label(&self) -> &'static str {
        match self.source {
            SRC_RUN_CU => "Registry (HKCU Run)",
            SRC_RUN_CU32 => "Registry (HKCU 32-bit)",
            SRC_RUN_LM => "Registry (HKLM Run)",
            SRC_RUN_LM32 => "Registry (HKLM 32-bit)",
            SRC_DIR_CU => "Startup folder (User)",
            SRC_DIR_ALL => "Startup folder (All users)",
            SRC_TASK => "Scheduled Task",
            SRC_SERVICE => "Third-party Service",
            SRC_UWP => "Store / UWP App",
            _ => "Startup",
        }
    }
}

fn hive_key(hklm: bool, sub: &str) -> String {
    if hklm {
        format!(r"HKLM\{sub}")
    } else {
        reg::user_path(&format!(r"HKCU\{sub}"))
    }
}

pub fn approved_enabled(hklm: bool, approved_sub: &str, name: &str) -> bool {
    let k = hive_key(hklm, &format!(r"{APPROVED}\{approved_sub}"));
    let Some((_, bytes)) = reg::get_raw(&k, name) else { return true };
    bytes.first().copied().is_none_or(|b| b & 1 == 0)
}

pub fn approved_value(enabled: bool, filetime: u64) -> [u8; 12] {
    let mut v = [0u8; 12];
    v[0] = if enabled { 2 } else { 3 };
    if !enabled {
        v[4..].copy_from_slice(&filetime.to_le_bytes());
    }
    v
}

fn now_filetime() -> u64 {
    use windows_sys::Win32::{Foundation::FILETIME, System::SystemInformation::GetSystemTimeAsFileTime};
    let mut ft = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    unsafe { GetSystemTimeAsFileTime(&mut ft) };
    (ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64
}

fn startup_dir(hklm: bool) -> Option<PathBuf> {
    let var = if hklm { "ProgramData" } else { "APPDATA" };
    std::env::var_os(var).map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
}

fn list_uwp_startup() -> Vec<StartupEntry> {
    let base = reg::user_path(UWP_APP_DATA);
    let mut out = vec![];
    for pfn in reg::subkeys(&base) {
        let pkg_key = format!(r"{base}\{pfn}");
        for task_id in reg::subkeys(&pkg_key) {
            let task_key = format!(r"{pkg_key}\{task_id}");
            let Some(state) = reg::get_dword(&task_key, "State") else { continue };
            let app_short = pfn.split('_').next().unwrap_or(&pfn);
            let display = if task_id.eq_ignore_ascii_case("StartupTask") || task_id.to_lowercase().starts_with(&app_short.to_lowercase()) {
                app_short.to_string()
            } else {
                format!("{app_short} ({task_id})")
            };
            // State: 2 = Enabled, 4 = EnabledByPolicy; 0 = Disabled, 1 = DisabledByUser, 3 = DisabledByPolicy
            out.push(StartupEntry {
                name: task_id.clone(),
                display,
                command: format!("ms-appx://{pfn}/{task_id}"),
                source: SRC_UWP,
                enabled: state == 2 || state == 4,
                extra_key: task_key,
            });
        }
    }
    out
}

fn cmd_ok(prog: &str, args: &[&str]) -> Result<(), String> {
    let o = Command::new(prog).args(args).creation_flags(0x0800_0000).output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        let msg = format!("{} {}", String::from_utf8_lossy(&o.stdout).trim(), String::from_utf8_lossy(&o.stderr).trim());
        Err(if msg.trim().is_empty() { format!("exit {:?}", o.status.code()) } else { msg.trim().to_string() })
    }
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let rest = &xml[xml.find(&open)? + open.len()..];
    Some(&rest[..rest.find(&format!("</{tag}>"))?])
}

pub fn parse_task_xml(xml: &str) -> Option<(String, bool)> {
    let triggers = xml_tag(xml, "Triggers")?;
    if !triggers.contains("<LogonTrigger") && !triggers.contains("<BootTrigger") {
        return None;
    }
    let exec = xml_tag(xml, "Exec")?;
    let cmd = xml_unescape(xml_tag(exec, "Command")?.trim());
    let args = xml_tag(exec, "Arguments").map(|a| xml_unescape(a.trim())).unwrap_or_default();
    let quoted = if cmd.contains(' ') && !cmd.starts_with('"') { format!("\"{cmd}\"") } else { cmd };
    let enabled = !xml_tag(xml, "Settings").is_some_and(|s| s.contains("<Enabled>false</Enabled>"));
    Some((if args.is_empty() { quoted } else { format!("{quoted} {args}") }, enabled))
}

fn decode_utf(b: &[u8]) -> String {
    match b {
        [0xFF, 0xFE, rest @ ..] => {
            let u: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&u)
        }
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

pub fn is_own_task(name_or_cmd: &str) -> bool {
    let lc = name_or_cmd.to_lowercase();
    [
        "topbar", "reshell", "rs-shell", "rs-launcher", "rs-search", "rtaskmgr", "debloatedxp",
        "dxp-", "dxpfiles", "dxp_files", "dxp ", "rust-settings", "winrust", "directlook",
        "lite wallpaper", "litewallpaper", "quietwall", "rustyfiles", "wiztree", "rs-du",
        "photoview", "debloater", "debloat", "purge",
    ]
    .iter()
    .any(|k| lc.contains(k))
}

pub fn parse_schtasks_csv(csv: &str) -> Vec<StartupEntry> {
    let mut out = vec![];
    let mut seen: Vec<String> = vec![];
    for line in csv.lines().skip(1) {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let inner = trimmed.strip_prefix('"').unwrap_or(trimmed);
        let inner = inner.strip_suffix('"').unwrap_or(inner);
        let cols: Vec<&str> = inner.split("\",\"").collect();
        if cols.len() < 19 {
            continue;
        }
        let name = cols[1].trim();
        if !name.starts_with('\\') || name.to_lowercase().starts_with("\\microsoft\\") {
            continue;
        }
        let cmd = cols[8].trim();
        if is_own_task(name) || is_own_task(cmd) {
            continue;
        }
        let trig = cols[18].to_lowercase();
        if !(trig.contains("logon") || trig.contains("start up") || trig.contains("startup") || trig.contains("boot") || trig.contains("вход") || trig.contains("запуск")) {
            continue;
        }
        if cmd.is_empty() || cmd.eq_ignore_ascii_case("N/A") || cmd.eq_ignore_ascii_case("COM handler") {
            continue;
        }
        if seen.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            continue;
        }
        seen.push(name.to_string());
        let state = cols[11].trim().to_lowercase();
        let status = cols[3].trim().to_lowercase();
        let enabled = !(state.contains("disabled") || state.contains("отключ") || status.contains("disabled") || status.contains("отключ"));
        out.push(StartupEntry {
            name: name.to_string(),
            display: name.trim_start_matches('\\').to_string(),
            command: cmd.to_string(),
            source: SRC_TASK,
            enabled,
            extra_key: String::new(),
        });
    }
    out
}

fn list_tasks() -> Vec<StartupEntry> {
    let mut out = vec![];
    if let Some(root) = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join(r"System32\Tasks")) {
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if dir != root || !e.file_name().eq_ignore_ascii_case("Microsoft") {
                        stack.push(p);
                    }
                } else if let Some((command, enabled)) = fs::read(&p).ok().and_then(|b| parse_task_xml(&decode_utf(&b))) {
                    let rel = p.strip_prefix(&root).map(|r| format!("\\{}", r.display())).unwrap_or_default();
                    let display = rel.trim_start_matches('\\').to_string();
                    if is_own_task(&display) || is_own_task(&command) {
                        continue;
                    }
                    out.push(StartupEntry { name: rel, display, command, source: SRC_TASK, enabled, extra_key: String::new() });
                }
            }
        }
    }
    if out.is_empty()
        && let Ok(o) = Command::new("schtasks").args(["/query", "/fo", "CSV", "/v"]).creation_flags(0x0800_0000).output()
        && o.status.success()
    {
        return parse_schtasks_csv(&String::from_utf8_lossy(&o.stdout));
    }
    out
}

pub fn third_party_image(image: &str) -> bool {
    let i = image.to_lowercase();
    !(i.is_empty() || i.contains("\\windows\\") || i.starts_with("system32") || i.starts_with("\\systemroot") || i.starts_with("%systemroot%") || i.contains("svchost.exe"))
}

fn list_third_party_services() -> Vec<StartupEntry> {
    let ours: Vec<String> = reg::values(SVC_OFF).into_iter().map(|(n, _, _)| n).collect();
    let mut out = vec![];
    for name in reg::subkeys(r"HKLM\SYSTEM\CurrentControlSet\Services") {
        let k = format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{name}");
        let start = reg::get_dword(&k, "Start");
        let ty = reg::get_dword(&k, "Type").unwrap_or(0);
        let image = reg::get_text(&k, "ImagePath").unwrap_or_default();
        if is_own_task(&name) || is_own_task(&image) {
            continue;
        }
        let mine = ours.iter().any(|o| o.eq_ignore_ascii_case(&name));
        if ty & 0x30 == 0 || !third_party_image(&image) || !(start == Some(2) || mine && start == Some(3)) {
            continue;
        }
        out.push(StartupEntry { name: name.clone(), display: name, command: image, source: SRC_SERVICE, enabled: start == Some(2), extra_key: String::new() });
    }
    out
}

/// Enumerates all startup items across Registry Run/Run32, Startup folders, UWP StartupTasks, Tasks, and 3rd-party services.
pub fn list_all_startup() -> Vec<StartupEntry> {
    let mut out = list_tasks();
    out.extend(list_third_party_services());
    out.extend(list_uwp_startup());
    for &(src_id, ref src) in REG_SOURCES {
        match src.run_key {
            Some(rk) => {
                let k = hive_key(src.hklm, rk);
                for (name, ty, bytes) in reg::values(&k) {
                    if let Some(command) = reg::text(ty, &bytes) {
                        if is_own_task(&name) || is_own_task(&command) {
                            continue;
                        }
                        let enabled = approved_enabled(src.hklm, src.approved_sub, &name);
                        out.push(StartupEntry { name: name.clone(), display: name, command, source: src_id, enabled, extra_key: String::new() });
                    }
                }
            }
            None => {
                let Some(d) = startup_dir(src.hklm) else { continue };
                for e in fs::read_dir(d).into_iter().flatten().flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let cmd = e.path().display().to_string();
                    if name.eq_ignore_ascii_case("desktop.ini") || is_own_task(&name) || is_own_task(&cmd) {
                        continue;
                    }
                    let enabled = approved_enabled(src.hklm, src.approved_sub, &name);
                    out.push(StartupEntry { name: name.clone(), display: name, command: cmd, source: src_id, enabled, extra_key: String::new() });
                }
            }
        }
    }
    out
}

/// Removes any accidental Windows StartupApproved disable marker for DebloatedXP's own entries.
pub fn heal_own_run_approvals() {
    for &(_, ref src) in REG_SOURCES {
        if src.hklm {
            continue;
        }
        let app_key = hive_key(false, &format!(r"{APPROVED}\{}", src.approved_sub));
        for (name, _, _) in reg::values(&app_key) {
            if is_own_task(&name) {
                reg::delete_value(&app_key, &name);
            }
        }
    }
}

/// Enables or disables any `StartupEntry`.
pub fn set_startup_enabled(it: &StartupEntry, on: bool) -> Result<(), String> {
    match it.source {
        SRC_TASK => cmd_ok("schtasks.exe", &["/change", "/tn", &it.name, if on { "/enable" } else { "/disable" }]),
        SRC_SERVICE => {
            if !svc::set_start(&it.name, if on { "auto" } else { "demand" }) {
                return Err(format!("Access denied modifying service {}", it.name));
            }
            if !on {
                svc::stop(&it.name);
                reg::set_dword(SVC_OFF, &it.name, 1);
            } else {
                reg::delete_value(SVC_OFF, &it.name);
            }
            Ok(())
        }
        SRC_UWP => {
            let state = if on { 2 } else { 1 };
            if reg::set_dword(&it.extra_key, "State", state) {
                Ok(())
            } else {
                Err(format!("Failed to write UWP startup state for {}", it.display))
            }
        }
        _ => {
            let Some((_, src)) = REG_SOURCES.iter().find(|(id, _)| *id == it.source) else {
                return Err("Unknown startup source".into());
            };
            let app_key = hive_key(src.hklm, &format!(r"{APPROVED}\{}", src.approved_sub));
            let val = approved_value(on, now_filetime());
            if reg::set_binary(&app_key, &it.name, &val) {
                Ok(())
            } else {
                Err(format!("Access denied writing StartupApproved for {}", it.name))
            }
        }
    }
}

/// Permanently removes a startup entry (Run value, Startup file, Task, or disables UWP/Service).
pub fn delete_startup_entry(it: &StartupEntry) -> Result<(), String> {
    match it.source {
        SRC_TASK => cmd_ok("schtasks.exe", &["/delete", "/tn", &it.name, "/f"]),
        SRC_SERVICE => {
            if !svc::set_start(&it.name, "disabled") {
                return Err(format!("Access denied disabling service {}", it.name));
            }
            svc::stop(&it.name);
            Ok(())
        }
        SRC_UWP => set_startup_enabled(it, false),
        _ => {
            let Some((_, src)) = REG_SOURCES.iter().find(|(id, _)| *id == it.source) else {
                return Err("Unknown startup source".into());
            };
            let app_key = hive_key(src.hklm, &format!(r"{APPROVED}\{}", src.approved_sub));
            reg::delete_value(&app_key, &it.name);
            match src.run_key {
                Some(rk) => {
                    let k = hive_key(src.hklm, rk);
                    if reg::delete_value(&k, &it.name) {
                        Ok(())
                    } else {
                        Err(format!("Access denied deleting registry startup item {}", it.name))
                    }
                }
                None => {
                    let p = Path::new(&it.command);
                    if p.exists() {
                        fs::remove_file(p).map_err(|e| format!("{}: {e}", p.display()))
                    } else {
                        Ok(())
                    }
                }
            }
        }
    }
}

// ========================= Safe Microsoft-Only Services =========================

pub struct MsSvcSpec {
    pub name: &'static str,
    pub desc: &'static str,
}

/// Curated non-essential Microsoft telemetry / companion / consumer services (critical OS/network/security/audio/update services excluded).
pub const MS_SERVICES: &[MsSvcSpec] = &[
    MsSvcSpec { name: "DiagTrack", desc: "Connected User Experiences and Telemetry" },
    MsSvcSpec { name: "dmwappushservice", desc: "WAP Push Message Routing (Telemetry helper)" },
    MsSvcSpec { name: "MapsBroker", desc: "Downloaded Maps Manager" },
    MsSvcSpec { name: "RetailDemo", desc: "Retail Demo Service" },
    MsSvcSpec { name: "WerSvc", desc: "Windows Error Reporting" },
    MsSvcSpec { name: "Fax", desc: "Windows Fax Service" },
    MsSvcSpec { name: "DPS", desc: "Diagnostic Policy Service" },
    MsSvcSpec { name: "WdiServiceHost", desc: "Diagnostic Service Host" },
    MsSvcSpec { name: "WdiSystemHost", desc: "Diagnostic System Host" },
    MsSvcSpec { name: "whesvc", desc: "Windows Health and Optimized Experiences" },
    MsSvcSpec { name: "TrkWks", desc: "Distributed Link Tracking Client" },
    MsSvcSpec { name: "WSAIFabricSvc", desc: "Windows AI Fabric Service (Copilot/Recall)" },
    MsSvcSpec { name: "PhoneSvc", desc: "Phone Service (Your Phone telephony)" },
    MsSvcSpec { name: "WalletService", desc: "Microsoft Wallet Service" },
    MsSvcSpec { name: "wisvc", desc: "Windows Insider Service" },
    MsSvcSpec { name: "RemoteRegistry", desc: "Remote Registry" },
    MsSvcSpec { name: "WMPNetworkSvc", desc: "Windows Media Player Network Sharing" },
    MsSvcSpec { name: "SEMgrSvc", desc: "Payments and NFC/SE Manager" },
    MsSvcSpec { name: "icssvc", desc: "Windows Mobile Hotspot Service" },
    MsSvcSpec { name: "lfsvc", desc: "Geolocation Service" },
    MsSvcSpec { name: "diagsvc", desc: "Diagnostic Execution Service" },
    MsSvcSpec { name: "PcaSvc", desc: "Program Compatibility Assistant" },
    MsSvcSpec { name: "XblAuthManager", desc: "Xbox Live Auth Manager" },
    MsSvcSpec { name: "XblGameSave", desc: "Xbox Live Game Save" },
    MsSvcSpec { name: "XboxGipSvc", desc: "Xbox Accessory Management Service" },
    MsSvcSpec { name: "XboxNetApiSvc", desc: "Xbox Live Networking Service" },
];

#[derive(Clone, Debug)]
pub struct MsServiceState {
    pub name: &'static str,
    pub desc: &'static str,
    pub display: String,
    pub mode: &'static str, // auto / delayed-auto / demand / disabled
    pub running: bool,
}

pub fn list_ms_services() -> Vec<MsServiceState> {
    MS_SERVICES
        .iter()
        .filter_map(|s| {
            let mode = svc::start_mode(s.name)?;
            let (display, running) = svc::info(s.name).unwrap_or_else(|| (s.name.to_string(), false));
            Some(MsServiceState { name: s.name, desc: s.desc, display, mode, running })
        })
        .collect()
}

/// Disables the chosen startup items, saving an undo list in `undo_file` (when `undo_file` is Some).
pub fn disable_startup_selection(items: &[&StartupEntry], undo_file: Option<&Path>) -> (usize, Vec<String>) {
    let mut log = undo_file.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut ok = 0;
    let mut errs = vec![];
    for it in items {
        if !it.enabled {
            continue;
        }
        match set_startup_enabled(it, false) {
            Ok(()) => {
                ok += 1;
                if undo_file.is_some() {
                    let key = it.key();
                    if !log.lines().any(|l| l == key) {
                        log.push_str(&key);
                        log.push('\n');
                    }
                }
            }
            Err(e) => errs.push(format!("{}: {e}", it.display)),
        }
    }
    if let Some(p) = undo_file {
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(p, log);
    }
    (ok, errs)
}

/// Restores startup items previously disabled via `disable_startup_selection`.
pub fn restore_startup_selection(undo_file: &Path) -> Result<(), String> {
    let Ok(txt) = fs::read_to_string(undo_file) else { return Ok(()) };
    let all = list_all_startup();
    for key in txt.lines().filter(|l| !l.trim().is_empty()) {
        if let Some(it) = all.iter().find(|s| s.key() == key) {
            let _ = set_startup_enabled(it, true);
        }
    }
    let _ = fs::remove_file(undo_file);
    Ok(())
}

/// Disables chosen Microsoft services and records previous start modes in `undo_file`.
pub fn disable_ms_services_selection(names: &[&str], undo_file: Option<&Path>) -> (usize, Vec<String>) {
    let mut lines: Vec<String> = undo_file
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|s| s.lines().map(str::to_string).collect())
        .unwrap_or_default();
    let mut ok = 0;
    let mut errs = vec![];
    for &name in names {
        if !MS_SERVICES.iter().any(|s| s.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        let Some(prev) = svc::start_mode(name) else { continue };
        if prev == "disabled" {
            continue;
        }
        svc::stop(name);
        if svc::set_start(name, "disabled") {
            ok += 1;
            if undo_file.is_some() && !lines.iter().any(|l| l.starts_with(&format!("{name}|"))) {
                lines.push(format!("{name}|{prev}"));
            }
        } else {
            errs.push(format!("Failed to disable service {name}"));
        }
    }
    if let Some(p) = undo_file {
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(p, lines.join("\n"));
    }
    (ok, errs)
}

/// Restores Microsoft services recorded in `undo_file`.
pub fn restore_ms_services_selection(undo_file: &Path) -> Result<(), String> {
    let Ok(txt) = fs::read_to_string(undo_file) else { return Ok(()) };
    for l in txt.lines() {
        if let Some((name, prev)) = l.split_once('|') {
            svc::set_start(name, prev);
        }
    }
    let _ = fs::remove_file(undo_file);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ms_services_catalog_excludes_critical_core_services() {
        let forbidden = ["RpcSs", "WinDefend", "wuauserv", "Dhcp", "Dnscache", "BFE", "mpssvc", "AudioSrv", "EventLog", "PlugPlay"];
        for f in forbidden {
            assert!(!MS_SERVICES.iter().any(|s| s.name.eq_ignore_ascii_case(f)), "core service {f} must never be in MS_SERVICES");
        }
        let live = list_ms_services();
        assert!(!live.is_empty(), "at least one standard MS optional/telemetry service should exist");
    }

    #[test]
    fn startup_list_and_uwp_toggle_state_logic() {
        let list = list_all_startup();
        assert!(list.iter().all(|s| !s.name.is_empty()));
        assert!(list.iter().all(|s| !is_own_task(&s.name) && !is_own_task(&s.command)), "DebloatedXP entries must never appear as disableable startup bloat");
        assert!(is_own_task(r"\topbar"));
        assert!(is_own_task(r"\DebloatedXP Wallpaper"));
        assert!(is_own_task(r"\rs-search-C"));
        assert!(is_own_task("WinRustNightLight"));
        assert!(is_own_task(r#""C:\Program Files\DXPFiles\dxp-files.exe""#));
        assert!(!is_own_task(r"\OneDrive Standalone Update Task"));
        assert_eq!(approved_value(false, 1)[0], 3);
        assert_eq!(approved_value(true, 1)[0], 2);
    }
}
