mod desktop_menu;
mod hotkeys;
mod menu;
mod saver;
mod watchdog;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let code = match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["saver", m @ ("on" | "off")] => saver::run(*m == "on"),
        ["hotkeys"] | [] => {
            // one hook per session: wait briefly on restart/update races so the old instance releases the mutex before giving up
            unsafe {
                use windows_sys::Win32::{
                    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
                    System::Threading::CreateMutexW,
                };
                let name: Vec<u16> = "Local\\reshell-hotkeys\0".encode_utf16().collect();
                for i in 0..15 {
                    let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
                    if GetLastError() != ERROR_ALREADY_EXISTS {
                        break;
                    }
                    if !h.is_null() {
                        CloseHandle(h);
                    }
                    if i == 14 {
                        std::process::exit(0);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            unsafe { windows_sys::Win32::System::Console::FreeConsole() }; // console exe, but the hook needs no window
            // Match WH_MOUSE_LL physical coordinates across all monitors/DPI scales so desktop hit-testing covers 100% of the screen.
            unsafe {
                unsafe extern "system" {
                    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
                }
                if SetProcessDpiAwarenessContext(-4isize) == 0 {
                    windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware();
                }
            }
            std::thread::spawn(watchdog::run); // brings the taskbar back if topbar dies
            hotkeys::run() // no args: started by the launcher/Run key
        }
        _ => {
            eprintln!("usage: reshell saver on|off | hotkeys (default)");
            2
        }
    };
    std::process::exit(code);
}
