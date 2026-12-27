use super::*;
use crate::ui::{canvas, heading, muted, INK, LILAC, MINT, SOFT};
#[derive(Clone, Copy)]
enum Row {
    Profile(usize),
    Output,
    Mic,
    Volume,
    Mute(bool),
    Save,
    Close,
    Pick(usize),
    Back,
}
pub struct Menu {
    rect: Rect,
    zoom: f32,
    max: bool,
    focus: usize,
    hidden: bool,
    selected: usize,
    picker: Option<bool>,
    save: bool,
    scroll: bool,
    placement: Option<Instant>,
}
impl App {
    pub fn open_menu(&mut self, c: &Context) {
        if self.menu.is_some() {
            return;
        }
        self.scan();
        let z = c.zoom_factor();
        let (rect, max) = c.input(|i| {
            (
                i.viewport().outer_rect.unwrap_or_else(|| i.screen_rect()),
                i.viewport().maximized.unwrap_or(false),
            )
        });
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
        let focus = shell::foreground();
        self.menu = Some(Menu {
            rect,
            zoom: z,
            max,
            focus,
            hidden: self.hidden,
            selected,
            picker: None,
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
        let (w, h) = shell::size();
        let native = c.pixels_per_point() / z;
        let zoom = (self.cfg.menu_scale as f32 / 100.)
            .min(w * 0.94 / (540. * native))
            .min(h * 0.92 / (635. * native))
            .max(0.55);
        let size = vec2(
            540.,
            (315. + 45. * self.cfg.profiles.iter().filter(|p| !p.hidden).count() as f32 + 140.)
                .min(690.)
                .min(h * 0.92 / (zoom * native)),
        );
        let pos = pos2(
            (w / (native * z) - size.x * zoom / z) * 0.5,
            (h / (native * z) - size.y * zoom / z) * 0.5,
        );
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
        log("INFO quick menu opened")
    }
    pub fn close_menu(&mut self, c: &Context) {
        let Some(m) = self.menu.take() else { return };
        self.resume_after = Some(Instant::now() + Duration::from_millis(650));
        OVERLAY.store(false, Ordering::Release);
        let _ = self.pad.tx.send(pad::Cmd::Menu(false));
        let k = m.zoom / c.zoom_factor();
        let mut origin = m.rect.min.to_vec2() * k;
        let px = c.pixels_per_point();
        if !shell::available_window(origin.x * px + 48., origin.y * px + 22.) {
            origin = vec2(38., 38.);
        }
        shell::return_focus(m.focus);
        for cmd in [
            V::WindowLevel(WindowLevel::Normal),
            V::InnerSize(m.rect.size() * k),
            V::OuterPosition(origin.to_pos2()),
            V::Maximized(m.max),
        ] {
            c.send_viewport_cmd(cmd)
        }
        c.set_zoom_factor(m.zoom);
        self.hidden = m.hidden;
        if self.hidden {
            self.hide(c)
        }
        log("INFO quick menu closed")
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
                    format!("{}{}", if Some(i) == active { "●   " } else { "" }, p.name),
                )
            })
            .collect();
        v.push((
            Row::Output,
            format!(
                "Звук     ›    {}",
                audio::title(&self.endpoints, &self.current[0])
            ),
        ));
        v.push((
            Row::Mic,
            format!(
                "Микрофон     ›    {}",
                audio::title(&self.endpoints, &self.current[1])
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
        v.push((Row::Close, "Закрыть меню".into()));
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
                m.selected = rows_offset(&self.cfg, mic)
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
            Row::Profile(i) => {
                self.switch(i);
                if !self.notice.as_ref().is_some_and(|n| n.1) {
                    self.close_menu(c)
                }
            }
            Row::Close => self.close_menu(c),
            Row::Back => {
                let mic = m.picker.take().unwrap();
                m.selected = rows_offset(&self.cfg, mic)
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
                m.selected = rows_offset(&self.cfg, mic);
                let id = self.endpoints[i].id.clone();
                if !mic {
                    self.remember()
                }
                if audio::select(&id, self.cfg.communications).is_ok() {
                    self.current[mic as usize] = id.clone();
                    self.route.profile.set_device(mic, id.clone());
                    self.route.communications = self.cfg.communications;
                    if !mic {
                        self.route.profile.volume = None
                    }
                    let _ = self.router.tx.send((self.route.clone(), [!mic, mic]));
                    if save {
                        if let Some(i) = self.active_index() {
                            self.cfg.profiles[i].set_device(mic, id);
                        }
                    }
                    log("INFO menu device changed");
                    self.say(
                        if save {
                            "Сохранено в профиле"
                        } else {
                            "Устройство изменено"
                        },
                        false,
                    )
                } else {
                    self.say("Windows не переключила устройство", true)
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
                    heading(
                        u,
                        match m.picker {
                            None => "Быстрое меню",
                            Some(true) => "Микрофон",
                            _ => "Звук",
                        },
                    );
                    u.with_layout(Layout::right_to_left(Align::Center), |u| {
                        if u.button("  ×  ").clicked() {
                            click = Some(2)
                        }
                    });
                });
                u.add_space(6.);
                ScrollArea::vertical()
                    .max_height((u.available_height() - 62.).max(60.))
                    .auto_shrink([false, false])
                    .show(u, |u| {
                        u.spacing_mut().item_spacing.y = 4.;
                        for (i, (row, label)) in rows.iter().enumerate() {
                            let active = i == m.selected;
                            let r = u.add_sized(
                                [u.available_width(), 37.],
                                Button::new(RichText::new(label).size(16.).color(if active {
                                    INK
                                } else {
                                    Color32::WHITE
                                }))
                                .fill(if active { LILAC } else { SOFT })
                                .corner_radius(12)
                                .truncate(),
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
                    muted(
                        u,
                        if ps {
                            "↑ ↓   Выбор       ×   Открыть       ○   Назад       ← →   Громкость"
                        } else {
                            "↑ ↓   Выбор       A   Открыть       B   Назад       ← →   Громкость"
                        },
                    );
                }
            });
        if let Some(k) = click {
            self.nav(c, k)
        }
    }
}
fn rows_offset(cfg: &Config, mic: bool) -> usize {
    cfg.profiles.iter().filter(|p| !p.hidden).count() + mic as usize
}
