use gilrs::{Button::*, Gilrs};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
pub fn listen() -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let Ok(mut g) = Gilrs::new() else {
            crate::log("ERROR controller initialization");
            return;
        };
        crate::log(&format!("INFO controllers={}", g.gamepads().count()));
        let keys = [
            (South, "A/×"),
            (East, "B/○"),
            (West, "X/□"),
            (North, "Y/△"),
            (LeftTrigger, "LB/L1"),
            (RightTrigger, "RB/R1"),
            (LeftThumb, "L3"),
            (RightThumb, "R3"),
            (Start, "Start"),
            (Select, "Select"),
            (DPadUp, "↑"),
            (DPadDown, "↓"),
            (DPadLeft, "←"),
            (DPadRight, "→"),
        ];
        let mut last = String::new();
        let mut ticks = 0;
        loop {
            while let Some(e) = g.next_event() {
                match e.event {
                    gilrs::EventType::Connected => crate::log("INFO controller connected"),
                    gilrs::EventType::Disconnected => crate::log("INFO controller disconnected"),
                    _ => {}
                }
            }
            let chord = g
                .gamepads()
                .map(|(_, p)| {
                    keys.iter()
                        .filter(|(k, _)| p.is_pressed(*k))
                        .map(|(_, n)| *n)
                        .collect::<Vec<_>>()
                })
                .find(|v| v.len() >= 2)
                .unwrap_or_default()
                .join(" + ");
            if chord != last {
                ticks = 0;
                last = chord;
            }
            if !last.is_empty() && ticks < 12 {
                ticks += 1;
                if ticks == 12
                    && crate::file("settings").exists()
                    && std::fs::read_to_string(crate::file("settings"))
                        .is_ok_and(|s| s.lines().skip(1).any(|k| k == last))
                {
                    crate::shell::wake()
                }
                if ticks == 12 && tx.send(last.clone()).is_err() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(40))
        }
    });
    rx
}
