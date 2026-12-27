use crate::log;
use std::{
    mem::{size_of, zeroed},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Default)]
pub struct Attempt {
    started: Option<Instant>,
    alt_sent: bool,
    requested: bool,
}

impl Attempt {
    fn fallback_allowed(&self, steam_active: bool, idle: bool) -> bool {
        steam_active
            && idle
            && !self.alt_sent
            && self
                .started
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(450))
    }
    // Return true once the game owns focus or this launch should no longer be followed.
    pub unsafe fn poll(&mut self, game: HWND, previous: HWND, steam_active: bool) -> bool {
        if previous == game {
            log("INFO game foreground verified");
            return true;
        }
        let start = *self.started.get_or_insert_with(Instant::now);
        if start.elapsed() > Duration::from_secs(8) {
            log("WARN game focus not confirmed");
            return true;
        }
        if GetForegroundWindow() != previous
            || IsWindowVisible(game) == 0
            || crate::shell::RESCUE.load(std::sync::atomic::Ordering::Acquire) != 0
        {
            return false;
        }
        if self.requested
            && self.fallback_allowed(
                steam_active,
                (1..=254).all(|key| GetAsyncKeyState(key) >= 0),
            )
        {
            // One paired Alt press. Never cycle through unrelated windows with Alt+Tab.
            let mut keys: [INPUT; 2] = zeroed();
            for key in &mut keys {
                key.r#type = INPUT_KEYBOARD;
                key.Anonymous.ki.wVk = VK_MENU;
            }
            keys[1].Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;
            if GetForegroundWindow() != previous {
                return false;
            }
            self.alt_sent = true;
            let sent = SendInput(2, keys.as_ptr(), size_of::<INPUT>() as _);
            if sent == 1 {
                SendInput(1, &keys[1], size_of::<INPUT>() as _);
            }
            log(if sent == 2 {
                "INFO Steam focus fallback sent"
            } else {
                "WARN Steam focus fallback unavailable"
            });
            if GetForegroundWindow() != previous {
                return false;
            }
        }
        self.requested = true;
        let result = SetForegroundWindow(game);
        if GetForegroundWindow() == game {
            log("INFO game foreground verified");
            return true;
        }
        log(if result != 0 {
            "INFO game activation pending"
        } else {
            "WARN game activation declined"
        });
        false
    }
}
#[test]
fn fallback_is_limited_to_idle_steam_once() {
    let mut a = Attempt::default();
    assert!(!a.fallback_allowed(true, true));
    a.started = Some(Instant::now() - Duration::from_secs(1));
    assert!(!a.fallback_allowed(false, true));
    assert!(!a.fallback_allowed(true, false));
    assert!(a.fallback_allowed(true, true));
    a.alt_sent = true;
    assert!(!a.fallback_allowed(true, true));
}
