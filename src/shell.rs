use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::{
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

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn startup_command(exe: &std::path::Path) -> String {
    format!("\"{}\" --tray", exe.display())
}

pub fn registered() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    registered_for(&exe)
}

pub fn registered_for(exe: &std::path::Path) -> bool {
    use winreg::{enums::*, RegKey};

    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|key| key.get_value::<String, _>("NexPad"))
        .is_ok_and(|value| value == startup_command(exe))
}

pub fn remove_registered_for(exe: &std::path::Path) -> std::io::Result<()> {
    use winreg::{enums::*, RegKey};

    if registered_for(exe) {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_SET_VALUE)?
            .delete_value("NexPad")?;
    }
    Ok(())
}

pub fn startup(enable: bool) -> std::io::Result<()> {
    use winreg::{enums::*, RegKey};

    let user = RegKey::predef(HKEY_CURRENT_USER);
    if enable {
        let exe = std::env::current_exe()?;
        let command = startup_command(&exe);
        let key = user.create_subkey(RUN)?.0;
        match key.get_value::<String, _>("NexPad") {
            Ok(existing) if existing != command => {
                return Err(std::io::Error::other(
                    "В автозапуске уже зарегистрирована другая копия NexPad",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                key.set_value("NexPad", &command)?;
                crate::ownership::autostart(true)?;
            }
            Err(error) => return Err(error),
        }
    } else if registered() {
        user.open_subkey_with_flags(RUN, KEY_SET_VALUE)?
            .delete_value("NexPad")?;
        crate::ownership::autostart(false)?;
    }
    Ok(())
}
pub fn shortcut_raw_target(path: &std::path::Path) -> Option<std::path::PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::{
        core::{Interface, HSTRING},
        Win32::{System::Com::*, UI::Shell::*},
    };
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let target = (|| {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let persist: IPersistFile = link.cast().ok()?;
            persist
                .Load(&HSTRING::from(path.as_os_str()), STGM_READ)
                .ok()?;
            let mut raw = [0; 32768];
            link.GetPath(&mut raw, std::ptr::null_mut(), SLGP_RAWPATH.0 as _)
                .ok()?;
            let len = raw.iter().position(|&n| n == 0)?;
            (len != 0).then(|| OsString::from_wide(&raw[..len]).into())
        })();
        if initialized {
            CoUninitialize();
        }
        target
    }
}

pub fn shortcut(directory: Option<&std::path::Path>) -> windows::core::Result<()> {
    let exe = std::env::current_exe()?;
    let path = shortcut_for(directory, &exe)?;
    crate::storage::record(&path, "shortcut").map_err(windows::core::Error::from)
}

pub fn shortcut_for(
    directory: Option<&std::path::Path>,
    exe: &std::path::Path,
) -> windows::core::Result<std::path::PathBuf> {
    use windows::{
        core::{Interface, HSTRING},
        Win32::{System::Com::*, UI::Shell::*},
    };
    unsafe {
        let dir = if let Some(directory) = directory {
            directory.to_owned()
        } else {
            let folder = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
            let text = folder.to_string();
            CoTaskMemFree(Some(folder.0.cast()));
            std::path::PathBuf::from(text?)
        };
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let _guards = crate::ownership::pin_directory(&dir)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        if let Some(parent) = exe.parent() {
            link.SetWorkingDirectory(&HSTRING::from(parent.as_os_str()))?;
        }
        let persist: IPersistFile = link.cast()?;
        let mut dest = dir.join("NexPad.lnk");
        for i in 2..1000 {
            if !dest.exists() {
                break;
            }
            dest = dir.join(format!("NexPad ({i}).lnk"))
        }
        if dest.exists() {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070050_u32 as i32,
            )));
        }
        let _ = link.SetRelativePath(&HSTRING::from(dest.as_os_str()), 0);
        let stage = dir.join(format!(".NexPad-{}.lnk", crate::ownership::new_id()?));
        persist.Save(&HSTRING::from(stage.as_os_str()), true)?;
        use std::os::windows::ffi::OsStrExt;
        let from: Vec<_> = stage.as_os_str().encode_wide().chain([0]).collect();
        let to: Vec<_> = dest.as_os_str().encode_wide().chain([0]).collect();
        if windows_sys::Win32::Storage::FileSystem::MoveFileExW(from.as_ptr(), to.as_ptr(), 0) == 0
        {
            return Err(windows::core::Error::from_thread());
        }
        Ok(dest)
    }
}
pub fn dialog(save: bool, diagnostic: bool) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        let mut path = [0u16; 32768];
        let default = wide(if diagnostic {
            "NexPad-diagnostics.txt"
        } else {
            "NexPad.json"
        });
        if save {
            path[..default.len()].copy_from_slice(&default)
        }
        let filter = wide(if diagnostic {
            "Отчёт\0*.txt\0"
        } else {
            "Настройки NexPad\0*.json\0"
        });
        let ext = wide(if diagnostic { "txt" } else { "json" });
        o.lStructSize = std::mem::size_of_val(&o) as _;
        o.hwndOwner = main_hwnd();
        o.lpstrFilter = filter.as_ptr();
        o.nFilterIndex = 1;
        o.lpstrFile = path.as_mut_ptr();
        o.nMaxFile = path.len() as _;
        o.lpstrDefExt = ext.as_ptr();
        o.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let ok = if save {
            GetSaveFileNameW(&mut o)
        } else {
            GetOpenFileNameW(&mut o)
        };
        if ok == 0 {
            return None;
        }
        let path = std::path::PathBuf::from(String::from_utf16_lossy(
            &path[..path.iter().position(|u| *u == 0)?],
        ));
        if !path
            .extension()?
            .to_str()?
            .eq_ignore_ascii_case(if diagnostic { "txt" } else { "json" })
        {
            return None;
        }
        Some(path)
    }
}
pub fn main_hwnd() -> HWND {
    unsafe {
        let h = FindWindowW(null(), wide("NexPad").as_ptr());
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == std::process::id() {
            h
        } else {
            null_mut()
        }
    }
}
pub fn glass(on: bool) {
    use windows_sys::Win32::Graphics::Dwm::*;
    unsafe {
        let h = main_hwnd();
        if !h.is_null() {
            for (a, v) in [
                (DWMWA_USE_IMMERSIVE_DARK_MODE, 1i32),
                (DWMWA_WINDOW_CORNER_PREFERENCE, 2),
                (
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    if on { DWMSBT_TRANSIENTWINDOW } else { 1 },
                ),
            ] {
                DwmSetWindowAttribute(h, a as _, (&v as *const i32).cast(), 4);
            }
        }
    }
}
pub fn open(s: &str) -> bool {
    unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            wide(s).as_ptr(),
            null(),
            null(),
            SW_SHOW,
        ) as usize
            > 32
    }
}
pub fn message(text: &str, question: bool) -> i32 {
    let flags = if question {
        MB_YESNOCANCEL | MB_ICONQUESTION
    } else {
        MB_OK | MB_ICONERROR
    };
    unsafe {
        MessageBoxW(
            main_hwnd(),
            wide(text).as_ptr(),
            wide("NexPad").as_ptr(),
            flags,
        )
    }
}

pub fn storage_choice(root: &std::path::Path) -> i32 {
    use windows_sys::Win32::UI::Controls::*;

    let title = wide("NexPad");
    let heading = wide("Где хранить NexPad?");
    let body = wide("Программа, профили и журналы по умолчанию хранятся в одной папке.");
    let here = wide(&format!("Использовать здесь\n{}", root.display()));
    let other = wide("Выбрать папку…\nУкажите единый каталог программы и данных.");
    let buttons = [
        TASKDIALOG_BUTTON {
            nButtonID: IDYES,
            pszButtonText: here.as_ptr(),
        },
        TASKDIALOG_BUTTON {
            nButtonID: IDNO,
            pszButtonText: other.as_ptr(),
        },
    ];
    let mut button = 0;
    let mut config: TASKDIALOGCONFIG = unsafe { std::mem::zeroed() };
    config.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
    config.dwFlags = TDF_USE_COMMAND_LINKS | TDF_ALLOW_DIALOG_CANCELLATION;
    config.pszWindowTitle = title.as_ptr();
    config.pszMainInstruction = heading.as_ptr();
    config.pszContent = body.as_ptr();
    config.cButtons = buttons.len() as u32;
    config.pButtons = buttons.as_ptr();
    config.nDefaultButton = IDYES;
    let result = unsafe { TaskDialogIndirect(&config, &mut button, null_mut(), null_mut()) };
    if result < 0 {
        return message(
            &format!(
                "Где хранить NexPad?\n\nДа — использовать здесь: {}\nНет — выбрать папку.",
                root.display()
            ),
            true,
        );
    }
    button
}

pub fn choose_folder(title: &str) -> Option<std::path::PathBuf> {
    use windows::{
        core::HSTRING,
        Win32::{Foundation::HWND, System::Com::*, UI::Shell::*},
    };
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog
            .SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        dialog.Show(Some(HWND(main_hwnd()))).ok()?;
        let path = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let value = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        value.ok().map(std::path::PathBuf::from)
    }
}

pub fn beep() {
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_OK);
    }
}
pub fn available_window(x: f32, y: f32) -> bool {
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::*;
        !MonitorFromPoint(
            POINT {
                x: x as i32,
                y: y as i32,
            },
            MONITOR_DEFAULTTONULL,
        )
        .is_null()
    }
}
pub fn is_foreground() -> bool {
    unsafe { GetForegroundWindow() == main_hwnd() }
}
pub fn activate() {
    unsafe {
        let h = main_hwnd();
        if !h.is_null() {
            ShowWindowAsync(h, SW_SHOW);
            SetForegroundWindow(h);
        }
    }
}
// Capture the original foreground owner before the input thread wakes the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviousWindow {
    handle: usize,
    pid: u32,
}
pub fn previous_window() -> Option<PreviousWindow> {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        if h.is_null() || GetWindowThreadProcessId(h, &mut pid) == 0 || pid == std::process::id() {
            return None;
        }
        Some(PreviousWindow {
            handle: h as usize,
            pid,
        })
    }
}
fn valid_target(saved: u32, current: u32, visible: bool, minimized: bool, our_focus: bool) -> bool {
    saved != 0 && saved == current && visible && !minimized && our_focus
}
// Hide on the UI thread before queued viewport commands can expose the launcher.
pub fn dismiss_overlay(previous: Option<PreviousWindow>) {
    unsafe {
        let h = main_hwnd();
        if h.is_null() {
            return;
        }
        let mut restored = false;
        if let Some(target) = previous {
            let other = target.handle as HWND;
            let mut pid = 0;
            GetWindowThreadProcessId(other, &mut pid);
            if valid_target(
                target.pid,
                pid,
                IsWindowVisible(other) != 0,
                IsIconic(other) != 0,
                GetForegroundWindow() == h,
            ) {
                restored = SetForegroundWindow(other) != 0;
            }
        }
        SetWindowPos(
            h,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
        if IsWindowVisible(h) != 0 {
            ShowWindow(h, SW_HIDE);
        }
        crate::log(&format!(
            "INFO overlay dismissed hidden={} previous={} restored={restored}",
            IsWindowVisible(h) == 0,
            previous.is_some()
        ));
    }
}
#[test]
fn focus_only_returns_to_the_original_window() {
    assert!(valid_target(12, 12, true, false, true));
    assert!(!valid_target(12, 13, true, false, true));
    assert!(!valid_target(12, 12, false, false, true));
    assert!(!valid_target(12, 12, true, true, true));
    assert!(!valid_target(12, 12, true, false, false));
}
pub fn steam_running() -> bool {
    use winreg::{enums::*, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam\ActiveProcess")
        .and_then(|k| k.get_value::<u32, _>("pid"))
        .unwrap_or_default()
        != 0
}

pub fn present() -> bool {
    unsafe { !FindWindowW(wide(CLASS).as_ptr(), null()).is_null() }
}
pub fn size() -> (f32, f32) {
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN) as f32,
            GetSystemMetrics(SM_CYSCREEN) as f32,
        )
    }
}

// The menu always follows the primary (active) screen, not the launcher monitor.
// Use physical work-area bounds so taskbar offsets and negative origins are
// respected. The native placement pass corrects the actual size after DPI changes.
pub fn primary_work_area() -> RECT {
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::*;
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as _;
        if !monitor.is_null()
            && GetMonitorInfoW(monitor, &mut info) != 0
            && info.rcWork.right > info.rcWork.left
            && info.rcWork.bottom > info.rcWork.top
        {
            return info.rcWork;
        }
    }
    let (w, h) = size();
    RECT {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    }
}

pub fn menu_origin(area: RECT, width: f32, height: f32) -> (f32, f32) {
    // When the menu is larger than the usable area, keep its top left visible.
    (
        area.left as f32 + ((area.right - area.left) as f32 - width).max(0.) * 0.5,
        area.top as f32 + ((area.bottom - area.top) as f32 - height).max(0.) * 0.5,
    )
}

// Called only on an explicit shortcut request. Make a covered, iconified or
// tray window drawable before waiting for eframe to consume the menu event.
pub fn wake_menu() {
    unsafe {
        let h = main_hwnd();
        if h.is_null() {
            return;
        }
        if IsIconic(h) != 0 {
            ShowWindowAsync(h, SW_RESTORE);
        }
        SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS,
        );
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(h, null(), 0);
    }
}
// Resolve the position again in physical pixels after the DPI transition.
// Only adjust z-order for a menu explicitly opened by the user.
pub fn place_menu() {
    unsafe {
        let h = main_hwnd();
        if h.is_null() {
            return;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut rect) == 0 {
            return;
        }
        let (w, hgt) = size();
        let (left, top) = menu_origin(
            primary_work_area(),
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
        );
        let ok = SetWindowPos(
            h,
            HWND_TOPMOST,
            left.round() as i32,
            top.round() as i32,
            0,
            0,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOSIZE,
        );
        crate::log(&format!(
            "INFO menu frame visible={} positioned={} foreground={} primary={}x{}",
            IsWindowVisible(h) != 0,
            ok != 0,
            is_foreground(),
            w,
            hgt
        ));
    }
}

#[test]
fn quick_menu_is_centered_in_primary_work_area() {
    let area = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    assert_eq!(menu_origin(area, 540., 635.), (690., 202.5));

    let tv = RECT {
        left: 0,
        top: 0,
        right: 3840,
        bottom: 2120,
    };
    // 150% DPI, actual outer size after the DPI change.
    assert_eq!(menu_origin(tv, 810., 952.5), (1515., 583.75));
}

#[test]
fn quick_menu_respects_offset_bounds_and_keeps_oversized_origin_visible() {
    let work = RECT {
        left: -1920,
        top: -60,
        right: -40,
        bottom: 1020,
    };
    assert_eq!(menu_origin(work, 540., 635.), (-1250., 162.5));
    assert_eq!(menu_origin(work, 3000., 1200.), (-1920., -60.));
}
