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
static SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub fn apply_tv(target: &Layout) -> Result<(), String> {
    let _guard = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    target.set(true)?;
    crate::log(&format!(
        "INFO TV after switch {:?}",
        active().ok().and_then(|l| l.signal())
    ));
    Ok(())
}
pub fn correct_high_rate() -> Result<(), String> {
    let _guard = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    // Recheck under the same lock as the emergency return. Never reactivate an inactive TV.
    if active()?.signal().is_some_and(Signal::too_fast) {
        plan(true)?.set(true)?;
        crate::log("INFO requested TV 120 Hz again after game mode change")
    }
    Ok(())
}
static PC: std::sync::Mutex<Option<Layout>> = std::sync::Mutex::new(None);
pub fn remember(layout: Layout) {
    if let Ok(mut saved) = PC.lock() {
        *saved = Some(layout)
    }
}
pub fn restore_pc() -> Result<(), String> {
    let _guard = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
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
    if tv {
        let p = selected[0];
        for (n, d) in [(120, 1), (120000, 1001), (119880, 1000)] {
            let l = tv_layout(p, n, d);
            if l.set(false).is_ok() {
                crate::log(&format!("INFO Windows validated TV 3840x2160 {n}/{d} Hz"));
                return Ok(l);
            }
        }
        return Err("Windows не приняла 4K 120 Гц. Экраны оставлены без изменений.".into());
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

// Supply the desktop size and refresh rate together. Leave target timings
// to the driver, without allowing it to substitute the preferred 144 Hz.
fn tv_layout(mut p: Path, n: u32, d: u32) -> Layout {
    p.sourceInfo.Anonymous.modeInfoIdx = 0;
    p.targetInfo.refreshRate = DISPLAYCONFIG_RATIONAL {
        Numerator: n,
        Denominator: d,
    };
    p.targetInfo.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE;
    p.targetInfo.scaling = DISPLAYCONFIG_SCALING_PREFERRED;
    let mut m: DISPLAYCONFIG_MODE_INFO = unsafe { zeroed() };
    m.infoType = DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE;
    m.id = p.sourceInfo.id;
    m.adapterId = p.sourceInfo.adapterId;
    m.Anonymous.sourceMode = DISPLAYCONFIG_SOURCE_MODE {
        width: 3840,
        height: 2160,
        pixelFormat: DISPLAYCONFIG_PIXELFORMAT_32BPP,
        position: windows_sys::Win32::Foundation::POINTL { x: 0, y: 0 },
    };
    Layout(vec![p], vec![m])
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    width: u32,
    height: u32,
    millihz: u32,
}
impl Signal {
    pub fn too_fast(self) -> bool {
        self.width == 3840 && self.height == 2160 && self.millihz > 121000
    }
    pub fn stable(self) -> bool {
        self.width == 3840 && self.height == 2160 && (119500..=120500).contains(&self.millihz)
    }
}
impl Layout {
    pub fn signal(&self) -> Option<Signal> {
        if self.0.len() != 1 || name(&self.0[0]) != "TV-Station" {
            return None;
        }
        let t = self.0[0].targetInfo;
        let mode = self.1.get(unsafe { t.Anonymous.modeInfoIdx } as usize)?;
        if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_TARGET {
            return None;
        }
        let info = unsafe { mode.Anonymous.targetMode.targetVideoSignalInfo };
        let f = info.vSyncFreq;
        let millihz = (f.Numerator as u64 * 1000).checked_div(f.Denominator as u64)? as u32;
        Some(Signal {
            width: info.activeSize.cx,
            height: info.activeSize.cy,
            millihz,
        })
    }
}
#[test]
fn accepts_120_family_only() {
    for (hz, valid) in [
        (119880, true),
        (120000, true),
        (144050, false),
        (60000, false),
    ] {
        assert_eq!(
            Signal {
                width: 3840,
                height: 2160,
                millihz: hz
            }
            .stable(),
            valid
        )
    }
}
#[test]
#[ignore = "Validate timings without applying them"]
fn tv_refresh_validation() {
    let l = plan(true).unwrap();
    let f = l.0[0].targetInfo.refreshRate;
    println!("Validated {}/{}", f.Numerator, f.Denominator);
    assert!((119.5..=120.5).contains(&(f.Numerator as f64 / f.Denominator as f64)));
    assert_eq!(unsafe { l.1[0].Anonymous.sourceMode.width }, 3840);
}
