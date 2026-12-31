use crate::{
    audio::{self, Endpoint},
    display::{self, Device, Screen},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Profile {
    pub preset: Option<u8>,
    pub name: String,
    pub desc: String,
    pub icon: usize,
    pub hidden: bool,
    pub screens: Vec<Screen>,
    pub output: String,
    pub mic: String,
    pub output_alt: String,
    pub mic_alt: String,
    pub volume: Option<u8>,
    pub borderless: bool,
    pub steam: usize,
    pub focus: bool,
    pub protect: bool,
    pub backup_hz: u32,
}
impl Profile {
    pub fn device(&self, mic: bool) -> &str {
        if mic {
            &self.mic
        } else {
            &self.output
        }
    }
    pub fn alt(&self, mic: bool) -> &str {
        if mic {
            &self.mic_alt
        } else {
            &self.output_alt
        }
    }
    pub fn set_device(&mut self, mic: bool, id: String) {
        if mic {
            self.mic = id
        } else {
            self.output = id
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DisplayRoles {
    pub monitors: Vec<String>,
    pub tv: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub schema: u8,
    pub profiles: Vec<Profile>,
    pub aliases: BTreeMap<String, String>,
    pub display_roles: Option<DisplayRoles>,
    pub volumes: BTreeMap<String, u8>,
    pub ready: bool,
    pub chord: u32,
    pub hold: u32,
    pub pad_kind: usize,
    pub vibrate: bool,
    pub feedback: bool,
    pub indicators: bool,
    pub notices: bool,
    pub scale: u32,
    pub menu_scale: u32,
    pub glass: bool,
    pub remember_volume: bool,
    pub smooth: bool,
    pub communications: bool,
    pub restore_windows: bool,
    pub restore_icons: bool,
    pub restore_steam: bool,
    pub recover: bool,
    pub auto_update: bool,
    pub keep_update_backup: bool,
    pub channel: crate::updates::Channel,
    pub log_policy: crate::journal::Policy,
    pub advanced_settings: bool,
    pub geometry: Option<[f32; 4]>,
    pub last_version: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            schema: 2,
            profiles: vec![],
            aliases: Default::default(),
            display_roles: None,
            volumes: Default::default(),
            ready: false,
            chord: 240,
            hold: 20,
            pad_kind: 0,
            vibrate: true,
            feedback: false,
            indicators: true,
            notices: true,
            scale: 100,
            menu_scale: 110,
            glass: true,
            remember_volume: true,
            smooth: true,
            communications: true,
            restore_windows: true,
            restore_icons: true,
            restore_steam: true,
            recover: false,
            auto_update: false,
            keep_update_backup: false,
            channel: Default::default(),
            log_policy: Default::default(),
            advanced_settings: false,
            geometry: None,
            last_version: String::new(),
        }
    }
}
pub fn screen(d: &Device) -> Screen {
    let mut s = d.live.clone().unwrap_or_else(|| d.preferred.clone());
    if s.w == 0 || s.h == 0 {
        s.w = 1920;
        s.h = 1080
    }
    s.hdr = 0;
    s
}
pub fn align(screens: &mut [Screen]) {
    let mut x = 0;
    for s in screens {
        s.x = x;
        s.y = 0;
        x = x.saturating_add(s.w as i32)
    }
}
pub fn screens_title(cfg: &Config, devices: &[Device], id: &str) -> String {
    cfg.aliases
        .get(id)
        .filter(|a| !a.trim().is_empty())
        .cloned()
        .or_else(|| devices.iter().find(|d| d.id == id).map(|d| d.label.clone()))
        .unwrap_or("Нет подключения".into())
}
impl Config {
    pub fn generate(
        devices: &[Device],
        audio: &[Endpoint],
        home: Vec<Screen>,
        tv: Option<&Device>,
        headphones: String,
        mic: String,
    ) -> Self {
        let mut c = Self::default();
        let mut tv: Vec<_> = tv.into_iter().map(screen).collect();
        align(&mut tv);
        if let Some(s) = tv.first_mut() {
            if display::plan(&[s.clone()]).is_err() {
                s.hz = 0;
            }
        }
        let mut mixed = tv.clone();
        if let Some(one) = home.first().filter(|x| !tv.is_empty() && tv[0].id != x.id) {
            mixed.push(one.clone());
            align(&mut mixed)
        }
        let speakers = tv
            .first()
            .and_then(|s| devices.iter().find(|d| d.id == s.id))
            .and_then(|d| {
                audio
                    .iter()
                    .find(|a| !a.mic && a.name.to_lowercase().contains(&d.label.to_lowercase()))
            })
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "@screen".into());
        for (i, (name, desc)) in [
            ("ПК", "Вернуть рабочий стол и окна"),
            ("ТВ + наушники", "Игра со звуком в гарнитуре"),
            ("ТВ + динамики", "Звук через телевизор"),
            ("ТВ + монитор", "Расширенный рабочий стол"),
        ]
        .into_iter()
        .enumerate()
        {
            c.profiles.push(Profile {
                name: name.into(),
                desc: desc.into(),
                preset: Some(i as u8),
                icon: i,
                hidden: false,
                screens: match i {
                    0 => home.clone(),
                    3 => {
                        if mixed.len() > 1 {
                            mixed.clone()
                        } else {
                            vec![]
                        }
                    }
                    _ => tv.clone(),
                },
                output: match i {
                    0 => String::new(),
                    1 => headphones.clone(),
                    _ => speakers.clone(),
                },
                mic: if i == 1 { mic.clone() } else { String::new() },
                steam: if i == 0 { 0 } else { 2 },
                focus: i != 0,
                protect: i != 0,
                backup_hz: 60000,
                ..Default::default()
            })
        }
        c
    }
    pub fn tv_id(&self) -> Option<&str> {
        if let Some(roles) = &self.display_roles {
            return roles.tv.as_deref();
        }
        self.profiles
            .iter()
            .find(|p| p.preset == Some(1))
            .and_then(|p| p.screens.first())
            .map(|screen| screen.id.as_str())
    }

    pub fn detect(devices: &[Device], audio: &[Endpoint], old: &str) -> Self {
        let mut home = display::active().map(|l| l.screens()).unwrap_or_default();
        let inactive: Vec<_> = devices.iter().filter(|d| d.live.is_none()).collect();
        let tv = if inactive.len() == 1 {
            Some(inactive[0])
        } else {
            None
        };
        if display::validate(&home).is_err() {
            home.truncate(1);
            align(&mut home)
        }
        let phones = audio::current(false);
        let mut cfg = Self::generate(devices, audio, home, tv, phones, String::new());
        if let Some(keys) = old.lines().skip(1).find(|s| !s.trim().is_empty()) {
            let mask = crate::pad::legacy(keys);
            if mask != 0 {
                cfg.chord = mask
            }
        }
        cfg
    }
    pub fn check(&self) -> Result<(), String> {
        if self.schema != 2
            || self.profiles.is_empty()
            || self.profiles.len() > 32
            || self.profiles[0].hidden
            || self.chord == 0
            || self.chord > 65535
            || !(1..=50).contains(&self.hold)
            || self.pad_kind > 2
            || !(80..=150).contains(&self.scale)
            || !(80..=200).contains(&self.menu_scale)
        {
            return Err("Проверьте версию файла, масштаб и управление".into());
        }
        if self.ready {
            display::validate(&self.profiles[0].screens)?;
        }
        if self.profiles.len() < 4
            || self.profiles[0].preset != Some(0)
            || (0..4).any(|i| self.profiles.iter().filter(|p| p.preset == Some(i)).count() != 1)
        {
            return Err("Повреждены базовые профили".into());
        }
        if let Some([x, y, w, h]) = self.geometry {
            if !(-65535.0..=65535.0).contains(&x)
                || !(-65535.0..=65535.0).contains(&y)
                || !(440.0..=16000.).contains(&w)
                || !(400.0..=16000.).contains(&h)
            {
                return Err("Некорректный размер окна".into());
            }
        }
        for p in &self.profiles {
            if p.name.trim().is_empty()
                || p.name.len() > 180
                || p.desc.len() > 1024
                || p.steam > 2
                || p.icon > 5
                || p.screens.len() > 16
                || p.volume.is_some_and(|v| v > 100)
                || p.backup_hz > 1000000
                || p.screens.iter().any(|s| {
                    s.hz > 2000000
                        || s.w > 32768
                        || s.h > 32768
                        || s.x.unsigned_abs() > 65535
                        || s.y.unsigned_abs() > 65535
                        || !(-1..=1).contains(&s.hdr)
                })
            {
                return Err("Проверьте параметры профиля".into());
            }
        }
        Ok(())
    }
    pub fn read(p: &Path) -> Result<Self, String> {
        if fs::metadata(p).map_err(|e| e.to_string())?.len() > 2_000_000 {
            return Err("Файл слишком большой".into());
        }
        let mut v: Self = serde_json::from_slice(&fs::read(p).map_err(|e| e.to_string())?)
            .map_err(|_| "Неверный формат настроек")?;
        if v.profiles.iter().all(|p| p.preset.is_none()) {
            for (i, p) in v.profiles.iter_mut().take(4).enumerate() {
                p.preset = Some(i as u8)
            }
        }
        v.check()?;
        Ok(v)
    }
    pub fn save(&self, p: &Path) -> Result<(), String> {
        self.check()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(format!(".{}.tmp", std::process::id()));
        fs::write(&tmp, bytes)
            .and_then(|_| fs::rename(tmp, p))
            .map_err(|e| e.to_string())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_roles_survive_a_changed_inventory() {
        let mut cfg = Config::generate(&[], &[], vec![], None, String::new(), String::new());
        cfg.profiles[1].screens.push(Screen {
            id: "original-hdmi".into(),
            hz: 144000,
            ..Default::default()
        });
        assert_eq!(cfg.tv_id(), Some("original-hdmi"));
        cfg.display_roles = Some(DisplayRoles {
            monitors: vec!["monitor".into()],
            tv: Some("new-hdmi".into()),
        });
        assert_eq!(cfg.tv_id(), Some("new-hdmi"));
        cfg.display_roles.as_mut().unwrap().tv = None;
        assert_eq!(cfg.tv_id(), None);
    }

    #[test]
    fn presets() {
        let c = Config::generate(&[], &[], vec![], None, String::new(), String::new());
        assert_eq!(c.profiles.len(), 4);
        assert_eq!(c.hold, 20);
        assert!(c.check().is_ok());
        let data = serde_json::to_vec(&c).unwrap();
        let mut d: Config = serde_json::from_slice(&data).unwrap();
        assert!(c == d);
        d.chord = 0;
        assert!(d.check().is_err())
    }
}
