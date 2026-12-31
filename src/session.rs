use crate::{
    desktop::Icons,
    display::Screen,
    game_placement::{Placement, Step},
    log,
};
use std::{
    collections::{HashMap, HashSet},
    mem::{size_of, zeroed},
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        Gdi::*,
    },
    System::Threading::*,
    UI::{
        HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        Shell::ShellExecuteW,
        WindowsAndMessaging::*,
    },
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
    pid: u32,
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
        (*(l as *mut Vec<Window>)).push(Window {
            h,
            pid: owner,
            title,
            path,
        });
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
                            s.stop_game_attempts();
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
type WindowKey = (usize, u32);

impl Window {
    fn key(&self) -> WindowKey {
        (self.h as usize, self.pid)
    }
}

fn window_pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

fn still_exists(&(hwnd, pid): &WindowKey) -> bool {
    pid != 0 && window_pid(hwnd as HWND) == pid
}

fn restoring() -> bool {
    crate::shell::RESCUE.load(std::sync::atomic::Ordering::Acquire) != 0
}

unsafe fn game_window(w: &Window) -> bool {
    if !still_exists(&w.key())
        || IsWindowVisible(w.h) == 0
        || IsIconic(w.h) != 0
        || !GetWindow(w.h, GW_OWNER).is_null()
        || GetWindowLongW(w.h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE != 0
    {
        return false;
    }
    let mut bounds: RECT = zeroed();
    if GetWindowRect(w.h, &mut bounds) == 0
        || bounds.right - bounds.left < 640
        || bounds.bottom - bounds.top < 360
    {
        return false;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(
        w.h,
        DWMWA_CLOAKED as u32,
        (&mut cloaked as *mut u32).cast(),
        size_of::<u32>() as u32,
    ) < 0
        || cloaked == 0
}

fn target_monitor(screen: &Screen) -> Option<(HMONITOR, RECT)> {
    let center = POINT {
        x: screen.x + (screen.w / 2) as i32,
        y: screen.y + (screen.h / 2) as i32,
    };
    unsafe {
        let handle = MonitorFromPoint(center, MONITOR_DEFAULTTONULL);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if handle.is_null() || GetMonitorInfoW(handle, &mut info) == 0 {
            return None;
        }
        let bounds = info.rcMonitor;
        // The active DisplayConfig path is selected by display identity. Match
        // its physical desktop bounds before using the GDI monitor handle.
        (bounds.left == screen.x
            && bounds.top == screen.y
            && bounds.right - bounds.left == screen.w as i32
            && bounds.bottom - bounds.top == screen.h as i32)
            .then_some((handle, bounds))
    }
}

unsafe fn user_moving(h: HWND) -> bool {
    let mut info: GUITHREADINFO = zeroed();
    info.cbSize = size_of::<GUITHREADINFO>() as u32;
    let thread = GetWindowThreadProcessId(h, null_mut());
    thread != 0 && GetGUIThreadInfo(thread, &mut info) != 0 && info.hwndMoveSize == h
}

unsafe fn last_input() -> Option<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    (GetLastInputInfo(&mut info) != 0).then_some(info.dwTime)
}

#[test]
fn game_diagnostics_accept_only_bounded_executable_basename() {
    assert_eq!(
        diagnostic_exe(r"C:\Users\Private\Games\HogwartsLegacy.exe"),
        "HogwartsLegacy.exe"
    );
    for name in [
        "game.exe --token",
        "bad\nname.exe",
        "game.exe:stream",
        "private.txt",
    ] {
        assert_eq!(diagnostic_exe(name), "unknown");
    }
    assert_eq!(
        diagnostic_exe(&format!("{}.exe", "a".repeat(100))),
        "unknown"
    );
}

fn diagnostic_exe(path: &str) -> &str {
    path.rsplit(['\\', '/'])
        .next()
        .filter(|name| {
            name.len() <= 96
                && name.to_ascii_lowercase().ends_with(".exe")
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
        .unwrap_or("unknown")
}

fn display_number(monitor: HMONITOR) -> u32 {
    let mut info: MONITORINFOEXW = unsafe { zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) } == 0 {
        return 0;
    }
    let len = info
        .szDevice
        .iter()
        .position(|&n| n == 0)
        .unwrap_or(info.szDevice.len());
    String::from_utf16_lossy(&info.szDevice[..len])
        .strip_prefix(r"\\.\DISPLAY")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

#[derive(Default)]
struct PlacementTrace {
    exe: String,
    target: u32,
    actual: u32,
}
impl PlacementTrace {
    fn event(&self, event: &str, detail: &str) {
        log(&format!(
            "{event} exe={} target={} actual={} {detail}",
            self.exe, self.target, self.actual
        ));
    }
}

struct LaunchAttempt {
    trace: PlacementTrace,
    placement: Placement,
    focus: crate::focus::Attempt,
    placement_done: bool,
    focus_done: bool,
    was_foreground: bool,
    borderless_checked: bool,
}

impl LaunchAttempt {
    fn new(now: Instant) -> Self {
        Self {
            trace: Default::default(),
            placement: Placement::new(now),
            focus: Default::default(),
            placement_done: false,
            focus_done: false,
            was_foreground: false,
            borderless_checked: false,
        }
    }

    fn should_yield(&self, allowed: bool, owns_focus: bool) -> bool {
        !allowed || (self.was_foreground && !owns_focus)
    }
}

struct Session {
    icons: Option<Icons>,
    steam: Option<WINDOWPLACEMENT>,
    was_big: bool,
    known: HashSet<WindowKey>,
    attempts: HashMap<WindowKey, LaunchAttempt>,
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
                .map(Window::key)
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
        self.stop_game_attempts();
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
        if self.rules.screens.is_empty() || restoring() {
            self.stop_game_attempts();
            return false;
        }
        let mut active_target = None;
        if let Ok(layout) = crate::display::active() {
            let live = layout.screens();
            let signal = live.iter().map(|s| (s.w, s.h, s.hz)).collect::<Vec<_>>();
            let target = &self.rules.screens[0];
            let Some(applied) = live.iter().find(|a| a.id == target.id) else {
                self.stop_game_attempts();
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
            };
            active_target = Some(applied.clone());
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
        let Some(screen) = active_target else {
            return false;
        };
        let dpi =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if let Some((monitor, bounds)) = target_monitor(&screen) {
            self.poll_games(now, monitor, bounds);
        } else {
            self.stop_game_attempts();
        }
        if !dpi.is_null() {
            unsafe { SetThreadDpiAwarenessContext(dpi) };
        }
        false
    }

    fn stop_game_attempts(&mut self) {
        for attempt in self
            .attempts
            .values()
            .filter(|attempt| !attempt.placement_done)
        {
            attempt
                .trace
                .event("INFO game placement stopped", "reason=session-ended");
        }
        self.known.extend(self.attempts.drain().map(|(key, _)| key));
    }

    fn poll_games(&mut self, now: Instant, target: HMONITOR, bounds: RECT) {
        self.known.retain(still_exists);
        self.attempts.retain(|key, attempt| {
            let exists = still_exists(key);
            if !exists && !attempt.placement_done {
                attempt
                    .trace
                    .event("INFO game placement stopped", "reason=window-closed");
            }
            exists
        });
        if crate::OVERLAY.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }

        for w in windows().iter().filter(|w| game(&w.path)) {
            let key = w.key();
            if self.known.contains(&key) {
                continue;
            }
            unsafe {
                if !game_window(w) {
                    if IsIconic(w.h) != 0 {
                        if let Some(attempt) = self.attempts.remove(&key) {
                            self.known.insert(key);
                            if !attempt.placement_done {
                                attempt
                                    .trace
                                    .event("INFO game placement stopped", "reason=minimized");
                            }
                        }
                    }
                    continue;
                }
                let foreground = GetForegroundWindow();
                let owns_focus = foreground == w.h;
                let foreground_path = if owns_focus {
                    String::new()
                } else {
                    path(foreground)
                };
                let steam_active = steam(&foreground_path);
                let allowed = owns_focus
                    || foreground.is_null()
                    || steam_active
                    || window_pid(foreground) == std::process::id()
                    || foreground_path.ends_with(r"\explorer.exe");
                let monitor = MonitorFromWindow(w.h, MONITOR_DEFAULTTONULL);
                let launch = self.attempts.entry(key).or_insert_with(|| {
                    let mut launch = LaunchAttempt::new(now);
                    launch.trace.exe = diagnostic_exe(&w.path).into();
                    launch.trace.target = display_number(target);
                    launch.trace.actual = display_number(monitor);
                    launch
                        .trace
                        .event("INFO game placement detected", "reason=eligible-window");
                    launch
                });
                let moving = user_moving(w.h);
                if launch.should_yield(allowed, owns_focus) || (launch.placement_done && moving) {
                    self.known.insert(key);
                    if !launch.placement_done {
                        launch.trace.actual = display_number(monitor);
                        launch.trace.event(
                            "INFO game placement stopped",
                            "reason=foreground-or-user-movement",
                        );
                    }
                    self.attempts.remove(&key);
                    continue;
                }
                launch.was_foreground |= owns_focus;

                if restoring() || GetForegroundWindow() != foreground || !still_exists(&key) {
                    return;
                }
                if !launch.placement_done {
                    let step = launch.placement.poll(
                        now,
                        monitor as usize,
                        target as usize,
                        last_input(),
                        moving,
                    );
                    if step != Step::Wait {
                        launch.trace.actual = display_number(monitor);
                    }
                    if step == Step::Cancelled {
                        self.known.insert(key);
                        launch
                            .trace
                            .event("INFO game placement stopped", "reason=user-movement");
                        self.attempts.remove(&key);
                        continue;
                    }
                    let fitted = if self.rules.borderless
                        && !launch.borderless_checked
                        && matches!(step, Step::Wait | Step::Move(_))
                    {
                        launch.borderless_checked = true;
                        fit_window(w.h, &bounds)
                    } else {
                        false
                    };
                    match step {
                        Step::Move(attempt) => {
                            let queued = fitted
                                || SetWindowPos(
                                    w.h,
                                    null_mut(),
                                    bounds.left,
                                    bounds.top,
                                    0,
                                    0,
                                    SWP_NOSIZE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE,
                                ) != 0;
                            launch.trace.event(
                                "INFO game placement request",
                                &format!("reason=wrong-screen attempt={attempt} queued={queued}"),
                            );
                        }
                        Step::Verified => {
                            launch.placement_done = true;
                            launch
                                .trace
                                .event("INFO game placement verified", "reason=stable-on-target");
                        }
                        Step::TimedOut => {
                            launch.placement_done = true;
                            launch
                                .trace
                                .event("WARN game placement unconfirmed", "reason=timeout");
                        }
                        Step::Wait | Step::Cancelled => {}
                    }
                }
                if !self.rules.focus {
                    launch.focus_done = true;
                } else if !launch.focus_done {
                    launch.focus_done = launch.focus.poll(w.h, foreground, steam_active);
                    // The focus fallback may have moved focus from Steam to the game.
                    launch.was_foreground |= GetForegroundWindow() == w.h;
                }
                if launch.placement_done && launch.focus_done {
                    self.known.insert(key);
                    self.attempts.remove(&key);
                }
                break;
            }
        }
    }
}

#[test]
fn game_launch_yields_after_user_changes_foreground() {
    let now = Instant::now();
    let mut launch = LaunchAttempt::new(now);
    assert!(!launch.should_yield(true, false));
    assert!(launch.should_yield(false, false));
    launch.was_foreground = true;
    assert!(!launch.should_yield(true, true));
    assert!(launch.should_yield(true, false));
}

#[test]
fn returning_to_pc_stops_pending_game_placement() {
    let now = Instant::now();
    let key = (12, 34);
    let mut session = Session {
        icons: None,
        steam: None,
        was_big: false,
        known: HashSet::new(),
        attempts: HashMap::from([(key, LaunchAttempt::new(now))]),
        signal: Vec::new(),
        rules: Rules::default(),
        positions: Vec::new(),
        missing: 0,
        corrected: false,
        next: now,
        returning: None,
        pass: 0,
    };
    session.restore();
    assert!(session.returning());
    assert!(session.attempts.is_empty());
    assert!(session.known.contains(&key));
}

#[test]
fn closed_game_handle_is_no_longer_tracked() {
    // A vanished HWND no longer has the recorded process owner.
    let mut known = HashSet::from([(0, std::process::id())]);
    known.retain(still_exists);
    assert!(known.is_empty());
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
unsafe fn fit_window(h: HWND, bounds: &RECT) -> bool {
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    if style & WS_CAPTION != WS_CAPTION {
        return false;
    }
    SetWindowLongW(
        h,
        GWL_STYLE,
        ((style & !WS_OVERLAPPEDWINDOW) | WS_POPUP) as i32,
    );
    let queued = SetWindowPos(
        h,
        null_mut(),
        bounds.left,
        bounds.top,
        bounds.right - bounds.left,
        bounds.bottom - bounds.top,
        SWP_ASYNCWINDOWPOS | SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER,
    ) != 0;
    log("INFO borderless window requested");
    queued
}
