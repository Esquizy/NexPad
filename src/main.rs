#![windows_subsystem = "windows"]
mod journal;
use journal::log;
mod audio;
mod display;
mod pad;
mod shell;
use eframe::egui::{ViewportCommand as V, *};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
const MODES: [&str; 3] = ["ПК", "ТВ + наушники", "ТВ + динамики"];
const ACC: Color32 = Color32::from_rgb(192, 174, 255);
const SOFT: Color32 = Color32::from_rgb(175, 177, 200);
fn file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("NexPad")
        .join(name)
}
struct Pending {
    old: display::Layout,
    mode: usize,
    until: Instant,
}
struct App {
    h: usize,
    rx: Receiver<bool>,
    pad: Receiver<String>,
    hot: [String; 3],
    record: Option<usize>,
    startup: bool,
    active: Option<usize>,
    status: String,
    pc: Option<display::Layout>,
    pending: Option<Pending>,
    exit: bool,
    initial: Option<usize>,
    icon: TextureHandle,
}
impl App {
    fn save(&mut self) {
        if fs::write(
            file("settings"),
            format!("{}\n{}", self.startup, self.hot.join("\n")),
        )
        .is_err()
        {
            log("ERROR settings write");
            self.status = "Не удалось сохранить настройки".into()
        }
    }
    fn start(&mut self, i: usize) -> Result<(), String> {
        log(&format!("INFO profile requested {}", MODES[i]));
        let old = display::active()?;
        log(&format!("INFO active screens={}", old.names().len()));
        if let Some(pc) = old.monitors() {
            self.pc = Some(pc);
            if i != 0 {
                if let Ok(id) = audio::current() {
                    if audio::find("TV-Station").ok() != Some(id.clone()) {
                        fs::write(file("audio"), id).ok();
                    }
                }
            }
        }
        let target = display::plan(i != 0)?;
        let mut names = old.names();
        names.sort();
        let mut wanted = target.names();
        wanted.sort();
        if names == wanted {
            return self.finish(i);
        }
        if i != 0 || !self.pc.as_ref().is_some_and(|l| l.set(true).is_ok()) {
            target.set(true)?
        }
        log("INFO display applied; pending confirmation");
        self.pending = Some(Pending {
            old,
            mode: i,
            until: Instant::now() + Duration::from_secs(20),
        });
        self.status = "Видно изображение? Сохраните режим или повторите сочетание.".into();
        Ok(())
    }
    fn finish(&mut self, i: usize) -> Result<(), String> {
        self.active = Some(i);
        let out = match i {
            0 => fs::read_to_string(file("audio")).ok(),
            1 => audio::find("DP-HS-1015").ok(),
            _ => audio::find("TV-Station").ok(),
        };
        let ok = match out {
            Some(id) => match audio::select(&id) {
                Ok(()) => {
                    log("INFO audio selected");
                    true
                }
                Err(e) => {
                    log(&format!("ERROR audio HRESULT={:?}", e.code()));
                    false
                }
            },
            None => {
                log("WARN audio endpoint unavailable");
                false
            }
        };
        if i != 0 {
            unsafe {
                use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOW};
                let uri: Vec<u16> = "steam://open/bigpicture\0".encode_utf16().collect();
                if ShellExecuteW(
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    uri.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOW,
                ) as usize
                    <= 32
                {
                    log("ERROR Steam launch");
                    return Err("Не удалось открыть Steam".into());
                }
            }
        }
        if i != 0 {
            log("INFO Steam URI dispatched")
        }
        self.status = if !ok && i != 0 {
            "Экран включён, проверьте устройство вывода звука".into()
        } else if !ok {
            "ПК • звук оставлен на выборе Windows".into()
        } else {
            format!("Активный режим   /   {}", MODES[i])
        };
        Ok(())
    }
    fn confirm(&mut self, yes: bool) {
        if let Some(p) = self.pending.take() {
            log(&format!("INFO confirmation={yes}"));
            if yes {
                if let Err(e) = self.finish(p.mode) {
                    log(&format!("ERROR {e}"));
                    self.status = e
                }
            } else {
                self.status = p
                    .old
                    .set(true)
                    .map(|_| {
                        log("INFO rollback succeeded");
                        "Восстановлены предыдущие экраны".into()
                    })
                    .unwrap_or_else(|e| {
                        log(&format!("ERROR {e}"));
                        e
                    })
            }
        }
    }
    fn mode(&mut self, i: usize, c: &Context) {
        if let Some(p) = &self.pending {
            self.confirm(i == p.mode);
            return;
        }
        if let Err(e) = self.start(i) {
            log(&format!("ERROR {e}"));
            self.status = e
        }
        if self.pending.is_some() {
            show(c);
            c.send_viewport_cmd(V::OuterPosition(pos2(80., 80.)))
        }
    }
}
fn show(c: &Context) {
    c.send_viewport_cmd(V::Visible(true));
    c.send_viewport_cmd(V::Minimized(false));
    c.send_viewport_cmd(V::Focus)
}
fn btn(u: &mut Ui, label: &str, w: f32, h: f32, on: bool) -> bool {
    let text = RichText::new(label).size(15.).color(if on {
        Color32::from_rgb(32, 27, 48)
    } else {
        Color32::WHITE
    });
    u.add_sized(
        [w, h],
        Button::new(text)
            .corner_radius(15)
            .stroke(Stroke::new(1f32, Color32::from_white_alpha(34)))
            .fill(if on {
                ACC
            } else {
                Color32::from_white_alpha(17)
            }),
    )
    .clicked()
}
impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, c: &Context, _: &mut eframe::Frame) {
        if let Some(i) = self.initial.take() {
            self.mode(i, c)
        }
        c.request_repaint_after(Duration::from_millis(120));
        while let Ok(open) = self.rx.try_recv() {
            if open {
                log("INFO window restored");
                show(c)
            } else if self.pending.is_none() {
                self.exit = true
            }
        }
        if self.exit {
            log("INFO exit");
            shell::close(self.h);
            c.send_viewport_cmd(V::Close);
            return;
        }
        if c.input(|i| i.viewport().close_requested()) && self.h != 0 {
            c.send_viewport_cmd(V::CancelClose);
            log("INFO hide to tray");
            c.send_viewport_cmd(V::Visible(false))
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|p| Instant::now() >= p.until)
        {
            log("WARN display timeout");
            self.confirm(false)
        }
        while let Ok(key) = self.pad.try_recv() {
            if let Some(i) = self.record.take() {
                for k in &mut self.hot {
                    if *k == key {
                        k.clear()
                    }
                }
                log(&format!("INFO hotkey assigned profile={i}"));
                self.hot[i] = key;
                self.status = "Сочетание сохранено".into();
                self.save()
            } else if let Some(i) = self.hot.iter().position(|k| *k == key) {
                log("INFO hotkey activated");
                self.mode(i, c)
            }
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(23, 23, 34, 244))
                    .corner_radius(24)
                    .inner_margin(24)
                    .stroke(Stroke::new(1f32, Color32::from_white_alpha(50))),
            )
            .show(c, |u| {
                u.spacing_mut().item_spacing = vec2(8., 10.);
                u.horizontal(|u| {
                    u.image((self.icon.id(), vec2(44., 44.)));
                    let title = u.add_sized(
                        [290., 44.],
                        Label::new(
                            RichText::new(format!("NexPad    /    {}", env!("CARGO_PKG_VERSION")))
                                .size(21.)
                                .strong(),
                        )
                        .sense(Sense::drag()),
                    );
                    if title.drag_started() {
                        c.send_viewport_cmd(V::StartDrag)
                    }
                    if btn(u, "—", 46., 36., false) {
                        c.send_viewport_cmd(V::Minimized(true))
                    }
                    if btn(u, "×", 46., 36., false) {
                        if self.h != 0 {
                            log("INFO hide to tray");
                            c.send_viewport_cmd(V::Visible(false))
                        } else {
                            self.exit = true
                        }
                    }
                });
                u.add_space(6.);
                u.label(
                    RichText::new("ЭКРАН И ЗВУК                                      ГЕЙМПАД")
                        .color(ACC)
                        .size(12.)
                        .strong(),
                );
                for (i, m) in MODES.iter().enumerate() {
                    u.horizontal(|u| {
                        if btn(u, m, 244., 54., self.active == Some(i)) {
                            self.record = None;
                            self.mode(i, c)
                        }
                        let rec = self.record == Some(i);
                        let label = if rec {
                            "Жду кнопки…"
                        } else if self.hot[i].is_empty() {
                            "+ Назначить"
                        } else {
                            &self.hot[i]
                        };
                        if btn(u, label, 194., 54., rec) {
                            self.record = if rec { None } else { Some(i) }
                        }
                    });
                }
                u.colored_label(
                    SOFT,
                    "Удерживайте две кнопки 0,5 с. Повторный клик отменяет запись.",
                );
                if let Some(p) = &self.pending {
                    let left = p.until.saturating_duration_since(Instant::now()).as_secs() + 1;
                    u.horizontal(|u| {
                        if btn(u, "Сохранить режим", 218., 44., true) {
                            self.confirm(true)
                        }
                        if btn(u, &format!("Вернуть • {left} с"), 220., 44., false) {
                            self.confirm(false)
                        }
                    });
                } else {
                    u.horizontal(|u| {
                        if btn(
                            u,
                            if self.startup {
                                "Автозапуск   •   вкл"
                            } else {
                                "Автозапуск   •   выкл"
                            },
                            218.,
                            44.,
                            self.startup,
                        ) {
                            match shell::startup(!self.startup) {
                                Ok(()) => {
                                    self.startup = !self.startup;
                                    log(&format!("INFO startup setting={}", self.startup));
                                    self.save()
                                }
                                Err(e) => {
                                    log("ERROR startup setting");
                                    self.status = e
                                }
                            }
                        }
                        if btn(u, "Создать ярлык", 220., 44., false) {
                            log("INFO shortcut requested");
                            self.status = shell::shortcut()
                                .map(|_| "Ярлык создан на рабочем столе".into())
                                .unwrap_or_else(|e| {
                                    log(&format!("ERROR {e}"));
                                    e
                                })
                        }
                    });
                }
                u.horizontal(|u| {
                    if btn(u, "Обновить", 112., 40., false) {
                        if self.h != 0 {
                            log("INFO update requested");
                            self.status = shell::ps(include_str!("update.ps1"), self.h)
                                .map(|_| "Проверка GitHub Releases…".into())
                                .unwrap_or_else(|e| {
                                    log(&format!("ERROR {e}"));
                                    e
                                })
                        }
                    }
                    if btn(u, "Сброс кнопок", 132., 40., false) {
                        log("INFO hotkeys reset");
                        self.hot = Default::default();
                        self.record = None;
                        self.save()
                    }
                    if btn(u, "Логи", 80., 40., false) {
                        if std::process::Command::new("explorer.exe")
                            .arg(file("logs"))
                            .spawn()
                            .is_err()
                        {
                            self.status = "Не удалось открыть журнал".into()
                        }
                    }
                    if btn(u, "Выход", 96., 40., false) {
                        self.confirm(false);
                        self.exit = true
                    }
                });
                u.colored_label(ACC, &self.status);
            });
    }
}
fn main() -> eframe::Result {
    journal::init();
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 2);
    }
    if shell::existing() {
        log("INFO reopen existing instance");
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let h = shell::tray(tx);
    let hidden = h != 0 && std::env::args().any(|a| a == "--tray");
    fs::create_dir_all(file("")).ok();
    log(&format!("INFO tray={} hidden={hidden}", h != 0));
    let conf = fs::read_to_string(file("settings")).unwrap_or_default();
    let mut lines = conf.split('\n');
    let startup = lines.next() == Some("true");
    let hot: [String; 3] = std::array::from_fn(|_| lines.next().unwrap_or("").into());
    let pad = pad::listen();
    let mut initial = None;
    if hidden {
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(true) => break,
                Ok(false) => return Ok(()),
                Err(_) => {}
            }
            if let Ok(key) = pad.try_recv() {
                initial = hot.iter().position(|k| *k == key);
                if initial.is_some() {
                    break;
                }
            }
        }
    }
    let rgba = include_bytes!(concat!(env!("OUT_DIR"), "/icon.bin")).to_vec();
    let viewport = ViewportBuilder::default()
        .with_title("NexPad")
        .with_icon(IconData {
            rgba: rgba.clone(),
            width: 64,
            height: 64,
        })
        .with_inner_size([500., 530.])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_visible(true);
    let result = eframe::run_native(
        "NexPad",
        eframe::NativeOptions {
            viewport,
            persist_window: false,
            ..Default::default()
        },
        Box::new(move |cc| {
            let icon = cc.egui_ctx.load_texture(
                "NexPad",
                ColorImage::from_rgba_unmultiplied([64, 64], &rgba),
                Default::default(),
            );
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(200));
                ctx.request_repaint()
            });
            Ok(Box::new(App {
                h,
                rx,
                pad,
                initial,
                hot,
                record: None,
                startup,
                active: None,
                status: "ТВ открывает Steam Big Picture   •   × сворачивает в трей".into(),
                pc: None,
                pending: None,
                exit: false,
                icon,
            }))
        }),
    );
    if result.is_err() {
        log("ERROR UI failed")
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn artwork_size() {
        assert_eq!(
            include_bytes!(concat!(env!("OUT_DIR"), "/icon.bin")).len(),
            64 * 64 * 4
        );
    }
    #[test]
    fn profiles() {
        assert_eq!(MODES.len(), 3);
        assert!(MODES[1..].iter().all(|m| m.starts_with("ТВ")));
    }
    #[test]
    #[ignore = "requires local screens and audio devices"]
    fn validate_hardware() {
        unsafe {
            windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 2);
        }
        let layout = display::active().unwrap();
        layout.set(false).unwrap();
        assert!(layout.monitors().is_some());
        assert_eq!(display::plan(true).unwrap().names(), ["TV-Station"]);
        assert_eq!(
            display::plan(false).unwrap().names(),
            ["LG ULTRAGEAR", "LG ULTRAGEAR"]
        );
        for part in ["TV-Station", "DP-HS-1015"] {
            assert!(audio::find(part).is_ok());
        }
    }
}
