//! Static (Windows) and dynamic/live (DebloatedXP Wallpaper) controls + wallpaper-synced accent colors.
use crate::sys;
use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::GdiPlus::{
        GdipBitmapGetPixel, GdipCreateBitmapFromFile, GdipDisposeImage, GdipGetImageHeight, GdipGetImageWidth,
        GpBitmap, GpImage,
    },
    System::Registry::{
        HKEY_CURRENT_USER, KEY_SET_VALUE, REG_BINARY, REG_DWORD, REG_SZ, RegCloseKey, RegOpenKeyExW, RegSetValueExW,
    },
    UI::WindowsAndMessaging::{
        HWND_BROADCAST, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER, SendNotifyMessageW,
        SystemParametersInfoW, WM_SETTINGCHANGE,
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
pub const FITS: [&str; 4] = ["fill", "fit", "stretch", "center"];
pub const SPEEDS: [(&str, i32); 5] = [("0.25x", 250), ("0.5x", 500), ("1.0x", 1000), ("1.5x", 1500), ("2.0x", 2000)];
pub const FPS_CAPS: [u32; 4] = [0, 30, 60, 120];
pub const POWER_MODES: [&str; 3] = ["reduce", "pause", "keep"];
pub const COVER_MODES: [&str; 2] = ["pause", "keep"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveSettings {
    pub rate_milli: i32,
    pub fps_cap: u32,
    pub fullscreen: String,
    pub covered: String,
    pub power: String,
    pub hotkeys: bool,
    pub muted: bool,
    pub volume: i32,
    pub auto_mute_other: bool,
    pub auto_mute_fs: bool,
    /// brightness (-100..100), contrast (-100..100), saturation (-100..100), hue (-100..100), sharpness (0..100)
    pub visual: [i32; 5],
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self {
            rate_milli: 1000,
            fps_cap: 0,
            fullscreen: "pause".into(),
            covered: "pause".into(),
            power: "reduce".into(),
            hotkeys: true,
            muted: true,
            volume: 50,
            auto_mute_other: true,
            auto_mute_fs: true,
            visual: [0; 5],
        }
    }
}

impl LiveSettings {
    pub fn to_json(&self) -> String {
        let speed = format!("{:.2}", self.rate_milli as f64 / 1000.0);
        format!(
            "{{\"speed\":{speed},\"fps_cap\":{},\"visual\":{{\"brightness\":{},\"contrast\":{},\"saturation\":{},\"hue\":{},\"sharpness\":{}}},\"behavior\":{{\"fullscreen\":\"{}\",\"focus\":\"keep\",\"covered\":\"{}\",\"power\":\"{}\",\"hotkeys\":{}}},\"audio\":{{\"muted\":{},\"volume\":{},\"auto_mute_other_audio\":{},\"auto_mute_fullscreen\":{}}}}}",
            self.fps_cap,
            self.visual[0],
            self.visual[1],
            self.visual[2],
            self.visual[3],
            self.visual[4],
            self.fullscreen,
            self.covered,
            self.power,
            self.hotkeys,
            self.muted,
            self.volume.clamp(0, 100),
            self.auto_mute_other,
            self.auto_mute_fs,
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub installed: bool,
    pub runtime_state: String,
    pub live_path: String,
    pub poster_path: String,
    pub fit: String,
    pub active_cfg: bool,
    pub live: LiveSettings,
}

impl State {
    pub fn is_live_running(&self) -> bool {
        matches!(self.runtime_state.as_str(), "video" | "gif" | "image" | "paused")
    }
    pub fn is_paused(&self) -> bool {
        self.runtime_state == "paused"
    }
}

static LIVE_DRAFT: Mutex<Option<LiveSettings>> = Mutex::new(None);

pub fn runtime_exe() -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("ProgramFiles")?).join("DXPWallpaper");
    ["dxp-wallpaper-runtime.exe", "LiteWallpaperRuntime.exe"]
        .into_iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

pub fn ui_exe() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("ProgramFiles")?).join(r"DXPWallpaper\dxp-wallpaper.exe")).filter(|p| p.is_file())
}

fn data_dir() -> Option<PathBuf> {
    let local = PathBuf::from(env::var_os("LOCALAPPDATA")?);
    let primary = local.join("DXPWallpaper");
    if primary.join("config.json").is_file() {
        return Some(primary);
    }
    let legacy = local.join("LiteWallpaper");
    if legacy.join("config.json").is_file() {
        return Some(legacy);
    }
    Some(primary)
}

pub fn json_str(doc: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = doc.find(&needle)? + needle.len();
    let mut out = String::new();
    let mut chars = doc[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('/') => out.push('/'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => break,
            },
            _ => out.push(c),
        }
    }
    None
}

pub fn json_bool(doc: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\":");
    let rest = doc[doc.find(&needle)? + needle.len()..].trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub fn json_num(doc: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\":");
    let rest = doc[doc.find(&needle)? + needle.len()..].trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '-' && c != '.').unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

fn parse_live_settings(doc: &str) -> LiveSettings {
    let mut s = LiveSettings::default();
    if let Some(sp) = json_num(doc, "speed") {
        s.rate_milli = (sp * 1000.0).round().clamp(100.0, 4000.0) as i32;
    }
    if let Some(fps) = json_num(doc, "fps_cap") {
        let f = fps.round() as u32;
        if FPS_CAPS.contains(&f) {
            s.fps_cap = f;
        }
    }
    if let Some(v) = json_str(doc, "fullscreen").filter(|x| COVER_MODES.contains(&x.as_str())) {
        s.fullscreen = v;
    }
    if let Some(v) = json_str(doc, "covered").filter(|x| COVER_MODES.contains(&x.as_str())) {
        s.covered = v;
    }
    if let Some(v) = json_str(doc, "power").filter(|x| POWER_MODES.contains(&x.as_str())) {
        s.power = v;
    }
    if let Some(v) = json_bool(doc, "hotkeys") {
        s.hotkeys = v;
    }
    if let Some(v) = json_bool(doc, "muted") {
        s.muted = v;
    }
    if let Some(v) = json_num(doc, "volume") {
        s.volume = v.round().clamp(0.0, 100.0) as i32;
    }
    if let Some(v) = json_bool(doc, "auto_mute_other_audio") {
        s.auto_mute_other = v;
    }
    if let Some(v) = json_bool(doc, "auto_mute_fullscreen") {
        s.auto_mute_fs = v;
    }
    for (idx, (k, min)) in [("brightness", -100), ("contrast", -100), ("saturation", -100), ("hue", -100), ("sharpness", 0)]
        .into_iter()
        .enumerate()
    {
        if let Some(v) = json_num(doc, k) {
            s.visual[idx] = (v.round() as i32).clamp(min, 100);
        }
    }
    s
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn runtime_process_running() -> bool {
    !winrust_common::proc::pids("dxp-wallpaper-runtime.exe").is_empty()
        || !winrust_common::proc::pids("LiteWallpaperRuntime.exe").is_empty()
}

pub fn state() -> State {
    let rt = runtime_exe();
    let mut st = State {
        installed: rt.is_some(),
        runtime_state: "not-running".into(),
        fit: "fill".into(),
        ..Default::default()
    };
    if let Some(cfg) = data_dir().map(|d| d.join("config.json")).and_then(|p| fs::read_to_string(p).ok()) {
        st.active_cfg = json_bool(&cfg, "active").unwrap_or(false);
        st.live_path = json_str(&cfg, "path").unwrap_or_default();
        st.poster_path = json_str(&cfg, "poster").unwrap_or_default();
        if let Some(f) = json_str(&cfg, "fit").filter(|f| FITS.contains(&f.as_str())) {
            st.fit = f;
        }
        st.live = parse_live_settings(&cfg);
    }
    if let Some(exe) = rt.filter(|_| runtime_process_running()) {
        if let Ok(o) = Command::new(exe).arg("--status").creation_flags(CREATE_NO_WINDOW).output() {
            let txt = String::from_utf8_lossy(&o.stdout);
            if let Some(s) = json_str(&txt, "state") {
                st.runtime_state = s;
            }
        }
    }
    let mut draft = LIVE_DRAFT.lock().unwrap();
    if let Some(d) = draft.as_ref() {
        st.live = d.clone();
    } else {
        *draft = Some(st.live.clone());
    }
    st
}

pub fn live_draft() -> LiveSettings {
    let guard = LIVE_DRAFT.lock().unwrap();
    if let Some(d) = guard.as_ref() {
        return d.clone();
    }
    drop(guard);
    state().live
}

pub fn update_draft_only(f: impl FnOnce(&mut LiveSettings)) {
    let mut guard = LIVE_DRAFT.lock().unwrap();
    let s = guard.get_or_insert_with(|| {
        data_dir()
            .map(|d| d.join("config.json"))
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|c| parse_live_settings(&c))
            .unwrap_or_default()
    });
    f(s);
}

pub fn flush_live_settings() -> Result<(), String> {
    let s = live_draft();
    let Some(rt) = runtime_exe() else {
        return Err("DebloatedXP Wallpaper is not installed".into());
    };
    let dir = data_dir().ok_or("LOCALAPPDATA missing")?;
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("settings-apply.json");
    fs::write(&file, s.to_json()).map_err(|e| e.to_string())?;
    if runtime_process_running() {
        let _ = run_hidden(&rt, &["--settings-file", &file.to_string_lossy()]);
    }
    Ok(())
}

pub fn apply_live_setting(f: impl FnOnce(&mut LiveSettings)) -> Result<(), String> {
    update_draft_only(f);
    flush_live_settings()
}

pub fn reset_draft_from_disk() {
    *LIVE_DRAFT.lock().unwrap() = None;
}

pub fn summary(st: &State) -> String {
    if st.is_live_running() {
        let name = file_name(&st.live_path);
        let kind = if st.is_paused() {
            t!("Пауза", "Paused", ja: "一時停止中", pt: "Pausado", zh: "已暂停")
        } else {
            t!("Живые обои", "Live", ja: "ライブ", pt: "Animado", zh: "动态壁纸")
        };
        if name.is_empty() { kind.to_string() } else { format!("{kind} ({}) · {name}", st.runtime_state) }
    } else {
        let name = sys::wallpaper_name();
        let kind = t!("Статичные", "Static", ja: "静止画", pt: "Estático", zh: "静态");
        if name.is_empty() { kind.to_string() } else { format!("{kind} · {name}") }
    }
}

pub fn fit_index(fit: &str) -> usize {
    FITS.iter().position(|&f| f == fit).unwrap_or(0)
}

pub fn fit_label(fit: &str) -> &'static str {
    match fit {
        "fit" => t!("По размеру", "Fit", ja: "合わせる", pt: "Ajustar", zh: "适应"),
        "stretch" => t!("Растянуть", "Stretch", ja: "引き伸ばす", pt: "Esticar", zh: "拉伸"),
        "center" => t!("По центру", "Center", ja: "中央", pt: "Centralizar", zh: "居中"),
        _ => t!("Заполнение", "Fill", ja: "ページ幅に合わせる", pt: "Preencher", zh: "填充"),
    }
}

pub fn speed_label(rate_milli: i32) -> String {
    SPEEDS
        .iter()
        .find(|(_, m)| *m == rate_milli)
        .map(|(l, _)| (*l).to_string())
        .unwrap_or_else(|| format!("{:.2}x", rate_milli as f64 / 1000.0))
}

pub fn fps_label(fps: u32) -> String {
    if fps == 0 {
        t!("Без лимита", "Uncapped", ja: "無制限", pt: "Sem limite", zh: "无限制").into()
    } else {
        format!("{fps} FPS")
    }
}

pub fn mode_label(m: &str) -> &'static str {
    match m {
        "reduce" => t!("Снижать скорость", "Reduce speed", ja: "速度を下げる", pt: "Reduzir velocidade", zh: "降速"),
        "keep" => t!("Продолжать", "Keep playing", ja: "再生を続ける", pt: "Continuar", zh: "继续播放"),
        _ => t!("Пауза", "Pause", ja: "一時停止", pt: "Pausar", zh: "暂停"),
    }
}

fn run_hidden(exe: &Path, args: &[&str]) -> bool {
    Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).status().is_ok_and(|s| s.success())
}

fn spawn_hidden(exe: &Path, args: &[&str]) -> Result<(), String> {
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn pick_static(owner: HWND) -> Result<bool, String> {
    let Some(path) = sys::pick_file(owner, "Images\0*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff;*.webp\0\0") else {
        return Ok(false);
    };
    if let Some(rt) = runtime_exe() {
        let _ = run_hidden(&rt, &["--restore"]);
    }
    if sys::set_static_wallpaper(&path) {
        if auto_color_enabled() {
            let _ = sync_colors_from_wallpaper();
        }
        Ok(true)
    } else {
        Err(t!("Не удалось установить обои", "Could not set wallpaper", ja: "壁紙を設定できませんでした", pt: "Não foi possível definir o papel de parede", zh: "无法设置壁纸").into())
    }
}

pub fn pick_live(owner: HWND, fit: &str) -> Result<bool, String> {
    let Some(rt) = runtime_exe() else {
        return Err(t!("DebloatedXP Wallpaper не установлен", "DebloatedXP Wallpaper is not installed", ja: "DebloatedXP Wallpaper がインストールされていません", pt: "O DebloatedXP Wallpaper não está instalado", zh: "未安装 DebloatedXP Wallpaper").into());
    };
    let Some(path) = sys::pick_file(owner, "Live Wallpapers (Video / GIF)\0*.mp4;*.mkv;*.webm;*.mov;*.avi;*.wmv;*.m4v;*.gif\0All files\0*.*\0\0") else {
        return Ok(false);
    };
    let is_gif = Path::new(&path).extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    if is_gif {
        spawn_hidden(&rt, &["--set-gif", &path, "--fit", fit])?;
    } else {
        let dir = data_dir().ok_or("LOCALAPPDATA missing")?;
        let _ = fs::create_dir_all(&dir);
        let poster = dir.join("settings-poster.png");
        let meta = dir.join("settings-preview.json");
        if let Some(ui) = ui_exe() {
            let _ = run_hidden(&ui, &["--preview", &path, &poster.to_string_lossy(), &meta.to_string_lossy()]);
        }
        if poster.is_file() {
            spawn_hidden(&rt, &["--set-video", &path, "--poster", &poster.to_string_lossy(), "--fit", fit])?;
            if auto_color_enabled() {
                let _ = apply_color_from_image(&poster);
            }
        } else {
            spawn_hidden(&rt, &["--set-image", &path, "--fit", fit])?;
        }
    }
    reset_draft_from_disk();
    if is_gif && auto_color_enabled() {
        let _ = apply_color_from_image(Path::new(&path));
    }
    Ok(true)
}

pub fn toggle_live(st: &State) -> Result<&'static str, String> {
    let Some(rt) = runtime_exe() else {
        return Err(t!("DebloatedXP Wallpaper не установлен", "DebloatedXP Wallpaper is not installed", ja: "DebloatedXP Wallpaper がインストールされていません", pt: "O DebloatedXP Wallpaper não está instalado", zh: "未安装 DebloatedXP Wallpaper").into());
    };
    if st.is_paused() {
        spawn_hidden(&rt, &["--resume"])?;
        Ok(t!("Живые обои возобновлены", "Live wallpaper resumed", ja: "ライブ壁紙を再開しました", pt: "Papel de parede animado retomado", zh: "动态壁纸已恢复"))
    } else if st.is_live_running() {
        spawn_hidden(&rt, &["--pause"])?;
        Ok(t!("Живые обои на паузе", "Live wallpaper paused", ja: "ライブ壁紙を一時停止しました", pt: "Papel de parede animado pausado", zh: "动态壁纸已暂停"))
    } else if !st.live_path.is_empty() && Path::new(&st.live_path).is_file() {
        spawn_hidden(&rt, &["--start"])?;
        Ok(t!("Живые обои запущены", "Live wallpaper started", ja: "ライブ壁紙を開始しました", pt: "Papel de parede animado iniciado", zh: "动态壁纸已启动"))
    } else {
        Err(t!("Сначала выберите видео или GIF", "Choose a video or GIF first", ja: "先に動画または GIF を選んでください", pt: "Escolha um vídeo ou GIF primeiro", zh: "请先选择视频或 GIF").into())
    }
}

pub fn restore_static() -> Result<(), String> {
    let Some(rt) = runtime_exe() else {
        return Err(t!("DebloatedXP Wallpaper не установлен", "DebloatedXP Wallpaper is not installed", ja: "DebloatedXP Wallpaper がインストールされていません", pt: "O DebloatedXP Wallpaper não está instalado", zh: "未安装 DebloatedXP Wallpaper").into());
    };
    let _ = run_hidden(&rt, &["--restore"]);
    if auto_color_enabled() {
        let _ = sync_colors_from_wallpaper();
    }
    Ok(())
}

pub fn windows_fit_style(fit: &str) -> (&'static str, &'static str) {
    match fit {
        "fit" => ("6", "0"),
        "stretch" => ("2", "0"),
        "center" => ("0", "0"),
        _ => ("10", "0"),
    }
}

pub fn set_fit(idx: usize) {
    let fit = FITS[idx.min(FITS.len() - 1)];
    if let Some(rt) = runtime_exe() {
        if runtime_process_running() {
            let _ = spawn_hidden(&rt, &["--fit", fit]);
        }
    }
    let (style, tile) = windows_fit_style(fit);
    set_hkcu_sz(r"Control Panel\Desktop", "WallpaperStyle", style);
    set_hkcu_sz(r"Control Panel\Desktop", "TileWallpaper", tile);
    let mut cur = [0u16; 1024];
    let wp = sys::string_long(HKEY_CURRENT_USER, r"Control Panel\Desktop", "WallPaper").unwrap_or_default();
    if !wp.is_empty() {
        let wwp = sys::wide(&wp);
        let n = wwp.len().min(cur.len());
        cur[..n].copy_from_slice(&wwp[..n]);
        unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, cur.as_mut_ptr() as _, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) };
    }
}

pub fn open_studio() -> Result<(), String> {
    let Some(ui) = ui_exe() else {
        return Err(t!("DebloatedXP Wallpaper не установлен", "DebloatedXP Wallpaper is not installed", ja: "DebloatedXP Wallpaper がインストールされていません", pt: "O DebloatedXP Wallpaper não está instalado", zh: "未安装 DebloatedXP Wallpaper").into());
    };
    spawn_hidden(&ui, &[])
}

// ---------- Dynamic colors from wallpaper (Windows DWM + Explorer + DebloatedXP) ----------

const DXP_KEY: &str = r"Software\DebloatedXP";
const AUTO_COLOR_VAL: &str = "AutoColorFromWallpaper";

pub fn auto_color_enabled() -> bool {
    sys::dword(HKEY_CURRENT_USER, DXP_KEY, AUTO_COLOR_VAL) == Some(1)
}

pub fn set_auto_color(on: bool) {
    set_hkcu_dword(DXP_KEY, AUTO_COLOR_VAL, on as u32);
    set_hkcu_dword(r"Control Panel\Desktop", "AutoColorization", on as u32);
    if on {
        let _ = sync_colors_from_wallpaper();
    } else {
        winrust_common::style::set_custom_color(4, None);
    }
}

fn set_hkcu_dword(sub: &str, name: &str, val: u32) {
    unsafe {
        let sub_w = sys::wide(sub);
        let mut h = std::ptr::null_mut();
        if windows_sys::Win32::System::Registry::RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub_w.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut h,
            std::ptr::null_mut(),
        ) == 0
        {
            let n = sys::wide(name);
            let bytes = val.to_le_bytes();
            RegSetValueExW(h, n.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), bytes.len() as u32);
            RegCloseKey(h);
        }
    }
}

fn set_hkcu_sz(sub: &str, name: &str, val: &str) {
    unsafe {
        let sub_w = sys::wide(sub);
        let mut h = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_SET_VALUE, &mut h) == 0 {
            let n = sys::wide(name);
            let v = sys::wide(val);
            RegSetValueExW(h, n.as_ptr(), 0, REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32);
            RegCloseKey(h);
        }
    }
}

fn set_hkcu_bin(sub: &str, name: &str, bytes: &[u8]) {
    unsafe {
        let sub_w = sys::wide(sub);
        let mut h = std::ptr::null_mut();
        if windows_sys::Win32::System::Registry::RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub_w.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut h,
            std::ptr::null_mut(),
        ) == 0
        {
            let n = sys::wide(name);
            RegSetValueExW(h, n.as_ptr(), 0, REG_BINARY, bytes.as_ptr(), bytes.len() as u32);
            RegCloseKey(h);
        }
    }
}

/// Builds Windows 10/11's 32-byte AccentPalette (8 RGBA shades from light to dark).
pub fn accent_palette(r: u8, g: u8, b: u8) -> [u8; 32] {
    let blend = |t: f32, target: u8| -> [u8; 4] {
        let mix_ch = |c: u8| ((c as f32 * (1.0 - t) + target as f32 * t).round().clamp(0.0, 255.0)) as u8;
        [mix_ch(r), mix_ch(g), mix_ch(b), 0xFF]
    };
    let shades = [
        blend(0.55, 255),
        blend(0.35, 255),
        blend(0.18, 255),
        [r, g, b, 0xFF],
        blend(0.18, 0),
        blend(0.35, 0),
        blend(0.55, 0),
        blend(0.70, 0),
    ];
    let mut out = [0u8; 32];
    for (i, s) in shades.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(s);
    }
    out
}

/// Picks the most vibrant dominant color from a list of ARGB pixels.
pub fn pick_dominant_rgb(pixels: &[u32]) -> Option<(u8, u8, u8)> {
    let mut buckets: [(u64, u64, u64, u64); 4096] = [(0, 0, 0, 0); 4096];
    let mut best_score = 0u64;
    let mut best_idx = 0usize;
    let mut fallback = (0u64, 0u64, 0u64, 0u64);
    for &argb in pixels {
        let (r, g, b) = (((argb >> 16) & 255) as u8, ((argb >> 8) & 255) as u8, (argb & 255) as u8);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        fallback.0 += r as u64;
        fallback.1 += g as u64;
        fallback.2 += b as u64;
        fallback.3 += 1;
        if max < 28 || min > 235 {
            continue;
        }
        let sat = ((max - min) as u64 * 255) / (max.max(1) as u64);
        if sat < 36 {
            continue;
        }
        let weight = 1 + (sat * sat) / 256;
        let idx = (((r >> 4) as usize) << 8) | (((g >> 4) as usize) << 4) | ((b >> 4) as usize);
        buckets[idx].0 += r as u64 * weight;
        buckets[idx].1 += g as u64 * weight;
        buckets[idx].2 += b as u64 * weight;
        buckets[idx].3 += weight;
        if buckets[idx].3 > best_score {
            best_score = buckets[idx].3;
            best_idx = idx;
        }
    }
    if best_score > 0 {
        let (sr, sg, sb, sw) = buckets[best_idx];
        Some(((sr / sw) as u8, (sg / sw) as u8, (sb / sw) as u8))
    } else if fallback.3 > 0 {
        Some(((fallback.0 / fallback.3) as u8, (fallback.1 / fallback.3) as u8, (fallback.2 / fallback.3) as u8))
    } else {
        None
    }
}

pub fn dominant_color(image: &Path) -> Option<(u8, u8, u8)> {
    let wpath = sys::wide(&image.to_string_lossy());
    let mut bmp: *mut GpBitmap = std::ptr::null_mut();
    if unsafe { GdipCreateBitmapFromFile(wpath.as_ptr(), &mut bmp) } != 0 || bmp.is_null() {
        return None;
    }
    let (mut w, mut h) = (0u32, 0u32);
    unsafe {
        GdipGetImageWidth(bmp as *mut GpImage, &mut w);
        GdipGetImageHeight(bmp as *mut GpImage, &mut h);
    }
    let mut pixels = Vec::with_capacity(576);
    if w > 0 && h > 0 {
        let step_x = (w / 24).max(1);
        let step_y = (h / 24).max(1);
        let mut y = step_y / 2;
        while y < h {
            let mut x = step_x / 2;
            while x < w {
                let mut argb = 0u32;
                if unsafe { GdipBitmapGetPixel(bmp, x as i32, y as i32, &mut argb) } == 0 {
                    pixels.push(argb);
                }
                x += step_x;
            }
            y += step_y;
        }
    }
    unsafe { GdipDisposeImage(bmp as *mut GpImage) };
    pick_dominant_rgb(&pixels)
}

pub fn derived_theme_palette(r: u8, g: u8, b: u8) -> [u32; 7] {
    use winrust_common::style::{mix, rgb};
    let accent = rgb(r, g, b);
    let bg = mix(rgb(10, 10, 12), accent, 0.08);
    let line = mix(rgb(28, 28, 34), accent, 0.24);
    let hover = mix(bg, accent, 0.14);
    let active = mix(bg, accent, 0.22);
    let text = mix(rgb(246, 246, 249), accent, 0.06);
    let dim = mix(rgb(142, 144, 154), accent, 0.25);
    [bg, line, hover, active, accent, text, dim]
}

pub fn apply_accent_color(r: u8, g: u8, b: u8) {
    let abgr: u32 = 0xFF00_0000 | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32);
    let argb: u32 = 0xC400_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    set_hkcu_dword(r"Software\Microsoft\Windows\DWM", "AccentColor", abgr);
    set_hkcu_dword(r"Software\Microsoft\Windows\DWM", "ColorizationColor", argb);
    set_hkcu_dword(r"Software\Microsoft\Windows\DWM", "ColorizationAfterglow", argb);
    set_hkcu_dword(r"Software\Microsoft\Windows\DWM", "EnableWindowColorization", 1);

    set_hkcu_dword(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "AccentColorMenu", abgr);
    set_hkcu_dword(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "StartColorMenu", abgr);
    set_hkcu_bin(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "AccentPalette", &accent_palette(r, g, b));

    // Switch the full 7-color DebloatedXP palette (bg, line, hover, active, accent, text, dim) to harmonize with the wallpaper
    winrust_common::style::set_custom_palette(derived_theme_palette(r, g, b));

    unsafe {
        SendNotifyMessageW(HWND_BROADCAST, WM_DWMCOLORIZATIONCOLORCHANGED, argb as usize, 1);
        let imm = sys::wide("ImmersiveColorSet");
        SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, imm.as_ptr() as isize);
    }
}

pub fn apply_color_from_image(path: &Path) -> Result<(u8, u8, u8), String> {
    let (r, g, b) = dominant_color(path).ok_or_else(|| "Could not read wallpaper colors".to_string())?;
    apply_accent_color(r, g, b);
    Ok((r, g, b))
}

fn fresh_poster(dir: &Path) -> Option<PathBuf> {
    let poster = dir.join("settings-poster.png");
    let cfg = dir.join("config.json");
    let p_time = poster.metadata().ok()?.modified().ok()?;
    let c_time = cfg.metadata().ok().and_then(|m| m.modified().ok());
    if poster.is_file() && c_time.is_none_or(|c| p_time >= c) {
        Some(poster)
    } else {
        None
    }
}

pub fn sync_colors_from_wallpaper() -> Result<(u8, u8, u8), String> {
    let st = state();
    let candidate = if st.is_live_running() || st.active_cfg {
        if !st.poster_path.is_empty() && Path::new(&st.poster_path).is_file() {
            Some(PathBuf::from(&st.poster_path))
        } else if data_dir().as_deref().and_then(fresh_poster).is_some() {
            data_dir().and_then(|d| fresh_poster(&d))
        } else if !st.live_path.is_empty() && Path::new(&st.live_path).is_file() {
            let is_img = Path::new(&st.live_path)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "gif" | "png" | "jpg" | "jpeg" | "bmp"));
            if is_img {
                Some(PathBuf::from(&st.live_path))
            } else if let (Some(ui), Some(dir)) = (ui_exe(), data_dir()) {
                let poster = dir.join("settings-poster.png");
                let meta = dir.join("settings-preview.json");
                let _ = fs::create_dir_all(&dir);
                let _ = run_hidden(&ui, &["--preview", &st.live_path, &poster.to_string_lossy(), &meta.to_string_lossy()]);
                poster.is_file().then_some(poster)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if let Some(p) = candidate {
        return apply_color_from_image(&p);
    }
    let wp = sys::string_long(HKEY_CURRENT_USER, r"Control Panel\Desktop", "WallPaper").unwrap_or_default();
    if !wp.is_empty() && Path::new(&wp).is_file() {
        return apply_color_from_image(Path::new(&wp));
    }
    Err(t!("Не найдена картинка обоев для извлечения цвета", "No wallpaper image found to extract color from", ja: "色を抽出できる壁紙画像が見つかりません", pt: "Nenhuma imagem de papel de parede encontrada para extrair cor", zh: "未找到可用于提取颜色的壁纸图片").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_json_fields_and_unescapes_paths() {
        let doc = r#"{"active":true,"path":"C:\\Users\\Me\\video.mp4","fit":"fit","state":"video","speed":1.5,"fps_cap":60,"muted":false,"volume":75,"brightness":-20,"sharpness":25}"#;
        assert_eq!(json_bool(doc, "active"), Some(true));
        assert_eq!(json_str(doc, "path").as_deref(), Some(r"C:\Users\Me\video.mp4"));
        assert_eq!(json_str(doc, "fit").as_deref(), Some("fit"));
        assert_eq!(json_str(doc, "state").as_deref(), Some("video"));
        let s = parse_live_settings(doc);
        assert_eq!((s.rate_milli, s.fps_cap, s.muted, s.volume), (1500, 60, false, 75));
        assert_eq!((s.visual[0], s.visual[4]), (-20, 25));
    }

    #[test]
    fn picks_dominant_vibrant_color() {
        let pixels = [0xFF101010, 0xFFF5F5F5, 0xFFDC143C, 0xFFD81238, 0xFF203040];
        let (r, g, b) = pick_dominant_rgb(&pixels).unwrap();
        assert!(r > 200 && g < 30 && b < 70, "expected crimson, got ({r},{g},{b})");
    }

    #[test]
    fn maps_fit_modes_and_palette() {
        assert_eq!(windows_fit_style("fill"), ("10", "0"));
        assert_eq!(windows_fit_style("fit"), ("6", "0"));
        assert_eq!(fit_index("stretch"), 2);
        let pal = accent_palette(200, 20, 40);
        assert_eq!(&pal[12..16], &[200, 20, 40, 0xFF]);
        let full = derived_theme_palette(60, 140, 240);
        assert_eq!(full[4], winrust_common::style::rgb(60, 140, 240));
        assert_ne!(full[0], full[1]);
        assert_ne!(full[1], full[2]);
    }
}
