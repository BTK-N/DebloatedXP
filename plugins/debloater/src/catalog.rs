//! Win11Debloat + Bloatynosy + DebloatedXP catalog: Registry/AI/Privacy/Gaming/Edge/Update tweaks (with undo), Presets, Appx & Win32 OEM Bloat scanner/remover, Startup Apps, and MS Services.
use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use winrust_common::{reg, svc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegVal {
    Dword(u32),
    Sz(&'static str),
}

#[derive(Clone, Copy)]
pub struct RegRule {
    pub key: &'static str,
    pub name: &'static str,
    pub apply: RegVal,
    pub undo: Option<RegVal>,
}

pub struct Tweak {
    pub id: &'static str,
    pub cat: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub recommended: bool,
    pub regs: &'static [RegRule],
    pub svcs: &'static [&'static str],
    pub tasks: &'static [&'static str],
}

const fn rdw(key: &'static str, name: &'static str, apply: u32, undo: Option<u32>) -> RegRule {
    RegRule {
        key,
        name,
        apply: RegVal::Dword(apply),
        undo: match undo {
            Some(u) => Some(RegVal::Dword(u)),
            None => None,
        },
    }
}

const fn rsz(key: &'static str, name: &'static str, apply: &'static str, undo: Option<&'static str>) -> RegRule {
    RegRule {
        key,
        name,
        apply: RegVal::Sz(apply),
        undo: match undo {
            Some(u) => Some(RegVal::Sz(u)),
            None => None,
        },
    }
}

pub const TWEAKS: &[Tweak] = &[
    Tweak {
        id: "telemetry",
        cat: "Privacy & Telemetry",
        title: "Disable Windows Telemetry & Error Reporting",
        desc: "Disables AllowTelemetry, Advertising ID, Tailored Experiences, Speech privacy, Activity tracking, DiagTrack & WerSvc.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "DoNotShowFeedbackNotifications", 1, Some(0)),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AppCompat", "AITEnable", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo", "DisabledByGroupPolicy", 1, None),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy", "HasAccepted", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Input\TIPC", "Enabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackProgs", 0, Some(1)),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "PersonalizationReportingEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "DiagnosticData", 0, None),
        ],
        svcs: &["DiagTrack", "dmwappushservice", "WerSvc", "DPS", "WdiServiceHost", "WdiSystemHost", "whesvc", "TrkWks"],
        tasks: &[],
    },
    Tweak {
        id: "telemetry_tasks",
        cat: "Privacy & Telemetry",
        title: "Disable Telemetry Scheduled Tasks",
        desc: "Disables Compatibility Appraiser, CEIP Consolidator, UsbCeip, DiskDiagnosticDataCollector, DmClient & QueueReporting.",
        recommended: true,
        regs: &[],
        svcs: &[],
        tasks: &[
            r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
            r"\Microsoft\Windows\Application Experience\ProgramDataUpdater",
            r"\Microsoft\Windows\Application Experience\StartupAppTask",
            r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator",
            r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip",
            r"\Microsoft\Windows\Customer Experience Improvement Program\KernelCeipTask",
            r"\Microsoft\Windows\DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector",
            r"\Microsoft\Windows\Feedback\Siuf\DmClient",
            r"\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload",
            r"\Microsoft\Windows\Windows Error Reporting\QueueReporting",
        ],
    },
    Tweak {
        id: "activity",
        cat: "Privacy & Telemetry",
        title: "Disable Activity History & Timeline",
        desc: "Stops Windows from collecting or publishing your activity history and cross-device timeline.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "EnableActivityFeed", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "PublishUserActivities", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "UploadUserActivities", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "location",
        cat: "Privacy & Telemetry",
        title: "Disable Location Services",
        desc: "Denies system-wide location access and disables the Geolocation Service (lfsvc).",
        recommended: false,
        regs: &[
            rsz(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location", "Value", "Deny", Some("Allow")),
            rsz(r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location", "Value", "Deny", Some("Allow")),
        ],
        svcs: &["lfsvc"],
        tasks: &[],
    },
    Tweak {
        id: "find_device",
        cat: "Privacy & Telemetry",
        title: "Disable Find My Device",
        desc: "Turns off periodic background GPS/IP location reporting for Find My Device.",
        recommended: false,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\Microsoft\FindMyDevice", "AllowFindMyDevice", 0, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "copilot",
        cat: "AI Features",
        title: "Disable Windows Copilot",
        desc: "Disables Windows Copilot via policy across shell and user sessions.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot", 1, None),
            rdw(r"HKCU\Software\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot", 1, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "recall",
        cat: "AI Features",
        title: "Disable Windows Recall & Click to Do",
        desc: "Disables AI screen snapshots (Recall) and Click to Do analysis.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis", 1, None),
            rdw(r"HKCU\Software\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI", "DisableClickToDo", 1, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "ai_service",
        cat: "AI Features",
        title: "Disable Windows AI Fabric Service",
        desc: "Disables WSAIFabricSvc background AI model host service.",
        recommended: true,
        regs: &[],
        svcs: &["WSAIFabricSvc"],
        tasks: &[],
    },
    Tweak {
        id: "edge_ai",
        cat: "AI Features",
        title: "Disable Microsoft Edge AI Features",
        desc: "Disables Edge Copilot icon, AI sidebar, Compose inline, Bing Chat NTP, and AI themes via Edge policy.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "HubsSidebarEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "CopilotCDPPageContext", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "CopilotPageContext", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "Microsoft365CopilotChatIconEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "ComposeInlineEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "NewTabPageBingChatEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "BuiltInAIAPIsEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "ShareBrowsingHistoryWithCopilotSearchAllowed", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "chrome_ai",
        cat: "AI Features",
        title: "Disable Google Chrome AI Features",
        desc: "Disables Chrome Gemini integration, Help Me Write, Tab Compare, AI themes, and DevTools GenAI via policy.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "AIModeSettings", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "GeminiSettings", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "GenAILocalFoundationalModelSettings", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "HelpMeWriteSettings", 2, None),
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "HistorySearchSettings", 2, None),
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "TabCompareSettings", 2, None),
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "DevToolsGenAiSettings", 2, None),
            rdw(r"HKLM\SOFTWARE\Policies\Google\Chrome", "FindAndFillWithGeminiSettings", 2, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "paint_ai",
        cat: "AI Features",
        title: "Disable Paint AI Features",
        desc: "Disables Cocreator, Generative Fill, Image Creator, Generative Erase, and Remove Background in MS Paint.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint", "DisableCocreator", 1, None),
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint", "DisableGenerativeFill", 1, None),
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint", "DisableImageCreator", 1, None),
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint", "DisableGenerativeErase", 1, None),
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint", "DisableRemoveBackground", 1, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "notepad_ai",
        cat: "AI Features",
        title: "Disable Notepad AI Features",
        desc: "Disables Rewrite / AI features in Windows Notepad.",
        recommended: true,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\WindowsNotepad", "DisableAIFeatures", 1, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "suggestions",
        cat: "Ads & Start Menu",
        title: "Disable Windows Suggestions, Ads & Silent Installs",
        desc: "Blocks ContentDeliveryManager promoted apps, Start suggestions, Lockscreen tips, and consumer cloud content.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableWindowsConsumerFeatures", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableCloudOptimizedContent", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableSoftLanding", 1, None),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SilentInstalledAppsEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "PreInstalledAppsEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "OemPreInstalledAppsEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SystemPaneSuggestionsEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-338388Value", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-338389Value", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-353694Value", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-353696Value", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "RotatingLockScreenOverlayEnabled", 0, Some(1)),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "settings_ads",
        cat: "Ads & Start Menu",
        title: "Disable Settings 365 Ads & Cluttered Home Page",
        desc: "Hides Microsoft 365 banners and Home recommendations in Windows Settings.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableConsumerAccountStateContent", 1, None),
            rsz(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer", "SettingsPageVisibility", "hide:home", None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "bing_search",
        cat: "Ads & Start Menu",
        title: "Disable Bing Web Search in Windows Search",
        desc: "Keeps local search local without web results or Bing search suggestions.",
        recommended: true,
        regs: &[
            rdw(r"HKCU\Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", 1, None),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search", "BingSearchEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search", "CortanaConsent", 0, Some(1)),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "edge_bg",
        cat: "Ads & Start Menu",
        title: "Disable Edge Startup Boost & Background Mode",
        desc: "Stops Microsoft Edge from preloading at login or staying alive after closing.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "NewTabPageAllowedBackgroundTypes", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "brave_bloat",
        cat: "Ads & Start Menu",
        title: "Disable Brave Browser Bloat",
        desc: "Disables Brave Rewards, Wallet, VPN, Leo AI chat, Talk, and News via policy.",
        recommended: false,
        regs: &[
            rdw(r"HKLM\Software\Policies\BraveSoftware\Brave", "BraveVPNDisabled", 1, None),
            rdw(r"HKLM\Software\Policies\BraveSoftware\Brave", "BraveWalletDisabled", 1, None),
            rdw(r"HKLM\Software\Policies\BraveSoftware\Brave", "BraveAIChatEnabled", 0, None),
            rdw(r"HKLM\Software\Policies\BraveSoftware\Brave", "BraveRewardsDisabled", 1, None),
            rdw(r"HKLM\Software\Policies\BraveSoftware\Brave", "BraveTalkDisabled", 1, None),
            rdw(r"HKLM\Software\Policies\BraveSoftware\Brave", "BraveNewsDisabled", 1, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "gamedvr",
        cat: "System & Performance",
        title: "Disable Game Bar / GameDVR Background Capture",
        desc: "Turns off background screen recording overhead during games.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR", "AllowGameDVR", 0, None),
            rdw(r"HKCU\System\GameConfigStore", "GameDVR_Enabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", 0, Some(1)),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "startup_delay",
        cat: "System & Performance",
        title: "Remove Windows Login Startup Delay",
        desc: "Sets StartupDelayInMSec=0 so startup apps launch immediately without Explorer's 10s wait.",
        recommended: true,
        regs: &[rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "StartupDelayInMSec", 0, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "fast_startup",
        cat: "System & Performance",
        title: "Disable Fast Startup (Clean Shutdowns)",
        desc: "Disables HiberbootEnabled so shutdowns perform a full clean kernel reset.",
        recommended: false,
        regs: &[rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Power", "HiberbootEnabled", 0, Some(1))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "standby_net",
        cat: "System & Performance",
        title: "Disable Modern Standby Networking",
        desc: "Stops Modern Standby laptops from waking and draining battery over Wi-Fi while asleep.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Power\PowerSettings\f15576e8-98b7-4186-b944-eafa664402d9", "ACSettingIndex", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Power\PowerSettings\f15576e8-98b7-4186-b944-eafa664402d9", "DCSettingIndex", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "bg_apps",
        cat: "System & Performance",
        title: "Block Background Store Apps & P2P Updates",
        desc: "Blocks Store UWP background execution and Delivery Optimization P2P upload sharing.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy", "LetAppsRunInBackground", 2, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "wu_no_reboot",
        cat: "Windows Update",
        title: "Prevent Auto-Reboot After Windows Updates",
        desc: "Stops Windows Update from restarting your PC automatically while you are signed in.",
        recommended: true,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU", "NoAutoRebootWithLoggedOnUsers", 1, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "wu_no_drivers",
        cat: "Windows Update",
        title: "Exclude Driver Updates from Windows Update",
        desc: "Stops Windows Update from overwriting GPU or hardware drivers behind your back.",
        recommended: false,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate", "ExcludeWUDriversInQualityUpdate", 1, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "explorer_clean",
        cat: "System & Performance",
        title: "Show Known File Extensions & Hidden Files",
        desc: "Reveals file extensions (.exe/.dll) and hidden files/folders in file managers.",
        recommended: false,
        regs: &[
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideFileExt", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Hidden", 1, Some(2)),
        ],
        svcs: &[],
        tasks: &[],
    },
    // ---------- Bloatynosy: Gaming Performance Pack ----------
    Tweak {
        id: "gaming_hags",
        cat: "Gaming & Performance",
        title: "Enable Hardware Accelerated GPU Scheduling (HAGS)",
        desc: "Lets compatible GPUs schedule their own graphics work to lower input latency (requires restart).",
        recommended: false,
        regs: &[rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", 2, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "gaming_scheduler",
        cat: "Gaming & Performance",
        title: "Prioritize Games in the MMCSS Scheduler",
        desc: "Raises CPU, GPU, and I/O priority reserved by Windows Multimedia Class Scheduler for games (requires restart).",
        recommended: false,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games", "Priority", 6, Some(2)),
            rsz(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games", "Scheduling Category", "High", Some("Medium")),
            rsz(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games", "SFIO Priority", "High", Some("Normal")),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "gaming_fse",
        cat: "Gaming & Performance",
        title: "Honour Fullscreen Exclusive Mode",
        desc: "Prevents Windows from forcing exclusive-fullscreen games into borderless windowed presentation.",
        recommended: false,
        regs: &[
            rdw(r"HKCU\System\GameConfigStore", "GameDVR_HonorUserFSEBehaviorMode", 1, Some(0)),
            rdw(r"HKCU\System\GameConfigStore", "GameDVR_DXGIHonorFSEWindowsCompatible", 1, Some(0)),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "gaming_mode",
        cat: "Gaming & Performance",
        title: "Enable Windows Game Mode",
        desc: "Holds back Windows Update driver installs and background work while a game is running.",
        recommended: true,
        regs: &[rdw(r"HKCU\Software\Microsoft\GameBar", "AutoGameModeEnabled", 1, Some(0))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "gaming_lighting",
        cat: "Gaming & Performance",
        title: "Disable Windows Dynamic Lighting Takeover",
        desc: "Hands peripheral RGB lighting control back to your hardware vendor software instead of Windows Lighting.",
        recommended: false,
        regs: &[
            rdw(r"HKCU\Software\Microsoft\Lighting", "AmbientLightingEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Lighting", "ControlledByForegroundApp", 0, Some(1)),
        ],
        svcs: &[],
        tasks: &[],
    },
    // ---------- Bloatynosy: System & Responsiveness ----------
    Tweak {
        id: "power_throttling",
        cat: "System & Performance",
        title: "Disable CPU Power Throttling",
        desc: "Prevents Windows from throttling background or minimized processes on AC/desktop workloads.",
        recommended: false,
        regs: &[rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling", "PowerThrottlingOff", 1, Some(0))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "net_throttling",
        cat: "System & Performance",
        title: "Disable Multimedia Network Throttling",
        desc: "Removes the default 10-packet multimedia networking throttle (NetworkThrottlingIndex = 0xFFFFFFFF).",
        recommended: true,
        regs: &[rdw(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile", "NetworkThrottlingIndex", u32::MAX, Some(10))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "mm_cpu_priority",
        cat: "System & Performance",
        title: "Optimize Multimedia CPU Priority",
        desc: "Lowers background CPU reservation (SystemResponsiveness) from 20% to 10% for better game/media headroom.",
        recommended: true,
        regs: &[rdw(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile", "SystemResponsiveness", 10, Some(20))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "menu_delay",
        cat: "System & Performance",
        title: "Reduce Menu Show Delay (10ms)",
        desc: "Cuts submenu hover delay from 400ms to 10ms for snappier native menus.",
        recommended: true,
        regs: &[rsz(r"HKCU\Control Panel\Desktop", "MenuShowDelay", "10", Some("400"))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "fast_shutdown",
        cat: "System & Performance",
        title: "Speed Up Service Shutdown (1000ms)",
        desc: "Lowers WaitToKillServiceTimeout from 5000ms to 1000ms so shutdown waits less on hanging services.",
        recommended: true,
        regs: &[rsz(r"HKLM\SYSTEM\CurrentControlSet\Control", "WaitToKillServiceTimeout", "1000", Some("5000"))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "long_paths",
        cat: "System & Performance",
        title: "Enable NTFS Long Paths (>260 chars)",
        desc: "Lifts the legacy MAX_PATH 260-character limit for LongPathsAware apps (requires restart).",
        recommended: false,
        regs: &[rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "LongPathsEnabled", 1, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "disable_hibernation",
        cat: "System & Performance",
        title: "Disable Hibernation (Free hiberfil.sys Disk Space)",
        desc: "Turns off hibernation and Fast Startup, deleting hiberfil.sys to reclaim GBs of disk space (requires restart).",
        recommended: false,
        regs: &[
            rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\Power", "HibernateEnabled", 0, Some(1)),
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FlyoutMenuSettings", "ShowHibernateOption", 0, Some(1)),
            rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Power", "HiberbootEnabled", 0, Some(1)),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "bsod_verbose",
        cat: "System & Performance",
        title: "Show BSOD Technical Details & Verbose Boot Status",
        desc: "Shows stop codes on crash screens and detailed startup/shutdown status messages (requires restart).",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\CrashControl", "DisplayParameters", 1, Some(0)),
            rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\CrashControl", "DisableEmoticon", 1, Some(0)),
            rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "VerboseStatus", 1, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "no_bitlocker_auto",
        cat: "System & Performance",
        title: "Disable Automatic Device Encryption",
        desc: "Prevents Windows from auto-enabling BitLocker device encryption during Microsoft account sign-in.",
        recommended: false,
        regs: &[rdw(r"HKLM\SYSTEM\CurrentControlSet\Control\BitLocker", "PreventDeviceEncryption", 1, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "storage_sense",
        cat: "System & Performance",
        title: "Disable Automatic Storage Sense",
        desc: "Prevents Storage Sense from automatically purging Recycle Bin or Downloads files on a schedule.",
        recommended: false,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\StorageSense", "AllowStorageSenseGlobal", 0, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "sticky_keys",
        cat: "System & Performance",
        title: "Disable Sticky Keys 5x Shift Prompt",
        desc: "Stops 5 rapid Shift presses from interrupting games/typing with the Sticky Keys dialog.",
        recommended: false,
        regs: &[rsz(r"HKCU\Control Panel\Accessibility\StickyKeys", "Flags", "506", Some("510"))],
        svcs: &[],
        tasks: &[],
    },
    // ---------- Bloatynosy: Extra Ads & Privacy ----------
    Tweak {
        id: "explorer_ads",
        cat: "Ads & Start Menu",
        title: "Disable File Explorer Sync Provider Ads",
        desc: "Hides OneDrive/sync provider promotional banners inside File Explorer.",
        recommended: true,
        regs: &[rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "ShowSyncProviderNotifications", 0, Some(1))],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "finish_setup_ads",
        cat: "Ads & Start Menu",
        title: "Disable Finish Setup & Welcome Experience Ads",
        desc: "Stops Windows from popping up 'Finish setting up your device' and post-update Welcome screens.",
        recommended: true,
        regs: &[
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-310093Enabled", 0, Some(1)),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "cloud_clipboard",
        cat: "Privacy & Telemetry",
        title: "Disable Cross-Device Cloud Clipboard Sync",
        desc: "Keeps clipboard history local to this PC instead of syncing copied data through a Microsoft account.",
        recommended: false,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "AllowCrossDeviceClipboard", 0, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "handwriting_sharing",
        cat: "Privacy & Telemetry",
        title: "Disable Inking, Typing Personalization & Handwriting Sharing",
        desc: "Stops Windows from learning your typing/inking vocabulary, harvesting contacts, or sharing pen reports.",
        recommended: true,
        regs: &[
            rdw(r"HKCU\Software\Microsoft\InputPersonalization", "RestrictImplicitInkCollection", 1, Some(0)),
            rdw(r"HKCU\Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", 1, Some(0)),
            rdw(r"HKCU\Software\Microsoft\InputPersonalization\TrainedDataStore", "HarvestContacts", 0, Some(1)),
            rdw(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\TabletPC", "PreventHandwritingDataSharing", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\TabletPC", "PreventHandwritingDataSharing", 1, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "online_speech",
        cat: "Privacy & Telemetry",
        title: "Disable Online Speech & Narrator Cloud Services",
        desc: "Blocks cloud speech input personalization and Narrator online service lookups.",
        recommended: true,
        regs: &[
            rdw(r"HKCU\SOFTWARE\Policies\Microsoft\InputPersonalization", "AllowInputPersonalization", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\InputPersonalization", "AllowInputPersonalization", 0, None),
            rdw(r"HKCU\Software\Microsoft\Narrator\NoRoam", "OnlineServicesEnabled", 0, Some(1)),
        ],
        svcs: &[],
        tasks: &[],
    },
    // ---------- Bloatynosy: Full Edge Debloat ----------
    Tweak {
        id: "edge_shopping_side",
        cat: "Edge Debloat",
        title: "Disable Edge Shopping Assistant, Hubs Sidebar & Collections",
        desc: "Removes Edge Shopping price-tracking, Collections, Gamer Mode, and the Hubs/Discover sidebar.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "EdgeShoppingAssistantEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "EdgeCollectionsEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "GamerModeEnabled", 0, None),
            rdw(r"HKCU\Software\Policies\Microsoft\Edge", "HubsSidebarEnabled", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "edge_prompts",
        cat: "Edge Debloat",
        title: "Disable Edge Sign-in, Default Browser & First-Run Prompts",
        desc: "Stops Edge Microsoft-account sign-in prompts, default browser nags, first-run wizard, auto-import, and feedback.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "BrowserSignin", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "DefaultBrowserSettingEnabled", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "HideFirstRunExperience", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "ImportOnEachLaunch", 0, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "UserFeedbackAllowed", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "edge_ntp_clean",
        cat: "Edge Debloat",
        title: "Disable Edge New Tab Default Top Sites & Quick Links",
        desc: "Hides sponsored MSN/Office top sites and quick link shortcuts on the Edge new tab page.",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "NewTabPageHideDefaultTopSites", 1, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "NewTabPageQuickLinksEnabled", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    // ---------- Bloatynosy: More Windows Update Controls ----------
    Tweak {
        id: "wu_ask_install",
        cat: "Windows Update",
        title: "Download Updates But Ask Before Installing (Pro/Ent)",
        desc: "Sets AUOptions=3 so Windows downloads updates but waits for you before installing.",
        recommended: false,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU", "AUOptions", 3, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "wu_pause_limit",
        cat: "Windows Update",
        title: "Keep Long Update Pause Available",
        desc: "Extends Windows Update pause period limit in Settings UX (FlightSettingsMaxPauseDays=36500).",
        recommended: true,
        regs: &[
            rdw(r"HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings", "FlightSettingsMaxPauseDays", 36500, None),
            rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate", "SetDisablePauseUXAccess", 0, None),
        ],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "wu_ms_only",
        cat: "Windows Update",
        title: "Download Updates Only From Microsoft (No P2P)",
        desc: "Sets Delivery Optimization DODownloadMode=0 so updates never download from or upload to other PCs.",
        recommended: false,
        regs: &[rdw(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", 0, None)],
        svcs: &[],
        tasks: &[],
    },
    Tweak {
        id: "wu_no_device_meta",
        cat: "Windows Update",
        title: "Do Not Download Device Icons & Metadata",
        desc: "Stops Windows from downloading vendor device icons, names, and suggested apps over the network.",
        recommended: false,
        regs: &[rdw(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Device Metadata", "PreventDeviceMetadataFromNetwork", 1, Some(0))],
        svcs: &[],
        tasks: &[],
    },
];

pub struct Preset {
    pub label: &'static str,
    pub desc: &'static str,
    pub tweaks: &'static [&'static str],
}

pub const PRESETS: &[Preset] = &[
    Preset {
        label: "Privacy",
        desc: "Amnesia / Zero AI, telemetry, cloud clipboard, handwriting & tracking",
        tweaks: &[
            "telemetry", "telemetry_tasks", "activity", "location", "copilot", "recall", "ai_service",
            "edge_ai", "notepad_ai", "bing_search", "cloud_clipboard", "handwriting_sharing", "online_speech",
        ],
    },
    Preset {
        label: "Less Ads",
        desc: "Windows suggestions, Settings, File Explorer, Finish Setup & Welcome ads",
        tweaks: &["suggestions", "settings_ads", "bing_search", "explorer_ads", "finish_setup_ads"],
    },
    Preset {
        label: "Gaming",
        desc: "HAGS, MMCSS priority, FSE, Game Mode, no GameDVR/RGB/power/network throttling",
        tweaks: &[
            "gaming_hags", "gaming_scheduler", "gaming_fse", "gaming_mode", "gaming_lighting",
            "gamedvr", "power_throttling", "net_throttling", "mm_cpu_priority", "sticky_keys",
        ],
    },
    Preset {
        label: "Clean Edge",
        desc: "Edge AI, Startup Boost, Shopping Assistant, Hubs Sidebar, Prompts & Top Sites",
        tweaks: &["edge_ai", "edge_bg", "edge_shopping_side", "edge_prompts", "edge_ntp_clean"],
    },
];

fn reg_matches(r: &RegRule) -> bool {
    let path = reg::user_path(r.key);
    match r.apply {
        RegVal::Dword(v) => reg::get_dword(&path, r.name) == Some(v),
        RegVal::Sz(s) => reg::get_text(&path, r.name).is_some_and(|x| x.eq_ignore_ascii_case(s)),
    }
}

fn task_disabled(tn: &str) -> bool {
    let Ok(o) = Command::new("schtasks").args(["/Query", "/TN", tn, "/XML"]).creation_flags(0x0800_0000).output() else {
        return true; // missing task
    };
    if !o.status.success() {
        return true;
    }
    String::from_utf8_lossy(&o.stdout).contains("<Enabled>false</Enabled>")
}

pub fn tweak_is_applied(t: &Tweak) -> bool {
    let regs_ok = t.regs.iter().all(reg_matches);
    let svcs_ok = t.svcs.iter().all(|s| svc::start_mode(s).is_none_or(|m| m == "disabled"));
    let tasks_ok = t.tasks.iter().all(|tk| task_disabled(tk));
    regs_ok && svcs_ok && tasks_ok
}

fn undo_dir() -> PathBuf {
    PathBuf::from(env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into())).join("DebloatedXP")
}

fn tweak_undo_file(id: &str) -> PathBuf {
    undo_dir().join(format!("debloater-tweak-{id}.txt"))
}

pub fn apply_tweak(t: &Tweak) -> Result<(), String> {
    let uf = tweak_undo_file(t.id);
    if !uf.is_file() {
        let mut bak = String::new();
        for r in t.regs {
            let p = reg::user_path(r.key);
            let prev = match (reg::get_dword(&p, r.name), reg::get_text(&p, r.name)) {
                (Some(d), _) => format!("dw:{d}"),
                (None, Some(s)) => format!("sz:{s}"),
                _ => "none".into(),
            };
            bak.push_str(&format!("reg|{}|{}|{}\n", r.key, r.name, prev));
        }
        for &s in t.svcs {
            if let Some(m) = svc::start_mode(s) {
                bak.push_str(&format!("svc|{s}|{m}\n"));
            }
        }
        for &tk in t.tasks {
            bak.push_str(&format!("task|{tk}|enabled\n"));
        }
        let _ = fs::create_dir_all(undo_dir());
        let _ = fs::write(&uf, bak);
    }

    for r in t.regs {
        let p = reg::user_path(r.key);
        let ok = match r.apply {
            RegVal::Dword(v) => reg::set_dword(&p, r.name, v),
            RegVal::Sz(s) => reg::set_sz(&p, r.name, s),
        };
        if !ok {
            return Err(format!("Failed writing {p}\\{}", r.name));
        }
    }
    for &s in t.svcs {
        if svc::start_mode(s).is_some() {
            svc::stop(s);
            let _ = svc::set_start(s, "disabled");
        }
    }
    for &tk in t.tasks {
        let _ = Command::new("schtasks").args(["/Change", "/TN", tk, "/DISABLE"]).creation_flags(0x0800_0000).output();
    }
    Ok(())
}

pub fn restore_tweak(t: &Tweak) -> Result<(), String> {
    let uf = tweak_undo_file(t.id);
    if let Ok(txt) = fs::read_to_string(&uf) {
        for line in txt.lines() {
            let parts: Vec<&str> = line.splitn(4, '|').collect();
            match parts.as_slice() {
                ["reg", k, n, prev] => {
                    let p = reg::user_path(k);
                    if let Some(d) = prev.strip_prefix("dw:").and_then(|x| x.parse::<u32>().ok()) {
                        reg::set_dword(&p, n, d);
                    } else if let Some(s) = prev.strip_prefix("sz:") {
                        reg::set_sz(&p, n, s);
                    } else {
                        reg::delete_value(&p, n);
                    }
                }
                ["svc", s, mode] => {
                    svc::set_start(s, mode);
                }
                ["task", tk, _] => {
                    let _ = Command::new("schtasks").args(["/Change", "/TN", tk, "/ENABLE"]).creation_flags(0x0800_0000).output();
                }
                _ => {}
            }
        }
        let _ = fs::remove_file(&uf);
        return Ok(());
    }
    for r in t.regs {
        let p = reg::user_path(r.key);
        match r.undo {
            Some(RegVal::Dword(v)) => { reg::set_dword(&p, r.name, v); }
            Some(RegVal::Sz(s)) => { reg::set_sz(&p, r.name, s); }
            None => { reg::delete_value(&p, r.name); }
        }
    }
    for &s in t.svcs {
        if svc::start_mode(s) == Some("disabled") {
            svc::set_start(s, "demand");
        }
    }
    for &tk in t.tasks {
        let _ = Command::new("schtasks").args(["/Change", "/TN", tk, "/ENABLE"]).creation_flags(0x0800_0000).output();
    }
    Ok(())
}

// ========================= Bloatware Apps Scanner & Remover =========================

const BLOAT_PATTERNS: &[(&str, &str, bool)] = &[
    ("Clipchamp.Clipchamp", "Clipchamp Video Editor", true),
    ("Microsoft.BingNews", "Microsoft News", true),
    ("Microsoft.BingWeather", "MSN Weather", true),
    ("Microsoft.BingFinance", "MSN Money / Finance", true),
    ("Microsoft.BingSports", "MSN Sports", true),
    ("Microsoft.BingFoodAndDrink", "Food & Drink", true),
    ("Microsoft.BingHealthAndFitness", "Health & Fitness", true),
    ("Microsoft.BingTranslator", "Microsoft Translator", true),
    ("Microsoft.BingTravel", "MSN Travel", true),
    ("Microsoft.BingSearch", "Microsoft Bing Search", true),
    ("Microsoft.Copilot", "Microsoft Copilot App", true),
    ("Microsoft.Windows.Ai.Copilot.Provider", "Copilot AI Provider", true),
    ("Microsoft.549981C3F5F10", "Cortana", true),
    ("Microsoft.GetHelp", "Get Help", true),
    ("Microsoft.Getstarted", "Tips / Get Started", true),
    ("Microsoft.MicrosoftOfficeHub", "Microsoft 365 (Office Hub)", true),
    ("Microsoft.Office.OneNote", "OneNote for Windows 10", true),
    ("Microsoft.Office.Sway", "Sway", true),
    ("Microsoft.MicrosoftSolitaireCollection", "Solitaire & Casual Games", true),
    ("Microsoft.People", "Microsoft People", true),
    ("Microsoft.PowerAutomateDesktop", "Power Automate Desktop", true),
    ("Microsoft.PowerBIForWindows", "Microsoft Power BI", true),
    ("Microsoft.PCManager", "Microsoft PC Manager", true),
    ("Microsoft.Todos", "Microsoft To Do", true),
    ("Microsoft.WindowsAlarms", "Alarms & Clock", false),
    ("microsoft.windowscommunicationsapps", "Mail and Calendar", true),
    ("Microsoft.WindowsFeedbackHub", "Feedback Hub", true),
    ("Microsoft.WindowsMaps", "Windows Maps", true),
    ("Microsoft.WindowsSoundRecorder", "Sound Recorder", false),
    ("Microsoft.YourPhone", "Phone Link", true),
    ("Microsoft.ZuneMusic", "Media Player / Groove", false),
    ("Microsoft.ZuneVideo", "Movies & TV", false),
    ("MicrosoftCorporationII.MicrosoftFamily", "Microsoft Family", true),
    ("MicrosoftCorporationII.QuickAssist", "Quick Assist", false),
    ("MicrosoftTeams", "Microsoft Teams (Consumer)", true),
    ("MSTeams", "Microsoft Teams (New)", true),
    ("Microsoft.OutlookForWindows", "New Outlook for Windows", true),
    ("Microsoft.Windows.DevHome", "Dev Home", true),
    ("MicrosoftWindows.Client.WebExperience", "Windows Widgets / Web Experience", true),
    ("Microsoft.SkypeApp", "Skype", true),
    ("Microsoft.MixedReality.Portal", "Mixed Reality Portal", true),
    ("Microsoft.Microsoft3DViewer", "3D Viewer", true),
    ("Microsoft.3DBuilder", "3D Builder", true),
    ("Microsoft.Print3D", "Print 3D", true),
    ("Microsoft.MicrosoftJournal", "Microsoft Journal", true),
    ("Microsoft.Messaging", "Microsoft Messaging", true),
    ("Microsoft.OneConnect", "Mobile Plans (OneConnect)", true),
    ("Microsoft.NetworkSpeedTest", "Network Speed Test", true),
    ("Microsoft.XboxApp", "Xbox Console Companion", false),
    ("Microsoft.GamingApp", "Xbox App", false),
    ("Microsoft.XboxGameOverlay", "Xbox Game Bar Plugin", false),
    ("Microsoft.XboxGamingOverlay", "Xbox Game Bar", false),
    ("Microsoft.XboxSpeechToTextOverlay", "Xbox Speech Overlay", false),
    ("Microsoft.Xbox.TCUI", "Xbox TCUI", false),
    ("SpotifyAB.SpotifyMusic", "Spotify", true),
    ("Disney.", "Disney+", true),
    ("Netflix", "Netflix", true),
    ("TikTok", "TikTok", true),
    ("Facebook", "Facebook", true),
    ("Instagram", "Instagram", true),
    ("LinkedIn", "LinkedIn", true),
    ("Twitter", "X / Twitter", true),
    ("AmazonVideo", "Prime Video", true),
    ("king.com.", "Candy Crush / King Games", true),
    ("Duolingo", "Duolingo", true),
];

const PROTECTED: &[&str] = &[
    "Microsoft.WindowsStore", "Microsoft.StorePurchaseApp", "Microsoft.DesktopAppInstaller", "windows.immersivecontrolpanel",
    "Microsoft.Windows.ShellExperienceHost", "Microsoft.Windows.StartMenuExperienceHost", "Microsoft.NET", "Microsoft.VCLibs",
    "Microsoft.UI.Xaml", "Microsoft.WindowsAppRuntime", "Microsoft.SecHealthUI", "Microsoft.AAD.BrokerPlugin",
    "Microsoft.AccountsControl", "Microsoft.LockApp", "Microsoft.WindowsTerminal", "Microsoft.WindowsCalculator",
    "Microsoft.Paint", "Microsoft.ScreenSketch", "Microsoft.Windows.Photos", "Microsoft.WindowsNotepad",
];

#[derive(Clone, Debug)]
pub struct BloatApp {
    pub id: String,
    pub label: String,
    pub kind: &'static str, // "Appx" | "Provisioned" | "Installer"
    pub full_name: String,
    pub recommended: bool,
}

fn match_bloat(name: &str) -> Option<(&'static str, bool)> {
    let lc = name.to_lowercase();
    if PROTECTED.iter().any(|p| lc.starts_with(&p.to_lowercase())) {
        return None;
    }
    BLOAT_PATTERNS.iter().find_map(|&(pat, label, rec)| {
        let pl = pat.to_lowercase();
        let hit = if pat.contains('.') { lc.starts_with(&pl) } else { lc.contains(&pl) };
        hit.then_some((label, rec))
    })
}

pub fn parse_bloat_listing(output: &str) -> Vec<BloatApp> {
    let mut out = vec![];
    for l in output.lines().map(str::trim) {
        let f: Vec<&str> = l.split('|').collect();
        if f.iter().any(|x| x.contains('\'')) {
            continue;
        }
        match f.as_slice() {
            ["appx", full, name, nonrem] if *nonrem != "True" => {
                if let Some((label, rec)) = match_bloat(name) {
                    out.push(BloatApp { id: format!("appx:{full}"), label: format!("{label} ({name})"), kind: "Appx", full_name: full.to_string(), recommended: rec });
                }
            }
            ["prov", pkg, name] => {
                if let Some((label, rec)) = match_bloat(name) {
                    out.push(BloatApp { id: format!("prov:{pkg}"), label: format!("{label} [Provisioned]"), kind: "Provisioned", full_name: pkg.to_string(), recommended: rec });
                }
            }
            _ => {}
        }
    }
    out
}

pub fn onedrive_setup() -> Option<PathBuf> {
    let root = PathBuf::from(env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    ["SysWOW64", "System32"].iter().map(|d| root.join(d).join("OneDriveSetup.exe")).find(|p| p.is_file())
}

pub fn edge_setup() -> Option<PathBuf> {
    let base = PathBuf::from(env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into())).join(r"Microsoft\Edge\Application");
    let mut vs: Vec<PathBuf> = fs::read_dir(base).ok()?.flatten().map(|e| e.path().join(r"Installer\setup.exe")).filter(|p| p.is_file()).collect();
    vs.sort();
    vs.pop()
}

const WIN32_PROTECTED: &[&str] = &[
    "microsoft visual c++", "microsoft .net runtime", "microsoft .net host", "microsoft asp.net core",
    "microsoft windows desktop runtime", "microsoft edge", "microsoft update health tools",
    "windows driver package", "application compatibility fix database", "intel(r) chipset",
    "intel(r) management engine", "realtek", "nvidia", "amd software",
];

const WIN32_BLOAT: &[&str] = &[
    "mcafee", "norton 360", "norton security", "nortonlifelock", "avast", "avg",
    "wildtangent", "booking.com", "expressvpn", "keeper password", "cyberlink power",
    "nitro pdf", "wps office", "candy crush",
];

pub fn match_win32_bloat(display: &str, publisher: &str) -> bool {
    let hay = format!("{} {}", display.to_lowercase(), publisher.to_lowercase());
    if WIN32_PROTECTED.iter().any(|p| hay.contains(p)) {
        return false;
    }
    WIN32_BLOAT.iter().any(|b| hay.contains(b))
}

pub fn build_win32_uninstall_cmd(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.to_ascii_lowercase().contains("msiexec") {
        // Turn interactive MSI modify/install command (`/I{GUID}`) into uninstall (`/X{GUID}`).
        if let Some(pos) = trimmed.to_ascii_lowercase().find("/i") {
            let after = trimmed[pos + 2..].trim_start();
            if after.starts_with('{') {
                return format!("{}/X{}", &trimmed[..pos], &trimmed[pos + 2..]);
            }
        }
    }
    trimmed.to_string()
}

fn scan_win32_bloat() -> Vec<BloatApp> {
    let hives = [
        ("HKLM64", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        ("HKLM32", r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        ("HKCU", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];
    let mut out = vec![];
    for &(tag, base) in &hives {
        let base_p = reg::user_path(base);
        for sub in reg::subkeys(&base_p) {
            let key = format!(r"{base_p}\{sub}");
            if reg::get_dword(&key, "SystemComponent") == Some(1) {
                continue;
            }
            let Some(name) = reg::get_text(&key, "DisplayName").filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            let pub_str = reg::get_text(&key, "Publisher").unwrap_or_default();
            if !match_win32_bloat(&name, &pub_str) {
                continue;
            }
            let cmd = reg::get_text(&key, "QuietUninstallString")
                .filter(|s| !s.trim().is_empty())
                .or_else(|| reg::get_text(&key, "UninstallString").filter(|s| !s.trim().is_empty()));
            let Some(cmd) = cmd else { continue };
            let cmd = build_win32_uninstall_cmd(&cmd);
            let label = if pub_str.trim().is_empty() {
                name
            } else {
                format!("{name} — {}", pub_str.trim())
            };
            out.push(BloatApp {
                id: format!("win32:{tag}:{sub}"),
                label,
                kind: "Win32",
                full_name: cmd,
                recommended: true,
            });
        }
    }
    out
}

pub fn scan_bloat_apps() -> Vec<BloatApp> {
    let mut out = vec![];
    let o = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", r#"Get-AppxPackage -AllUsers | ForEach-Object { "appx|$($_.PackageFullName)|$($_.Name)|$($_.NonRemovable)" }; Get-AppxProvisionedPackage -Online | ForEach-Object { "prov|$($_.PackageName)|$($_.DisplayName)" }"#])
        .creation_flags(0x0800_0000)
        .output();
    if let Ok(o) = o {
        out = parse_bloat_listing(&String::from_utf8_lossy(&o.stdout));
    }
    out.extend(scan_win32_bloat());
    if onedrive_setup().is_some() {
        out.push(BloatApp { id: "sys:onedrive".into(), label: "Microsoft OneDrive (Desktop Sync Client)".into(), kind: "Installer", full_name: "OneDrive".into(), recommended: false });
    }
    if edge_setup().is_some() {
        out.push(BloatApp { id: "sys:edge".into(), label: "Microsoft Edge Browser (Uninstaller)".into(), kind: "Installer", full_name: "Edge".into(), recommended: false });
    }
    out
}

pub fn remove_bloat_apps(items: &[&BloatApp]) -> (usize, Vec<String>) {
    let mut script = String::new();
    let mut count = 0;
    let mut errs = vec![];
    for a in items {
        if a.kind != "Win32" && a.full_name.contains('\'') {
            continue;
        }
        match a.kind {
            "Appx" => {
                script.push_str(&format!("Remove-AppxPackage -AllUsers -Package '{}' -ErrorAction SilentlyContinue;\n", a.full_name));
                count += 1;
            }
            "Provisioned" => {
                script.push_str(&format!("Remove-AppxProvisionedPackage -Online -PackageName '{}' -ErrorAction SilentlyContinue | Out-Null;\n", a.full_name));
                count += 1;
            }
            "Win32" => {
                match Command::new("cmd").args(["/C", &a.full_name]).creation_flags(0x0800_0000).output() {
                    Ok(o) if o.status.success() => count += 1,
                    Ok(o) => errs.push(format!("{}: exit {}", a.label, o.status)),
                    Err(e) => errs.push(format!("{}: {e}", a.label)),
                }
            }
            "Installer" if a.id == "sys:onedrive" => {
                if let Some(exe) = onedrive_setup() {
                    let _ = Command::new("taskkill").args(["/f", "/im", "OneDrive.exe"]).creation_flags(0x0800_0000).output();
                    let _ = Command::new(exe).arg("/uninstall").creation_flags(0x0800_0000).output();
                    count += 1;
                }
            }
            "Installer" if a.id == "sys:edge" => {
                if let Some(exe) = edge_setup() {
                    let _ = Command::new("taskkill").args(["/f", "/im", "msedge.exe"]).creation_flags(0x0800_0000).output();
                    let _ = Command::new(exe).args(["--uninstall", "--system-level", "--force-uninstall"]).creation_flags(0x0800_0000).output();
                    count += 1;
                }
            }
            _ => {}
        }
    }
    if !script.is_empty() {
        let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let b64 = b64_encode(&utf16);
        match Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &b64]).creation_flags(0x0800_0000).output() {
            Ok(o) if !o.status.success() => {
                let msg = String::from_utf8_lossy(&o.stderr).trim().to_string();
                if !msg.is_empty() {
                    errs.push(msg);
                }
            }
            Err(e) => errs.push(e.to_string()),
            _ => {}
        }
    }
    (count, errs)
}

fn b64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// Helper used by CLI flags when installer/script delegates directly.
pub fn ms_undo_file() -> &'static Path {
    Path::new(r"C:\ProgramData\DebloatedXP\undo-ms-services.txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloat_listing_protects_core_store_and_system_apps() {
        let sample = "\
appx|Clipchamp.Clipchamp_1.0_x64|Clipchamp.Clipchamp|False
appx|Microsoft.WindowsStore_224.0_x64|Microsoft.WindowsStore|False
appx|Microsoft.WindowsCalculator_11.0_x64|Microsoft.WindowsCalculator|False
appx|Microsoft.Windows.Photos_1.0_x64|Microsoft.Windows.Photos|False
appx|Microsoft.BingNews_4.0_x64|Microsoft.BingNews|False
prov|Microsoft.Teams_1.0|MSTeams
";
        let apps = parse_bloat_listing(sample);
        assert_eq!(apps.len(), 3, "{apps:?}");
        assert!(apps.iter().any(|a| a.id.starts_with("appx:Clipchamp")));
        assert!(apps.iter().any(|a| a.id.starts_with("appx:Microsoft.BingNews")));
        assert!(apps.iter().any(|a| a.id.starts_with("prov:Microsoft.Teams")));
        assert!(!apps.iter().any(|a| a.label.contains("Store") || a.label.contains("Calculator") || a.label.contains("Photos")));
    }

    #[test]
    fn all_tweaks_have_valid_unique_ids() {
        let mut ids = std::collections::HashSet::new();
        for t in TWEAKS {
            assert!(ids.insert(t.id), "duplicate tweak id {}", t.id);
            assert!(!t.title.is_empty() && !t.cat.is_empty());
        }
        assert!(TWEAKS.len() >= 45);
    }

    #[test]
    fn all_presets_reference_existing_tweaks() {
        for p in PRESETS {
            assert!(!p.tweaks.is_empty());
            for &tid in p.tweaks {
                assert!(TWEAKS.iter().any(|t| t.id == tid), "preset {} missing tweak {tid}", p.label);
            }
        }
    }

    #[test]
    fn win32_bloat_matcher_filters_oem_and_protects_runtimes() {
        assert!(match_win32_bloat("McAfee LiveSafe", "McAfee, LLC"));
        assert!(match_win32_bloat("WildTangent Games", "WildTangent"));
        assert!(match_win32_bloat("Booking.com", ""));
        assert!(match_win32_bloat("Candy Crush Saga", "King"));
        assert!(!match_win32_bloat("Microsoft Visual C++ 2022 Redistributable", "Microsoft"));
        assert!(!match_win32_bloat("NVIDIA Graphics Driver", "NVIDIA Corporation"));
        assert!(!match_win32_bloat("Realtek Audio Driver", "Realtek Semiconductor Corp."));
        assert_eq!(build_win32_uninstall_cmd("MsiExec.exe /I{1234-ABCD}"), "MsiExec.exe /X{1234-ABCD}");
    }
}
