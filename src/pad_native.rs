//! Direct XInput samples do not depend on window focus or WGI events.
use crate::pad::{stick, Sample, Source};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::XboxController::*;

const KEYS: [u16; 14] = [
    XINPUT_GAMEPAD_A,
    XINPUT_GAMEPAD_B,
    XINPUT_GAMEPAD_X,
    XINPUT_GAMEPAD_Y,
    XINPUT_GAMEPAD_LEFT_SHOULDER,
    XINPUT_GAMEPAD_RIGHT_SHOULDER,
    XINPUT_GAMEPAD_LEFT_THUMB,
    XINPUT_GAMEPAD_RIGHT_THUMB,
    XINPUT_GAMEPAD_START,
    XINPUT_GAMEPAD_BACK,
    XINPUT_GAMEPAD_DPAD_UP,
    XINPUT_GAMEPAD_DPAD_DOWN,
    XINPUT_GAMEPAD_DPAD_LEFT,
    XINPUT_GAMEPAD_DPAD_RIGHT,
];

fn decode(index: u32, g: &XINPUT_GAMEPAD) -> Sample {
    let mut keys = 0u32;
    for (bit, button) in KEYS.iter().enumerate() {
        if g.wButtons & *button != 0 {
            keys |= 1 << bit
        }
    }
    if g.bLeftTrigger > XINPUT_GAMEPAD_TRIGGER_THRESHOLD as u8 {
        keys |= 1 << 14
    }
    if g.bRightTrigger > XINPUT_GAMEPAD_TRIGGER_THRESHOLD as u8 {
        keys |= 1 << 15
    }
    Sample {
        source: Source::Native(index),
        keys,
        axis: stick(g.sThumbLX as f32 / 32768., g.sThumbLY as f32 / 32768.),
    }
}
fn read(index: u32) -> Option<Sample> {
    let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
    let result = unsafe { XInputGetState(index, &mut state) };
    (result == 0).then(|| decode(index, &state.Gamepad))
}
fn battery(index: u32) -> Option<u8> {
    let mut info = XINPUT_BATTERY_INFORMATION {
        BatteryType: 0,
        BatteryLevel: 0,
    };
    if unsafe { XInputGetBatteryInformation(index, BATTERY_DEVTYPE_GAMEPAD, &mut info) } != 0
        || !matches!(info.BatteryType, BATTERY_TYPE_NIMH | BATTERY_TYPE_ALKALINE)
    {
        return None;
    }
    Some(match info.BatteryLevel {
        BATTERY_LEVEL_EMPTY => 0,
        BATTERY_LEVEL_LOW => 25,
        BATTERY_LEVEL_MEDIUM => 60,
        _ => 100,
    })
}
#[derive(Default)]
pub struct Pads {
    connected: [bool; XUSER_MAX_COUNT as usize],
    battery: [Option<u8>; XUSER_MAX_COUNT as usize],
    probe: Option<Instant>,
    refresh: Option<Instant>,
}
impl Pads {
    pub fn collect(&mut self, now: Instant, samples: &mut Vec<Sample>) {
        let probe = self.probe.is_none_or(|t| t <= now);
        let refresh = self.refresh.is_none_or(|t| t <= now);
        if probe {
            self.probe = Some(now + Duration::from_millis(850))
        }
        if refresh {
            self.refresh = Some(now + Duration::from_secs(30))
        }
        for (i, present) in self.connected.iter_mut().enumerate() {
            if !*present && !probe {
                continue;
            }
            if let Some(s) = read(i as u32) {
                if !*present || refresh {
                    self.battery[i] = battery(i as u32)
                }
                if !*present {
                    crate::log("INFO XInput connected")
                }
                *present = true;
                samples.push(s)
            } else if *present {
                *present = false;
                crate::log("INFO XInput disconnected")
            }
        }
    }
    pub fn info(&self, i: u32) -> (String, bool, Option<u8>) {
        (
            format!("Геймпад Xbox · {}", i + 1),
            false,
            self.battery[i as usize],
        )
    }
}
pub fn rumble(index: u32) {
    std::thread::spawn(move || {
        let mut motors = XINPUT_VIBRATION {
            wLeftMotorSpeed: 0,
            wRightMotorSpeed: 24000,
        };
        if unsafe { XInputSetState(index, &motors) } == 0 {
            std::thread::sleep(Duration::from_millis(100));
            motors.wRightMotorSpeed = 0;
            unsafe {
                XInputSetState(index, &motors);
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shoulders_do_not_include_stick_or_trigger_noise() {
        let mut g: XINPUT_GAMEPAD = unsafe { std::mem::zeroed() };
        g.wButtons = XINPUT_GAMEPAD_LEFT_SHOULDER | XINPUT_GAMEPAD_RIGHT_SHOULDER;
        g.sThumbLY = i16::MAX;
        g.bLeftTrigger = 20;
        let s = decode(0, &g);
        assert_eq!(s.keys, 48);
        assert_eq!(s.axis, crate::pad::UP);
        g.wButtons = KEYS.iter().fold(0, |bits, mask| bits | *mask);
        g.bLeftTrigger = 255;
        g.bRightTrigger = 255;
        assert_eq!(decode(0, &g).keys, 65535)
    }
    #[test]
    #[ignore = "Read-only native controller poll"]
    fn inventory_xinput() {
        let mut pads = Pads::default();
        let mut samples = vec![];
        pads.collect(Instant::now(), &mut samples);
        println!(
            "XInput gamepads visible to background process: {}",
            samples.len()
        );
    }
}
