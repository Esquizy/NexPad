use crate::{desktop::Icons, log};
use std::{
    collections::HashSet,
    mem::{size_of, zeroed},
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::Threading::*,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn steam_uri(uri: &str) {
    unsafe {
        if ShellExecuteW(
            null_mut(),
            std::ptr::null(),
            wide(uri).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOW,
        ) as usize
            <= 32
        {
            log("WARN Steam desktop command failed")
        }
    }
}
unsafe fn path(h: HWND) -> String {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return String::new();
    }
    let mut buf = [0; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(handle);
    if ok == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()
}
fn steam(p: &str) -> bool {
    p.ends_with(r"\steamwebhelper.exe") || p.ends_with(r"\steam.exe")
}
fn game(p: &str) -> bool {
    p.contains(r"\steamapps\common\")
        && !p.ends_with("launcher.exe")
        && !p.contains("crashreport")
        && !p.contains("easyanticheat")
}
struct Window {
    h: HWND,
    title: String,
    path: String,
}
unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> i32 {
    if IsWindowVisible(h) == 0 || GetWindowLongW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as i32 != 0 {
        return 1;
    }
    // Never synchronously query captions owned by the UI waiting for us.
    let mut owner = 0;
    GetWindowThreadProcessId(h, &mut owner);
    if owner == std::process::id() {
        return 1;
    }
    let path = path(h);
    if steam(&path) || game(&path) {
        let title = if steam(&path) {
            let mut text = [0; 256];
            let n = GetWindowTextW(h, text.as_mut_ptr(), 256);
            String::from_utf16_lossy(&text[..n as usize])
        } else {
            String::new()
        };
        (*(l as *mut Vec<Window>)).push(Window { h, title, path });
    }
    1
}
fn windows() -> Vec<Window> {
    unsafe {
        let mut list = Vec::<Window>::new();
        EnumWindows(Some(collect), &mut list as *mut _ as isize);
        list
    }
}
fn big(w: &Window) -> bool {
    steam(&w.path) && w.title.to_lowercase().contains("big picture")
}
fn main_window(list: &[Window]) -> Option<HWND> {
    list.iter()
        .find(|w| steam(&w.path) && w.title == "Steam")
        .map(|w| w.h)
}
fn placement(h: HWND) -> Option<WINDOWPLACEMENT> {
    unsafe {
        let mut p: WINDOWPLACEMENT = zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as _;
        (GetWindowPlacement(h, &mut p) != 0).then_some(p)
    }
}
// Keep Explorer COM objects on one apartment. Continue monitoring while the UI is hidden.
pub struct Worker(std::sync::mpsc::Sender<Action>);
#[derive(Clone, Default)]
pub struct Rules {
    pub windows: bool,
    pub icons: bool,
    pub steam: bool,
    pub focus: bool,
    pub protect: bool,
    pub recover: bool,
    pub screens: Vec<crate::display::Screen>,
    pub backup: u32,
    pub borderless: bool,
}
enum Action {
    Watch(Rules),
    Capture(std::sync::mpsc::Sender<()>),
    Restore,
    Cancel,
}
impl Worker {
    pub fn new() -> Self {
        use std::sync::mpsc::{channel, RecvTimeoutError};
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            unsafe {
                windows_sys::Win32::System::Com::CoInitializeEx(null_mut(), 2);
            }
            let mut current: Option<Session> = None;
            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(Action::Capture(done)) => {
                        if current.as_ref().is_none_or(Session::returning) {
                            current = Some(Session::capture())
                        }
                        if done.send(()).is_err() {
                            current = None
                        }
                    }
                    Ok(Action::Watch(r)) => {
                        if let Some(s) = current.as_mut() {
                            s.rules = r;
                            s.corrected = false;
                            s.missing = 0;
                        }
                    }
                    Ok(Action::Restore) => {
                        if let Some(s) = current.as_mut() {
                            s.restore()
                        }
                    }
                    Ok(Action::Cancel) => current = None,
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if current.as_mut().is_some_and(Session::tick) {
                    current = None
                }
            }
        });
        Self(tx)
    }
    pub fn capture(&self) -> Result<(), String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = self.0.send(Action::Capture(tx));
        rx.recv_timeout(Duration::from_secs(4))
            .map_err(|_| "Не удалось сохранить рабочий стол. Повторите переключение.".to_string())
    }
    pub fn watch(&self, r: Rules) {
        let _ = self.0.send(Action::Watch(r));
    }
    pub fn restore(&self) {
        let _ = self.0.send(Action::Restore);
    }
    pub fn cancel(&self) {
        let _ = self.0.send(Action::Cancel);
    }
}
struct Session {
    icons: Option<Icons>,
    steam: Option<WINDOWPLACEMENT>,
    was_big: bool,
    known: HashSet<usize>,
    attempts: std::collections::HashMap<usize, crate::focus::Attempt>,
    signal: Vec<(u32, u32, u32)>,
    rules: Rules,
    positions: Vec<(usize, u32, WINDOWPLACEMENT)>,
    missing: u8,
    corrected: bool,
    next: Instant,
    returning: Option<Instant>,
    pass: u8,
}
impl Session {
    pub fn capture() -> Self {
        let list = windows();
        let steam = main_window(&list).and_then(placement);
        let was_big = list.iter().any(big);
        let icons = Icons::read()
            .map_err(|_| log("WARN desktop capture unavailable"))
            .ok();
        log(&format!(
            "INFO captured icons={} Steam window={} Big Picture={was_big}",
            icons.is_some(),
            steam.is_some()
        ));
        Self {
            icons,
            steam,
            was_big,
            known: list
                .iter()
                .filter(|w| game(&w.path))
                .map(|w| w.h as usize)
                .collect(),
            attempts: Default::default(),
            signal: vec![],
            rules: Default::default(),
            positions: capture_positions(),
            missing: 0,
            corrected: false,
            next: Instant::now(),
            returning: None,
            pass: 0,
        }
    }
    pub fn returning(&self) -> bool {
        self.returning.is_some()
    }
    pub fn restore(&mut self) {
        if self.returning() {
            return;
        }
        if self.rules.steam && !self.was_big {
            steam_uri("steam://close/bigpicture")
        }
        self.returning = Some(Instant::now());
        self.pass = 0;
    }
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        if let Some(start) = self.returning {
            if start.elapsed() < Duration::from_millis([600, 2200, 4500][self.pass as usize]) {
                return false;
            }
            self.pass += 1;
            if self.rules.windows && self.pass == 2 {
                restore_positions(&self.positions)
            }
            if let Some(icons) = self.icons.as_ref().filter(|_| self.rules.icons) {
                match icons.restore() {
                    Ok(n) => log(&format!("INFO desktop icons repositioned={n}")),
                    Err(_) => log("WARN desktop restore failed"),
                }
            }
            if self.rules.steam && !self.was_big {
                let list = windows();
                if let Some(h) = main_window(&list) {
                    if let Some(saved) = self.steam {
                        let mut p = saved;
                        if p.showCmd == SW_SHOWMINIMIZED as u32 {
                            p.showCmd = SW_SHOWMINNOACTIVE as u32;
                        }
                        if p.showCmd == SW_SHOWNORMAL as u32 {
                            p.showCmd = SW_SHOWNOACTIVATE as u32
                        }
                        p.flags |= WPF_ASYNCWINDOWPLACEMENT;
                        let ok = unsafe { SetWindowPlacement(h, &p) };
                        log(if ok != 0 {
                            "INFO Steam placement applied"
                        } else {
                            "WARN Steam placement unavailable"
                        });
                    } else if !unsafe { IsIconic(h) != 0 } {
                        unsafe {
                            ShowWindowAsync(h, SW_MINIMIZE);
                        }
                    }
                } else if self.steam.is_some() && self.pass == 1 {
                    steam_uri("steam://open/main")
                }
            }
            return self.pass >= 3;
        }
        if now < self.next {
            return false;
        }
        self.next = now + Duration::from_millis(450);
        if self.rules.screens.is_empty()
            || crate::shell::RESCUE.load(std::sync::atomic::Ordering::Acquire) != 0
        {
            return false;
        }
        if let Ok(layout) = crate::display::active() {
            let live = layout.screens();
            let signal = live.iter().map(|s| (s.w, s.h, s.hz)).collect::<Vec<_>>();
            let target = &self.rules.screens[0];
            if !live.iter().any(|a| a.id == target.id) {
                if self.rules.recover && self.missing < 8 {
                    self.missing += 1;
                    if self.missing == 3 || self.missing == 5 {
                        let mut retry = self.rules.screens.clone();
                        if self.missing == 5 {
                            retry[0].hz = self.rules.backup
                        }
                        let _ = crate::display::recover(&retry);
                    } else if self.missing == 8 {
                        let ok = crate::display::restore_pc().is_ok();
                        crate::shell::RESCUE
                            .store(if ok { 1 } else { 2 }, std::sync::atomic::Ordering::Release);
                        crate::shell::wake();
                    }
                }
                return false;
            }
            self.missing = 0;
            if signal != self.signal {
                log(&format!("INFO display sizes and mHz {signal:?}"));
                self.signal = signal
            } else if self.rules.protect
                && !self.corrected
                && target.hz > 0
                && live
                    .iter()
                    .any(|s| s.id == target.id && s.hz > target.hz + 1000)
            {
                self.corrected = true;
                let _ = crate::display::correct(&self.rules.screens);
            }
        }
        if !self.rules.focus && !self.rules.borderless {
            return false;
        }
        let list = windows();
        self.known
            .retain(|h| list.iter().any(|w| w.h as usize == *h));
        self.attempts
            .retain(|id, _| !self.known.contains(id) && list.iter().any(|w| w.h as usize == *id));
        for w in list.iter().filter(|w| game(&w.path)) {
            let id = w.h as usize;
            if self.known.contains(&id) {
                continue;
            }
            unsafe {
                let mut r: RECT = zeroed();
                if GetWindowRect(w.h, &mut r) == 0
                    || r.right - r.left < 640
                    || r.bottom - r.top < 360
                    || IsIconic(w.h) != 0
                {
                    continue;
                }
                let width = GetSystemMetrics(SM_CXSCREEN);
                let height = GetSystemMetrics(SM_CYSCREEN);
                if r.left >= width || r.top >= height || r.right <= 0 || r.bottom <= 0 {
                    let moved = SetWindowPos(
                        w.h,
                        null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE,
                    );
                    log(if moved != 0 {
                        "INFO game reposition requested"
                    } else {
                        "WARN game reposition denied"
                    });
                }
                let fg = GetForegroundWindow();
                if self.rules.borderless && !self.attempts.contains_key(&id) {
                    fit_window(w.h, width, height);
                }
                if !self.rules.focus {
                    self.known.insert(id);
                    continue;
                }
                if fg == w.h {
                    log("INFO game already foreground");
                    self.known.insert(id);
                    continue;
                }
                let foreground = path(fg);
                if crate::OVERLAY.load(std::sync::atomic::Ordering::Relaxed) {
                    continue;
                }
                if !(fg.is_null()
                    || steam(&foreground)
                    || foreground.ends_with(r"\explorer.exe")
                    || foreground.ends_with(r"\nexpad.exe")
                    || foreground.ends_with(r"\nexpad-dev.exe"))
                {
                    self.known.insert(id);
                    continue;
                }
                let attempt = self.attempts.entry(id).or_insert_with(|| {
                    log("INFO Steam game detected");
                    Default::default()
                });
                if attempt.poll(w.h, fg, steam(&foreground)) {
                    self.known.insert(id);
                }
                break;
            }
        }
        false
    }
}
#[test]
fn game_paths() {
    assert!(game(r"d:\games\steamapps\common\sample\bin\game.exe"));
    assert!(!game(r"c:\steam\steamwebhelper.exe"));
    assert!(!game(r"d:\steamapps\common\game\launcher.exe"));
}
#[test]
#[ignore = "inspect Steam window without changing it"]
fn inspect_steam() {
    let ws = windows();
    println!(
        "main visible: {}, big: {}",
        main_window(&ws).and_then(placement).is_some(),
        ws.iter().any(big)
    );
}

// The UI waits for capture without pumping messages. GetWindowTextW on
// our own visible window would synchronously send WM_GETTEXT to that UI.
#[test]
#[ignore = "requires an interactive desktop"]
fn capture_with_blocked_window_owner() {
    unsafe {
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE,
            wide("STATIC").as_ptr(),
            wide("NexPad test").as_ptr(),
            WS_POPUP | WS_VISIBLE,
            -30000,
            -30000,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        assert!(!h.is_null());
        let w = Worker::new();
        let start = Instant::now();
        let result = w.capture();
        println!("Capture took {:?}", start.elapsed());
        DestroyWindow(h);
        result.unwrap();
        w.cancel();
    }
}

type Position = (usize, u32, WINDOWPLACEMENT);
unsafe extern "system" fn position(h: HWND, l: LPARAM) -> i32 {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == std::process::id()
        || IsWindowVisible(h) == 0
        || GetWindow(h, GW_OWNER) != null_mut()
        || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION
        || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
    {
        return 1;
    }
    let exe = path(h);
    if !exe.is_empty() && !steam(&exe) && !game(&exe) {
        if let Some(p) = placement(h) {
            (*(l as *mut Vec<Position>)).push((h as usize, pid, p))
        }
    }
    1
}
fn capture_positions() -> Vec<Position> {
    let mut out = vec![];
    unsafe {
        EnumWindows(Some(position), &mut out as *mut _ as isize);
    }
    out
}
fn restore_positions(list: &[Position]) {
    unsafe {
        for &(h, owner, mut p) in list {
            let h = h as HWND;
            let mut pid = 0;
            if GetWindowThreadProcessId(h, &mut pid) == 0 || pid != owner || IsWindowVisible(h) == 0
            {
                continue;
            }
            p.flags |= WPF_ASYNCWINDOWPLACEMENT;
            if p.showCmd == SW_SHOWNORMAL as u32 {
                p.showCmd = SW_SHOWNOACTIVATE as u32
            }
            if p.showCmd == SW_SHOWMINIMIZED as u32 {
                p.showCmd = SW_SHOWMINNOACTIVE as u32
            }
            SetWindowPlacement(h, &p);
        }
    }
}
unsafe fn fit_window(h: HWND, w: i32, height: i32) {
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    if style & WS_CAPTION != WS_CAPTION {
        return;
    }
    SetWindowLongW(
        h,
        GWL_STYLE,
        ((style & !WS_OVERLAPPEDWINDOW) | WS_POPUP) as i32,
    );
    SetWindowPos(
        h,
        null_mut(),
        0,
        0,
        w,
        height,
        SWP_ASYNCWINDOWPOS | SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER,
    );
    log("INFO borderless window requested")
}
