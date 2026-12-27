use crate::log;
use serde::{Deserialize, Serialize};
use std::{
    mem::{size_of_val, zeroed},
    sync::Mutex,
};
use windows_sys::Win32::Devices::Display::*;
type Path = DISPLAYCONFIG_PATH_INFO;
#[derive(Clone)]
pub struct Layout(Vec<Path>, Vec<DISPLAYCONFIG_MODE_INFO>);
struct Desktop {
    layout: Layout,
    before: Vec<Screen>,
    requested: Vec<Screen>,
}
static ORIGINAL: Mutex<Option<Desktop>> = Mutex::new(None);
fn same_outputs(a: &[Screen], b: &[Screen]) -> bool {
    !a.is_empty() && a.len() == b.len() && a.iter().all(|d| b.iter().any(|e| e.id == d.id))
}
impl Desktop {
    fn restore(&self) -> Result<(), String> {
        self.layout.set(false)?;
        self.layout.set(true)?;
        for p in &self.layout.0 {
            if let Some((id, _)) = identity(p) {
                if let Some(s) = self.before.iter().find(|s| s.id == id) {
                    set_hdr(p, s.hdr)
                }
            }
        }
        Ok(())
    }
}
static HOME: Mutex<Vec<Screen>> = Mutex::new(Vec::new());
static SWITCH: Mutex<()> = Mutex::new(());
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Screen {
    pub id: String,
    pub w: u32,
    pub h: u32,
    pub hz: u32,
    pub x: i32,
    pub y: i32,
    pub hdr: i8,
}
#[derive(Clone, Debug)]
pub struct Device {
    pub id: String,
    pub label: String,
    pub preferred: Screen,
    pub live: Option<Screen>,
    pub hdr: bool,
}
impl Screen {
    pub fn info(&self) -> String {
        let rate = if self.hz == 0 {
            "Авто".into()
        } else if self.hz % 1000 == 0 {
            format!("{} Гц", self.hz / 1000)
        } else {
            format!("{:.2} Гц", self.hz as f64 / 1000.)
        };
        format!("{} × {}  ·  {}", self.w, self.h, rate)
    }
    pub fn matches(&self, s: &Screen) -> bool {
        self.id == s.id
            && self.w == s.w
            && self.h == s.h
            && self.x == s.x
            && self.y == s.y
            && (self.hz == 0 || self.hz.abs_diff(s.hz) < 600)
            && (self.hdr == 0 || self.hdr == s.hdr)
    }
}
fn check(n: u32) -> Result<(), String> {
    if n == 0 {
        Ok(())
    } else {
        Err(format!(
            "Windows отклонила схему экранов (код {n}). Проверьте частоту и расположение."
        ))
    }
}
fn query(flags: u32) -> Result<Layout, String> {
    unsafe {
        for _ in 0..3 {
            let (mut n, mut m) = (0, 0);
            check(GetDisplayConfigBufferSizes(flags, &mut n, &mut m))?;
            let mut paths = vec![zeroed(); n as usize];
            let mut modes = vec![zeroed(); m as usize];
            let err = QueryDisplayConfig(
                flags,
                &mut n,
                paths.as_mut_ptr(),
                &mut m,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            );
            if err == 122 {
                continue;
            }
            check(err)?;
            paths.truncate(n as _);
            modes.truncate(m as _);
            return Ok(Layout(paths, modes));
        }
        Err("Windows меняет список дисплеев. Повторите проверку.".into())
    }
}
fn hdr(p: &Path) -> Option<bool> {
    unsafe {
        let mut c: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = zeroed();
        c.header = header(
            p,
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            size_of_val(&c),
        );
        if DisplayConfigGetDeviceInfo(&mut c.header) != 0 || c.Anonymous.value & 1 == 0 {
            return None;
        }
        Some(c.Anonymous.value & 2 != 0)
    }
}
fn header(
    p: &Path,
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    sz: usize,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: sz as _,
        adapterId: p.targetInfo.adapterId,
        id: p.targetInfo.id,
    }
}
fn set_hdr(p: &Path, want: i8) {
    if want == 0 {
        return;
    }
    if let Some(current) = hdr(p) {
        if current != (want == 1) {
            unsafe {
                let mut c: DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE = zeroed();
                c.header = header(
                    p,
                    DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
                    size_of_val(&c),
                );
                c.Anonymous.value = (want == 1) as _;
                if DisplayConfigSetDeviceInfo(&c.header) != 0 {
                    log("WARN HDR change rejected")
                }
            }
        }
    }
}
fn identity(p: &Path) -> Option<(String, String)> {
    unsafe {
        let mut d: DISPLAYCONFIG_TARGET_DEVICE_NAME = zeroed();
        d.header = header(
            p,
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size_of_val(&d),
        );
        if DisplayConfigGetDeviceInfo(&mut d.header) != 0 {
            return None;
        }
        let mut id = String::from_utf16_lossy(&d.monitorDevicePath)
            .trim_end_matches('\0')
            .to_lowercase();
        if id.is_empty() {
            id = format!(
                "port-{}-{}-{}",
                p.targetInfo.adapterId.HighPart, p.targetInfo.adapterId.LowPart, p.targetInfo.id
            )
        }
        let label = String::from_utf16_lossy(&d.monitorFriendlyDeviceName)
            .trim_end_matches('\0')
            .to_string();
        Some((
            id,
            if label.is_empty() {
                "Дисплей".into()
            } else {
                label
            },
        ))
    }
}
fn rate(f: DISPLAYCONFIG_RATIONAL) -> u32 {
    ((f.Numerator as u64 * 1000)
        .checked_div(f.Denominator as u64)
        .unwrap_or_default()) as u32
}
fn preferred(p: &Path, id: String) -> Screen {
    unsafe {
        let mut a: DISPLAYCONFIG_TARGET_PREFERRED_MODE = zeroed();
        a.header = header(
            p,
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
            size_of_val(&a),
        );
        let ok = DisplayConfigGetDeviceInfo(&mut a.header) == 0;
        Screen {
            id,
            w: if ok { a.width } else { 0 },
            h: if ok { a.height } else { 0 },
            hz: if ok {
                rate(a.targetMode.targetVideoSignalInfo.vSyncFreq)
            } else {
                0
            },
            ..Default::default()
        }
    }
}
pub fn active() -> Result<Layout, String> {
    query(QDC_ONLY_ACTIVE_PATHS)
}
impl Layout {
    pub fn screens(&self) -> Vec<Screen> {
        let mut v: Vec<_> = self
            .0
            .iter()
            .filter_map(|p| unsafe {
                let m = self.1.get(p.sourceInfo.Anonymous.modeInfoIdx as usize)?;
                if m.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
                    return None;
                }
                let s = m.Anonymous.sourceMode;
                let hz = self
                    .1
                    .get(p.targetInfo.Anonymous.modeInfoIdx as usize)
                    .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET)
                    .map(|m| rate(m.Anonymous.targetMode.targetVideoSignalInfo.vSyncFreq))
                    .unwrap_or_else(|| rate(p.targetInfo.refreshRate));
                Some(Screen {
                    id: identity(p)?.0,
                    w: s.width,
                    h: s.height,
                    hz,
                    x: s.position.x,
                    y: s.position.y,
                    hdr: match hdr(p) {
                        Some(true) => 1,
                        Some(false) => -1,
                        None => 0,
                    },
                })
            })
            .collect();
        v.sort_by_key(|s| s.x != 0 || s.y != 0);
        v
    }
    pub fn set(&self, apply: bool) -> Result<(), String> {
        if self.0.is_empty() {
            return Err("Нет выбранных дисплеев".into());
        }
        unsafe {
            let flags =
                SDC_USE_SUPPLIED_DISPLAY_CONFIG | if apply { SDC_APPLY } else { SDC_VALIDATE };
            check(SetDisplayConfig(
                self.0.len() as _,
                self.0.as_ptr(),
                self.1.len() as _,
                self.1.as_ptr(),
                flags,
            ) as u32)
        }
    }
}
pub fn devices() -> Result<Vec<Device>, String> {
    let live = active()?.screens();
    let mut result: Vec<Device> = Vec::new();
    let mut paths = query(QDC_ALL_PATHS)?.0;
    paths.sort_by_key(|p| p.flags & 1 == 0);
    for p in paths
        .into_iter()
        .filter(|p| p.targetInfo.targetAvailable != 0)
    {
        let Some((id, label)) = identity(&p) else {
            continue;
        };
        if result.iter().any(|x| x.id == id) {
            continue;
        }
        let state = live.iter().find(|x| x.id == id).cloned();
        result.push(Device {
            preferred: preferred(&p, id.clone()),
            live: state,
            id,
            label,
            hdr: hdr(&p).is_some(),
        })
    }
    result.sort_by(|a, b| a.id.cmp(&b.id));
    let names: Vec<_> = result.iter().map(|d| d.label.clone()).collect();
    for (i, d) in result.iter_mut().enumerate() {
        if names.iter().filter(|n| **n == d.label).count() > 1 {
            d.label = format!(
                "{} · {}",
                d.label,
                names[..i].iter().filter(|n| **n == d.label).count() + 1
            )
        }
    }
    Ok(result)
}
pub fn normalize(s: &mut [Screen]) {
    if let Some(first) = s.first() {
        let (x, y) = (first.x, first.y);
        for p in s {
            p.x = p.x.saturating_sub(x);
            p.y = p.y.saturating_sub(y)
        }
    }
}
fn compatible(p: &Path, q: &Path) -> bool {
    let a = p.sourceInfo;
    let b = q.sourceInfo;
    a.id != b.id
        || a.adapterId.LowPart != b.adapterId.LowPart
        || a.adapterId.HighPart != b.adapterId.HighPart
}
fn assign(choices: &[Vec<Path>], out: &mut Vec<Path>) -> bool {
    let Some((first, rest)) = choices.split_first() else {
        return true;
    };
    for &p in first {
        if out.iter().all(|q| compatible(&p, q)) {
            out.push(p);
            if assign(rest, out) {
                return true;
            }
            out.pop();
        }
    }
    false
}
pub fn validate(screens: &[Screen]) -> Result<(), String> {
    if screens.is_empty() || screens.len() > 16 {
        return Err("Выберите от 1 до 16 экранов".into());
    }
    for (i, s) in screens.iter().enumerate() {
        if s.id.is_empty()
            || s.w == 0
            || s.h == 0
            || s.w > 32768
            || s.h > 32768
            || s.x.unsigned_abs() > 65535
            || s.y.unsigned_abs() > 65535
            || s.hz > 2000000
            || i == 0 && (s.x != 0 || s.y != 0)
        {
            return Err("Проверьте размер и координаты экрана".into());
        }
        for q in &screens[..i] {
            if q.id == s.id {
                return Err("Экран выбран дважды".into());
            }
            if q.x < s.x + s.w as i32
                && s.x < q.x + q.w as i32
                && q.y < s.y + s.h as i32
                && s.y < q.y + q.h as i32
            {
                return Err("Экраны перекрываются. Разместите их рядом.".into());
            }
        }
    }
    Ok(())
}
pub fn plan(screens: &[Screen]) -> Result<Layout, String> {
    validate(screens)?;
    let mut all: Vec<_> = query(QDC_ALL_PATHS)?
        .0
        .into_iter()
        .filter(|p| p.targetInfo.targetAvailable != 0)
        .filter_map(|p| Some((identity(&p)?.0, p)))
        .collect();
    all.sort_by_key(|(_, p)| p.flags & 1 == 0);
    let choices: Vec<Vec<_>> = screens
        .iter()
        .map(|s| {
            all.iter()
                .filter(|(id, _)| id == &s.id)
                .map(|(_, p)| *p)
                .collect()
        })
        .collect();
    if choices.iter().any(Vec::is_empty) {
        return Err("Дисплей недоступен. Проверьте подключение и выбор в профиле.".into());
    }
    let mut paths = Vec::new();
    if !assign(&choices, &mut paths) {
        return Err("Недостаточно независимых видеовыходов".into());
    }
    let mut modes = vec![];
    for (i, (s, p)) in screens.iter().zip(&mut paths).enumerate() {
        p.flags = 1;
        p.sourceInfo.Anonymous.modeInfoIdx = i as _;
        p.targetInfo.Anonymous.modeInfoIdx = u32::MAX;
        p.targetInfo.scaling = DISPLAYCONFIG_SCALING_PREFERRED;
        p.targetInfo.refreshRate = DISPLAYCONFIG_RATIONAL {
            Numerator: s.hz,
            Denominator: if s.hz > 0 { 1000 } else { 0 },
        };
        p.targetInfo.scanLineOrdering = if s.hz > 0 {
            DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE
        } else {
            DISPLAYCONFIG_SCANLINE_ORDERING_UNSPECIFIED
        };
        let mut m: DISPLAYCONFIG_MODE_INFO = unsafe { zeroed() };
        m.infoType = DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE;
        m.id = p.sourceInfo.id;
        m.adapterId = p.sourceInfo.adapterId;
        m.Anonymous.sourceMode = DISPLAYCONFIG_SOURCE_MODE {
            width: s.w,
            height: s.h,
            pixelFormat: DISPLAYCONFIG_PIXELFORMAT_32BPP,
            position: windows_sys::Win32::Foundation::POINTL { x: s.x, y: s.y },
        };
        modes.push(m)
    }
    let mut l = Layout(paths, modes);
    if l.set(false).is_err() {
        for p in &mut l.0 {
            let f = &mut p.targetInfo.refreshRate;
            if f.Numerator > 0 && f.Numerator % 1000 == 0 {
                f.Denominator = 1001
            }
        }
        l.set(false)?
    }
    Ok(l)
}
pub fn set_home(s: &[Screen]) {
    *HOME.lock().unwrap() = s.to_vec()
}
pub fn same(wanted: &[Screen], current: &[Screen]) -> bool {
    !wanted.is_empty()
        && wanted.len() == current.len()
        && wanted.iter().all(|s| current.iter().any(|c| s.matches(c)))
}
pub fn apply(screens: &[Screen], home: bool) -> Result<(), String> {
    let _guard = SWITCH.lock().unwrap();
    let now = active()?;
    let before = now.screens();
    if home {
        let mut snapshot = ORIGINAL.lock().unwrap();
        if let Some(old) = snapshot.as_ref() {
            if screens == old.requested && (same(&old.before, &before) || old.restore().is_ok()) {
                log("INFO exact desktop restored");
                *snapshot = None;
                return Ok(());
            }
        }
    }
    if same(screens, &before) {
        if home {
            *ORIGINAL.lock().unwrap() = None
        }
        return Ok(());
    }
    let l = plan(screens)?;
    let requested = HOME.lock().unwrap().clone();
    l.set(true)?;
    let mut snapshot = ORIGINAL.lock().unwrap();
    if home {
        *snapshot = None
    } else if snapshot.is_none() && same_outputs(&requested, &before) {
        *snapshot = Some(Desktop {
            layout: now,
            before,
            requested,
        });
    }
    drop(snapshot);
    for (s, p) in screens.iter().zip(&l.0) {
        set_hdr(p, s.hdr)
    }
    log("INFO display profile applied");
    Ok(())
}
pub fn restore_pc() -> Result<(), String> {
    let wanted = HOME.lock().unwrap().clone();
    if apply(&wanted, true).is_ok() {
        return Ok(());
    }
    let _guard = SWITCH.lock().unwrap();
    {
        let mut snapshot = ORIGINAL.lock().unwrap();
        if snapshot.as_ref().is_some_and(|l| l.restore().is_ok()) {
            *snapshot = None;
            return Ok(());
        }
    }
    for s in wanted {
        let mut first = s;
        first.x = 0;
        first.y = 0;
        first.hz = 0;
        if let Ok(l) = plan(&[first]) {
            if l.set(true).is_ok() {
                log("WARN emergency single monitor");
                return Ok(());
            }
        }
    }
    Err("Недоступны дисплеи профиля ПК".into())
}
pub fn correct(screens: &[Screen]) -> Result<(), String> {
    let _guard = SWITCH.lock().unwrap();
    let actual = active()?.screens();
    if actual.len() == screens.len()
        && screens.iter().all(|s| {
            actual
                .iter()
                .any(|a| s.id == a.id && s.w == a.w && s.h == a.h)
        })
        && screens
            .first()
            .is_some_and(|p| p.hz > 0 && actual.iter().any(|a| a.id == p.id && a.hz > p.hz + 1000))
    {
        plan(screens)?.set(true)?;
        log("INFO requested configured refresh again")
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement() {
        let a = Screen {
            id: "a".into(),
            w: 100,
            h: 100,
            ..Default::default()
        };
        let mut b = a.clone();
        b.id = "b".into();
        let mut pair = [a, b];
        assert!(validate(&pair).is_err());
        pair[1].x = 100;
        pair.swap(0, 1);
        normalize(&mut pair);
        assert_eq!(pair[1].x, -100);
        validate(&pair).unwrap()
    }
    #[test]
    fn original_uses_device_identity() {
        let mut a = Screen {
            id: "a".into(),
            ..Default::default()
        };
        let b = Screen {
            id: "b".into(),
            ..Default::default()
        };
        let expect = vec![a.clone(), b.clone()];
        a.x = 124;
        assert!(same_outputs(&expect, &[b.clone(), a]));
        assert!(!same_outputs(&expect, &[b]));
    }
    #[test]
    fn fractional() {
        let mut a = Screen {
            hz: 120000,
            ..Default::default()
        };
        let b = a.clone();
        a.hz = 119880;
        assert!(a.matches(&b));
        a.hz = 144000;
        assert!(!a.matches(&b))
    }
}
pub fn recover(s: &[Screen]) -> Result<(), String> {
    let _guard = SWITCH.lock().unwrap();
    if crate::shell::RESCUE.load(std::sync::atomic::Ordering::Acquire) != 0 {
        return Ok(());
    }
    plan(s)?.set(true)
}
