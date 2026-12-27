use windows::{
    core::*,
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::*,
        System::Com::{StructuredStorage::PropVariantToStringAlloc, *},
    },
};
#[repr(transparent)]
#[derive(Clone)]
struct Policy(IUnknown);
unsafe impl Interface for Policy {
    type Vtable = PolicyTable;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}
#[repr(C)]
struct PolicyTable {
    base: IUnknown_Vtbl,
    other: [usize; 10],
    set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, i32) -> HRESULT,
}
unsafe fn string(s: PWSTR) -> String {
    let v = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0.cast()));
    v
}
unsafe fn devices() -> Result<IMMDeviceEnumerator> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
}

use std::ptr::null;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
#[derive(Clone, Debug)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub mic: bool,
    pub active: bool,
}
pub fn list() -> Result<Vec<Endpoint>> {
    unsafe {
        let dev = devices()?;
        let mut result = Vec::new();
        for mic in [false, true] {
            let list = dev.EnumAudioEndpoints(
                if mic { eCapture } else { eRender },
                DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0),
            )?;
            for i in 0..list.GetCount()? {
                let Ok(d) = list.Item(i) else { continue };
                let Ok(prop) = d
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                else {
                    continue;
                };
                let name = string(PropVariantToStringAlloc(&prop)?);
                let active = d.GetState()? == DEVICE_STATE_ACTIVE;
                result.push(Endpoint {
                    id: string(d.GetId()?),
                    name,
                    mic,
                    active,
                })
            }
        }
        result.sort_by_key(|e| (!e.active, e.name.clone()));
        Ok(result)
    }
}
fn role(r: i32) -> ERole {
    match r {
        2 => eCommunications,
        1 => eMultimedia,
        _ => eConsole,
    }
}
fn endpoint(mic: bool, r: i32) -> Result<IMMDevice> {
    unsafe { devices()?.GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, role(r)) }
}
pub fn current(mic: bool) -> String {
    unsafe {
        endpoint(mic, 1)
            .and_then(|e| e.GetId())
            .map(|s| string(s))
            .unwrap_or_default()
    }
}
pub fn defaults() -> [String; 6] {
    std::array::from_fn(|i| unsafe {
        endpoint(i >= 3, (i % 3) as i32)
            .and_then(|e| e.GetId())
            .map(|s| string(s))
            .unwrap_or_default()
    })
}
fn policy() -> Result<Policy> {
    unsafe {
        CoCreateInstance(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_ALL,
        )
    }
}
fn set(obj: &Policy, id: &str, r: i32) -> Result<()> {
    unsafe {
        let s = HSTRING::from(id);
        (obj.vtable().set)(obj.as_raw(), PCWSTR(s.as_ptr()), r).ok()
    }
}
pub fn restore(ids: &[String; 6], mic: bool) -> bool {
    let Ok(obj) = policy() else { return false };
    let mut ok = true;
    for r in 0..3 {
        let id = &ids[if mic { r + 3 } else { r }];
        if !id.is_empty() {
            ok &= set(&obj, id, r as _).is_ok()
        }
    }
    ok
}
pub fn select(id: &str, communications: bool) -> Result<()> {
    let obj = policy()?;
    for r in 0..if communications { 3 } else { 2 } {
        set(&obj, id, r)?
    }
    Ok(())
}
fn volume_device(mic: bool) -> Result<IAudioEndpointVolume> {
    unsafe { endpoint(mic, 1)?.Activate(CLSCTX_ALL, None) }
}
pub fn read(mic: bool) -> Option<(u8, bool)> {
    unsafe {
        let v = volume_device(mic).ok()?;
        Some((
            (v.GetMasterVolumeLevelScalar().ok()? * 100.).round() as u8,
            v.GetMute().ok()?.as_bool(),
        ))
    }
}
pub fn volume(mic: bool, level: u8) -> Result<()> {
    unsafe { volume_device(mic)?.SetMasterVolumeLevelScalar(level.min(100) as f32 / 100., null()) }
}
pub fn mute(mic: bool, b: bool) -> Result<()> {
    unsafe { volume_device(mic)?.SetMute(b, null()) }
}
pub fn peak() -> f32 {
    unsafe {
        endpoint(true, 1)
            .and_then(|d| d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None))
            .and_then(|v| v.GetPeakValue())
            .unwrap_or_default()
    }
}
pub fn fade(id: &str, level: u8, smooth: bool) {
    let id = id.to_owned();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(dev) = devices()
            .and_then(|d| d.GetDevice(&HSTRING::from(&id)))
            .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None))
        {
            let target = level.min(100) as f32 / 100.;
            let from = dev.GetMasterVolumeLevelScalar().unwrap_or(target);
            let steps = if smooth { 8 } else { 1 };
            for i in 1..=steps {
                let _ = dev.SetMasterVolumeLevelScalar(
                    from + (target - from) * i as f32 / steps as f32,
                    null(),
                );
                std::thread::sleep(std::time::Duration::from_millis(16))
            }
        }
        CoUninitialize()
    });
}
pub fn title(all: &[Endpoint], id: &str) -> String {
    if id.is_empty() {
        return "Без изменений".into();
    }
    if id == "@screen" {
        return "Динамики основного экрана".into();
    }
    match all.iter().find(|e| e.id == id) {
        Some(e) => {
            if e.active {
                e.name.clone()
            } else {
                format!("{} · отключено", e.name)
            }
        }
        None => "Устройство недоступно".into(),
    }
}

// Keep retrying disconnected endpoints even while the renderer sleeps in the tray.
use crate::{config::Profile, log};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
#[derive(Clone, Default)]
pub struct Route {
    pub profile: Profile,
    pub label: String,
    pub communications: bool,
    pub smooth: bool,
    pub restore: Option<[String; 6]>,
    pub volumes: std::collections::BTreeMap<String, u8>,
}
impl Route {
    fn target<'a>(&self, list: &'a [Endpoint], mic: bool) -> Option<&'a Endpoint> {
        let id = self.profile.device(mic);
        list.iter().find(|e| {
            e.active
                && e.mic == mic
                && if id == "@screen" {
                    !mic && !self.label.is_empty()
                        && e.name.to_lowercase().contains(&self.label.to_lowercase())
                } else {
                    e.id == id
                }
        })
    }
}
pub struct Router {
    pub tx: Sender<(Route, [bool; 2])>,
    pub rx: Receiver<&'static str>,
}
pub fn router() -> Router {
    let (tx, rx) = channel::<(Route, [bool; 2])>();
    let (send, events) = channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut route = Route::default();
        let mut applied = [false; 2];
        let mut retry = [0u32; 2];
        let mut fast = 0u32;
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(if fast > 0 {
                180
            } else {
                2100
            })) {
                Ok((new, reset)) => {
                    route = new;
                    fast = 32;
                    for i in 0..2 {
                        if reset[i] {
                            applied[i] = false;
                            retry[i] = 0;
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            fast = fast.saturating_sub(1u32);
            if route.restore.is_none()
                && route.profile.output.is_empty()
                && route.profile.mic.is_empty()
            {
                continue;
            }
            let Ok(list) = list() else { continue };
            for (i, mic) in [false, true].into_iter().enumerate() {
                let id = route.profile.device(mic);
                if id.is_empty() && route.restore.is_none() {
                    continue;
                }
                let endpoint = route.target(&list, mic);
                if applied[i] {
                    if !id.is_empty() && endpoint.is_none() {
                        applied[i] = false;
                        retry[i] = 0;
                        fast = 32
                    } else {
                        continue;
                    }
                }
                let ok = if id.is_empty() {
                    route.restore.as_ref().is_some_and(|ids| restore(ids, mic))
                } else if let Some(e) = endpoint {
                    let result = select(&e.id, route.communications).is_ok();
                    if result && !mic {
                        if let Some(v) = route
                            .profile
                            .volume
                            .or_else(|| route.volumes.get(&e.id).copied())
                        {
                            fade(&e.id, v, route.smooth)
                        }
                    }
                    result
                } else {
                    false
                };
                if ok {
                    log(if mic {
                        "INFO microphone routed"
                    } else {
                        "INFO sound routed"
                    });
                    applied[i] = true;
                } else {
                    retry[i] = retry[i].saturating_add(1);
                    if retry[i] == 26 {
                        let alt = route.profile.alt(mic);
                        let fallback = list.iter().any(|e| e.mic == mic && e.active && e.id == alt)
                            && select(alt, route.communications).is_ok();
                        log(&format!(
                            "WARN route unavailable mic={mic} fallback={fallback}"
                        ));
                        let _ = send.send(if fallback {
                            "Включено запасное устройство"
                        } else if mic {
                            "Микрофон недоступен"
                        } else {
                            "Аудиовыход недоступен"
                        });
                    }
                }
            }
        }
        unsafe { CoUninitialize() }
    });
    Router { tx, rx: events }
}
#[test]
fn route_screen() {
    let mut r = Route::default();
    r.label = "Экран".into();
    r.profile.output = "@screen".into();
    let mut list = vec![Endpoint {
        id: "123".into(),
        name: "1 — ЭКРАН (HDMI)".into(),
        mic: false,
        active: true,
    }];
    assert!(r.target(&list, false).is_some());
    list[0].active = false;
    assert!(r.target(&list, false).is_none());
}
