use super::*;
pub const INK: Color32 = Color32::from_rgb(23, 26, 28);
pub const MINT_ACCENT: Color32 = Color32::from_rgb(134, 228, 198);
pub const MINT: Color32 = Color32::from_rgb(134, 228, 198);
pub const SOFT: Color32 = Color32::from_rgb(39, 45, 47);
const TEXT: Color32 = Color32::from_rgb(242, 242, 250);
const SUB: Color32 = Color32::from_rgb(176, 178, 201);
const LINE: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);

pub fn style(c: &Context) {
    // Native glyphs for controller symbols and navigation arrows.
    if let Some(data) = std::env::var_os("WINDIR")
        .and_then(|d| fs::read(PathBuf::from(d).join("Fonts/seguisym.ttf")).ok())
    {
        let mut defs = FontDefinitions::default();
        defs.font_data
            .insert("symbols".into(), Arc::new(FontData::from_owned(data)));
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("symbols".into());
        c.set_fonts(defs);
    }
    let mut s = Style::default();
    let mut v = Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.window_corner_radius = 14.into();
    v.menu_corner_radius = 12.into();
    v.window_fill = Color32::from_rgb(30, 35, 37);
    v.panel_fill = INK;
    v.extreme_bg_color = Color32::from_rgb(19, 22, 23);
    v.faint_bg_color = SOFT;
    v.selection.bg_fill = Color32::from_rgb(48, 80, 71);
    v.selection.stroke = Stroke::new(1.5f32, MINT_ACCENT);
    v.hyperlink_color = MINT_ACCENT;
    for (w, bg) in [
        (&mut v.widgets.inactive, SOFT),
        (&mut v.widgets.active, Color32::from_rgb(58, 86, 79)),
        (&mut v.widgets.hovered, Color32::from_rgb(48, 63, 61)),
        (&mut v.widgets.noninteractive, SOFT),
        (&mut v.widgets.open, SOFT),
    ] {
        w.corner_radius = 10.into();
        w.bg_fill = bg;
        w.weak_bg_fill = bg;
        w.fg_stroke = Stroke::new(1.4f32, TEXT);
        w.bg_stroke = Stroke::new(1.0f32, LINE);
        w.expansion = 0.;
    }
    s.visuals = v;
    s.spacing.item_spacing = vec2(9., 9.);
    s.spacing.button_padding = vec2(12., 7.);
    s.spacing.interact_size.y = 30.;
    s.spacing.slider_width = 210.;
    s.text_styles
        .insert(TextStyle::Body, FontId::proportional(15.));
    s.text_styles
        .insert(TextStyle::Button, FontId::proportional(15.));
    c.set_style(s)
}
pub fn canvas(glass: bool) -> egui::Frame {
    egui::Frame::new()
        .inner_margin(18)
        .corner_radius(20)
        .fill(Color32::from_rgba_unmultiplied(
            23,
            26,
            28,
            if glass { 241 } else { 255 },
        ))
        .stroke(Stroke::new(1.0f32, Color32::from_white_alpha(42)))
}
pub fn box_ui(u: &mut Ui, title: &str, f: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .inner_margin(16)
        .corner_radius(17)
        .fill(Color32::from_rgba_unmultiplied(37, 38, 53, 230))
        .stroke(Stroke::new(1.0f32, LINE))
        .show(u, |u| {
            u.set_width(u.available_width());
            if !title.is_empty() {
                u.label(RichText::new(title).size(18.).strong());
                u.add_space(1.);
            }
            f(u);
        });
    u.add_space(3.);
}
pub fn heading(u: &mut Ui, t: &str) {
    u.label(RichText::new(t).size(24.).strong());
}
pub fn muted(u: &mut Ui, s: impl Into<String>) {
    u.label(RichText::new(s).size(14.).color(SUB));
}
pub fn action(u: &mut Ui, s: &str) -> bool {
    u.add(
        Button::new(RichText::new(s).color(INK).strong())
            .fill(MINT_ACCENT)
            .corner_radius(11),
    )
    .clicked()
}
pub fn toggle(u: &mut Ui, b: &mut bool, name: &str, hint: &str) -> bool {
    let mut clicked = false;
    u.horizontal(|u| {
        let (r, response) = u.allocate_exact_size(vec2(38., 22.), Sense::click());
        let label = u
            .vertical(|u| {
                u.spacing_mut().item_spacing.y = 2.;
                u.label(name);
                if !hint.is_empty() {
                    muted(u, hint)
                }
            })
            .response
            .interact(Sense::click());
        if response.clicked() || label.clicked() {
            *b = !*b;
            clicked = true
        }
        let t = u.ctx().animate_bool(response.id, *b);
        let p = u.painter();
        p.rect_filled(
            r,
            11,
            if *b {
                MINT_ACCENT
            } else {
                Color32::from_rgb(76, 77, 99)
            },
        );
        p.circle_filled(
            pos2(r.left() + 11. + 16. * t, r.center().y),
            8.,
            if *b { INK } else { TEXT },
        );
    });
    clicked
}
pub fn choose(u: &mut Ui, id: impl std::hash::Hash, selected: &mut usize, names: &[&str]) {
    ComboBox::from_id_salt(id)
        .selected_text(names[*selected])
        .width(u.available_width().min(320.))
        .truncate()
        .show_ui(u, |u| {
            for (i, n) in names.iter().enumerate() {
                u.selectable_value(selected, i, *n);
            }
        });
}
fn resize(c: &Context) {
    use egui::ResizeDirection::*;
    let Some(m) = c.pointer_latest_pos() else {
        return;
    };
    let r = c.screen_rect();
    let x = if m.x < 7. {
        -1
    } else if m.x > r.right() - 7. {
        1
    } else {
        0
    };
    let y = if m.y < 7. {
        -1
    } else if m.y > r.bottom() - 7. {
        1
    } else {
        0
    };
    let (dir, cursor) = match (x, y) {
        (-1, -1) => (NorthWest, CursorIcon::ResizeNwSe),
        (1, 1) => (SouthEast, CursorIcon::ResizeNwSe),
        (-1, 1) => (SouthWest, CursorIcon::ResizeNeSw),
        (1, -1) => (NorthEast, CursorIcon::ResizeNeSw),
        (0, -1) => (North, CursorIcon::ResizeVertical),
        (0, 1) => (South, CursorIcon::ResizeVertical),
        (-1, 0) => (West, CursorIcon::ResizeHorizontal),
        (1, 0) => (East, CursorIcon::ResizeHorizontal),
        _ => return,
    };
    c.set_cursor_icon(cursor);
    if c.input(|i| i.pointer.primary_pressed()) {
        c.send_viewport_cmd(V::BeginResize(dir))
    }
}
fn glyph(p: &Painter, x: Pos2, i: usize, color: Color32) {
    let s = Stroke::new(1.8f32, color);
    let line = |a, b| {
        p.line_segment([x + a, x + b], s);
    };
    let screen = |z: Vec2, w: f32| {
        p.rect_stroke(
            Rect::from_center_size(x + z, vec2(w, w * 0.65)),
            3,
            s,
            StrokeKind::Inside,
        );
    };
    match i {
        1 => {
            p.add(Shape::line(
                (0..=24)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::PI / 24.;
                        x - vec2(a.cos(), a.sin()) * 10.
                    })
                    .collect(),
                s,
            ));
            for j in [-1., 1.] {
                p.rect_filled(
                    Rect::from_center_size(x + vec2(8.5 * j, 4.), vec2(5., 10.)),
                    2,
                    color,
                );
            }
        }
        2 => {
            p.add(Shape::convex_polygon(
                vec![
                    x + vec2(-10., -3.),
                    x + vec2(-6., -3.),
                    x + vec2(0., -9.),
                    x + vec2(0., 9.),
                    x + vec2(-6., 3.),
                    x + vec2(-10., 3.),
                ],
                color,
                Stroke::NONE,
            ));
            for r in [6., 10.] {
                p.add(Shape::line(
                    (-8..=8)
                        .map(|i| {
                            let a = i as f32 / 10.;
                            x + vec2(a.cos(), a.sin()) * r
                        })
                        .collect(),
                    s,
                ));
            }
        }
        3 => {
            screen(vec2(-3., -4.), 19.);
            p.rect_filled(
                Rect::from_center_size(x + vec2(5., 5.), vec2(17., 12.)),
                3,
                INK,
            );
            screen(vec2(5., 5.), 16.);
        }
        4 => {
            for j in [-1., 1.] {
                line(vec2(-6. * j, -3. * j), vec2(-6. * j, 3. * j));
                line(vec2(-9. * j, 0.), vec2(-3. * j, 0.));
            }
            p.rect_stroke(
                Rect::from_center_size(x, vec2(26., 18.)),
                8,
                s,
                StrokeKind::Inside,
            );
        }
        5 => {
            for (j, h) in [4., 8., 12., 6., 3.].iter().enumerate() {
                let n = j as f32 * 5. - 10.;
                line(vec2(n, -*h), vec2(n, *h));
            }
        }
        _ => {
            screen(vec2(0., -2.), 24.);
            line(vec2(0., 6.), vec2(0., 10.));
            line(vec2(-6., 10.), vec2(6., 10.));
        }
    }
}
fn card(u: &mut Ui, i: usize, app: &App, active: bool) -> (bool, bool) {
    let v = &app.cfg.profiles[i];
    let available = !v.screens.is_empty()
        && v.screens
            .iter()
            .all(|s| app.devices.iter().any(|d| d.id == s.id));
    let frame = egui::Frame::new()
        .inner_margin(12)
        .corner_radius(14)
        .fill(if active {
            Color32::from_rgb(27, 47, 43)
        } else {
            SOFT
        })
        .stroke(Stroke::new(
            1.0_f32,
            if active {
                MINT.gamma_multiply(0.65)
            } else {
                LINE
            },
        ));
    frame
        .show(u, |u| {
            u.set_min_width(u.available_width());
            let (icon, _) = u.allocate_exact_size(Vec2::splat(35.), Sense::hover());
            u.painter()
                .rect_filled(icon, 8, Color32::from_rgb(40, 62, 62));
            glyph(u.painter(), icon.center(), v.icon, MINT);
            u.add(Label::new(RichText::new(&v.name).size(17.).strong()).truncate());
            let summary = v.screens.first().filter(|_| available).map_or_else(
                || "Нужна настройка экранов".to_owned(),
                |screen| {
                    format!(
                        "{} · {}",
                        screen.info(),
                        audio::title(&app.endpoints, &v.output, false)
                    )
                },
            );
            u.add(Label::new(RichText::new(summary).color(SUB)).truncate());
            muted(
                u,
                ["Steam без изменений", "Steam", "Steam Big Picture"][v.steam],
            );
            u.horizontal_wrapped(|u| {
                let activate = if active {
                    u.colored_label(MINT, "Активен");
                    false
                } else {
                    u.add_enabled(
                        available,
                        Button::new(RichText::new("Включить").color(INK)).fill(MINT),
                    )
                    .clicked()
                };
                (activate, u.button("Настроить").clicked())
            })
            .inner
        })
        .inner
}

fn release_status(check: &crate::ReleaseCheck) -> &str {
    if check.pending.is_some() {
        "Проверяем…"
    } else if let Some(error) = &check.error {
        error
    } else if check.checked.is_some() {
        "В этом канале пока нет выпусков"
    } else {
        "Ещё не проверено"
    }
}

fn notes_link(
    u: &mut Ui,
    channel: updates::Channel,
    selected: &mut Option<updates::Channel>,
) -> Response {
    let response = u
        .push_id(("release_notes_link", channel.label()), |u| {
            u.button("Что нового?")
        })
        .inner;
    if response.clicked() {
        *selected = Some(channel);
    }
    response
}

#[test]
fn release_status_separates_first_check_pending_empty_and_error() {
    let mut check = crate::ReleaseCheck::default();
    assert_eq!(release_status(&check), "Ещё не проверено");
    check.pending = Some(std::sync::mpsc::channel().1);
    assert_eq!(release_status(&check), "Проверяем…");
    check.pending = None;
    check.checked = Some(std::time::Instant::now());
    assert_eq!(release_status(&check), "В этом канале пока нет выпусков");
    check.error = Some("Репозиторий экспериментальных выпусков недоступен".into());
    assert_eq!(
        release_status(&check),
        "Репозиторий экспериментальных выпусков недоступен"
    );
}

#[test]
fn release_card_buttons_select_their_own_notes() {
    use updates::Channel::{Dev, Main};

    let context = Context::default();
    let mut selected = None;
    let mut run_frame = |events| {
        let mut centers = [Pos2::ZERO; 2];
        let _ = context.run(
            RawInput {
                events,
                ..Default::default()
            },
            |c| {
                CentralPanel::default().show(c, |u| {
                    for (idx, channel) in [Main, Dev].into_iter().enumerate() {
                        box_ui(u, channel.label(), |u| {
                            centers[idx] = notes_link(u, channel, &mut selected).rect.center();
                        });
                    }
                });
            },
        );
        (centers, selected)
    };
    let (centers, _) = run_frame(vec![]);
    let click = |pos| {
        [true, false]
            .map(|pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            })
            .to_vec()
    };
    assert_eq!(run_frame(click(centers[1])).1, Some(Dev));
    assert_eq!(run_frame(click(centers[0])).1, Some(Main));
}

impl App {
    pub fn main_ui(&mut self, c: &Context) {
        let max = c.input(|i| i.viewport().maximized.unwrap_or(false));
        if !max {
            resize(c);
            let zoom = c.zoom_factor();
            if let Some(r) = c.input(|i| i.viewport().outer_rect) {
                let g = [
                    r.left() * zoom,
                    r.top() * zoom,
                    r.width() * zoom,
                    r.height() * zoom,
                ];
                if self.resume_after.is_none_or(|t| t <= Instant::now())
                    && g[2] >= 480.
                    && g[3] >= 410.
                    && g[0] > -30000.
                    && g[1] > -30000.
                {
                    self.cfg.geometry = Some(g)
                }
            }
        }
        CentralPanel::default()
            .frame(canvas(self.cfg.glass))
            .show(c, |u| {
                let width = u.available_width();
                let small = width < 605.;
                u.horizontal(|u| {
                    u.image((self.icon.id(), vec2(34., 34.)));
                    u.label(RichText::new("NexPad").size(21.).strong());
                    if !small {
                        muted(u, format!("v{}", updates::installed_version()))
                    }
                    let space = u.available_width() - if small { 122. } else { 210. };
                    let (_, drag) =
                        u.allocate_exact_size(vec2(space.max(3.), 32.), Sense::click_and_drag());
                    if drag.double_clicked() {
                        c.send_viewport_cmd(V::Maximized(!max))
                    } else if drag.drag_started() {
                        c.send_viewport_cmd(V::StartDrag)
                    }
                    u.with_layout(Layout::right_to_left(Align::Center), |u| {
                        if u.button("×").on_hover_text("Свернуть в трей").clicked() {
                            self.hide(c)
                        }
                        if u.button("□")
                            .on_hover_text("Развернуть или восстановить")
                            .clicked()
                        {
                            c.send_viewport_cmd(V::Maximized(!max))
                        }
                        if u.button("−").on_hover_text("Свернуть").clicked() {
                            c.send_viewport_cmd(V::Minimized(true))
                        }
                        if !small && u.button("Выход").clicked() {
                            self.exit = true
                        }
                    });
                });
                u.add_space(4.);
                let prev = self.tab;
                u.horizontal_wrapped(|u| {
                    u.spacing_mut().item_spacing = vec2(5., 4.);
                    for (i, key) in [
                        (0, "Режимы"),
                        (UPDATES_TAB, "Обновления"),
                        (1, "Профили"),
                        (2, "Геймпад"),
                        (3, "Настройки"),
                        (4, "О приложении"),
                    ] {
                        let active = i == self.tab && !self.setup;
                        if u.add(
                            Button::new(
                                RichText::new(key)
                                    .size(if small { 13. } else { 15. })
                                    .color(if active { INK } else { SUB }),
                            )
                            .fill(if active {
                                MINT_ACCENT
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(14),
                        )
                        .clicked()
                        {
                            self.tab = i;
                            self.setup = false;
                        }
                    }
                });
                if self.record.is_some() && self.tab != 2 {
                    self.record = None;
                    let _ = self.pad.tx.send(pad::Cmd::Record(false));
                }
                u.add_space(4.);
                ScrollArea::vertical()
                    .id_salt(("tab", self.tab, self.setup))
                    .auto_shrink([false, false])
                    .max_height((u.available_height() - 44.).max(60.))
                    .show(u, |u| {
                        if self.setup {
                            self.wizard_ui(u);
                            return;
                        }
                        match self.tab {
                            0 => self.home(u, c),
                            1 => self.editor_ui(u),
                            2 => self.controls(u, c),
                            3 => self.settings(u),
                            UPDATES_TAB => self.update_channels(u),
                            5 | 6 => self.feedback(u),
                            _ => self.about(u),
                        }
                    });
                if self.tab != prev {
                    c.request_repaint()
                }
                u.add_space(3.);
                u.separator();
                u.horizontal(|u| {
                    if !shell::READY.load(Ordering::Acquire) {
                        u.colored_label(Color32::LIGHT_RED, "Ctrl + Alt + F8 недоступно");
                    } else if let Some((s, e, _)) = self
                        .notice
                        .as_ref()
                        .filter(|(_, e, t)| (*e || self.cfg.notices) && t.elapsed().as_secs() < 6)
                    {
                        u.add(
                            Label::new(RichText::new(s).color(if *e {
                                Color32::LIGHT_RED
                            } else {
                                MINT
                            }))
                            .truncate(),
                        )
                        .on_hover_text(s);
                    } else {
                        muted(u, "Ctrl + Alt + F8    Вернуться на ПК");
                        if !small {
                            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                                muted(
                                    u,
                                    if self.pad_name.is_empty() {
                                        "Геймпад не подключён".into()
                                    } else {
                                        format!(
                                            "{}   ·   {:.1} с",
                                            self.chord(),
                                            self.cfg.hold as f32 / 10.
                                        )
                                    },
                                );
                            });
                        }
                    }
                });
            });
        if self.cfg.indicators && self.progress > 0. {
            let p = c.layer_painter(LayerId::new(Order::Foreground, Id::new("hold")));
            let x = c.screen_rect().right_bottom() - vec2(42., 65.);
            p.circle_filled(x, 25., INK);
            p.add(Shape::line(
                (0..=50)
                    .map(|i| {
                        x + Vec2::angled(
                            -1.57 + i as f32 * self.progress * std::f32::consts::TAU / 50.,
                        ) * 18.
                    })
                    .collect(),
                Stroke::new(4.0f32, MINT_ACCENT),
            ));
        }
    }
    fn home(&mut self, u: &mut Ui, c: &Context) {
        let active = self.active_index();
        if let Some(i) = active {
            let profile = &self.cfg.profiles[i];
            egui::Frame::new()
                .inner_margin(18)
                .corner_radius(14)
                .fill(Color32::from_rgb(29, 47, 48))
                .show(u, |u| {
                    u.set_min_width(u.available_width());
                    u.horizontal_wrapped(|u| {
                        u.vertical(|u| {
                            u.colored_label(MINT, "Активен");
                            u.label(RichText::new(&profile.name).size(30.).strong());
                            if let Some(screen) = self.live.first() {
                                muted(
                                    u,
                                    format!(
                                        "{} · {}",
                                        config::screens_title(&self.cfg, &self.devices, &screen.id),
                                        screen.info()
                                    ),
                                );
                            }
                            u.horizontal_wrapped(|u| {
                                for (label, text) in [
                                    (
                                        "Выход",
                                        audio::title(&self.endpoints, &self.current[0], false),
                                    ),
                                    (
                                        "Микрофон",
                                        audio::title(&self.endpoints, &self.current[1], true),
                                    ),
                                    (
                                        "Steam",
                                        ["Без изменений", "Steam", "Big Picture"][profile.steam]
                                            .into(),
                                    ),
                                ] {
                                    u.vertical(|u| {
                                        muted(u, label);
                                        u.label(text);
                                    });
                                }
                            });
                        });
                        if u.available_width() >= 170. {
                            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                                let (r, _) = u.allocate_exact_size(vec2(150., 80.), Sense::hover());
                                let screen = r.shrink2(vec2(9., 7.)).translate(vec2(0., -5.));
                                u.painter()
                                    .rect_filled(screen, 10, Color32::from_rgb(48, 73, 75));
                                u.painter().rect_stroke(
                                    screen,
                                    10,
                                    Stroke::new(2.0_f32, MINT),
                                    StrokeKind::Inside,
                                );
                                let foot = screen.center_bottom() + vec2(0., 10.);
                                u.painter().line_segment(
                                    [screen.center_bottom(), foot],
                                    Stroke::new(2.0_f32, MINT),
                                );
                                u.painter().line_segment(
                                    [foot - vec2(18., 0.), foot + vec2(18., 0.)],
                                    Stroke::new(2.0_f32, MINT),
                                );
                            });
                        }
                    });
                });
        }
        u.horizontal_wrapped(|u| {
            heading(u, "Выбор режима");
            if u.add(Button::new("Обратная связь").fill(Color32::from_rgb(151, 42, 52)))
                .clicked()
            {
                self.tab = 5;
            }
            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                if u.button("Быстрое меню").clicked() {
                    self.open_menu(c, menu::Origin::Launcher)
                }
            });
        });
        u.add_space(3.);
        let cols = if u.available_width() >= 990. {
            4
        } else if u.available_width() >= 490. {
            2
        } else {
            1
        };
        let ids: Vec<_> = self
            .cfg
            .profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.hidden)
            .map(|(i, _)| i)
            .collect();
        let mut switch = None;
        for pair in ids.chunks(cols) {
            u.columns(cols, |columns| {
                for (j, &i) in pair.iter().enumerate() {
                    let (on, edit) = card(&mut columns[j], i, self, Some(i) == active);
                    if on {
                        switch = Some(i)
                    }
                    if edit {
                        self.tab = 1;
                        self.edit = i
                    }
                }
            });
        }
        if let Some(i) = switch {
            self.switch(c, i)
        }
        u.add_space(4.);
        u.horizontal_wrapped(|u| {
            if u.button("+   Новый профиль").clicked() {
                self.new_profile()
            }
            if u.button("Обновить список устройств").clicked() {
                self.scan();
                self.say("Список обновлён", false)
            }
        });
        u.add_space(4.);
        box_ui(u, "", |u| {
            u.horizontal_wrapped(|u| {
                if let Some((mut v, b)) = self.levels[0] {
                    u.label("Громкость");
                    u.spacing_mut().slider_width = 165.;
                    if u.add(Slider::new(&mut v, 0..=100).suffix(" %")).changed()
                        && audio::volume(false, v).is_ok()
                    {
                        self.levels[0] = Some((v, b));
                    }
                }
                for (i, k) in ["Звук", "Микрофон"].iter().enumerate() {
                    if let Some((v, b)) = self.levels[i] {
                        let text = if b { "выкл." } else { "вкл." };
                        if u.button(RichText::new(format!("{k}   ·   {text}")).color(if b {
                            SUB
                        } else {
                            MINT
                        }))
                        .clicked()
                        {
                            if audio::mute(i == 1, !b).is_ok() {
                                self.levels[i] = Some((v, !b));
                                log("INFO mute toggled")
                            } else {
                                self.say("Windows не изменила состояние устройства", true)
                            }
                        }
                    }
                }
            });
        });
    }
    fn controls(&mut self, u: &mut Ui, c: &Context) {
        heading(u, "Управление");
        box_ui(u, "Геймпад", |u| {
            if self.pad_name.is_empty() {
                muted(u, "Подключите геймпад по USB или Bluetooth")
            } else {
                u.colored_label(
                    MINT,
                    format!(
                        "{}  {}",
                        self.pad_name,
                        self.battery
                            .map(|b| format!("·   {b} %"))
                            .unwrap_or_default()
                    ),
                );
            }
            choose(
                u,
                "type",
                &mut self.cfg.pad_kind,
                &["Определять автоматически", "Xbox", "PlayStation"],
            );
            muted(
                u,
                "Меняются обозначения кнопок. Для вызова меню достаточно одного сочетания.",
            );
        });
        box_ui(u, "Вызов быстрого меню", |u| {
            let ps = self.ps();
            let recording = self.record.is_some();
            u.horizontal_wrapped(|u| {
                u.label(
                    RichText::new(if let Some(mask) = self.record {
                        if mask == 0 {
                            "Нажмите кнопки и отпустите".into()
                        } else {
                            pad::label(mask, ps)
                        }
                    } else {
                        self.chord()
                    })
                    .size(19.)
                    .color(MINT_ACCENT),
                );
                if u.button(if recording {
                    "Отмена"
                } else {
                    "Записать"
                })
                .clicked()
                {
                    self.record = if recording { None } else { Some(0) };
                    let _ = self.pad.tx.send(pad::Cmd::Record(!recording));
                }
            });
            u.horizontal_wrapped(|u| {
                for (i, b) in (if ps { pad::PS } else { pad::XBOX })
                    .into_iter()
                    .enumerate()
                {
                    let on = self.cfg.chord & (1 << i) != 0;
                    if u.selectable_label(on, b).clicked() && self.cfg.chord != (1 << i) {
                        self.cfg.chord ^= 1 << i
                    }
                }
            });
            muted(
                u,
                "Выберите одну или несколько кнопок. Для повторного вызова отпустите их все.",
            );
            let mut secs = self.cfg.hold as f32 / 10.;
            if u.add(
                Slider::new(&mut secs, 0.1..=5.)
                    .step_by(0.1)
                    .suffix(" с")
                    .text("Удержание"),
            )
            .changed()
            {
                self.cfg.hold = (secs * 10.).round() as u32;
            }
            u.horizontal_wrapped(|u| {
                if action(u, "Открыть меню") {
                    self.open_menu(c, menu::Origin::Launcher)
                }
                if u.button("Сбросить").clicked() {
                    self.cfg.chord = 240;
                    self.cfg.hold = 20;
                }
            });
        });
        box_ui(u, "Обратная связь", |u| {
            toggle(
                u,
                &mut self.cfg.vibrate,
                "Вибрация",
                "Короткий отклик при вызове, если геймпад поддерживает вибрацию.",
            );
            toggle(
                u,
                &mut self.cfg.feedback,
                "Звуковой сигнал",
                "При открытии меню и смене профиля.",
            );
            toggle(
                u,
                &mut self.cfg.indicators,
                "Индикатор удержания",
                "Показывать прогресс в окне NexPad.",
            );
            toggle(
                u,
                &mut self.cfg.notices,
                "Уведомления",
                "Показывать результат действий. Ошибки видны всегда.",
            );
            muted(u,"Стик или крестовина — выбор. A / × — действие. B / ○ — назад. Для наложения лучше подходит игра в окне без рамки. Игра с фоновым вводом может продолжать получать нажатия.")
        });
    }

    fn start_install(&mut self, release: Release, allow_downgrade: bool) {
        self.persist();
        if self.save_error {
            self.say("Перед установкой сохраните текущие настройки", true);
            return;
        }
        self.download.store(0, Ordering::Relaxed);
        self.install = Some(updates::install(
            release,
            self.cfg.channel,
            allow_downgrade,
            self.cfg.keep_update_backup,
            self.download.clone(),
        ));
    }

    fn update_channels(&mut self, u: &mut Ui) {
        use updates::{Channel, Source};

        heading(u, "Обновления");
        box_ui(u, "Канал обновлений", |u| {
            let installed = Channel::installed();
            let version = updates::installed_version();
            u.label(format!("Выбранный канал · {}", self.cfg.channel.label()));
            u.label(format!("Установлено · {} · v{version}", installed.label()));
            let checking = self
                .release_checks
                .iter()
                .any(|check| check.pending.is_some());
            let check_label = if checking {
                "Проверяем…"
            } else {
                "Проверить обновления"
            };
            if u.add_enabled(
                !checking && self.install.is_none(),
                Button::new(check_label),
            )
            .clicked()
            {
                for source in Source::ALL {
                    self.check_releases(source);
                }
            }
            if let Some(checked) =
                self.release_checks[Source::for_channel(self.cfg.channel).index()].checked
            {
                muted(
                    u,
                    format!(
                        "Последняя успешная проверка · {} мин назад",
                        checked.elapsed().as_secs() / 60
                    ),
                );
            }
            let mut jump_to_notes = false;
            for channel in Channel::ALL {
                let latest = self
                    .releases
                    .iter()
                    .find(|r| r.channel() == Some(channel))
                    .cloned();
                box_ui(u, channel.label(), |u| {
                    let source = Source::for_channel(channel);
                    let check = &self.release_checks[source.index()];
                    if channel == installed {
                        u.colored_label(MINT, format!("Установлено · v{version}"));
                    }
                    if channel == self.cfg.channel {
                        muted(u, "Выбранный канал");
                    }
                    if let Some(release) = &latest {
                        u.label(&release.tag_name);
                        muted(
                            u,
                            release
                                .published_at
                                .as_ref()
                                .and_then(|date| date.get(..10))
                                .unwrap_or("Дата выпуска недоступна"),
                        );

                        if let Some(error) = &check.error {
                            muted(u, error);
                        }
                        if !release.compatible() {
                            muted(u, "Эта версия использует прежнее хранилище данных");
                        } else if channel == Channel::Test && !release.has_verified_asset() {
                            muted(u, "В выпуске нет EXE с проверяемым размером и SHA-256.");
                        }
                    } else {
                        muted(u, release_status(check));
                    }
                    jump_to_notes |= notes_link(u, channel, &mut self.notes_channel).clicked();
                    if channel != self.cfg.channel
                        && u.add_enabled(self.install.is_none(), Button::new("Сменить канал…"))
                            .clicked()
                    {
                        self.channel_prompt = Some(channel);
                    }
                });
            }
            u.separator();
            let mut notes_channel = self.notes_channel.unwrap_or(self.cfg.channel);
            let history = u.label("Что нового?");
            if jump_to_notes {
                history.scroll_to_me(Some(Align::Min));
            }
            u.horizontal_wrapped(|u| {
                for channel in Channel::ALL {
                    let tab = u.selectable_label(notes_channel == channel, channel.label());
                    if jump_to_notes && notes_channel == channel {
                        tab.request_focus();
                    }
                    if tab.clicked() {
                        notes_channel = channel;
                        self.notes_channel = Some(channel);
                    }
                }
            });
            if let Some(release) = self
                .releases
                .iter()
                .find(|r| r.channel() == Some(notes_channel))
            {
                u.label(format!(
                    "{} · {}",
                    release.tag_name,
                    release
                        .published_at
                        .as_ref()
                        .and_then(|date| date.get(..10))
                        .unwrap_or("Дата выпуска недоступна")
                ));
                muted(u, format!("GitHub · {}", release.source.repository()));
                if let Some(notes) = release.body.as_deref().filter(|s| !s.trim().is_empty()) {
                    let description = match notes_channel {
                        Channel::Main => "Основные изменения",
                        Channel::Dev => "Изменения и исправления",
                        Channel::Test => "Изменения, проверка и известные проблемы",
                    };
                    u.label(RichText::new(description).strong());
                    {
                        let summary = notes
                            .lines()
                            .filter(|line| !line.trim().is_empty())
                            .take(6)
                            .collect::<Vec<_>>()
                            .join("\n");
                        u.label(summary);
                        egui::CollapsingHeader::new("Полное описание выпуска")
                            .id_salt(("release_full_notes", notes_channel.label()))
                            .show(u, |u| {
                                u.label(notes);
                            });
                    }
                } else {
                    muted(u, "Описание выпуска недоступно");
                }
            } else {
                muted(
                    u,
                    release_status(
                        &self.release_checks[Source::for_channel(notes_channel).index()],
                    ),
                );
            }
            if let Some(target) = self.channel_prompt {
                let target_release = self.releases.iter().find(|r| r.channel() == Some(target));
                let target_tag = target_release
                    .map_or("Версия пока недоступна", |r| {
                        r.tag_name.as_str()
                    });
                let warning = match target {
                    Channel::Main => {
                        "Для установки будет предложена совместимая стабильная сборка."
                    }
                    Channel::Dev => "В предрелизных сборках возможны ошибки.",
                    Channel::Test => {
                        "В экспериментальных сборках отдельные функции могут не работать."
                    }
                };
                let warning = if target_release.is_some_and(Release::older) {
                    format!("{warning}\nЦелевая сборка старше установленной. Перед откатом экспортируйте профили.")
                } else {
                    warning.to_owned()
                };
                let prompt = format!(
                    "Установлено · {} · v{version}
Цель · {} · {target_tag}
{warning}",
                    installed.label(),
                    target.label()
                );
                match Self::update_confirmation(u.ctx(), "Сменить канал обновлений?", &prompt)
                {
                    Some(true) => {
                        self.cfg.channel = target;
                        self.notes_channel = None;
                        self.channel_prompt = None;
                        self.downgrade_prompt = None;
                        self.persist();
                    }
                    Some(false) => self.channel_prompt = None,
                    None => {}
                }
            }
            if self.install.is_some() {
                u.add(
                    ProgressBar::new(self.download.load(Ordering::Relaxed) as f32 / 100.)
                        .show_percentage(),
                );
            } else if let Some(release) =
                updates::install_candidate(&self.releases, self.cfg.channel)
                    .filter(|release| {
                        release.source != Source::Experimental
                            || self.release_checks[Source::Experimental.index()]
                                .pending
                                .is_none()
                    })
                    .cloned()
            {
                if self.original.is_some() {
                    muted(
                        u,
                        "Перед установкой вернитесь на ПК, чтобы восстановить рабочий стол.",
                    );
                } else if action(
                    u,
                    &format!("Установить {} и перезапустить", release.tag_name),
                ) {
                    if release.older() {
                        self.downgrade_prompt = Some(release);
                    } else {
                        self.start_install(release, false);
                    }
                }
            }
            if let Some(release) = self.downgrade_prompt.clone() {
                let prompt = format!(
                    "Установить {} вместо v{version}? Перед установкой экспортируйте профили.",
                    release.tag_name
                );
                if let Some(accept) =
                    Self::update_confirmation(u.ctx(), "Подтвердите возврат", &prompt)
                {
                    self.downgrade_prompt = None;
                    if accept && self.original.is_none() && release.available(self.cfg.channel) {
                        self.start_install(release, true);
                    }
                }
            }
            toggle(
                u,
                &mut self.cfg.auto_update,
                "Проверять при открытии",
                "Установка только по кнопке.",
            );
            toggle(
                u,
                &mut self.cfg.keep_update_backup,
                "Сохранять предыдущий EXE",
                "Резервная копия предназначена только для ручного восстановления.",
            );
            if self.install.is_none() && updates::cleanup_pending() {
                muted(u, "Очистка после обновления ещё не завершена. Закройте программы, занявшие файлы NexPad, и откройте приложение снова.");
            }
            self.update_backup_controls(u);
            if self.history {
                u.collapsing(
                    "Изменения установленной версии",
                    |u| {
                        u.label(include_str!("../CHANGELOG.md").trim());
                    },
                );
            }
        });
    }

    fn update_backup_controls(&mut self, u: &mut Ui) {
        if u.add_enabled(
            self.install.is_none(),
            Button::new("Показать резервные EXE"),
        )
        .clicked()
        {
            self.update_backups =
                Some(crate::ownership::update_backups().map_err(|e| e.to_string()));
        }
        let mut export = None;
        if let Some(items) = &self.update_backups {
            match items {
                Ok(items) if items.is_empty() => {
                    muted(u, "Управляемых резервных копий нет.");
                }
                Ok(items) => {
                    for backup in items {
                        u.horizontal_wrapped(|u| {
                            u.label(
                                backup
                                    .path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy(),
                            );
                            if u.button("Сохранить EXE для ручного отката").clicked()
                            {
                                export = Some(backup.clone());
                            }
                            if u.button("Удалить копию").clicked() {
                                self.delete_update_backup = Some(backup.clone());
                            }
                        });
                    }
                }
                Err(error) => {
                    u.colored_label(Color32::LIGHT_RED, error);
                }
            }
        }
        if let Some(backup) = export {
            if let Some(folder) = shell::choose_folder("Куда сохранить EXE для ручной установки?")
            {
                let mut path = folder.join(backup.path.file_name().unwrap_or_default());
                path.set_extension("exe");
                let result = crate::ownership::export_update_backup(&backup, &path)
                    .map_err(|e| e.to_string());
                self.result(result, "Копия сохранена для ручной установки");
            }
        }
        if let Some(backup) = self.delete_update_backup.clone() {
            let name = format!(
                "{}\nСвязанные ярлыки этой копии также будут удалены.",
                backup.path.display()
            );
            if let Some(accept) =
                Self::update_confirmation(u.ctx(), "Удалить резервный EXE?", &name)
            {
                self.delete_update_backup = None;
                if accept {
                    let result =
                        crate::ownership::remove_update_backup(&backup).map_err(|e| e.to_string());
                    self.result(result, "Резервная копия удалена");
                    self.update_backups =
                        Some(crate::ownership::update_backups().map_err(|e| e.to_string()));
                }
            }
        }
    }

    fn update_confirmation(c: &Context, title: &str, description: &str) -> Option<bool> {
        let mut answer = None;
        egui::Modal::new(Id::new(title)).show(c, |u| {
            heading(u, title);
            u.label(description);
            u.horizontal_wrapped(|u| {
                if u.button("Продолжить").clicked() {
                    answer = Some(true);
                }
                let cancel = u.button("Отмена");
                let focus = u.id().with("initial_focus");
                if !c.data(|d| d.get_temp::<bool>(focus).unwrap_or_default()) {
                    cancel.request_focus();
                    c.data_mut(|d| d.insert_temp(focus, true));
                }
                if cancel.clicked() || c.input(|i| i.key_pressed(Key::Escape)) {
                    answer = Some(false);
                }
                if answer.is_some() {
                    c.data_mut(|d| d.remove::<bool>(focus));
                }
            });
        });
        answer
    }

    fn settings(&mut self, u: &mut Ui) {
        heading(u, "Настройки");

        box_ui(u, "Папка данных", |u| {
            let path = storage::data().display().to_string();
            u.label(&path);
            u.horizontal_wrapped(|u| {
                if u.button("Открыть папку").clicked() && !shell::open(&path) {
                    self.say("Не удалось открыть папку данных", true);
                }
                if u.add_enabled(self.original.is_none() && self.install.is_none(), Button::new("Папка данных…")).clicked() {
                    if let Some(target) = shell::choose_folder("Куда перенести данные NexPad?") {
                        let description = format!(
                            "Скопировать данные в папку NexPad внутри {} и перезапустить приложение? Исходные данные сохранятся.",
                            target.display()
                        );
                        if shell::message(&description, true) == 6 {
                            self.persist();
                            if !self.save_error {
                                let result = storage::move_data(&target).and_then(|changed| {
                                    if changed {
                                        self.exit = true;
                                        std::process::Command::new(std::env::current_exe()?).arg("--updated").spawn()?;
                                    }
                                    Ok(())
                                });
                                if let Err(error) = result {
                                    self.say(format!("Не удалось завершить перенос. {error}"), true);
                                }
                            }
                        }
                    }
                }
            });
        });
        u.checkbox(&mut self.cfg.advanced_settings, "Расширенные настройки");
        if self.cfg.advanced_settings {
            u.collapsing("Расположение данных", |u| {
                let data = storage::data();
                u.label(format!("Профили и настройки · {}", data.display()));
                let app = storage::program_root().unwrap_or_else(|_| data.to_path_buf());
                if u.button("Открыть папку NexPad").clicked()
                    && !shell::open(&app.to_string_lossy())
                {
                    self.say("Не удалось открыть папку NexPad", true);
                }
                let policy = &mut self.cfg.log_policy;
                u.add(Slider::new(&mut policy.file_mib, 1..=16).text("Размер сегмента, МиБ"));
                u.add(
                    Slider::new(&mut policy.total_mib, (policy.file_mib * 2)..=128)
                        .text("Предупреждать при размере, МиБ"),
                );
                muted(u, "История хранится, пока вы не удалите её вручную.");
                let logs = journal::folder();
                u.label(format!("Журналы · {}", logs.display()));
                self.journal_warning(u, !logs.is_dir());
                u.horizontal_wrapped(|u| {
                    if u.button("Открыть журналы").clicked()
                        && !shell::open(&logs.to_string_lossy())
                    {
                        self.say("Не удалось открыть папку журналов", true);
                    }
                    if u.button("Выбрать папку журналов…").clicked() {
                        self.choose_log_folder();
                    }
                    if u.button("Создать ярлык в папке…").clicked() {
                        if let Some(path) = shell::choose_folder("Где создать ярлык NexPad?")
                        {
                            self.result(
                                shell::shortcut(Some(&path)).map_err(|e| e.to_string()),
                                "Ярлык создан",
                            );
                        }
                    }
                });
            });
        }
        box_ui(u, "Окно и запуск", |u| {
            if toggle(
                u,
                &mut self.startup,
                "Запускать вместе с Windows",
                "Запускать сразу в трей. Крестик скрывает окно.",
            ) {
                let result = shell::startup(self.startup).map_err(|e| e.to_string());
                self.startup = shell::registered();
                self.result(result, "Автозапуск изменён")
            }
            toggle(
                u,
                &mut self.cfg.glass,
                "Эффект стекла",
                "Прозрачность и системное размытие, если оно доступно.",
            );
            u.add(
                Slider::new(&mut self.cfg.scale, 80..=150)
                    .suffix(" %")
                    .text("Окно"),
            );
            u.add(
                Slider::new(&mut self.cfg.menu_scale, 80..=200)
                    .suffix(" %")
                    .text("Быстрое меню"),
            );
            u.horizontal_wrapped(|u| {
                if u.button("Сбросить масштаб").clicked() {
                    self.cfg.scale = 100;
                    self.cfg.menu_scale = 110
                }
                if u.button("Создать ярлык")
                    .on_hover_text("Ярлык можно переместить с рабочего стола в любую папку")
                    .clicked()
                {
                    self.result(
                        shell::shortcut(None).map_err(|e| e.to_string()),
                        "Ярлык на рабочем столе",
                    )
                }
                if u.button("Выход").clicked() {
                    self.exit = true
                }
            });
        });
        box_ui(u, "Звук", |u| {
            toggle(u,&mut self.cfg.communications,"Менять устройства связи","Включая звонки, если в Discord или другой программе выбрано устройство Windows по умолчанию.");
            toggle(
                u,
                &mut self.cfg.remember_volume,
                "Запоминать громкость",
                "Отдельно для каждого выхода. Громкость профиля имеет приоритет.",
            );
            toggle(
                u,
                &mut self.cfg.smooth,
                "Плавная смена громкости",
                "Постепенно устанавливать сохранённый уровень.",
            );
        });
        box_ui(u, "Возврат на ПК", |u| {
            toggle(u,&mut self.cfg.restore_icons,"Вернуть ярлыки","Автоматическое упорядочивание рабочего стола в Windows может мешать восстановлению.");
            toggle(
                u,
                &mut self.cfg.restore_windows,
                "Вернуть расположение окон",
                "Для окон, открытых до смены режима.",
            );
            toggle(
                u,
                &mut self.cfg.restore_steam,
                "Восстановить окно Steam",
                "Вернуть размер и положение, закрыть Big Picture, если его открыл NexPad.",
            );
            toggle(u,&mut self.cfg.recover,"Восстановление при потере экрана","Если основной дисплей исчезнет из Windows, повторить подключение, попробовать запасную частоту и при неудаче вернуть ПК.");
        });
        box_ui(u, "Данные", |u| {
            muted(u,"Настройки сохраняются на этом ПК. После переноса на другой компьютер заново выберите его устройства.");
            u.horizontal_wrapped(|u| {
                if u.button("Экспорт").clicked() {
                    if let Some(path) = shell::dialog(true, false) {
                        self.result(self.cfg.save(&path), "Файл сохранён")
                    }
                }
                if u.add_enabled(self.original.is_none(), Button::new("Импорт"))
                    .clicked()
                {
                    if let Some(path) = shell::dialog(false, false) {
                        match Config::read(&path) {
                            Ok(mut cfg) => {
                                cfg.geometry = self.cfg.geometry;
                                cfg.last_version = VERSION.into();
                                cfg.auto_update = self.cfg.auto_update;
                                cfg.keep_update_backup = self.cfg.keep_update_backup;
                                cfg.channel = self.cfg.channel;
                                if let Err(e) = display::plan(&cfg.profiles[0].screens) {
                                    cfg.profiles[0].screens = self.cfg.profiles[0].screens.clone();
                                    self.say(format!("Схема ПК сохранена. {e}"), true)
                                } else {
                                    self.say("Профили загружены без переключения", false)
                                }
                                self.active = None;
                                self.edit = 0;
                                self.cfg = cfg;
                                self.wizard = editor::Wizard::new(&self.cfg);
                            }
                            Err(e) => self.say(e, true),
                        }
                    }
                }
                if u.button("Настроить устройства").clicked() {
                    self.wizard = editor::Wizard::new(&self.cfg);
                    self.setup = true
                }
            });
        });
    }
    fn report(&self) -> String {
        let mut s = format!("NexPad {VERSION}\nЭкраны: {}\n", self.devices.len());
        for (i, d) in self.devices.iter().enumerate() {
            s.push_str(&format!(
                "{}  {}  HDR: {}\n",
                i + 1,
                d.live
                    .as_ref()
                    .map(|l| l.info())
                    .unwrap_or("не активен".into()),
                d.hdr
            ))
        }
        for mic in [false, true] {
            s.push_str(&format!(
                "{}: {} / {}\n",
                if mic {
                    "Микрофоны"
                } else {
                    "Аудиовыходы"
                },
                self.endpoints
                    .iter()
                    .filter(|e| e.mic == mic && e.active)
                    .count(),
                self.endpoints.iter().filter(|e| e.mic == mic).count()
            ))
        }
        s.push_str(&format!(
            "Ctrl + Alt + F8: {}\nГеймпад: {}\nSteam: {}\n",
            shell::READY.load(Ordering::Acquire),
            !self.pad_name.is_empty(),
            shell::steam_running()
        ));
        s.replace("true", "да").replace("false", "нет")
    }
    fn feedback(&mut self, u: &mut Ui) {
        heading(u, "Обратная связь");
        u.horizontal_wrapped(|u| {
            if u.selectable_label(self.tab == 5, "Формы").clicked() {
                self.tab = 5;
            }
            if u.selectable_label(self.tab == 6, "Логи").clicked() {
                self.tab = 6;
                self.shared_log = journal::shareable_latest().map_err(|e| e.to_string());
            }
        });
        if self.tab == 5 {
            box_ui(u, "Формы", |u| {
                choose(
                    u,
                    "feedback_category",
                    &mut self.feedback_category,
                    &["Ошибка", "Предложение", "Другое"],
                );
                let category = ["Ошибка", "Предложение", "Другое"][self.feedback_category];
                if u.button("Скопировать категорию").clicked() {
                    u.ctx().copy_text(category.into());
                }
                muted(u, "Укажите категорию в отзыве. Для Google можно вставить текст из вкладки «Логи».");
                for (name, url) in [
                    (
                        "Яндекс",
                        Some("https://forms.yandex.ru/u/6b32b7f0aeb3522a810cd0a9"),
                    ),
                    ("Google", Some("https://docs.google.com/forms/d/e/1FAIpQLSebrEZ93sJ2yJTFjm2QaVVbKBRd6sy5uYT1tPiPD-6_IcTZtw/viewform?usp=publish-editor")),
                ] {
                    u.horizontal_wrapped(|u| {
                        if u.add_enabled(url.is_some(), Button::new(name)).clicked() {
                            if let Some(url) = url {
                                if !shell::open(url) {
                                    self.say("Не удалось открыть форму", true);
                                }
                            }
                        }
                        if url.is_none() {
                            muted(u, "Форма пока недоступна");
                        }
                    });
                }
            });
            return;
        }

        box_ui(u, "Журнал для отправки", |u| {
            self.journal_history_panel(u);
            if self.journal_warning(u, !journal::folder().is_dir())
                && u.button("Выбрать папку журналов…").clicked()
            {
                self.choose_log_folder();
            }
            muted(
                u,
                "В копию попадают только известные события. Отправка выполняется вручную.",
            );
            if u.button("Обновить").clicked() {
                self.shared_log = journal::shareable_latest().map_err(|e| e.to_string());
            }
            match &self.shared_log {
                Ok(text) if text.is_empty() => {
                    muted(u, "Журнал пуст");
                }
                Ok(text) => {
                    let text = text.clone();
                    let mut preview = text.as_str();
                    u.horizontal_wrapped(|u| {
                        if u.button("Копировать").clicked() {
                            u.ctx().copy_text(text.clone());
                        }
                        if u.button("Экспортировать").clicked() {
                            if let Some(path) = shell::dialog(true, true) {
                                let result = fs::write(path, &text).map_err(|e| e.to_string());
                                self.result(result, "Журнал сохранён");
                            }
                        }
                    });
                    u.add(TextEdit::multiline(&mut preview).desired_width(f32::INFINITY));
                }
                Err(error) => {
                    u.colored_label(
                        Color32::LIGHT_RED,
                        format!("Не удалось прочитать журнал. {error}"),
                    );
                }
            }
        });
    }

    fn journal_history_panel(&mut self, u: &mut Ui) {
        u.collapsing("История сеансов", |u| {
            if self.journal_history.is_none() || u.button("Обновить историю").clicked()
            {
                self.journal_history = Some(journal::history().map_err(|e| e.to_string()));
                self.journal_segment = 0;
                self.journal_page = 0;
                self.journal_text = None;
            }
            match &self.journal_history {
                Some(Ok(history)) => {
                    let bytes = history.parts.iter().map(|entry| entry.size).sum::<u64>();
                    let mib = 1024 * 1024;
                    u.label(format!(
                        "Журнал занимает {:.1} МиБ",
                        bytes as f64 / mib as f64
                    ));
                    if bytes >= u64::from(history.warning_mib) * mib
                        || history.free_bytes.is_some_and(|free| free < 128 * mib)
                    {
                        u.colored_label(
                            Color32::LIGHT_RED,
                            "Проверьте размер журнала и свободное место на диске.",
                        );
                    }
                    if let Some(free) = history.free_bytes {
                        muted(
                            u,
                            format!("Свободно на диске · {:.1} МиБ", free as f64 / mib as f64),
                        );
                    }
                    if history.parts.is_empty() {
                        muted(u, "Нет записей журнала.");
                        return;
                    }
                    let old = self.journal_segment;
                    ComboBox::from_id_salt("journal-history-segment")
                        .selected_text(history.parts[old].label())
                        .show_ui(u, |u| {
                            for (i, part) in history.parts.iter().enumerate() {
                                u.selectable_value(&mut self.journal_segment, i, part.label());
                            }
                        });
                    let segment = &history.parts[self.journal_segment];
                    if old != self.journal_segment {
                        self.journal_page = 0;
                        self.journal_text = None;
                    }
                    let prior = self.journal_page;
                    u.horizontal_wrapped(|u| {
                        if u.add_enabled(prior > 0, Button::new("Назад")).clicked() {
                            self.journal_page -= 1;
                        }
                        u.label(format!(
                            "Фрагмент {} / {}",
                            self.journal_page + 1,
                            segment.page_count()
                        ));
                        if u.add_enabled(prior + 1 < segment.page_count(), Button::new("Далее"))
                            .clicked()
                        {
                            self.journal_page += 1;
                        }
                        if segment.can_remove() && u.button("Удалить сегмент").clicked()
                        {
                            self.journal_delete = Some(segment.clone());
                        }
                    });
                    if self.journal_text.is_none() || prior != self.journal_page {
                        self.journal_text = Some(
                            segment
                                .read_page(self.journal_page)
                                .map_err(|e| e.to_string()),
                        );
                    }
                    match &self.journal_text {
                        Some(Ok(text)) => {
                            let mut view = text.as_str();
                            u.add(
                                TextEdit::multiline(&mut view)
                                    .desired_rows(12)
                                    .desired_width(f32::INFINITY),
                            );
                        }
                        Some(Err(error)) => {
                            u.colored_label(Color32::LIGHT_RED, error);
                        }
                        None => {}
                    }
                }
                Some(Err(error)) => {
                    u.colored_label(Color32::LIGHT_RED, error);
                }
                None => {}
            }
        });
        if let Some(segment) = self.journal_delete.clone() {
            if let Some(accept) =
                Self::update_confirmation(u.ctx(), "Удалить сегмент журнала?", segment.label())
            {
                self.journal_delete = None;
                if accept {
                    self.result(
                        segment.remove().map_err(|e| e.to_string()),
                        "Сегмент удалён",
                    );
                    self.journal_history = None;
                }
            }
        }
    }

    fn journal_warning(&mut self, u: &mut Ui, folder_missing: bool) -> bool {
        if !folder_missing && !journal::write_failed() {
            return false;
        }
        u.colored_label(
            Color32::LIGHT_RED,
            "Запись журнала приостановлена. Проверьте доступ к выбранной папке.",
        );
        if u.button("Проверить запись").clicked() {
            if journal::check_write().is_ok() {
                self.shared_log = journal::shareable_latest().map_err(|e| e.to_string());
            }
        }
        true
    }

    fn choose_log_folder(&mut self) {
        let Some(path) = shell::choose_folder("Куда сохранять журналы NexPad?")
        else {
            return;
        };
        let result = match journal::change_folder(&path, false) {
            Ok(journal::FolderChange::Complete) => Ok(()),
            Ok(journal::FolderChange::NeedsConfirmation) => {
                if shell::message(
                    "Прежнюю папку журналов не удалось прочитать. Начать запись в выбранную папку без копирования прежних журналов?",
                    true,
                ) != 6 {
                    return;
                }
                journal::change_folder(&path, true).map(|_| ())
            }
            Err(error) => Err(error),
        };
        if result.is_ok() {
            self.shared_log = journal::shareable_latest().map_err(|e| e.to_string());
        }
        self.result(
            result.map_err(|e| e.to_string()),
            "Папка журналов сохранена",
        );
    }

    fn about(&mut self, u: &mut Ui) {
        heading(u, "О приложении");
        box_ui(u, &format!("NexPad   ·   {VERSION}"), |u| {
            muted(u,"Профили экранов, звука и геймпада для Windows. Работает локально. Для проверки и установки обновлений нужен доступ к GitHub.");
            u.horizontal_wrapped(|u| {
                if u.button("Что нового").clicked() {
                    self.history = true;
                    self.tab = UPDATES_TAB
                }
                if u.button("Открыть журнал").clicked() {
                    shell::open(&journal::folder().to_string_lossy());
                }
                if u.button("Сохранить отчёт").clicked() {
                    if let Some(p) = shell::dialog(true, true) {
                        self.result(
                            fs::write(p, self.report()).map_err(|e| e.to_string()),
                            "Отчёт сохранён",
                        )
                    }
                }
            });
        });
        box_ui(u, "Диагностика", |u| {
            u.label(self.report());
            if u.button("Проверить все схемы без переключения").clicked()
            {
                let r = self.cfg.profiles.iter().try_for_each(|p| {
                    display::plan(&p.screens)
                        .map(|_| ())
                        .map_err(|e| format!("{} — {e}", p.name))
                });
                self.result(r, "Windows приняла все схемы")
            }
        });
        box_ui(u, "Устройства", |u| {
            if let Some(id) = self.cfg.tv_id() {
                if !self.devices.iter().any(|d| d.id == id) {
                    u.colored_label(
                        Color32::LIGHT_RED,
                        "Назначенный ТВ недоступен. Назначение сохранено.",
                    );
                }
            }
            for (number, d) in self.devices.iter().enumerate() {
                let role = if self.cfg.tv_id() == Some(d.id.as_str()) {
                    "ТВ"
                } else if self.cfg.display_roles.as_ref().map_or_else(
                    || self.cfg.profiles[0].screens.iter().any(|s| s.id == d.id),
                    |roles| roles.monitors.contains(&d.id),
                ) {
                    "Монитор ПК"
                } else {
                    "Роль не назначена"
                };
                u.label(format!(
                    "{}  ·  {}  ·  {}  ·  {}",
                    number + 1,
                    d.label,
                    role,
                    d.live
                        .as_ref()
                        .map(|s| s.info())
                        .unwrap_or("Не активен".into())
                ));
            }
            for e in &self.endpoints {
                muted(
                    u,
                    format!("{}   {}", if e.active { "●" } else { "○" }, e.name),
                )
            }
        });
    }
}
