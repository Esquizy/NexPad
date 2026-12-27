use std::mem::{size_of_val, zeroed};
use windows_sys::Win32::Devices::Display::*;
type Path = DISPLAYCONFIG_PATH_INFO;
#[derive(Clone)]
pub struct Layout(Vec<Path>, Vec<DISPLAYCONFIG_MODE_INFO>);
fn check(e: u32) -> Result<(), String> {
    if e == 0 {
        Ok(())
    } else {
        Err(format!(
            "Экраны: {}",
            std::io::Error::from_raw_os_error(e as i32)
        ))
    }
}
fn query(flags: u32) -> Result<Layout, String> {
    unsafe {
        let (mut n, mut m) = (0, 0);
        check(GetDisplayConfigBufferSizes(flags, &mut n, &mut m))?;
        let mut paths = vec![zeroed(); n as usize];
        let mut modes = vec![zeroed(); m as usize];
        check(QueryDisplayConfig(
            flags,
            &mut n,
            paths.as_mut_ptr(),
            &mut m,
            modes.as_mut_ptr(),
            std::ptr::null_mut(),
        ))?;
        paths.truncate(n as usize);
        modes.truncate(m as usize);
        Ok(Layout(paths, modes))
    }
}
fn name(p: &Path) -> String {
    unsafe {
        let mut t: DISPLAYCONFIG_TARGET_DEVICE_NAME = zeroed();
        t.header.size = size_of_val(&t) as _;
        t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        t.header.id = p.targetInfo.id;
        t.header.adapterId = p.targetInfo.adapterId;
        if DisplayConfigGetDeviceInfo(&mut t.header) != 0 {
            return String::new();
        }
        String::from_utf16_lossy(&t.monitorFriendlyDeviceName)
            .trim_end_matches('\0')
            .into()
    }
}
static PC: std::sync::Mutex<Option<Layout>> = std::sync::Mutex::new(None);
pub fn remember(layout: Layout) {
    if let Ok(mut saved) = PC.lock() {
        *saved = Some(layout)
    }
}
pub fn restore_pc() -> Result<(), String> {
    let saved = PC.lock().ok().and_then(|s| s.clone());
    if let Some(layout) = saved {
        if layout.set(false).and_then(|_| layout.set(true)).is_ok() {
            crate::log("INFO restored exact LG source IDs, positions and modes");
            return Ok(());
        }
        crate::log("WARN stored display modes rejected")
    }
    if let Some(current) = active().ok().and_then(|l| l.monitors()) {
        return current.set(true);
    }
    crate::log("WARN no matching layout; selecting connected LG displays");
    plan(false)?.set(true)
}
pub fn active() -> Result<Layout, String> {
    query(QDC_ONLY_ACTIVE_PATHS)
}
impl Layout {
    pub fn names(&self) -> Vec<String> {
        self.0.iter().map(name).collect()
    }
    pub fn set(&self, apply: bool) -> Result<(), String> {
        unsafe {
            let flags = SDC_USE_SUPPLIED_DISPLAY_CONFIG
                | if self.1.is_empty() {
                    SDC_ALLOW_CHANGES
                } else {
                    0
                }
                | if apply { SDC_APPLY } else { SDC_VALIDATE };
            check(SetDisplayConfig(
                self.0.len() as _,
                self.0.as_ptr(),
                self.1.len() as _,
                if self.1.is_empty() {
                    std::ptr::null()
                } else {
                    self.1.as_ptr()
                },
                flags,
            ) as u32)
        }
    }
}
pub fn plan(tv: bool) -> Result<Layout, String> {
    let mut paths = query(QDC_ALL_PATHS)?.0;
    paths.retain(|p| {
        p.targetInfo.targetAvailable != 0
            && name(p) == if tv { "TV-Station" } else { "LG ULTRAGEAR" }
    });
    paths.sort_by_key(|p| p.flags & 1 == 0);
    let mut selected: Vec<Path> = vec![];
    for mut p in paths {
        if selected
            .iter()
            .any(|q| q.targetInfo.id == p.targetInfo.id || q.sourceInfo.id == p.sourceInfo.id)
        {
            continue;
        }
        p.flags = 1;
        p.sourceInfo.Anonymous.modeInfoIdx = u32::MAX;
        p.targetInfo.Anonymous.modeInfoIdx = u32::MAX;
        p.targetInfo.refreshRate = DISPLAYCONFIG_RATIONAL {
            Numerator: 0,
            Denominator: 0,
        };
        p.targetInfo.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_UNSPECIFIED;
        selected.push(p);
    }
    if selected.len() != if tv { 1 } else { 2 } {
        return Err("Проверьте подключение TV-Station и двух LG ULTRAGEAR".into());
    }
    let l = Layout(selected, vec![]);
    l.set(false)?;
    Ok(l)
}
impl Layout {
    pub fn monitors(&self) -> Option<Self> {
        let p: Vec<_> = self
            .0
            .iter()
            .filter(|p| name(p) == "LG ULTRAGEAR")
            .copied()
            .collect();
        if p.len() != 2 {
            return None;
        }
        let pc = Layout(p, self.1.clone());
        pc.set(false).ok().map(|_| pc)
    }
}
