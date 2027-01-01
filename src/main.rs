#![windows_subsystem = "windows"]
mod audio;
mod config;
mod desktop;
mod display;
mod focus;
mod game_placement;
mod journal;
mod ownership;
mod pad;
mod pad_native;
mod session;
mod shell;
mod storage;
mod updates;
use journal::log;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
pub static OVERLAY: AtomicBool = AtomicBool::new(false);
fn file(name: &str) -> PathBuf {
    storage::data().join(name)
}
#[test]
#[ignore = "Read-only inventory and driver validation"]
fn inventory() {
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 2);
    }
    let v = display::devices().unwrap();
    let a = audio::list().unwrap();
    let c = config::Config::detect(&v, &a, "");
    println!(
        "screens {} audio {} active {} mic {} chord {}",
        v.len(),
        a.len(),
        a.iter().filter(|x| x.active).count(),
        audio::read(true).is_some(),
        c.chord
    );
    for p in &c.profiles {
        println!(
            "profile {} screens {:?} allowed {:?} audio {}",
            p.icon,
            p.screens.iter().map(|s| s.info()).collect::<Vec<_>>(),
            display::plan(&p.screens).map(|_| ()),
            !p.output.is_empty()
        );
    }
    assert!(!v.is_empty());
    assert!(display::active().unwrap().set(false).is_ok())
}

mod editor;
mod menu;
mod ui;
use audio::Endpoint;
use config::{Config, Profile};
use display::{Device, Screen};
use eframe::egui::{self, ViewportCommand as V, *};
use std::sync::{
    atomic::AtomicU32,
    mpsc::{channel, Receiver},
    Arc,
};
use updates::{Release, VERSION};
type Answer<T> = Receiver<Result<T, String>>;
const UPDATES_TAB: usize = 7;
struct App {
    cfg: Config,
    saved: Config,
    store: PathBuf,
    dirty: Option<Instant>,
    save_error: bool,
    devices: Vec<Device>,
    endpoints: Vec<Endpoint>,
    live: Vec<Screen>,
    current: [String; 2],
    levels: [Option<(u8, bool)>; 2],
    peak: f32,
    session: session::Worker,
    router: audio::Router,
    route: audio::Route,
    original: Option<[String; 6]>,
    active: Option<usize>,
    steam_changed: bool,
    pad: pad::Pad,
    pad_messages: Vec<pad::Msg>,
    pad_settings: bool,
    pad_name: String,
    ps: bool,
    battery: Option<u8>,
    record: Option<u32>,
    progress: f32,
    tray: Receiver<bool>,
    exit: bool,
    hidden: bool,
    opening: Option<menu::Origin>,
    parked: Option<menu::MainWindow>,
    init: bool,
    icon: TextureHandle,
    tab: usize,
    edit: usize,
    setup: bool,
    wizard: editor::Wizard,
    menu: Option<menu::Menu>,
    resume_after: Option<Instant>,
    notice: Option<(String, bool, Instant)>,
    last_scan: Instant,
    last_levels: Instant,
    startup: bool,
    release_checks: [ReleaseCheck; 2],
    install: Option<Answer<()>>,
    download: Arc<AtomicU32>,
    releases: Vec<Release>,
    history: bool,
    channel_prompt: Option<updates::Channel>,
    notes_channel: Option<updates::Channel>,
    downgrade_prompt: Option<Release>,
    update_backups: Option<Result<Vec<ownership::UpdateBackup>, String>>,
    delete_update_backup: Option<ownership::UpdateBackup>,
    feedback_category: usize,
    shared_log: Result<String, String>,
    journal_history: Option<Result<journal::History, String>>,
    journal_segment: usize,
    journal_page: u64,
    journal_text: Option<Result<String, String>>,
    journal_delete: Option<journal::HistoryPart>,
}
#[derive(Default)]
struct ReleaseCheck {
    pending: Option<Answer<Vec<Release>>>,
    checked: Option<Instant>,
    error: Option<String>,
}

fn inventory_now() -> (Vec<Device>, Vec<Endpoint>, Vec<Screen>) {
    (
        display::devices().unwrap_or_default(),
        audio::list().unwrap_or_default(),
        display::active().map(|l| l.screens()).unwrap_or_default(),
    )
}
impl App {
    fn say(&mut self, s: impl Into<String>, error: bool) {
        self.notice = Some((s.into(), error, Instant::now()));
    }
    fn result(&mut self, r: Result<(), String>, ok: &str) {
        match r {
            Ok(()) => self.say(ok, false),
            Err(e) => {
                log("WARN operation failed");
                self.say(e, true)
            }
        }
    }
    fn ps(&self) -> bool {
        self.cfg.pad_kind == 2 || self.cfg.pad_kind == 0 && self.ps
    }
    fn chord(&self) -> String {
        pad::label(self.cfg.chord, self.ps())
    }
    fn persist(&mut self) {
        self.dirty = None;
        if self.cfg == self.saved && self.store.exists() {
            return;
        }
        let track = storage::can_claim(&self.store);
        match self.cfg.save(&self.store) {
            Ok(()) => {
                if track && storage::record(&self.store, "profiles").is_err() {
                    log("WARN ownership manifest not saved");
                }
                self.saved = self.cfg.clone();
                self.save_error = false;
                log("INFO preferences saved");
            }
            Err(e) => {
                if !self.save_error {
                    log("WARN preferences not saved");
                    self.say(format!("Настройки не сохранены. {e}"), true)
                }
                self.save_error = true;
            }
        }
    }
    fn sync(&mut self, old: &Config, c: &Context) {
        if old.log_policy != self.cfg.log_policy {
            self.cfg.log_policy = self.cfg.log_policy.bounded();
            journal::set_policy(self.cfg.log_policy);
        }
        if *old == self.cfg {
            return;
        }
        if old.profiles[0].screens != self.cfg.profiles[0].screens
            && display::plan(&self.cfg.profiles[0].screens).is_ok()
        {
            display::set_home(&self.cfg.profiles[0].screens)
        }
        if old.chord != self.cfg.chord || old.hold != self.cfg.hold {
            let _ = self
                .pad
                .tx
                .send(pad::Cmd::Config(self.cfg.chord, self.cfg.hold));
        }
        if old.glass != self.cfg.glass {
            shell::glass(self.cfg.glass)
        }
        if old.scale != self.cfg.scale {
            c.set_zoom_factor(self.cfg.scale as f32 / 100.)
        }
        self.dirty = Some(Instant::now());
    }
    fn scan(&mut self) {
        let (d, a, l) = inventory_now();
        self.devices = d;
        self.endpoints = a;
        self.live = l;
        self.current = [audio::current(false), audio::current(true)];
        self.last_scan = Instant::now()
    }
    fn remember(&mut self) {
        if self.cfg.remember_volume {
            let id = audio::current(false);
            if !id.is_empty() {
                if let Some((v, _)) = audio::read(false) {
                    self.cfg.volumes.insert(id, v);
                }
            }
        }
    }
    fn audio_label(&self, p: &Profile) -> String {
        p.screens
            .first()
            .and_then(|s| self.devices.iter().find(|d| d.id == s.id))
            .map(|d| d.label.split(" · ").next().unwrap().to_string())
            .unwrap_or_default()
    }
    fn switch(&mut self, c: &Context, i: usize) {
        let p = self.cfg.profiles[i].clone();
        log(&format!(
            "INFO switching profile {i} screens={}",
            p.screens.len()
        ));
        if i != 0 && display::validate(&self.cfg.profiles[0].screens).is_err() {
            self.say("Проверьте схему ПК для возврата", true);
            return;
        }
        if let Err(e) = display::validate(&p.screens) {
            self.say(e, true);
            return;
        }
        // HDMI endpoints may only become active after the display switch.
        // Preflight informs routing without blocking display recovery/hotplug.
        let preview = audio::Route {
            profile: p.clone(),
            label: self.audio_label(&p),
            ..Default::default()
        };
        if preview.awaits_endpoint(&self.endpoints) {
            log("INFO audio endpoint pending before display switch");
        }
        let begin = i != 0 && self.original.is_none();
        self.remember();
        if begin {
            if let Err(e) = self.session.capture() {
                self.say(e, true);
                return;
            }
            let pending = self.router.pending_restore(&self.route);
            let mut original = audio::defaults();
            if let Some(pending) = pending {
                for (flow, saved) in original.chunks_exact_mut(3).zip(pending.chunks_exact(3)) {
                    if saved.iter().any(|id| !id.is_empty()) {
                        flow.clone_from_slice(saved);
                    }
                }
            }
            self.original = Some(original);
        }
        if let Err(e) = display::apply(&p.screens, i == 0) {
            if begin {
                self.session.cancel();
                self.original = None
            }
            log(&format!("ERROR switch failed {e}"));
            self.say(e, true);
            return;
        }
        self.leave_menu(c, menu::Exit::Switch);
        self.finish(i, false);
    }
    fn finish(&mut self, i: usize, rescue: bool) {
        let p = self.cfg.profiles[i].clone();
        if i == 0 {
            self.session.restore();
            self.steam_changed = false
        } else {
            self.steam_changed |= p.steam != 0;
            self.session.watch(session::Rules {
                windows: self.cfg.restore_windows,
                icons: self.cfg.restore_icons,
                steam: self.cfg.restore_steam && self.steam_changed,
                focus: p.focus,
                protect: p.protect,
                recover: self.cfg.recover,
                screens: p.screens.clone(),
                backup: p.backup_hz,
                borderless: p.borderless,
            });
        }
        self.active = Some(i);
        let label = self.audio_label(&p);
        self.route = audio::Route {
            profile: p.clone(),
            label,
            communications: self.cfg.communications,
            smooth: self.cfg.smooth,
            restore: if i == 0 {
                self.original
                    .take()
                    .or_else(|| self.router.pending_restore(&self.route))
            } else {
                None
            },
            volumes: if self.cfg.remember_volume {
                self.cfg.volumes.clone()
            } else {
                Default::default()
            },
        };
        let queued = self.router.submit(&self.route, [true, true]);
        self.scan();
        log(&format!(
            "INFO profile {i} applied, steam={} rescue={rescue}",
            p.steam
        ));
        let mode = if rescue {
            "Возврат на ПК".into()
        } else {
            format!("Экраны режима «{}» применены", p.name)
        };
        let notice = if !queued {
            format!("{mode}. Служба переключения звука недоступна")
        } else if self.route.awaits_endpoint(&self.endpoints) {
            format!("{mode}. Ожидаем аудиоустройство")
        } else if self.route.needs(false) || self.route.needs(true) {
            format!("{mode}. Проверяем аудиоустройства")
        } else {
            mode
        };
        self.say(notice, !queued);
        if !rescue
            && p.steam != 0
            && !shell::open(if p.steam == 2 {
                "steam://open/bigpicture"
            } else {
                "steam://open/main"
            })
        {
            self.say("Не удалось открыть Steam. Проверьте установку.", true);
            log("WARN Steam URI failed")
        }
        if self.cfg.feedback {
            shell::beep()
        }
    }
    fn active_index(&self) -> Option<usize> {
        let same = |i: usize| {
            self.cfg
                .profiles
                .get(i)
                .is_some_and(|p| display::same(&p.screens, &self.live))
        };
        self.active.filter(|i| same(*i)).or_else(|| {
            self.cfg
                .profiles
                .iter()
                .enumerate()
                .find(|(i, p)| same(*i) && (p.output.is_empty() || p.output == self.current[0]))
                .map(|(i, _)| i)
        })
    }
    fn hide(&mut self, c: &Context) {
        self.persist();
        self.hidden = true;
        c.send_viewport_cmd(V::Visible(false))
    }
    fn check_releases(&mut self, source: updates::Source) {
        if self
            .downgrade_prompt
            .as_ref()
            .is_some_and(|release| release.source == source)
        {
            self.downgrade_prompt = None;
        }
        self.release_checks[source.index()].pending = Some(updates::check(source));
    }

    fn poll(&mut self, c: &Context) {
        if !self.init {
            self.init = true;
            shell::glass(self.cfg.glass);
            if self.cfg.auto_update {
                self.check_releases(updates::Source::for_channel(self.cfg.channel));
            }
        }
        if let Some(origin) = self.opening.take() {
            self.open_menu(c, origin);
        }
        while let Ok(show) = self.tray.try_recv() {
            if !show {
                self.exit = true;
                break;
            }
            self.leave_menu(c, menu::Exit::ShowLauncher);
            self.restore_launcher(c);
            c.send_viewport_cmd(V::Visible(true));
            c.send_viewport_cmd(V::Minimized(false));
            c.send_viewport_cmd(V::Focus);
            shell::activate();
        }
        match shell::RESCUE.swap(0, Ordering::AcqRel) {
            1 => {
                self.leave_menu(c, menu::Exit::Switch);
                self.finish(0, true);
                if self.hidden {
                    self.hide(c)
                }
            }
            2 => self.say("Не удалось вернуть мониторы", true),
            _ => {}
        }
        for msg in std::mem::take(&mut self.pad_messages) {
            match msg {
                pad::Msg::Info(n, ps, b) => {
                    self.pad_name = n;
                    self.ps = ps;
                    self.battery = b;
                }
                pad::Msg::Disconnected => {
                    self.pad_name.clear();
                    self.progress = 0.;
                    self.battery = None;
                    self.close_menu(c);
                    self.record = None;
                    let _ = self.pad.tx.send(pad::Cmd::Record(false));
                }
                pad::Msg::Progress(f) => self.progress = f,
                pad::Msg::Open(previous) => {
                    self.progress = 0.;
                    self.open_menu(c, menu::Origin::Controller(previous))
                }
                pad::Msg::Key(key) => self.nav(c, key),
                pad::Msg::SettingsKey(_) => {}
                pad::Msg::Raw(mask) => {
                    if let Some(m) = self.record.as_mut() {
                        *m |= mask;
                        if mask == 0 && *m != 0 {
                            self.cfg.chord = *m;
                            self.record = None;
                            let _ = self.pad.tx.send(pad::Cmd::Record(false));
                        }
                    }
                }
            }
        }
        let mut messages = Vec::new();
        let mut warning = false;
        while let Some((msg, error, save)) = self.router.next() {
            if let Some(save) = save {
                save.apply(self.active_index(), &mut self.cfg.profiles);
            }
            messages.push(msg);
            warning |= error;
        }
        if !messages.is_empty() {
            self.current = [audio::current(false), audio::current(true)];
            self.say(messages.join(". "), warning);
        }
        for source in updates::Source::ALL {
            let check = &mut self.release_checks[source.index()];
            let Some(result) =
                check
                    .pending
                    .as_ref()
                    .and_then(|receiver| match receiver.try_recv() {
                        Ok(result) => Some(result),
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            Some(Err("Проверка обновлений прервана".into()))
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    })
            else {
                continue;
            };
            check.pending = None;
            let selected = source == updates::Source::for_channel(self.cfg.channel);
            match result {
                Ok(releases) => {
                    self.releases.retain(|release| release.source != source);
                    self.releases.extend(releases);
                    check.checked = Some(Instant::now());
                    check.error = None;
                    if selected {
                        let msg = updates::install_candidate(&self.releases, self.cfg.channel)
                            .map(|release| format!("Доступна версия {}", release.tag_name))
                            .unwrap_or_else(|| "Для этого канала нет доступной установки".into());
                        self.say(msg, false);
                    }
                    log("INFO releases checked");
                }
                Err(error) => {
                    check.error = Some(error.clone());
                    if source == updates::Source::Experimental {
                        self.releases.retain(|release| release.source != source);
                    }
                    log("WARN update check failed");
                    if selected {
                        self.say(error, true);
                    }
                }
            }
        }
        if let Some(res) = self.install.as_ref().and_then(|r| r.try_recv().ok()) {
            self.install = None;
            match res {
                Ok(()) => self.exit = true,
                Err(e) => {
                    log("WARN install failed");
                    self.say(e, true)
                }
            }
        }
        if !self.hidden || self.menu.is_some() {
            if self.last_scan.elapsed() > Duration::from_secs(3) {
                self.scan()
            }
            if self.last_levels.elapsed()
                > Duration::from_millis(if self.menu.is_some() { 95 } else { 600 })
            {
                self.levels = [audio::read(false), audio::read(true)];
                if self.menu.is_some() {
                    self.peak = audio::peak()
                }
                self.last_levels = Instant::now()
            }
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &Context, input: &mut egui::RawInput) {
        let settings = matches!(self.tab, 3 | UPDATES_TAB)
            && !self.setup
            && !self.hidden
            && self.menu.is_none()
            && input.focused;
        if self.pad_settings != settings {
            self.pad_settings = settings;
            let _ = self.pad.tx.send(pad::Cmd::Settings(settings));
        }
        let mut keys = 0;
        for message in self.pad.rx.try_iter() {
            match message {
                pad::Msg::SettingsKey(mask) if settings => keys |= mask,
                pad::Msg::SettingsKey(_) => {}
                _ => self.pad_messages.push(message),
            }
        }
        if keys != 0
            && !self
                .pad_messages
                .iter()
                .any(|message| matches!(message, pad::Msg::Open(_)))
        {
            for (mask, key) in [
                (pad::UP, Key::ArrowUp),
                (pad::DOWN, Key::ArrowDown),
                (pad::LEFT, Key::ArrowLeft),
                (pad::RIGHT, Key::ArrowRight),
                (1, Key::Enter),
                (2, Key::Escape),
            ] {
                if keys & mask != 0 {
                    for pressed in [true, false] {
                        input.events.push(Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        });
                    }
                }
            }
        }
    }

    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, c: &Context, _: &mut eframe::Frame) {
        let old = self.cfg.clone();
        self.poll(c);
        if c.input(|i| i.viewport().close_requested()) && !self.exit {
            c.send_viewport_cmd(V::CancelClose);
            if self.menu.is_some() {
                self.close_menu(c)
            } else {
                self.hide(c)
            }
        }
        if self.exit {
            self.persist();
            c.send_viewport_cmd(V::Close);
            return;
        }
        if self.menu.is_some() {
            self.menu_ui(c)
        } else if !self.hidden {
            self.main_ui(c)
        }
        self.sync(&old, c);
        if self
            .dirty
            .is_some_and(|t| t.elapsed() > Duration::from_millis(450))
        {
            self.persist()
        }
        c.request_repaint_after(Duration::from_millis(if self.menu.is_some() {
            48
        } else {
            160
        }));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.persist();
        log("INFO exit")
    }
}
fn main() -> eframe::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = ownership::maintenance(&args) {
        std::process::exit(code);
    }
    let updated = std::env::args_os().any(|a| a == "--updated");
    if args.iter().any(|arg| arg == "--confirm-update") && updates::confirm_handoff().is_err() {
        return Ok(());
    }
    if updated {
        for _ in 0..120 {
            if !shell::present() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100))
        }
    }
    if shell::existing() {
        return Ok(());
    }
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 2);
    }
    match storage::initialize() {
        Ok(true) => {}
        Ok(false) => return Ok(()),
        Err(error) => {
            shell::message(&format!("Хранилище NexPad недоступно. {error}"), false);
            return Ok(());
        }
    }

    let (devices, endpoints, live) = inventory_now();
    let store = file("profiles.json");
    let mut cfg = Config::read(&store).unwrap_or_else(|_| {
        if store.exists() {
            let backup = file("profiles-invalid.json");
            if storage::copy_new(&store, &backup).is_ok() {
                let _ = storage::record(&backup, "settings");
            }
            log("WARN invalid preferences preserved")
        }
        let legacy = fs::read_to_string(file("settings")).unwrap_or_default();
        let mut x = Config::detect(&devices, &endpoints, &legacy);
        x.ready = file("settings").exists()
            && x.profiles
                .iter()
                .all(|p| display::validate(&p.screens).is_ok());
        x
    });
    if !store.exists() && !file("settings").exists() {
        let proposed = storage::offered_channel();
        if proposed != updates::Channel::Main {
            let warning = format!(
                "Копия NexPad предлагает канал «{}». Возможны ошибки и недоступные функции. Выбрать этот канал обновлений? Установка выполняется отдельно.",
                proposed.label()
            );
            if shell::message(&warning, true) == 6 {
                cfg.channel = proposed;
            }
            if let Err(error) = cfg.save(&store).and_then(|_| {
                storage::record(&store, "profiles").map_err(|error| error.to_string())
            }) {
                shell::message(
                    &format!("Не удалось сохранить выбор канала. {error}"),
                    false,
                );
                return Ok(());
            }
        }
    }
    journal::init(cfg.log_policy);
    std::thread::spawn(|| {
        for _ in 0..30 {
            if updates::finish_pending().is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        log("WARN update cleanup pending");
    });
    let setup = !cfg.ready;
    let history = updated || (!cfg.last_version.is_empty() && cfg.last_version != VERSION);
    let saved = cfg.clone();
    cfg.last_version = VERSION.into();
    display::set_home(&cfg.profiles[0].screens);
    let (tx, rx) = channel();
    let h = shell::tray(tx);
    let pad = pad::listen(cfg.chord, cfg.hold);
    let mut opening = None;
    let mut pad_name = String::new();
    let mut ps = false;
    let mut battery = None;
    if h != 0 && std::env::args_os().any(|s| s == "--tray") && !updated {
        loop {
            match rx.recv_timeout(Duration::from_millis(80)) {
                Ok(true) => break,
                Ok(false) => {
                    shell::close(h);
                    return Ok(());
                }
                Err(_) => {}
            }
            while let Ok(m) = pad.rx.try_recv() {
                match m {
                    pad::Msg::Open(previous) => opening = Some(menu::Origin::Controller(previous)),
                    pad::Msg::Info(n, p, b) => {
                        pad_name = n;
                        ps = p;
                        battery = b
                    }
                    pad::Msg::Disconnected => pad_name.clear(),
                    _ => {}
                }
            }
            if opening.is_some() {
                break;
            }
        }
    }
    let rgba = include_bytes!(concat!(env!("OUT_DIR"), "/icon.bin")).to_vec();
    let (sw, sh) = shell::size();
    let mut viewport = ViewportBuilder::default()
        .with_title("NexPad")
        .with_icon(IconData {
            rgba: rgba.clone(),
            width: 64,
            height: 64,
        })
        .with_inner_size([938f32.min(sw * 0.88), 760f32.min(sh * 0.86)])
        .with_min_inner_size([490., 420.])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(true);
    if let Some([x, y, w, h]) = cfg
        .geometry
        .filter(|g| shell::available_window(g[0] + 40., g[1] + 24.))
    {
        viewport = viewport.with_inner_size([w, h]).with_position([x, y]);
    }
    let r = eframe::run_native(
        "NexPad",
        eframe::NativeOptions {
            viewport,
            persist_window: false,
            ..Default::default()
        },
        Box::new(move |cc| {
            let c = cc.egui_ctx.clone();
            ui::style(&c);
            c.set_zoom_factor(cfg.scale as f32 / 100.);
            let icon = c.load_texture(
                "NexPad",
                ColorImage::from_rgba_unmultiplied([64, 64], &rgba),
                Default::default(),
            );
            let wizard = editor::Wizard::new(&cfg);
            let mut app = App {
                cfg,
                saved,
                store,
                dirty: Some(Instant::now()),
                save_error: false,
                devices,
                endpoints,
                live,
                current: [audio::current(false), audio::current(true)],
                levels: [audio::read(false), audio::read(true)],
                peak: 0.,
                session: session::Worker::new(),
                router: audio::router(),
                route: Default::default(),
                original: None,
                active: None,
                steam_changed: false,
                pad,
                pad_messages: Vec::new(),
                pad_settings: false,
                pad_name,
                ps,
                battery,
                record: None,
                progress: 0.,
                tray: rx,
                exit: false,
                hidden: opening.is_some(),
                parked: None,
                opening,
                init: false,
                icon,
                tab: if history { UPDATES_TAB } else { 0 },
                edit: 0,
                setup,
                wizard,
                menu: None,
                resume_after: None,
                notice: None,
                last_scan: Instant::now(),
                last_levels: Instant::now(),
                startup: shell::registered(),
                release_checks: Default::default(),
                install: None,
                download: Default::default(),
                releases: vec![],
                history,
                channel_prompt: None,
                notes_channel: None,
                downgrade_prompt: None,
                update_backups: None,
                delete_update_backup: None,
                feedback_category: 0,
                shared_log: Ok(String::new()),
                journal_history: None,
                journal_segment: 0,
                journal_page: 0,
                journal_text: None,
                journal_delete: None,
            };
            if h == 0 {
                app.say("Системный трей недоступен", true)
            }
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(115));
                c.request_repaint()
            });
            Ok(Box::new(app))
        }),
    );
    shell::close(h);
    if r.is_err() {
        log("ERROR renderer failed")
    }
    r
}
#[test]
fn artwork_size() {
    assert_eq!(
        include_bytes!(concat!(env!("OUT_DIR"), "/icon.bin")).len(),
        64 * 64 * 4
    )
}
