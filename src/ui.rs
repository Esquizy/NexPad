use super::*;
pub const INK: Color32 = Color32::from_rgb(28, 27, 42);
pub const LILAC: Color32 = Color32::from_rgb(196, 183, 255);
pub const MINT: Color32 = Color32::from_rgb(134, 228, 198);
pub const SOFT: Color32 = Color32::from_rgb(48, 48, 66);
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
    v.window_fill = Color32::from_rgb(33, 34, 48);
    v.panel_fill = INK;
    v.extreme_bg_color = Color32::from_rgb(23, 23, 35);
    v.faint_bg_color = SOFT;
    v.selection.bg_fill = Color32::from_rgb(92, 77, 151);
    v.selection.stroke = Stroke::new(1.5f32, LILAC);
    v.hyperlink_color = LILAC;
    for (w, bg) in [
        (&mut v.widgets.inactive, SOFT),
        (&mut v.widgets.active, Color32::from_rgb(86, 78, 129)),
        (&mut v.widgets.hovered, Color32::from_rgb(67, 63, 94)),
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
            21,
            22,
            33,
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
            .fill(LILAC)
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
                LILAC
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
fn short(p: &Painter, x: Pos2, w: f32, s: &str, n: f32, col: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), FontId::proportional(n), col);
    job.wrap = egui::text::TextWrapping::truncate_at_width(w.max(1.));
    let g = p.layout_job(job);
    p.galley(x, g, col)
}
fn card(u: &mut Ui, i: usize, app: &App, active: bool) -> (bool, bool) {
    let v = &app.cfg.profiles[i];
    let count = v.screens.len().max(2);
    let (r, response) = u.allocate_exact_size(
        vec2(u.available_width(), 177. + 21. * (count - 2) as f32),
        Sense::click(),
    );
    let gear = Rect::from_center_size(r.right_top() + vec2(-26., 28.), vec2(32., 32.));
    let edit = u
        .interact(gear, u.id().with(("edit", i)), Sense::click())
        .on_hover_text("Настроить профиль");
    let p = u.painter_at(r);
    let base = r.min;
    let w = r.width();
    let ok = !v.screens.is_empty()
        && v.screens
            .iter()
            .all(|s| app.devices.iter().any(|d| d.id == s.id));
    let color = if active { MINT } else { LILAC };
    p.rect_filled(
        r,
        18,
        if active {
            Color32::from_rgb(41, 49, 60)
        } else if response.hovered() {
            Color32::from_rgb(53, 51, 75)
        } else {
            Color32::from_rgb(36, 37, 52)
        },
    );
    p.rect_stroke(
        r,
        18,
        Stroke::new(
            1.0f32,
            if active {
                MINT.gamma_multiply(0.65)
            } else if response.hovered() {
                LILAC
            } else {
                LINE
            },
        ),
        StrokeKind::Inside,
    );
    let center = base + vec2(34., 32.);
    p.rect_filled(
        Rect::from_center_size(center, Vec2::splat(40.)),
        13,
        color.gamma_multiply(0.13),
    );
    glyph(&p, center, v.icon, color);
    short(&p, base + vec2(65., 10.), w - 112., &v.name, 19., TEXT);
    short(
        &p,
        base + vec2(65., 34.),
        w - 112.,
        if !ok {
            "Нужна настройка экранов"
        } else {
            &v.desc
        },
        13.,
        if !ok { Color32::LIGHT_RED } else { SUB },
    );
    if edit.hovered() {
        p.rect_filled(gear, 10, SOFT);
    }
    let e = gear.center();
    for (j, h) in [-3., 4., -1.].iter().enumerate() {
        let y = j as f32 * 6. - 6.;
        p.line_segment(
            [e + vec2(-8., y), e + vec2(8., y)],
            Stroke::new(1.5f32, SUB),
        );
        p.circle_filled(e + vec2(*h, y), 2.6, TEXT);
    }
    let row = |y: f32, k: &str, t: &str| {
        short(&p, base + vec2(16., y), 89., k, 13., SUB);
        short(&p, base + vec2(103., y), w - 115., t, 14., TEXT);
    };
    for (j, s) in v.screens.iter().enumerate() {
        row(
            60. + 21. * j as f32,
            if j == 0 {
                "Основной"
            } else {
                "Доп. экран"
            },
            &format!(
                "{}  ·  {}",
                config::screens_title(&app.cfg, &app.devices, &s.id),
                s.info()
            ),
        )
    }
    let y = 60. + 21. * count as f32;
    for (k, mic) in [("Звук", false), ("Микрофон", true)] {
        let id = if active {
            &app.current[mic as usize]
        } else {
            v.device(mic)
        };
        let label = if i == 0 && id.is_empty() {
            "Вернуть исходный".into()
        } else {
            audio::title(&app.endpoints, id)
        };
        row(y + mic as u8 as f32 * 21., k, &label)
    }
    short(
        &p,
        base + vec2(16., r.height() - 26.),
        w - 130.,
        ["Steam без изменений", "Steam", "Steam Big Picture"][v.steam],
        13.,
        SUB,
    );
    p.text(
        r.right_bottom() - vec2(16., 18.),
        Align2::RIGHT_CENTER,
        if active {
            "●  Активен"
        } else if ok {
            "Включить  →"
        } else {
            "Настроить  →"
        },
        FontId::proportional(14.),
        color,
    );
    let hit = response.on_hover_cursor(CursorIcon::PointingHand).clicked();
    (hit && ok && !edit.clicked(), edit.clicked() || hit && !ok)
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
                        muted(u, format!("v{VERSION}"))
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
                    for (i, key) in ["Режимы", "Профили", "Геймпад", "Настройки", "О приложении"]
                        .iter()
                        .enumerate()
                    {
                        let active = i == self.tab && !self.setup;
                        if u.add(
                            Button::new(
                                RichText::new(*key)
                                    .size(if small { 13. } else { 15. })
                                    .color(if active { INK } else { SUB }),
                            )
                            .fill(if active { LILAC } else { Color32::TRANSPARENT })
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
                Stroke::new(4.0f32, LILAC),
            ));
        }
    }
    fn home(&mut self, u: &mut Ui, c: &Context) {
        let active = self.active_index();
        u.horizontal_wrapped(|u| {
            heading(u, "Режимы экрана");
            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                if u.button("Быстрое меню").clicked() {
                    self.open_menu(c, menu::Origin::Launcher)
                }
            });
        });
        u.add_space(3.);
        let cols = if u.available_width() >= 773. { 2 } else { 1 };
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
                    .color(LILAC),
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

    fn settings(&mut self, u: &mut Ui) {
        heading(u, "Настройки");
        box_ui(u, "Обновления", |u| {
            u.horizontal_wrapped(|u| {
                if u.add_enabled(
                    self.checks.is_none() && self.install.is_none(),
                    Button::new(if self.checks.is_some() {
                        "Проверка…"
                    } else {
                        "Проверить обновления"
                    }),
                )
                .clicked()
                {
                    self.checks = Some(updates::check());
                }
                if u.button(if self.history {
                    "Скрыть историю"
                } else {
                    "Что нового"
                })
                .clicked()
                {
                    self.history = !self.history
                }
            });
            if self.install.is_some() {
                u.add(
                    ProgressBar::new(self.download.load(Ordering::Relaxed) as f32 / 100.)
                        .show_percentage(),
                );
            } else if let Some(r) = self.releases.iter().find(|r| r.available(self.cfg.dev)) {
                if self.original.is_some() {
                    muted(
                        u,
                        "Перед обновлением вернитесь на ПК, чтобы восстановить рабочий стол.",
                    )
                } else if action(u, &format!("Обновить до {} и перезапустить", r.tag_name))
                {
                    self.download.store(0, Ordering::Relaxed);
                    self.install = Some(updates::install(
                        r.clone(),
                        self.cfg.dev,
                        self.download.clone(),
                    ));
                }
            }
            toggle(
                u,
                &mut self.cfg.dev,
                "Тестовые версии",
                "Включить предварительные выпуски из ветки dev.",
            );
            toggle(
                u,
                &mut self.cfg.auto_update,
                "Проверять при открытии",
                "Запрашивать выпуски на GitHub. Установка только по кнопке.",
            );
            if self.history {
                u.separator();
                u.label(include_str!("../CHANGELOG.md").trim());
                for r in self
                    .releases
                    .iter()
                    .filter(|r| self.cfg.dev || !r.prerelease)
                {
                    u.collapsing(
                        format!(
                            "{}    {}",
                            r.tag_name,
                            r.published_at
                                .as_ref()
                                .and_then(|v| v.get(..10))
                                .unwrap_or_default()
                        ),
                        |u| {
                            u.label(r.body.as_deref().unwrap_or("Нет описания"));
                        },
                    );
                }
            }
        });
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
                        shell::shortcut().map_err(|e| e.to_string()),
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
                                cfg.dev = self.cfg.dev;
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
    fn about(&mut self, u: &mut Ui) {
        heading(u, "О приложении");
        box_ui(u, &format!("NexPad   ·   {VERSION}"), |u| {
            muted(u,"Профили экранов, звука и геймпада для Windows. Работает локально. Для проверки и установки обновлений нужен доступ к GitHub.");
            u.horizontal_wrapped(|u| {
                if u.button("Что нового").clicked() {
                    self.history = true;
                    self.tab = 3
                }
                if u.button("Открыть журнал").clicked() {
                    shell::open(&file("logs").to_string_lossy());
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
            for d in &self.devices {
                u.label(format!(
                    "{}  ·  {}",
                    d.label,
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
