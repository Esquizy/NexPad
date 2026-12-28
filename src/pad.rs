use crate::log;
use gilrs::{
    ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat, Replay, Ticks},
    Axis,
    Button::*,
    Gilrs, PowerInfo,
};
use std::{
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};
pub const XBOX: [&str; 16] = [
    "A", "B", "X", "Y", "LB", "RB", "L3", "R3", "Menu", "View", "↑", "↓", "←", "→", "LT", "RT",
];
pub const PS: [&str; 16] = [
    "×", "○", "□", "△", "L1", "R1", "L3", "R3", "Options", "Share", "↑", "↓", "←", "→", "L2", "R2",
];
pub const UP: u32 = 1 << 10;
pub const DOWN: u32 = 1 << 11;
pub const LEFT: u32 = 1 << 12;
pub const RIGHT: u32 = 1 << 13;
pub fn legacy(s: &str) -> u32 {
    let old = [
        "A/×", "B/○", "X/□", "Y/△", "LB/L1", "RB/R1", "L3", "R3", "Start", "Select", "↑", "↓", "←",
        "→",
    ];
    s.split(" + ")
        .filter_map(|s| old.iter().position(|k| *k == s.trim()))
        .fold(0, |m, i| m | (1 << i))
}
pub fn label(mask: u32, ps: bool) -> String {
    (if ps { PS } else { XBOX })
        .iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, s)| *s)
        .collect::<Vec<_>>()
        .join(" + ")
}
pub enum Msg {
    Info(String, bool, Option<u8>),
    Progress(f32),
    Open(Option<crate::shell::PreviousWindow>),
    Key(u32),
    SettingsKey(u32),
    Raw(u32),
    Disconnected,
}
pub enum Cmd {
    Config(u32, u32),
    Menu(bool),
    Settings(bool),
    Record(bool),
    Rumble,
}
pub struct Pad {
    pub tx: Sender<Cmd>,
    pub rx: Receiver<Msg>,
}
#[derive(Default)]
struct Hold {
    since: Option<Instant>,
    latched: bool,
}
impl Hold {
    fn sample(&mut self, mask: u32, want: u32, delay: u32, now: Instant) -> Option<f32> {
        if mask & want == 0 {
            self.latched = false
        }
        if !matches_chord(mask, want) || self.latched {
            return self.since.take().map(|_| 0.);
        }
        let start = *self.since.get_or_insert(now);
        let f = now.duration_since(start).as_secs_f32() * 10. / delay.max(1) as f32;
        if f >= 1. {
            self.latched = true;
            self.since = None;
        }
        Some(f.min(1.))
    }
}

// With several requested buttons, an unrelated trigger held in a game must not
// cancel the chord. Keep one-button shortcuts exact to avoid accidental calls.
fn matches_chord(mask: u32, want: u32) -> bool {
    want != 0 && mask & want == want && (mask == want || want.count_ones() > 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Native(u32),
    Mapped(gilrs::GamepadId),
}
impl Source {
    fn backend(self) -> &'static str {
        match self {
            Self::Native(_) => "XInput",
            Self::Mapped(_) => "WGI",
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub source: Source,
    pub keys: u32,
    pub axis: u32,
}
pub fn stick(x: f32, y: f32) -> u32 {
    if y > 0.62 {
        UP
    } else if y < -0.62 {
        DOWN
    } else if x > 0.62 {
        RIGHT
    } else if x < -0.62 {
        LEFT
    } else {
        0
    }
}
fn playstation(p: &gilrs::Gamepad<'_>) -> bool {
    let name = p.name().to_lowercase();
    p.vendor_id() == Some(0x54c)
        || [
            "dualshock",
            "dualsense",
            "playstation",
            "wireless controller",
        ]
        .iter()
        .any(|k| name.contains(k))
}
fn mapped(g: &mut Gilrs, samples: &mut Vec<Sample>) {
    // A continuous stream of axis events must not starve shortcut recognition.
    for _ in 0..256 {
        if g.next_event().is_none() {
            break;
        }
    }
    let native = samples.len();
    for (id, p) in g.gamepads() {
        // Ignore duplicate WGI readings of an XInput device. WGI can retain the
        // last button state when the foreground changes to Steam or a game.
        if native > 0
            && !playstation(&p)
            && (p.name().to_lowercase().contains("xbox")
                || p.name().to_lowercase().contains("xinput"))
        {
            continue;
        }
        let mut keys = 0;
        for (i, key) in [
            South,
            East,
            West,
            North,
            LeftTrigger,
            RightTrigger,
            LeftThumb,
            RightThumb,
            Start,
            Select,
            DPadUp,
            DPadDown,
            DPadLeft,
            DPadRight,
            LeftTrigger2,
            RightTrigger2,
        ]
        .into_iter()
        .enumerate()
        {
            if p.is_pressed(key) {
                keys |= 1 << i
            }
        }
        samples.push(Sample {
            source: Source::Mapped(id),
            keys,
            axis: stick(p.value(Axis::LeftStickX), p.value(Axis::LeftStickY)),
        });
    }
}
fn select(samples: &[Sample], owner: Option<Source>, want: u32, locked: bool) -> Option<Sample> {
    if locked {
        if let Some(current) = samples.iter().find(|s| Some(s.source) == owner) {
            return Some(*current);
        }
    }
    // Never combine buttons from different controllers. A complete chord takes
    // priority over stick drift on another device or duplicate Steam Input data.
    samples.iter().copied().max_by_key(|s| {
        (
            matches_chord(s.keys, want),
            s.keys != 0,
            s.axis != 0,
            matches!(s.source, Source::Native(_)),
            Some(s.source) == owner,
        )
    })
}

#[derive(Default)]
struct Input {
    hold: Hold,
    owner: Option<Source>,
    menu: bool,
    record: bool,
    neutral: bool,
    locked: bool,
    prev: u32,
    repeat: Option<Instant>,
    pending: Option<Instant>,
}
impl Input {
    fn reset(&mut self) {
        self.hold = Hold {
            latched: true,
            ..Default::default()
        };
        self.prev = 0;
        self.neutral = false;
        self.repeat = None;
    }
    fn menu(&mut self, visible: bool) {
        self.locked = visible && self.pending.is_some();
        self.menu = visible;
        self.pending = None;
        self.reset();
    }
    fn sample(&mut self, s: Sample, want: u32, delay: u32, now: Instant) -> Option<Msg> {
        if self.owner != Some(s.source) {
            self.hold.since = None;
            self.prev = 0;
            self.neutral = false;
            self.repeat = None;
            self.owner = Some(s.source);
        }
        if self.record {
            let changed = self.prev != s.keys;
            self.prev = s.keys;
            return changed.then_some(Msg::Raw(s.keys));
        }
        if self.pending.is_some() {
            return None;
        }
        if self.menu {
            let nav = (s.keys & (UP | DOWN | LEFT | RIGHT | 1 | 2)) | s.axis;
            let mut pressed = nav & !self.prev;
            self.prev = nav;
            if nav == 0 {
                if s.keys & want == 0 {
                    self.neutral = true;
                }
                self.repeat = None;
                return None;
            }
            if !self.neutral {
                return None;
            }
            self.locked = true;
            let movement = nav & (UP | DOWN | LEFT | RIGHT);
            if movement != 0 {
                if pressed != 0 {
                    self.repeat = Some(now + Duration::from_millis(390))
                } else if self.repeat.is_some_and(|t| now >= t) {
                    pressed = movement;
                    self.repeat = Some(now + Duration::from_millis(135))
                }
            }
            return (pressed != 0).then_some(Msg::Key(pressed));
        }
        let elapsed = self.hold.sample(s.keys, want, delay, now)?;
        if elapsed >= 1. {
            self.pending = Some(now);
            return Some(Msg::Open(None));
        }
        Some(Msg::Progress(elapsed))
    }
}

pub fn listen(want: u32, delay: u32) -> Pad {
    let (tx, cmd) = channel();
    let (send, rx) = channel();
    std::thread::spawn(move || {
        let mut native = crate::pad_native::Pads::default();
        let mut mapped_pads = Gilrs::new().ok();
        if mapped_pads.is_none() {
            log("WARN WGI unavailable, using XInput")
        }
        let mut input = Input::default();
        let mut want = want;
        let mut delay = delay;
        let mut samples = Vec::with_capacity(8);
        let mut effect = None;
        let mut previous_info = None;
        let mut settings_input = Input::default();
        let mut retry = 0;
        log(&format!(
            "INFO gamepad listening buttons={} hold_ms={}",
            want.count_ones(),
            delay * 100
        ));
        loop {
            while let Ok(c) = cmd.try_recv() {
                match c {
                    Cmd::Config(w, d) => {
                        want = w;
                        delay = d;
                        input.reset();
                        log(&format!(
                            "INFO shortcut configured buttons={} hold_ms={}",
                            want.count_ones(),
                            delay * 100
                        ));
                    }
                    Cmd::Settings(visible) => settings_input.menu(visible),
                    Cmd::Menu(b) => {
                        settings_input.reset();
                        input.menu(b);
                        log(if b {
                            "INFO gamepad menu acknowledged"
                        } else {
                            "INFO gamepad waiting for shortcut release"
                        })
                    }
                    Cmd::Record(b) => {
                        input.record = b;
                        input.reset();
                    }
                    Cmd::Rumble => match input.owner {
                        Some(Source::Native(i)) => crate::pad_native::rumble(i),
                        Some(Source::Mapped(id)) => {
                            if let Some(g) = mapped_pads.as_mut() {
                                if g.connected_gamepad(id).is_some_and(|p| p.is_ff_supported()) {
                                    let t = Ticks::from_ms(100);
                                    effect = EffectBuilder::new()
                                        .add_effect(BaseEffect {
                                            kind: BaseEffectType::Weak { magnitude: 24000 },
                                            scheduling: Replay {
                                                play_for: t,
                                                ..Default::default()
                                            },
                                            ..Default::default()
                                        })
                                        .repeat(Repeat::For(t))
                                        .gamepads(&[id])
                                        .finish(g)
                                        .ok();
                                    if let Some(e) = &effect {
                                        let _ = e.play();
                                    }
                                }
                            }
                        }
                        None => {}
                    },
                }
            }
            let now = Instant::now();
            samples.clear();
            native.collect(now, &mut samples);
            if let Some(g) = mapped_pads.as_mut() {
                mapped(g, &mut samples)
            }
            let selected = select(
                &samples,
                input.owner,
                want,
                input.locked || input.pending.is_some(),
            );
            if let Some(sample) = selected {
                let (name, ps, battery) = match sample.source {
                    Source::Native(i) => native.info(i),
                    Source::Mapped(id) => {
                        let p = mapped_pads.as_ref().unwrap().gamepad(id);
                        let battery = match p.power_info() {
                            PowerInfo::Discharging(v) | PowerInfo::Charging(v) => Some(v),
                            PowerInfo::Charged => Some(100),
                            _ => None,
                        };
                        (p.name().to_owned(), playstation(&p), battery)
                    }
                };
                let info = (sample.source, battery);
                if previous_info != Some(info) {
                    previous_info = Some(info);
                    log(&format!(
                        "INFO controller active via {}",
                        sample.source.backend()
                    ));
                    if send.send(Msg::Info(name, ps, battery)).is_err() {
                        break;
                    }
                }
                if settings_input.menu
                    && !input.menu
                    && !input.record
                    && input.pending.is_none()
                    && !matches_chord(sample.keys, want)
                {
                    if let Some(Msg::Key(key)) = settings_input.sample(sample, want, delay, now) {
                        if send.send(Msg::SettingsKey(key)).is_err() {
                            break;
                        }
                    }
                } else {
                    settings_input.reset();
                }
                if let Some(mut msg) = input.sample(sample, want, delay, now) {
                    let open = matches!(msg, Msg::Open(_));
                    if let Msg::Open(ref mut previous) = msg {
                        *previous = crate::shell::previous_window();
                        log(&format!(
                            "INFO shortcut recognized via {}",
                            sample.source.backend()
                        ));
                        retry = 0;
                    }
                    if send.send(msg).is_err() {
                        break;
                    }
                    if open {
                        crate::shell::wake_menu()
                    }
                }
                if let Some(request) = input.pending {
                    if request.elapsed() > Duration::from_millis(650) && retry == 0 {
                        retry = 1;
                        log("WARN menu acknowledgement delayed");
                        crate::shell::wake_menu()
                    }
                }
            } else if input.owner.is_some() {
                input = Input::default();
                previous_info = None;
                settings_input.reset();
                settings_input.owner = None;
                if send.send(Msg::Disconnected).is_err() {
                    break;
                }
                log("INFO controller disconnected")
            }
            let _ = &effect;
            std::thread::sleep(Duration::from_millis(if selected.is_some() {
                16
            } else {
                120
            }));
        }
    });
    Pad { tx, rx }
}

#[test]
fn no_repeats() {
    let mut h = Hold::default();
    let t = Instant::now();
    assert_eq!(h.sample(1, 1, 20, t), Some(0.));
    assert_eq!(h.sample(1, 1, 20, t + Duration::from_secs(2)), Some(1.));
    assert_eq!(h.sample(1, 1, 20, t + Duration::from_secs(3)), None);
    h.sample(0, 1, 20, t);
    assert_eq!(h.sample(1, 1, 20, t), Some(0.));
    assert_eq!(h.sample(3, 1, 20, t), Some(0.));
    assert_eq!(legacy("LB/L1 + RB/R1"), 48);
    assert_eq!(label(240, true), "L1 + R1 + L3 + R3")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pad(i: u32, keys: u32) -> Sample {
        Sample {
            source: Source::Native(i),
            keys,
            axis: 0,
        }
    }
    #[test]
    fn open_choose_tv_then_reopen_with_game_input() {
        let mut input = Input::default();
        let t = Instant::now();
        let chord = 48;
        let trigger = 1 << 14;
        let poll = |input: &mut Input, mask, ms| {
            input.sample(pad(0, mask), chord, 20, t + Duration::from_millis(ms))
        };
        assert!(matches!(poll(&mut input, chord, 0), Some(Msg::Progress(_))));
        assert!(matches!(poll(&mut input, chord, 2000), Some(Msg::Open(_))));
        assert!(poll(&mut input, chord, 2010).is_none());
        input.menu(true);
        assert!(poll(&mut input, chord, 2100).is_none());
        assert!(poll(&mut input, 0, 2150).is_none());
        assert!(matches!(poll(&mut input, DOWN, 2200), Some(Msg::Key(DOWN))));
        poll(&mut input, 0, 2220);
        assert!(matches!(poll(&mut input, 1, 2300), Some(Msg::Key(1))));
        input.menu(false);
        poll(&mut input, trigger, 3300);
        assert!(matches!(
            poll(&mut input, chord | trigger, 3400),
            Some(Msg::Progress(_))
        ));
        assert!(matches!(
            poll(&mut input, chord, 5399),
            Some(Msg::Progress(_))
        ));
        assert!(matches!(
            poll(&mut input, chord | trigger, 5400),
            Some(Msg::Open(_))
        ));
        input.menu(true);
        poll(&mut input, trigger, 5600);
        assert!(matches!(
            poll(&mut input, trigger | 2, 5900),
            Some(Msg::Key(2))
        ));
    }
    #[test]
    fn owner_is_not_stolen_by_another_pad() {
        let noisy = Sample {
            axis: UP,
            ..pad(0, 0)
        };
        let both = pad(1, 48);
        let owner = select(&[noisy, both], None, 48, false).unwrap().source;
        assert_eq!(owner, both.source);
        assert_eq!(
            select(&[pad(0, 48), pad(1, 0)], Some(owner), 48, true)
                .unwrap()
                .source,
            owner
        );
        assert!(!matches_chord(
            select(&[pad(0, 16), pad(1, 32)], None, 48, false)
                .unwrap()
                .keys,
            48
        ));
    }
    #[test]
    fn hold_does_not_transfer_across_controllers() {
        let mut input = Input::default();
        let t = Instant::now();
        input.sample(pad(0, 48), 48, 20, t);
        assert!(matches!(
            input.sample(pad(1, 48), 48, 20, t + Duration::from_secs(2)),
            Some(Msg::Progress(0.))
        ));
    }
}
