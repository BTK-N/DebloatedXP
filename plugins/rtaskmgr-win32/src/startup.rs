//! Автозагрузка: делегирует перечисление, переключение (вкл/выкл) и удаление в `winrust_common::startup_ms`
//! (HKCU/HKLM Run и Run32, папки автозагрузки, UWP/Store-задачи AppModel, задачи планировщика и сторонние службы)
//! + чтение журнала загрузки Windows Diagnostics-Performance.
use winrust_common::{reg, startup_ms};

pub type Item = StartupWrap;

#[derive(Clone, Debug)]
pub struct StartupWrap(pub startup_ms::StartupEntry);

impl std::ops::Deref for StartupWrap {
    type Target = startup_ms::StartupEntry;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub const SERVICE: usize = startup_ms::SRC_SERVICE;

impl StartupWrap {
    pub fn source_label(&self) -> &'static str {
        match self.0.source {
            startup_ms::SRC_RUN_CU => t!("Реестр, текущий пользователь", "Registry, current user", ja: "レジストリ (現在のユーザー)", pt: "Registro, usuário atual", zh: "注册表，当前用户"),
            startup_ms::SRC_RUN_CU32 => t!("Реестр, текущий пользователь (32-бит)", "Registry, current user (32-bit)", ja: "レジストリ (現在のユーザー、32 ビット)", pt: "Registro, usuário atual (32 bits)", zh: "注册表，当前用户（32 位）"),
            startup_ms::SRC_RUN_LM => t!("Реестр, все пользователи", "Registry, all users", ja: "レジストリ (全ユーザー)", pt: "Registro, todos os usuários", zh: "注册表，所有用户"),
            startup_ms::SRC_RUN_LM32 => t!("Реестр, все пользователи (32-бит)", "Registry, all users (32-bit)", ja: "レジストリ (全ユーザー、32 ビット)", pt: "Registro, todos os usuários (32 bits)", zh: "注册表，所有用户（32 位）"),
            startup_ms::SRC_DIR_CU => t!("Папка автозагрузки (пользователь)", "Startup folder (user)", ja: "スタートアップ フォルダー (ユーザー)", pt: "Pasta Inicializar (usuário)", zh: "启动文件夹（当前用户）"),
            startup_ms::SRC_DIR_ALL => t!("Папка автозагрузки (все)", "Startup folder (all users)", ja: "スタートアップ フォルダー (全ユーザー)", pt: "Pasta Inicializar (todos os usuários)", zh: "启动文件夹（所有用户）"),
            startup_ms::SRC_TASK => t!("Планировщик заданий (при входе или загрузке)", "Task Scheduler (at sign-in or boot)", ja: "タスク スケジューラ (サインイン時または起動時)", pt: "Agendador de Tarefas (no logon ou na inicialização)", zh: "任务计划程序（登录或启动时）"),
            startup_ms::SRC_SERVICE => t!("Служба с автозапуском (отключение = запуск вручную)", "Auto-start service (disabling = manual start)", ja: "自動開始サービス (無効にすると手動開始)", pt: "Serviço de início automático (desativar = início manual)", zh: "自动启动服务（禁用 = 手动启动）"),
            startup_ms::SRC_UWP => t!("Приложение Store / UWP (StartupTask)", "Store / UWP App (StartupTask)", ja: "Store / UWP アプリ (StartupTask)", pt: "App da Store / UWP (StartupTask)", zh: "Store / UWP 应用（StartupTask）"),
            _ => "Startup",
        }
    }

    pub fn exe_name(&self) -> Option<String> {
        let exe = crate::model::exe_from_command(&self.0.command)?;
        Some(exe.rsplit(['\\', '/']).next()?.to_lowercase())
    }
}

pub fn list() -> Vec<Item> {
    startup_ms::list_all_startup().into_iter().map(StartupWrap).collect()
}

pub fn set_enabled(it: &Item, on: bool) -> Result<(), String> {
    startup_ms::set_startup_enabled(&it.0, on)
}

pub fn delete_entry(it: &Item) -> Result<(), String> {
    startup_ms::delete_startup_entry(&it.0)
}

// ---------- журнал загрузки ----------

#[derive(Default, Debug, PartialEq)]
pub struct BootLog {
    pub boots: Vec<(String, u32, u32)>,
    pub slow: Vec<(String, String, u32)>,
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let rest = &xml[xml.find(&open)? + open.len()..];
    Some(&rest[..rest.find(&format!("</{tag}>"))?])
}

fn data_field<'a>(ev: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("<Data Name='{name}'>");
    let rest = &ev[ev.find(&key)? + key.len()..];
    Some(&rest[..rest.find("</Data>")?])
}

pub fn parse_boot_log(xml: &str) -> BootLog {
    let mut log = BootLog::default();
    for ev in xml.split("<Event ").skip(1) {
        let id = tag(ev, "EventID").and_then(|s| s.trim().parse::<u32>().ok());
        let num = |n: &str| data_field(ev, n).and_then(|v| v.trim().parse::<u32>().ok());
        match id {
            Some(100) => {
                let date = ev.split("SystemTime='").nth(1).map(|s| s.chars().take(16).collect::<String>().replace('T', " ")).unwrap_or_default();
                if let Some(b) = num("BootTime") {
                    log.boots.push((date, b, num("MainPathBootTime").unwrap_or(0)));
                }
            }
            Some(101 | 103) => {
                let (Some(name), Some(deg)) = (data_field(ev, "Name"), num("DegradationTime")) else { continue };
                let name = xml_unescape(name).to_lowercase();
                let friendly = data_field(ev, "FriendlyName").map(xml_unescape).unwrap_or_default();
                match log.slow.iter_mut().find(|s| s.0 == name) {
                    Some(s) => s.2 = s.2.max(deg),
                    None => log.slow.push((name, friendly, deg)),
                }
            }
            _ => {}
        }
    }
    log.slow.sort_by(|a, b| b.2.cmp(&a.2));
    log
}

pub fn boot_log() -> &'static BootLog {
    static LOG: std::sync::OnceLock<BootLog> = std::sync::OnceLock::new();
    LOG.get_or_init(|| parse_boot_log(&events_xml("Microsoft-Windows-Diagnostics-Performance/Operational", "*[System[(EventID=100 or EventID=101 or EventID=103)]]", 200)))
}

fn events_xml(channel: &str, query: &str, max: usize) -> String {
    use windows_sys::Win32::System::EventLog::*;
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut out = String::new();
    unsafe {
        let q = EvtQuery(0, w(channel).as_ptr(), w(query).as_ptr(), EvtQueryChannelPath | EvtQueryReverseDirection);
        if q == 0 {
            return out;
        }
        let mut buf: Vec<u16> = vec![0; 8192];
        let mut left = max;
        while left > 0 {
            let mut batch = [0isize; 16];
            let mut got = 0u32;
            let ask = batch.len().min(left) as u32;
            if EvtNext(q, ask, batch.as_mut_ptr(), 2000, 0, &mut got) == 0 || got == 0 {
                break;
            }
            left -= got as usize;
            for &ev in &batch[..got as usize] {
                let mut used = 0u32;
                let mut props = 0u32;
                if EvtRender(0, ev, EvtRenderEventXml, (buf.len() * 2) as u32, buf.as_mut_ptr().cast(), &mut used, &mut props) != 0 {
                    let n = (used as usize / 2).saturating_sub(1);
                    out.push_str(&String::from_utf16_lossy(&buf[..n]));
                }
                EvtClose(ev);
            }
        }
        EvtClose(q);
    }
    out
}

pub fn boot_impact(it: &Item, log: &BootLog) -> Option<u32> {
    let key = if it.source == SERVICE { it.name.to_lowercase() } else { it.exe_name()? };
    log.slow.iter().find(|s| s.0 == key).map(|s| s.2)
}

const RUN_SELF_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const SELF_NAME: &str = "RTaskMgr";

pub fn self_autostart() -> bool {
    reg::get_text(&reg::user_path(RUN_SELF_KEY), SELF_NAME).is_some()
}

pub fn set_self_autostart(on: bool, exe: &str) -> bool {
    let k = reg::user_path(RUN_SELF_KEY);
    if on {
        reg::set_sz(&k, SELF_NAME, &format!("\"{exe}\" --tray"))
    } else {
        reg::delete_value(&k, SELF_NAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_live_event_log() {
        let xml = events_xml("System", "*", 40);
        assert_eq!(xml.matches("<Event ").count(), 40);
        assert!(xml.trim_end().ends_with("</Event>") && !xml.contains('\0'));
        assert_eq!(events_xml("No-Such-Channel/winrust", "*", 5), "");
    }

    #[test]
    fn approved_flags_round_trip() {
        let filetime = 0x0102_0304_0506_0708u64;
        let disabled = startup_ms::approved_value(false, filetime);
        assert_eq!(disabled[..4], [3, 0, 0, 0]);
        assert_eq!(disabled[4..], filetime.to_le_bytes());
        assert_eq!(startup_ms::approved_value(true, filetime), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn task_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?><Task><Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
            <Settings><Enabled>false</Enabled></Settings><Actions Context="Author"><Exec><Command>C:\Program Files\App\up.exe</Command><Arguments>/silent &amp; /x</Arguments></Exec></Actions></Task>"#;
        assert_eq!(startup_ms::parse_task_xml(xml), Some((r#""C:\Program Files\App\up.exe" /silent & /x"#.to_string(), false)));
        assert_eq!(startup_ms::parse_task_xml(&xml.replace("LogonTrigger", "TimeTrigger")), None);
        assert!(startup_ms::parse_task_xml(&xml.replace("<Settings><Enabled>false</Enabled></Settings>", "<Settings></Settings>")).unwrap().1);
    }

    #[test]
    fn service_images() {
        assert!(startup_ms::third_party_image(r#""C:\Program Files\Steam\steamservice.exe" /RunAsService"#));
        assert!(!startup_ms::third_party_image(r"C:\WINDOWS\system32\svchost.exe -k netsvcs"));
        assert!(!startup_ms::third_party_image(r"system32\DRIVERS\x.sys"));
        assert!(!startup_ms::third_party_image(r"\SystemRoot\System32\drivers\y.sys"));
        assert!(!startup_ms::third_party_image(""));
    }

    #[test]
    fn boot_log_events() {
        let xml = "<Events><Event xmlns='x'><System><EventID>100</EventID><TimeCreated SystemTime='2026-11-20T08:15:01.1Z'/></System><EventData><Data Name='BootTime'>41234</Data><Data Name='MainPathBootTime'>15000</Data></EventData></Event>\
            <Event xmlns='x'><System><EventID>101</EventID></System><EventData><Data Name='Name'>OneDrive.exe</Data><Data Name='FriendlyName'>Microsoft OneDrive</Data><Data Name='TotalTime'>3000</Data><Data Name='DegradationTime'>2100</Data></EventData></Event>\
            <Event xmlns='x'><System><EventID>101</EventID></System><EventData><Data Name='Name'>onedrive.exe</Data><Data Name='DegradationTime'>900</Data></EventData></Event>\
            <Event xmlns='x'><System><EventID>103</EventID></System><EventData><Data Name='Name'>Steam Client Service</Data><Data Name='FriendlyName'>Steam</Data><Data Name='DegradationTime'>3000</Data></EventData></Event></Events>";
        let log = parse_boot_log(xml);
        assert_eq!(log.boots, vec![("2026-11-20 08:15".to_string(), 41234, 15000)]);
        assert_eq!(log.slow, vec![("steam client service".to_string(), "Steam".to_string(), 3000), ("onedrive.exe".to_string(), "Microsoft OneDrive".to_string(), 2100)]);
        let it = StartupWrap(startup_ms::StartupEntry {
            name: "OneDrive".into(),
            display: "OneDrive".into(),
            command: r#""C:\Users\a\OneDrive.exe" /background"#.into(),
            source: 0,
            enabled: true,
            extra_key: String::new(),
        });
        assert_eq!(boot_impact(&it, &log), Some(2100));
        assert_eq!(parse_boot_log(""), BootLog::default());
    }
}
