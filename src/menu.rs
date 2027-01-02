use super::*;
use crate::ui::{canvas, INK, MINT, MINT_ACCENT, SOFT};
#[derive(Clone, Copy)]
enum Row {
    Profile(usize),
    Output,
    Mic,
    Volume,
    Mute(bool),
    Save,
    Settings,
    Pick(usize),
    Back,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Launcher,
    Controller(Option<shell::PreviousWindow>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Dismiss,
    Switch,
    ShowLauncher,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Launcher,
    Tray(Option<shell::PreviousWindow>),
}
impl Origin {
    fn destination(self, why: Exit) -> Destination {
        match (self, why) {
            (_, Exit::ShowLauncher) | (Origin::Launcher, Exit::Dismiss) => Destination::Launcher,
            // A new profile can launch Steam or restore the desktop. Do not
            // reactivate the app that was focused before switching displays.
            (_, Exit::Switch) => Destination::Tray(None),
            (Origin::Controller(previous), Exit::Dismiss) => Destination::Tray(previous),
        }
    }
}

// Store logical window coordinates independently of the overlay zoom and
// retain them across any number of consecutive menu calls from the tray.
#[derive(Clone, Copy)]
pub struct MainWindow {
    rect: Rect,
    maximized: bool,
}
impl MainWindow {
    fn snapshot(c: &Context, saved: Option<[f32; 4]>) -> Self {
        let scale = c.zoom_factor();
        let maximized = c.input(|i| i.viewport().maximized.unwrap_or(false));
        let rect = if let Some([x, y, w, h]) = saved {
            Rect::from_min_size(pos2(x, y), vec2(w, h))
        } else {
            let r = c.input(|i| i.viewport().outer_rect.unwrap_or_else(|| i.screen_rect()));
            Rect::from_min_size((r.min.to_vec2() * scale).to_pos2(), r.size() * scale)
        };
        Self { rect, maximized }
    }
    fn restore(self, c: &Context) {
        let zoom = c.zoom_factor();
        let mut origin = self.rect.min.to_vec2() / zoom;
        let px = c.pixels_per_point();
        if !shell::available_window(origin.x * px + 48., origin.y * px + 22.) {
            origin = vec2(38., 38.)
        }
        c.send_viewport_cmd(V::InnerSize(self.rect.size() / zoom));
        c.send_viewport_cmd(V::OuterPosition(origin.to_pos2()));
        if self.maximized {
            c.send_viewport_cmd(V::Maximized(true))
        }
    }
}

pub struct Menu {
    window: MainWindow,
    origin: Origin,
    selected: usize,
    picker: Option<bool>,
    settings: bool,
    save: bool,
    scroll: bool,
    placement: Option<Instant>,
}
impl App {
    pub fn open_menu(&mut self, c: &Context, origin: Origin) {
        if self.menu.is_some() {
            return;
        }
        let window = self
            .parked
            .take()
            .unwrap_or_else(|| MainWindow::snapshot(c, self.cfg.geometry));
        self.scan();
        let z = c.zoom_factor();
        let selected = self
            .active_index()
            .and_then(|i| {
                self.cfg
                    .profiles
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| !p.hidden)
                    .position(|(j, _)| i == j)
            })
            .unwrap_or_default();
        self.menu = Some(Menu {
            window,
            origin,
            selected,
            picker: None,
            settings: false,
            save: false,
            scroll: true,
            placement: Some(Instant::now() + Duration::from_millis(140)),
        });
        OVERLAY.store(true, Ordering::Release);
        let _ = self.pad.tx.send(pad::Cmd::Menu(true));
        if self.cfg.vibrate {
            let _ = self.pad.tx.send(pad::Cmd::Rumble);
        }
        if self.cfg.feedback {
            shell::beep()
        }
        let area = shell::primary_work_area();
        let w = (area.right - area.left).max(1) as f32;
        let h = (area.bottom - area.top).max(1) as f32;
        let native = c.pixels_per_point() / z;
        let (size, zoom) = menu_layout(w, h, native, self.cfg.menu_scale);
        let (left, top) = shell::menu_origin(
            shell::primary_work_area(),
            size.x * zoom * native,
            size.y * zoom * native,
        );
        let pos = pos2(left / (native * z), top / (native * z));
        for cmd in [
            V::Visible(true),
            V::Minimized(false),
            V::Maximized(false),
            V::WindowLevel(WindowLevel::AlwaysOnTop),
            V::OuterPosition(pos),
            V::InnerSize(size * zoom / z),
            V::Focus,
        ] {
            c.send_viewport_cmd(cmd)
        }
        c.set_zoom_factor(zoom);
        shell::activate();
        log(if origin == Origin::Launcher {
            "INFO quick menu opened from launcher"
        } else {
            "INFO quick menu opened from gamepad"
        })
    }
    pub fn close_menu(&mut self, c: &Context) {
        self.leave_menu(c, Exit::Dismiss)
    }

    pub fn leave_menu(&mut self, c: &Context, why: Exit) {
        let Some(m) = self.menu.take() else { return };
        let destination = m.origin.destination(why);
        let _ = self.pad.tx.send(pad::Cmd::Menu(false));
        c.send_viewport_cmd(V::WindowLevel(WindowLevel::Normal));
        c.set_zoom_factor(self.cfg.scale as f32 / 100.);
        self.parked = Some(m.window);
        match destination {
            Destination::Launcher => self.restore_launcher(c),
            Destination::Tray(previous) => {
                // Never resize, unmaximize or draw the launcher on this path.
                shell::dismiss_overlay(previous);
                self.hide(c);
            }
        }
        OVERLAY.store(false, Ordering::Release);
        log(&format!(
            "INFO quick menu closed reason={why:?} tray={}",
            self.hidden
        ))
    }

    pub fn restore_launcher(&mut self, c: &Context) {
        self.hidden = false;
        if let Some(window) = self.parked.take() {
            self.resume_after = Some(Instant::now() + Duration::from_millis(650));
            window.restore(c);
        }
    }
    fn menu_rows(&self) -> Vec<(Row, String)> {
        let m = self.menu.as_ref().unwrap();
        if let Some(mic) = m.picker {
            let mut v = vec![(Row::Back, "←   Назад".to_owned())];
            for (i, e) in self
                .endpoints
                .iter()
                .enumerate()
                .filter(|(_, e)| e.active && e.mic == mic)
            {
                v.push((
                    Row::Pick(i),
                    format!(
                        "{}{}",
                        if e.id == self.current[mic as usize] {
                            "●  "
                        } else {
                            ""
                        },
                        e.name
                    ),
                ))
            }
            return v;
        }
        if !m.settings {
            let active = self.active_index();
            let mut v: Vec<_> = self
                .cfg
                .profiles
                .iter()
                .enumerate()
                .filter(|(_, p)| !p.hidden)
                .map(|(i, p)| {
                    (
                        Row::Profile(i),
                        format!(
                            "{}   {}{}",
                            if p.preset == Some(0) { "▣" } else { "▰" },
                            p.name,
                            if Some(i) == active {
                                "     ● Активен"
                            } else {
                                ""
                            }
                        ),
                    )
                })
                .collect();
            v.push((Row::Settings, "⚙   Настройки".into()));
            return v;
        }
        let mut v = vec![(Row::Back, "←   Назад".into())];
        v.push((
            Row::Output,
            format!(
                "Звук     ›    {}",
                audio::title(&self.endpoints, &self.current[0], false)
            ),
        ));
        v.push((
            Row::Mic,
            format!(
                "Микрофон     ›    {}",
                audio::title(&self.endpoints, &self.current[1], true)
            ),
        ));
        v.push((
            Row::Volume,
            format!(
                "Громкость     ‹    {} %    ›",
                self.levels[0].unwrap_or_default().0
            ),
        ));
        for mic in [false, true] {
            let muted = self.levels[mic as usize].is_some_and(|(_, b)| b);
            v.push((
                Row::Mute(mic),
                format!(
                    "{}    ·    {}",
                    if mic { "Микрофон" } else { "Звук" },
                    if muted {
                        "выключен"
                    } else {
                        "включён"
                    }
                ),
            ))
        }
        v.push((
            Row::Save,
            if m.save {
                "Выбор устройств   ·   сохранять в профиле"
            } else {
                "Выбор устройств   ·   до смены режима"
            }
            .into(),
        ));
        v
    }
    pub fn nav(&mut self, c: &Context, key: u32) {
        if self.menu.is_none() {
            return;
        }
        let rows = self.menu_rows();
        let m = self.menu.as_mut().unwrap();
        m.selected = m.selected.min(rows.len() - 1);
        m.scroll = true;
        if key & 2 != 0 {
            if let Some(mic) = m.picker.take() {
                m.selected = settings_offset(mic)
            } else if m.settings {
                m.settings = false;
                m.selected = self.cfg.profiles.iter().filter(|p| !p.hidden).count();
            } else {
                self.close_menu(c)
            }
            return;
        }
        if key & pad::UP != 0 {
            m.selected = (m.selected + rows.len() - 1) % rows.len();
            return;
        }
        if key & pad::DOWN != 0 {
            m.selected = (m.selected + 1) % rows.len();
            return;
        }
        let row = rows[m.selected].0;
        if matches!(row, Row::Volume) && key & (pad::LEFT | pad::RIGHT) != 0 {
            if let Some((v, mute)) = self.levels[0] {
                let v = if key & pad::LEFT != 0 {
                    v.saturating_sub(3)
                } else {
                    (v + 3).min(100)
                };
                if audio::volume(false, v).is_ok() {
                    self.levels[0] = Some((v, mute));
                    if m.save {
                        if let Some(i) = self.active_index() {
                            self.cfg.profiles[i].volume = Some(v)
                        }
                    }
                }
            }
            return;
        }
        if key & 1 == 0 {
            return;
        }
        match row {
            Row::Profile(i) => self.switch(c, i),
            Row::Settings => {
                m.settings = true;
                m.selected = 0;
            }
            Row::Back => {
                if let Some(mic) = m.picker.take() {
                    m.selected = settings_offset(mic);
                } else {
                    m.settings = false;
                    m.selected = self.cfg.profiles.iter().filter(|p| !p.hidden).count();
                }
            }
            Row::Mic | Row::Output => {
                m.picker = Some(matches!(row, Row::Mic));
                m.selected = if self
                    .endpoints
                    .iter()
                    .any(|e| e.active && Some(e.mic) == m.picker)
                {
                    1
                } else {
                    0
                }
            }
            Row::Save => {
                m.save = !m.save;
                if self.active_index().is_none() {
                    self.menu.as_mut().unwrap().save = false;
                    self.say("Сначала выберите режим", true)
                }
            }
            Row::Pick(i) => {
                let mic = m.picker.take().unwrap();
                let save = m.save;
                m.selected = settings_offset(mic);
                let id = self.endpoints[i].id.clone();
                if !mic {
                    self.remember()
                }

                self.route.profile.set_device(mic, id);
                self.route.communications = self.cfg.communications;
                if !mic {
                    self.route.profile.volume = None
                }
                let target = self
                    .active_index()
                    .filter(|_| save)
                    .map(|i| (i, &self.cfg.profiles[i]));
                if self.router.submit_pick(&self.route, mic, target) {
                    log("INFO menu device requested");
                    self.say("Проверяем устройство", false)
                } else {
                    self.say("Служба переключения звука недоступна", true)
                }
            }
            Row::Mute(_) | Row::Volume => {
                let mic = matches!(row, Row::Mute(true));
                if let Some((v, b)) = self.levels[mic as usize] {
                    if audio::mute(mic, !b).is_ok() {
                        self.levels[mic as usize] = Some((v, !b));
                        log("INFO mute toggled")
                    } else {
                        self.say("Устройство недоступно", true)
                    }
                }
            }
        }
    }
    pub fn menu_ui(&mut self, c: &Context) {
        if let Some(menu) = self.menu.as_mut() {
            if menu.placement.is_some_and(|at| Instant::now() >= at) {
                menu.placement = None;
                shell::place_menu();
            }
        }
        for (k, key) in [
            (Key::ArrowUp, pad::UP),
            (Key::ArrowDown, pad::DOWN),
            (Key::ArrowLeft, pad::LEFT),
            (Key::ArrowRight, pad::RIGHT),
            (Key::Escape, 2),
            (Key::Enter, 1),
        ] {
            if c.input(|i| i.key_pressed(k)) {
                self.nav(c, key);
                if self.menu.is_none() {
                    return;
                }
            }
        }
        let mut click = None;
        let rows = self.menu_rows();
        let ps = self.ps();
        let m = self.menu.as_mut().unwrap();
        m.selected = m.selected.min(rows.len() - 1);
        CentralPanel::default()
            .frame(canvas(self.cfg.glass))
            .show(c, |u| {
                u.horizontal(|u| {
                    u.label(
                        RichText::new(match m.picker {
                            None if m.settings => "Настройки",
                            None => "Быстрое меню",
                            Some(true) => "Микрофон",
                            _ => "Звук",
                        })
                        .size(44.)
                        .strong()
                        .color(Color32::WHITE),
                    );
                    u.with_layout(Layout::right_to_left(Align::Center), |u| {
                        if u.add(
                            Button::new(RichText::new("×").size(38.).strong())
                                .min_size(vec2(72., 58.)),
                        )
                        .clicked()
                        {
                            click = Some(2)
                        }
                    });
                });
                u.add_space(6.);
                ScrollArea::vertical()
                    .max_height((u.available_height() - 86.).max(60.))
                    .auto_shrink([false, false])
                    .show(u, |u| {
                        u.spacing_mut().item_spacing.y = 12.;
                        for (i, (row, label)) in rows.iter().enumerate() {
                            if i == 0 && !m.settings {
                                u.label(
                                    RichText::new("ВЫБЕРИТЕ РЕЖИМ")
                                        .size(22.)
                                        .strong()
                                        .color(MINT),
                                );
                            }
                            let active = i == m.selected;
                            let applied =
                                matches!(row, Row::Profile(_)) && label.ends_with("● Активен");
                            let r = u.add_sized(
                                [u.available_width(), if m.settings { 86. } else { 142. }],
                                Button::new(
                                    RichText::new(label)
                                        .size(if m.settings { 32. } else { 44. })
                                        .strong()
                                        .color(if active { INK } else { Color32::WHITE }),
                                )
                                .fill(if active {
                                    MINT_ACCENT
                                } else if applied {
                                    Color32::from_rgb(36, 76, 64)
                                } else {
                                    SOFT
                                })
                                .stroke(if active {
                                    Stroke::new(4.0_f32, Color32::WHITE)
                                } else if applied {
                                    Stroke::new(3.0_f32, MINT_ACCENT)
                                } else {
                                    Stroke::new(1.0_f32, Color32::from_rgb(73, 80, 83))
                                })
                                .corner_radius(18)
                                .wrap(),
                            );
                            if r.clicked() {
                                m.selected = i;
                                click = Some(1)
                            }
                            if active && m.scroll {
                                r.scroll_to_me(None);
                                m.scroll = false
                            }
                            if matches!(row, Row::Volume) && r.hovered() {
                                let delta = u.input(|i| i.raw_scroll_delta.y);
                                if delta != 0. {
                                    m.selected = i;
                                    click = Some(if delta > 0. { pad::RIGHT } else { pad::LEFT })
                                }
                            }
                            if matches!(row, Row::Mic) {
                                u.add(ProgressBar::new(self.peak).fill(MINT).desired_height(4.));
                            }
                        }
                    });
                u.add_space(6.);
                if let Some((s, e, _)) = self
                    .notice
                    .as_ref()
                    .filter(|(_, e, t)| (*e || self.cfg.notices) && t.elapsed().as_secs() < 4)
                {
                    u.colored_label(if *e { Color32::LIGHT_RED } else { MINT }, s);
                } else {
                    u.label(
                        RichText::new(if ps {
                            "↑ ↓   Выбор       ×   Открыть       ○   Назад       ← →   Громкость"
                        } else {
                            "↑ ↓   Выбор       A   Открыть       B   Назад       ← →   Громкость"
                        })
                        .size(24.)
                        .color(Color32::WHITE),
                    );
                }
            });
        if let Some(k) = click {
            self.nav(c, k)
        }
    }
}
fn settings_offset(mic: bool) -> usize {
    1 + mic as usize
}

fn menu_layout(w: f32, h: f32, native: f32, percent: u32) -> (Vec2, f32) {
    let size = vec2(1440., 880.);
    let physical = (w / 1920.).min(h / 1040.) * percent as f32 / 100.;
    let zoom = physical.min(w * 0.94 / size.x).min(h * 0.94 / size.y) / native;
    (size, zoom)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tv_menu_fits_and_scales_at_full_hd_and_4k() {
        for (w, h, dpi) in [(1920., 1040., 1.), (3840., 2080., 1.5), (1280., 680., 1.)] {
            for p in [80, 110, 200] {
                let (size, zoom) = menu_layout(w, h, dpi, p);
                assert!(size.x * zoom * dpi <= w * 0.95);
                assert!(size.y * zoom * dpi <= h * 0.95);
                if p == 110 && w >= 1920. {
                    assert!(size.x * zoom * dpi >= w * 0.80);
                }
            }
        }
        assert_eq!(settings_offset(false), 1);
        assert_eq!(settings_offset(true), 2);
    }

    #[test]
    fn closing_a_controller_menu_never_unhides_the_launcher() {
        assert_eq!(
            Origin::Controller(None).destination(Exit::Dismiss),
            Destination::Tray(None)
        );
        assert_eq!(
            Origin::Controller(None).destination(Exit::ShowLauncher),
            Destination::Launcher
        );
        assert_eq!(
            Origin::Launcher.destination(Exit::Dismiss),
            Destination::Launcher
        );
    }
    #[test]
    fn changing_profiles_does_not_restore_the_previous_foreground() {
        for source in [Origin::Controller(None), Origin::Launcher] {
            assert_eq!(source.destination(Exit::Switch), Destination::Tray(None))
        }
    }
    #[test]
    fn launcher_size_is_not_taken_from_the_overlay() {
        let ctx = Context::default();
        let saved = Some([100., 110., 910., 670.]);
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(540., 635.))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |c| {
            let main = MainWindow::snapshot(c, saved);
            assert_eq!(main.rect.min, pos2(100., 110.));
            assert_eq!(main.rect.size(), vec2(910., 670.));
        });
    }
}
