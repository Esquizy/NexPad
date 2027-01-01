use super::*;
use crate::ui::{action, box_ui, choose, heading, muted, toggle, INK, MINT, MINT_ACCENT, SOFT};
pub struct Wizard {
    home: Vec<Screen>,
    tv: String,
    phones: String,
    speakers: String,
    mic: String,
}
impl Wizard {
    pub fn new(c: &Config) -> Self {
        let tv = c.profiles.iter().find(|p| p.preset == Some(1));
        Self {
            home: c.profiles[0].screens.clone(),
            tv: c.tv_id().unwrap_or_default().into(),
            phones: tv.map(|t| t.output.clone()).unwrap_or_default(),
            speakers: c
                .profiles
                .iter()
                .find(|p| p.preset == Some(2))
                .map(|p| p.output.clone())
                .unwrap_or("@screen".into()),
            mic: tv.map(|t| t.mic.clone()).unwrap_or_default(),
        }
    }
}
fn output(u: &mut Ui, title: &str, mic: bool, id: &mut String, all: &[Endpoint], dynamic: bool) {
    u.label(title);
    ComboBox::from_id_salt(title)
        .width(u.available_width())
        .truncate()
        .selected_text(audio::title(all, id, mic))
        .show_ui(u, |u| {
            u.set_max_width(520.);
            u.selectable_value(id, String::new(), "Без изменений");
            if dynamic && !mic {
                u.selectable_value(id, "@screen".into(), "Динамики основного экрана");
            }
            for e in all.iter().filter(|e| e.mic == mic) {
                u.selectable_value(id, e.id.clone(), audio::title(all, &e.id, mic));
            }
        });
}
fn screens(
    u: &mut Ui,
    list: &mut Vec<Screen>,
    devices: &[Device],
    aliases: &std::collections::BTreeMap<String, String>,
) {
    let mut remove = None;
    for (i, s) in list.iter().enumerate() {
        if !devices.iter().any(|d| d.id == s.id) {
            u.horizontal(|u| {
                u.colored_label(Color32::LIGHT_RED, "Нет подключения");
                if u.button("Убрать").clicked() {
                    remove = Some(i)
                }
            });
        }
    }
    if let Some(i) = remove {
        list.remove(i);
        config::align(list)
    }
    for (number, d) in devices.iter().enumerate() {
        let index = list.iter().position(|s| s.id == d.id);
        let mut selected = index.is_some();
        let label = aliases
            .get(&d.id)
            .filter(|a| !a.is_empty())
            .unwrap_or(&d.label);
        u.horizontal_wrapped(|u| {
            if u.checkbox(&mut selected, format!("{} · {label}", number + 1))
                .changed()
            {
                if let Some(i) = index {
                    list.remove(i);
                } else {
                    list.push(config::screen(d))
                }
                config::align(list)
            } else if let Some(i) = index {
                if i == 0 {
                    u.colored_label(MINT, "Основной");
                } else if u.button("Сделать основным").clicked() {
                    list.swap(0, i);
                    display::normalize(list)
                }
            }
        });
    }
}
fn map(u: &mut Ui, list: &mut [Screen]) {
    if list.len() < 2 {
        return;
    }
    let (bounds, _) = u.allocate_exact_size(vec2(u.available_width(), 158.), Sense::hover());
    let p = u.painter_at(bounds);
    p.rect_filled(bounds, 13, INK);
    let mut total = Rect::NOTHING;
    for s in list.iter() {
        total = total.union(Rect::from_min_size(
            pos2(s.x as f32, s.y as f32),
            vec2(s.w as f32, s.h as f32),
        ))
    }
    let k = ((bounds.width() - 35.) / total.width().max(1.)).min(122. / total.height().max(1.));
    let mut drag = None;
    for (i, s) in list.iter().enumerate() {
        let a = bounds.center() + (pos2(s.x as f32, s.y as f32) - total.center()) * k;
        let r = Rect::from_min_size(a, vec2(s.w as f32, s.h as f32) * k).shrink(2.);
        if r.is_negative() {
            continue;
        }
        if i > 0 {
            let response = u
                .interact(r, u.id().with(("map", i)), Sense::drag())
                .on_hover_cursor(CursorIcon::Grab);
            if response.dragged() {
                let delta = response.drag_delta() / k;
                drag = Some((i, delta, false))
            }
            if response.drag_stopped() {
                drag = Some((i, Vec2::ZERO, true))
            }
        }
        p.rect_filled(r, 9, if i == 0 { MINT_ACCENT } else { SOFT });
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            FontId::proportional(21.),
            if i == 0 { INK } else { Color32::WHITE },
        );
    }
    if let Some((i, d, snap)) = drag {
        let s = &mut list[i];
        s.x = (s.x + d.x.round() as i32).clamp(-65535, 65535);
        s.y = (s.y + d.y.round() as i32).clamp(-65535, 65535);
        if snap {
            let (x, y, w, h) = (s.x, s.y, s.w as i32, s.h as i32);
            let mut options = vec![];
            for (j, t) in list.iter().enumerate().filter(|(j, _)| *j != i) {
                let _ = j;
                for (xx, yy) in [
                    (t.x - w, t.y),
                    (t.x + t.w as i32, t.y),
                    (t.x, t.y - h),
                    (t.x, t.y + t.h as i32),
                ] {
                    options.push(((xx - x).unsigned_abs() + (yy - y).unsigned_abs(), xx, yy))
                }
            }
            if let Some((_, x, y)) = options.into_iter().min() {
                list[i].x = x;
                list[i].y = y
            }
        }
    }
    muted(
        u,
        "Перетащите дополнительный экран к нужной стороне или задайте координаты ниже.",
    );
}
fn timing(u: &mut Ui, index: usize, s: &mut Screen, d: Option<&Device>, name: String) {
    u.label(
        RichText::new(format!("{}    {name}", index + 1))
            .strong()
            .color(MINT_ACCENT),
    );
    u.horizontal_wrapped(|u| {
        u.add(
            DragValue::new(&mut s.w)
                .range(1..=32768)
                .prefix("Ширина   "),
        );
        u.add(
            DragValue::new(&mut s.h)
                .range(1..=32768)
                .prefix("Высота   "),
        );
        let mut hz = s.hz as f64 / 1000.;
        if u.add(
            DragValue::new(&mut hz)
                .range(0.0..=2000.0)
                .speed(0.1)
                .max_decimals(3)
                .suffix(" Гц"),
        )
        .changed()
        {
            s.hz = (hz * 1000.).round() as u32;
        }
        ComboBox::from_id_salt(("hz", index))
            .selected_text("Частота")
            .show_ui(u, |u| {
                for n in [0, 50, 60, 75, 90, 100, 120, 144, 165, 180, 240, 360] {
                    u.selectable_value(
                        &mut s.hz,
                        n * 1000,
                        if n == 0 {
                            "Авто".into()
                        } else {
                            format!("{n} Гц")
                        },
                    );
                }
            });
        if let Some(d) = d {
            if u.button("Родное разрешение").clicked() && d.preferred.w > 0 {
                s.w = d.preferred.w;
                s.h = d.preferred.h;
            }
        }
    });
    u.horizontal_wrapped(|u| {
        if index > 0 {
            u.add(
                DragValue::new(&mut s.x)
                    .range(-65535..=65535)
                    .prefix("X   "),
            );
            u.add(
                DragValue::new(&mut s.y)
                    .range(-65535..=65535)
                    .prefix("Y   "),
            );
        }
        u.label("HDR");
        let mut j = (s.hdr + 1) as usize;
        choose(
            u,
            ("hdr", index),
            &mut j,
            &["Выключить", "Как в Windows", "Включить"],
        );
        s.hdr = j as i8 - 1;
    });
}
impl App {
    pub fn wizard_ui(&mut self, u: &mut Ui) {
        heading(u, "Настройка устройств");
        muted(u,"Создайте четыре базовых профиля. Вы сможете изменить их позже. Экраны и звук сейчас не переключатся.");
        if u.button("Обновить список экранов").clicked() {
            self.scan();
        }
        box_ui(u, "Мониторы ПК", |u| {
            screens(u, &mut self.wizard.home, &self.devices, &self.cfg.aliases);
            if u.button("Использовать текущий рабочий стол").clicked()
            {
                self.wizard.home = self.live.clone()
            }
        });
        box_ui(u, "Телевизор и гарнитура", |u| {
            ComboBox::from_id_salt("tv")
                .width(u.available_width())
                .selected_text(
                    self.devices
                        .iter()
                        .find(|d| d.id == self.wizard.tv)
                        .map(|d| d.label.as_str())
                        .unwrap_or(if self.wizard.tv.is_empty() {
                            "Выберите телевизор"
                        } else {
                            "Назначенный ТВ недоступен"
                        }),
                )
                .show_ui(u, |u| {
                    u.selectable_value(&mut self.wizard.tv, String::new(), "Позже");
                    for (number, d) in self.devices.iter().enumerate() {
                        if u.selectable_value(
                            &mut self.wizard.tv,
                            d.id.clone(),
                            format!("{} · {}", number + 1, d.label),
                        )
                        .changed()
                        {
                            self.wizard.speakers = "@screen".into()
                        }
                    }
                });
            output(
                u,
                "Наушники",
                false,
                &mut self.wizard.phones,
                &self.endpoints,
                false,
            );
            output(
                u,
                "Звук ТВ",
                false,
                &mut self.wizard.speakers,
                &self.endpoints,
                true,
            );
            output(
                u,
                "Микрофон гарнитуры",
                true,
                &mut self.wizard.mic,
                &self.endpoints,
                false,
            );
            u.label("Геймпад");
            choose(
                u,
                "pad",
                &mut self.cfg.pad_kind,
                &["Автоматически", "Xbox", "PlayStation"],
            );
        });
        u.horizontal_wrapped(|u| {
            if action(
                u,
                if self.cfg.ready {
                    "Заменить базовые профили"
                } else {
                    "Готово"
                },
            ) {
                let w = &self.wizard;
                let tv = self.devices.iter().find(|d| d.id == w.tv);
                if tv.is_none() && !w.tv.is_empty() {
                    self.say(
                        "Назначенный ТВ недоступен. Подключите его или явно выберите другой экран.",
                        true,
                    )
                } else if w.home.iter().any(|s| s.id == w.tv) {
                    self.say("Уберите ТВ из мониторов ПК", true)
                } else if let Err(e) = display::plan(&w.home) {
                    self.say(e, true)
                } else {
                    let mut profiles = Config::generate(
                        &self.devices,
                        &self.endpoints,
                        w.home.clone(),
                        tv,
                        w.phones.clone(),
                        w.mic.clone(),
                    )
                    .profiles;
                    for p in &mut profiles[2..] {
                        p.output = w.speakers.clone()
                    }
                    profiles.extend(
                        self.cfg
                            .profiles
                            .iter()
                            .filter(|p| p.preset.is_none())
                            .cloned(),
                    );
                    self.cfg.display_roles = Some(config::DisplayRoles {
                        monitors: w.home.iter().map(|screen| screen.id.clone()).collect(),
                        tv: (!w.tv.is_empty()).then(|| w.tv.clone()),
                    });
                    self.cfg.profiles = profiles;
                    self.cfg.ready = true;
                    self.setup = false;
                    self.tab = 0;
                    self.edit = 0;
                    self.active = None;
                    self.say("Профили сохранены", false)
                }
            }
            if u.button("Позже").clicked() {
                self.setup = false;
                self.tab = 0;
            }
        });
    }
    pub fn new_profile(&mut self) {
        if self.cfg.profiles.len() >= 32 {
            self.say("Доступно до 32 профилей", true);
            return;
        }
        self.tab = 1;
        self.edit = self.cfg.profiles.len();
        self.cfg.profiles.push(Profile {
            name: format!("Режим {}", self.edit + 1),
            screens: self.live.clone(),
            icon: 4,
            backup_hz: 60000,
            ..Default::default()
        })
    }

    pub fn editor_ui(&mut self, u: &mut Ui) {
        u.horizontal_wrapped(|u| {
            heading(u, "Профили");
            ComboBox::from_id_salt("edit")
                .width(200.)
                .truncate()
                .selected_text(&self.cfg.profiles[self.edit].name)
                .show_ui(u, |u| {
                    for (i, p) in self.cfg.profiles.iter().enumerate() {
                        u.selectable_value(&mut self.edit, i, &p.name);
                    }
                });
            if u.button("+   Добавить").clicked() {
                self.new_profile()
            }
        });
        let i = self.edit;
        box_ui(u, "Карточка режима", |u| {
            let p = &mut self.cfg.profiles[i];
            u.horizontal_wrapped(|u| {
                u.add(
                    TextEdit::singleline(&mut p.name)
                        .hint_text("Название")
                        .char_limit(45),
                );
                choose(
                    u,
                    "icon",
                    &mut p.icon,
                    &[
                        "Монитор",
                        "Наушники",
                        "Динамик",
                        "Два экрана",
                        "Геймпад",
                        "Аудио",
                    ],
                );
            });
            u.add(
                TextEdit::singleline(&mut p.desc)
                    .desired_width(u.available_width())
                    .hint_text("Короткое описание")
                    .char_limit(200),
            );
            if i > 0 {
                toggle(
                    u,
                    &mut p.hidden,
                    "Скрыть профиль",
                    "Скрыть на главной и в быстром меню.",
                );
            } else {
                muted(
                    u,
                    "Сюда возвращает Ctrl + Alt + F8. Выберите мониторы без ТВ.",
                )
            }
            u.horizontal_wrapped(|u| {
                if i > 0 {
                    for (b, j) in [("↑  Выше", i - 1), ("↓  Ниже", i + 1)] {
                        if u.add_enabled(j > 0 && j < self.cfg.profiles.len(), Button::new(b))
                            .clicked()
                        {
                            self.cfg.profiles.swap(i, j);
                            self.edit = j;
                            if self.active == Some(i) {
                                self.active = Some(j)
                            } else if self.active == Some(j) {
                                self.active = Some(i)
                            }
                        }
                    }
                }
                if self.cfg.profiles[i].preset.is_none()
                    && self.active != Some(i)
                    && u.button("Удалить профиль").clicked()
                {
                    self.cfg.profiles.remove(i);
                    self.edit = 0;
                    if let Some(a) = self.active.as_mut() {
                        if *a > i {
                            *a -= 1
                        }
                    }
                }
            });
        });
        if self.edit != i {
            return;
        }
        box_ui(u, "Экраны", |u| {
            let list = &mut self.cfg.profiles[i].screens;
            screens(u, list, &self.devices, &self.cfg.aliases);
            u.horizontal_wrapped(|u| {
                if u.button("Как сейчас в Windows").clicked() {
                    *list = self.live.clone()
                }
                if list.len() > 1 && u.button("Выровнять в ряд").clicked() {
                    config::align(list)
                }
            });
            map(u, list);
            for (j, s) in list.iter_mut().enumerate() {
                let d = self.devices.iter().find(|d| d.id == s.id);
                let title = self
                    .cfg
                    .aliases
                    .get(&s.id)
                    .filter(|v| !v.is_empty())
                    .map(|s| s.as_str())
                    .or_else(|| d.map(|d| d.label.as_str()))
                    .unwrap_or("Нет подключения");
                u.push_id(j, |u| timing(u, j, s, d, title.into()));
            }
            if let Err(e) = display::validate(list) {
                u.colored_label(Color32::LIGHT_RED, e);
            }
            muted(u,"0 Гц — частоту выбирает Windows. Доступность HDR зависит от экрана и драйвера. Проверка не меняет рабочий стол.");
            if u.button("Проверить схему").clicked() {
                let r = display::plan(list).map(|_| ());
                self.result(r, "Схема поддерживается")
            }
            u.collapsing("Свои названия экранов", |u| {
                for d in &self.devices {
                    u.horizontal_wrapped(|u| {
                        u.label(&d.label);
                        u.add(
                            TextEdit::singleline(self.cfg.aliases.entry(d.id.clone()).or_default())
                                .hint_text("Например, левый")
                                .char_limit(35),
                        );
                    });
                }
            });
        });
        box_ui(u, "Звук и микрофон", |u| {
            let p = &mut self.cfg.profiles[i];
            output(
                u,
                "Устройство вывода",
                false,
                &mut p.output,
                &self.endpoints,
                true,
            );
            output(u, "Микрофон", true, &mut p.mic, &self.endpoints, false);
            if i == 0 {
                muted(u,"«Без изменений» при возврате на ПК восстанавливает устройства, выбранные перед переходом на ТВ.")
            }
            let mut fixed = p.volume.is_some();
            if toggle(
                u,
                &mut fixed,
                "Громкость профиля",
                "Уровень для выбранного выхода.",
            ) {
                p.volume = fixed.then_some(35)
            }
            if let Some(v) = p.volume.as_mut() {
                u.add(Slider::new(v, 0..=100).suffix(" %"));
            }
            u.collapsing("Запасные устройства", |u| {
                muted(
                    u,
                    "Если устройство отключится, использовать резервное до восстановления связи.",
                );
                output(
                    u,
                    "Запасной выход",
                    false,
                    &mut p.output_alt,
                    &self.endpoints,
                    false,
                );
                output(
                    u,
                    "Запасной микрофон",
                    true,
                    &mut p.mic_alt,
                    &self.endpoints,
                    false,
                );
            });
        });
        box_ui(u, "Игры", |u| {
            let p = &mut self.cfg.profiles[i];
            choose(
                u,
                "steam",
                &mut p.steam,
                &["Не запускать Steam", "Открыть Steam", "Steam Big Picture"],
            );
            if i != 0 {
                toggle(
                    u,
                    &mut p.focus,
                    "Переводить игру на передний план",
                    "Для новых окон игр Steam, если фокус остался у оболочки или Steam.",
                );
                toggle(u,&mut p.borderless,"Оконные игры без рамки","Растянуть обычное окно игры на основной экран. Не меняет файлы игр или эксклюзивный полноэкранный режим.");
                toggle(
                    u,
                    &mut p.protect,
                    "Контроль частоты",
                    "Один раз вернуть заданную частоту, если она выросла при запуске игры.",
                );
                u.horizontal_wrapped(|u| {
                    u.label("Резервная частота");
                    let mut hz = p.backup_hz / 1000;
                    if u.add(DragValue::new(&mut hz).range(0..=1000).suffix(" Гц"))
                        .changed()
                    {
                        p.backup_hz = hz * 1000;
                    }
                });
                muted(
                    u,
                    "Используется, если в настройках включено восстановление при потере экрана.",
                );
            }
        });
        u.horizontal_wrapped(|u| {
            if action(u, "Включить режим") {
                self.switch(u.ctx(), i)
            }
            if u.button("К режимам").clicked() {
                self.tab = 0
            }
            muted(u, "Изменения сохраняются автоматически.");
        });
    }
}
