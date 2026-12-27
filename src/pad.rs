use gilrs::{Button::*, Gilrs};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
pub fn listen() -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let Ok(mut g) = Gilrs::new() else { return };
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
            while g.next_event().is_some() {}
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
                if ticks == 12 && tx.send(last.clone()).is_err() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(40))
        }
    });
    rx
}
