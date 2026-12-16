//! Platform plumbing for the GPUI spike.
//!
//! Windows (the only real platform in this spike):
//! - current mode via `EnumDisplaySettingsW`
//! - one message-only window that watches `WM_DISPLAYCHANGE` and receives
//!   tray callbacks (`Shell_NotifyIconW` with `WM_APP+42` callback message)
//! - tray icon via `Shell_NotifyIconW` + `TrackPopupMenu` on right-click
//! - autostart via `HKCU\...\Run` registry value (DIY; GPUI has none)
//!
//! Other platforms: stubs returning "unavailable" — GPUI has no tray API,
//! so this module is the scored DIY cost vs Rune's built-in `App::tray`.

use std::sync::mpsc::Sender;

#[derive(Debug, Clone)]
pub enum PlatformEvent {
    DisplayChanged,
    TrayActivate,
    TrayOpen,
    TrayQuit,
}

pub fn current_mode() -> String {
    #[cfg(windows)]
    {
        windows_mode()
    }
    #[cfg(not(windows))]
    {
        "n/a (non-windows spike stub)".to_string()
    }
}

/// Spawn the watcher/tray thread. Events arrive on `tx`.
/// Returns false when the platform has no implementation.
pub fn spawn_platform(tx: Sender<PlatformEvent>) -> bool {
    #[cfg(windows)]
    {
        win32_impl::spawn(tx);
        true
    }
    #[cfg(not(windows))]
    {
        let _ = tx;
        eprintln!("wd-gpui-spike: platform watcher/tray unavailable on this OS (stub)");
        false
    }
}

/// Autostart state: Windows reads the HKCU Run value; elsewhere false.
pub fn autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        win32_impl::autostart_enabled()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32_impl::set_autostart(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("autostart unsupported on this platform (spike stub)".to_string())
    }
}

#[cfg(windows)]
fn windows_mode() -> String {
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let mut dm = DEVMODEW::default();
    // SAFETY: dm is a valid zeroed struct; the API fills it.
    unsafe {
        if EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm as *mut _).as_bool() {
            format!("{}x{}@{}", dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency)
        } else {
            "enumfail".to_string()
        }
    }
}

#[cfg(windows)]
mod win32_impl {
    use super::PlatformEvent;
    use std::sync::mpsc::Sender;
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        System::Registry::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, GetMessageW, HMENU,
            RegisterClassW, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WM_APP,
            WM_DISPLAYCHANGE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
        },
    };
    use windows::core::{PCWSTR, w};

    const TRAY_CALLBACK: u32 = WM_APP + 42;
    const MENU_OPEN: usize = 1001;
    const MENU_QUIT: usize = 1002;
    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE: &str = "WinDisplayRewriteSpike";

    pub fn autostart_enabled() -> bool {
        // SAFETY: registry read on a key we open read-only.
        unsafe {
            let mut key = windows::Win32::System::Registry::HKEY::default();
            let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().chain(std::iter::once(0)).collect();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), None, KEY_READ, &mut key).is_err() {
                return false;
            }
            let name: Vec<u16> = RUN_VALUE.encode_utf16().chain(std::iter::once(0)).collect();
            let mut buf = [0u8; 1024];
            let mut len = buf.len() as u32;
            let mut ty = REG_SZ;
            let ok = RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, Some(&mut ty), Some(buf.as_mut_ptr()), Some(&mut len)).is_ok();
            let _ = RegCloseKey(key);
            ok
        }
    }

    pub fn set_autostart(enabled: bool) -> Result<(), String> {
        // SAFETY: registry write of our own Run value.
        unsafe {
            let mut key = windows::Win32::System::Registry::HKEY::default();
            let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().chain(std::iter::once(0)).collect();
            let open_rc = RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), None, KEY_WRITE, &mut key);
            if open_rc.is_err() {
                return Err(format!("RegOpenKeyExW failed (code {})", open_rc.0));
            }
            let name: Vec<u16> = RUN_VALUE.encode_utf16().chain(std::iter::once(0)).collect();
            let result = if enabled {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let val: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(val.as_ptr().cast::<u8>(), val.len() * 2);
                RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes))
            } else {
                windows::Win32::System::Registry::RegDeleteValueW(key, PCWSTR(name.as_ptr()))
            };
            let _ = RegCloseKey(key);
            if result.is_err() {
                Err(format!("registry write failed (code {})", result.0))
            } else {
                Ok(())
            }
        }
    }

    static TX: std::sync::Mutex<Option<Sender<PlatformEvent>>> = std::sync::Mutex::new(None);

    pub fn spawn(tx: Sender<PlatformEvent>) {
        if let Ok(mut g) = TX.lock() {
            *g = Some(tx);
        }
        std::thread::spawn(move || {
            // SAFETY: dedicated thread owns this window and its message loop.
            unsafe {
                let class_name = w!("WdGpuiSpikeMonitorClass");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(wnd_proc),
                    lpszClassName: class_name,
                    hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
                    ..Default::default()
                };
                if RegisterClassW(&wc) == 0 {
                    eprintln!("wd-gpui-spike: RegisterClassW failed");
                    return;
                }
                let hwnd = match CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class_name,
                    w!("WdGpuiSpike Monitor"),
                    WS_OVERLAPPEDWINDOW,
                    0, 0, 0, 0,
                    None,
                    None,
                    Some(GetModuleHandleW(None).unwrap_or_default().into()),
                    None,
                ) {
                    Ok(h) => h,
                    Err(e) => {
                        eprintln!("wd-gpui-spike: CreateWindowExW failed: {e}");
                        return;
                    }
                };
                add_tray_icon(hwnd);
                let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
    }

    fn send(ev: PlatformEvent) {
        if let Ok(g) = TX.lock() {
            if let Some(tx) = g.as_ref() {
                let _ = tx.send(ev);
            }
        }
    }

    fn add_tray_icon(hwnd: HWND) {
        use windows::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NOTIFYICONDATAW, Shell_NotifyIconW};
        // SAFETY: NOTIFYICONDATAW fully initialized below before the call.
        unsafe {
            let mut data = NOTIFYICONDATAW::default();
            data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = hwnd;
            data.uID = 1;
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            data.uCallbackMessage = TRAY_CALLBACK;
            // Stock globe icon: no icon asset needed for the spike.
            data.hIcon = windows::Win32::UI::WindowsAndMessaging::LoadIconW(None, windows::Win32::UI::WindowsAndMessaging::IDI_APPLICATION).unwrap_or_default();
            let tip: Vec<u16> = "WinDisplay Rewrite (GPUI spike) — click to open"
                .encode_utf16()
                .take(127)
                .chain(std::iter::once(0))
                .collect();
            let n = tip.len().min(data.szTip.len());
            data.szTip[..n].copy_from_slice(&tip[..n]);
            let _ = Shell_NotifyIconW(windows::Win32::UI::Shell::NIM_ADD, &data);
        }
    }

    fn show_tray_menu(hwnd: HWND) {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreatePopupMenu, DestroyMenu, GetCursorPos, TPM_RETURNCMD, TrackPopupMenu,
        };
        // SAFETY: menu handles owned locally, destroyed after tracking.
        unsafe {
            let menu = match CreatePopupMenu() {
                Ok(m) => m,
                Err(_) => return,
            };
            let open_s: Vec<u16> = "Open Window\0".encode_utf16().collect();
            let quit_s: Vec<u16> = "Quit\0".encode_utf16().collect();
            let _ = windows::Win32::UI::WindowsAndMessaging::AppendMenuW(menu, windows::Win32::UI::WindowsAndMessaging::MF_STRING, MENU_OPEN, PCWSTR(open_s.as_ptr()));
            let _ = windows::Win32::UI::WindowsAndMessaging::AppendMenuW(menu, windows::Win32::UI::WindowsAndMessaging::MF_STRING, MENU_QUIT, PCWSTR(quit_s.as_ptr()));
            let mut pt = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut pt);
            // Win32 requires the foreground window to own the menu for dismissal tracking.
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD,
                pt.x,
                pt.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            match cmd.0 as u32 as usize {
                MENU_OPEN => send(PlatformEvent::TrayOpen),
                MENU_QUIT => send(PlatformEvent::TrayQuit),
                _ => {}
            }
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_DISPLAYCHANGE => {
                send(PlatformEvent::DisplayChanged);
                LRESULT(0)
            }
            m if m == TRAY_CALLBACK => {
                // lparam low word = mouse message (WM_LBUTTONUP=0x202, WM_RBUTTONUP=0x205)
                match (lparam.0 & 0xFFFF) as u32 {
                    0x0202 => send(PlatformEvent::TrayActivate),
                    0x0205 => show_tray_menu(hwnd),
                    _ => {}
                }
                LRESULT(0)
            }
            _ => {
                // SAFETY: standard passthrough.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }
}
