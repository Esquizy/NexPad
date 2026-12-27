use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::POINT,
        System::{Com::*, Variant::VARIANT},
        UI::Shell::{Common::ITEMIDLIST, *},
    },
};
struct Item(*mut ITEMIDLIST);
impl Drop for Item {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}
pub struct Icons(Vec<(Item, POINT)>);
unsafe fn view() -> Result<IFolderView> {
    let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
    let empty = VARIANT::default();
    let service: IServiceProvider = shell
        .FindWindowSW(
            &VARIANT::from(0i32),
            &empty,
            SWC_DESKTOP,
            &mut 0,
            SWFO_NEEDDISPATCH,
        )?
        .cast()?;
    let browser: IShellBrowser = service.QueryService(&SID_STopLevelBrowser)?;
    browser.QueryActiveShellView()?.cast()
}
impl Icons {
    pub fn read() -> Result<Self> {
        unsafe {
            let v = view()?;
            let mut entries = Vec::new();
            for i in 0..v.ItemCount(SVGIO_ALLVIEW)? {
                let item = Item(v.Item(i)?);
                if !item.0.is_null() {
                    if let Ok(pt) = v.GetItemPosition(item.0) {
                        entries.push((item, pt))
                    }
                }
            }
            Ok(Self(entries))
        }
    }
    pub fn restore(&self) -> Result<usize> {
        unsafe {
            let v = view()?;
            let auto = (v.vtable().GetAutoArrange)(v.as_raw());
            auto.ok()?;
            if auto.0 == 0 {
                crate::log("WARN Explorer auto-arrange enabled");
                return Ok(0);
            }
            let now = Self::read()?;
            let (mut ids, mut points) = (Vec::new(), Vec::new());
            for (id, pos) in &now.0 {
                if let Some((_, pt)) = self
                    .0
                    .iter()
                    .find(|(old, _)| ILIsEqual(old.0, id.0).as_bool())
                {
                    if pt.x != pos.x || pt.y != pos.y {
                        ids.push(id.0 as *const _);
                        points.push(*pt)
                    }
                }
            }
            if !ids.is_empty() {
                v.SelectAndPositionItems(
                    ids.len() as _,
                    ids.as_ptr(),
                    Some(points.as_ptr()),
                    SVSI_POSITIONITEM.0 as u32,
                )?
            }
            Ok(ids.len())
        }
    }
}
#[test]
#[ignore = "reads the interactive Windows desktop without modifying it"]
fn read_desktop() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    let icons = Icons::read().unwrap();
    println!("desktop icons: {}", icons.0.len());
    assert!(!icons.0.is_empty());
    let second = Icons::read().unwrap();
    let v = unsafe { view().unwrap() };
    let auto = unsafe { (v.vtable().GetAutoArrange)(v.as_raw()) };
    println!("auto-arrange: {}", auto.0 == 0);
    for (id, _) in &icons.0 {
        assert_eq!(
            second
                .0
                .iter()
                .filter(|(other, _)| unsafe { ILIsEqual(id.0, other.0).as_bool() })
                .count(),
            1
        )
    }
}
