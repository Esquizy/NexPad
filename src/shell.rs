use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::{
    os::windows::process::CommandExt,
    process::Command,
    ptr::*,
    sync::{mpsc::Sender, OnceLock},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_F8,
};
use windows_sys::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*},
};
// Wake a hidden winit viewport even if Windows stopped sending redraw events.
pub fn wake() {
    unsafe {
        let h = FindWindowW(null(), wide("NexPad").as_ptr());
        let mut pid = 0;
        if !h.is_null()
            && GetWindowThreadProcessId(h, &mut pid) != 0
            && pid == std::process::id()
            && IsWindowVisible(h) == 0
        {
            ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
    }
}
pub static READY: AtomicBool = AtomicBool::new(false);
pub static RESCUE: AtomicU8 = AtomicU8::new(0);
const BACK: i32 = 88;
unsafe fn register(h: HWND) -> bool {
    RegisterHotKey(h, BACK, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_F8 as u32) != 0
}
#[test]
#[ignore = "checks shortcut availability on this machine"]
fn hotkey_available() {
    unsafe {
        assert!(register(null_mut()));
        assert_ne!(UnregisterHotKey(null_mut(), BACK), 0)
    }
}
static TX: OnceLock<Sender<bool>> = OnceLock::new();
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
const CLASS: &str = "NexPadTray_01";
pub fn existing() -> bool {
    unsafe {
        let h = FindWindowW(wide(CLASS).as_ptr(), null());
        if h.is_null() {
            false
        } else {
            PostMessageW(h, WM_APP + 2, 0, 0);
            true
        }
    }
}
unsafe fn icon(h: HWND, action: u32) -> bool {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = std::mem::size_of_val(&d) as _;
    d.hWnd = h;
    d.uID = 1;
    d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    d.uCallbackMessage = WM_APP + 1;
    d.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as _);
    if d.hIcon.is_null() {
        d.hIcon = LoadIconW(null_mut(), IDI_APPLICATION)
    }
    d.szTip[..7].copy_from_slice(&wide("NexPad"));
    Shell_NotifyIconW(action, &d) != 0
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_APP + 2 || (m == WM_APP + 1 && matches!(l as u32, WM_LBUTTONUP | WM_RBUTTONUP)) {
        let _ = TX.get().unwrap().send(true);
        wake();
        return 0;
    }
    if m == WM_APP + 3 {
        let _ = TX.get().unwrap().send(false);
        wake();
        return 0;
    }
    // Run independently of the rendering loop, including before the first window opens.
    if m == WM_HOTKEY && w == BACK as usize {
        crate::log("INFO emergency monitors requested");
        let mut result = Err(String::new());
        for _ in 0..3 {
            result = crate::display::restore_pc();
            if result.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        match result {
            Ok(()) => {
                crate::log("INFO emergency monitors applied");
                RESCUE.store(1, Ordering::Release);
                wake();
            }
            Err(e) => {
                crate::log(&format!("ERROR emergency {e}"));
                RESCUE.store(2, Ordering::Release)
            }
        }
        return 0;
    }
    if m == WM_CLOSE {
        UnregisterHotKey(h, BACK);
        icon(h, NIM_DELETE);
        DestroyWindow(h);
        PostQuitMessage(0);
        return 0;
    }
    if m == RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) {
        icon(h, NIM_ADD);
        return 0;
    }
    DefWindowProcW(h, m, w, l)
}
pub fn tray(tx: Sender<bool>) -> usize {
    let _ = TX.set(tx);
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let class = wide(CLASS);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.lpszClassName = class.as_ptr();
        wc.hInstance = GetModuleHandleW(null());
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        if h.is_null() || !icon(h, NIM_ADD) {
            send.send(0).ok();
            return;
        }
        let ok = register(h);
        READY.store(ok, Ordering::Release);
        crate::log(if ok {
            "INFO rescue shortcut registered"
        } else {
            "ERROR rescue shortcut unavailable"
        });
        send.send(h as usize).ok();
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    });
    recv.recv().unwrap_or(0)
}
pub fn close(h: usize) {
    if h != 0 {
        unsafe {
            PostMessageW(h as _, WM_CLOSE, 0, 0);
        }
    }
}
pub fn ps(script: &str, h: usize) -> Result<(), String> {
    let mut c = Command::new(
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/WindowsPowerShell/v1.0/powershell.exe"),
    );
    c.args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x08000000)
        .env("NP_EXE", std::env::current_exe().unwrap())
        .env("NP_VERSION", env!("CARGO_PKG_VERSION"))
        .env("NP_PID", std::process::id().to_string())
        .env("NP_WINDOW", h.to_string());
    if h != 0 {
        c.spawn().map_err(|e| e.to_string())?;
    } else if !c.status().map_err(|e| e.to_string())?.success() {
        return Err("Windows не выполнила команду".into());
    }
    Ok(())
}
pub fn startup(enable: bool) -> Result<(), String> {
    ps(
        if enable {
            r#"$ErrorActionPreference='Stop';Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' NexPad ('"'+$env:NP_EXE+'" --tray')"#
        } else {
            r#"Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' NexPad -ErrorAction SilentlyContinue;exit 0"#
        },
        0,
    )
}
pub fn shortcut() -> Result<(), String> {
    ps(
        r#"$ErrorActionPreference='Stop';$s=(New-Object -ComObject WScript.Shell).CreateShortcut([IO.Path]::Combine([Environment]::GetFolderPath('Desktop'),'NexPad.lnk'));$s.TargetPath=$env:NP_EXE;$s.Save()"#,
        0,
    )
}
