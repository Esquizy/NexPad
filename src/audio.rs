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
                let d = list.Item(i)?;
                let name = d
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                    .and_then(|prop| PropVariantToStringAlloc(&prop))
                    .map(|s| string(s))
                    .unwrap_or_else(|_| "Устройство без имени".into());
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
fn restore(ids: &[String; 6], mic: bool, request: &Request) -> bool {
    let Ok(obj) = policy() else { return false };
    let mut ok = true;
    for r in 0..3 {
        let id = &ids[if mic { r + 3 } else { r }];
        if !id.is_empty() {
            if request.cancelled() {
                return false;
            }
            ok &= set(&obj, id, r as _).is_ok()
        }
    }
    ok
}
fn select(id: &str, communications: bool, request: &Request) -> Result<()> {
    let obj = policy()?;
    for r in 0..if communications { 3 } else { 2 } {
        if request.cancelled() {
            break;
        }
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
fn fade(id: &str, level: u8, smooth: bool, request: Arc<Request>) {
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
                if request.cancelled() {
                    break;
                }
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
// Exact Core Audio IDs take precedence. A case-only variant is accepted
// only when it uniquely identifies an endpoint in the requested flow.
fn resolve_endpoint<'a>(all: &'a [Endpoint], id: &str, mic: bool) -> Option<&'a Endpoint> {
    if id.is_empty() {
        return None;
    }
    let eligible = |e: &Endpoint| e.mic == mic;
    if let Some(exact) = all.iter().find(|e| eligible(e) && e.id == id) {
        return Some(exact);
    }
    let mut matching = all
        .iter()
        .filter(|e| eligible(e) && e.id.eq_ignore_ascii_case(id));
    let only = matching.next()?;
    matching.next().is_none().then_some(only)
}

fn selected_roles_match(actual: &[String; 6], id: &str, mic: bool, communications: bool) -> bool {
    let start = if mic { 3 } else { 0 };
    let count = if communications { 3 } else { 2 };
    !id.is_empty() && actual[start..start + count].iter().all(|v| v == id)
}

fn restored_roles_match(actual: &[String; 6], saved: &[String; 6], mic: bool) -> bool {
    let start = if mic { 3 } else { 0 };
    (start..start + 3).all(|i| saved[i].is_empty() || actual[i] == saved[i])
}

fn select_verified(id: &str, mic: bool, communications: bool, request: &Request) -> bool {
    selected_roles_match(&defaults(), id, mic, communications)
        || (select(id, communications, request).is_ok()
            && selected_roles_match(&defaults(), id, mic, communications))
}

fn restore_verified(ids: &[String; 6], mic: bool, request: &Request) -> bool {
    restored_roles_match(&defaults(), ids, mic)
        || (restore(ids, mic, request) && restored_roles_match(&defaults(), ids, mic))
}

pub fn title(all: &[Endpoint], id: &str, mic: bool) -> String {
    if id.is_empty() {
        return "Без изменений".into();
    }
    if id == "@screen" {
        return "Динамики основного экрана".into();
    }
    match resolve_endpoint(all, id, mic) {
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
        if id == "@screen" {
            let mut matches = list.iter().filter(|e| {
                e.active
                    && !mic
                    && !e.mic
                    && !self.label.is_empty()
                    && e.name.to_lowercase().contains(&self.label.to_lowercase())
            });
            let only = matches.next()?;
            matches.next().is_none().then_some(only)
        } else {
            resolve_endpoint(list, id, mic).filter(|e| e.active)
        }
    }
    pub fn needs(&self, mic: bool) -> bool {
        let start = if mic { 3 } else { 0 };
        !self.profile.device(mic).is_empty()
            || self
                .restore
                .as_ref()
                .is_some_and(|ids| ids[start..start + 3].iter().any(|id| !id.is_empty()))
    }
    pub fn awaits_endpoint(&self, list: &[Endpoint]) -> bool {
        [false, true]
            .into_iter()
            .any(|mic| !self.profile.device(mic).is_empty() && self.target(list, mic).is_none())
    }
}
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

// A menu change replaces only the selected flow. The other flow keeps
// its pending retries, confirmations and volume transition.
#[derive(Default)]
struct Request {
    cancelled: AtomicBool,
    confirmed: AtomicBool,
}
impl Request {
    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}
type Requests = [Arc<Request>; 2];
type Event = (Arc<Request>, &'static str, bool);
pub struct Router {
    tx: Sender<(Route, Requests)>,
    rx: Receiver<Event>,
    requests: Requests,
}
impl Router {
    pub fn submit(&mut self, route: &Route, reset: [bool; 2]) -> bool {
        for (request, reset) in self.requests.iter_mut().zip(reset) {
            if reset {
                request.cancelled.store(true, Ordering::Release);
                *request = Arc::default();
            }
        }
        self.tx.send((route.clone(), self.requests.clone())).is_ok()
    }
    pub fn next(&self) -> Option<(&'static str, bool)> {
        self.rx
            .try_iter()
            .find_map(|(request, msg, error)| (!request.cancelled()).then_some((msg, error)))
    }
    // A second PC request or a new TV session may arrive before the first
    // restore finishes. Never replace those saved roles with interim defaults.
    pub fn pending_restore(&self, route: &Route) -> Option<[String; 6]> {
        let mut saved = route.restore.clone()?;
        for (i, request) in self.requests.iter().enumerate() {
            if !route.profile.device(i == 1).is_empty() || request.confirmed.load(Ordering::Acquire)
            {
                saved[i * 3..i * 3 + 3].fill(String::new());
            }
        }
        saved.iter().any(|id| !id.is_empty()).then_some(saved)
    }
}

const WARN_AFTER: u32 = 26;
#[derive(Default)]
struct Progress {
    // Canonical endpoint ID, or an empty string for a completed restore.
    applied: Option<String>,
    retries: u32,
    errors: u32,
}
impl Progress {
    // An HRESULT failure is not evidence that a device was unplugged.
    fn enumeration_failed(&mut self) -> bool {
        self.errors = self.errors.saturating_add(1);
        self.applied.is_none() && self.errors == WARN_AFTER
    }
    fn should_apply(&mut self, list: &[Endpoint], mic: bool) -> bool {
        self.errors = 0;
        if let Some(id) = &self.applied {
            if id.is_empty() || list.iter().any(|e| e.mic == mic && e.active && e.id == *id) {
                return false;
            }
            *self = Self::default();
        }
        true
    }
}
pub fn router() -> Router {
    let (tx, rx) = channel::<(Route, Requests)>();
    let (send, events) = channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut route = Route::default();
        let mut requests: Requests = Default::default();
        let mut progress = [Progress::default(), Progress::default()];
        let mut fast = 0u32;
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(if fast > 0 {
                180
            } else {
                2100
            })) {
                Ok(command) => {
                    let (new, latest) = rx.try_iter().last().unwrap_or(command);
                    for i in 0..2 {
                        if !Arc::ptr_eq(&requests[i], &latest[i]) {
                            progress[i] = Progress::default();
                        }
                    }
                    route = new;
                    requests = latest;
                    fast = 32;
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            fast = fast.saturating_sub(1);
            if !route.needs(false) && !route.needs(true) {
                continue;
            }
            let endpoints = list();
            for (i, mic) in [false, true].into_iter().enumerate() {
                let request = &requests[i];
                let state = &mut progress[i];
                let id = route.profile.device(mic);
                if !route.needs(mic) || request.cancelled() {
                    continue;
                }
                let notify = |msg, error| {
                    let _ = send.send((request.clone(), msg, error));
                };
                // Restoring a saved Windows ID does not require enumeration.
                let endpoint = if id.is_empty() {
                    None
                } else if let Ok(list) = &endpoints {
                    route.target(list, mic)
                } else {
                    if state.enumeration_failed() {
                        log("WARN audio enumeration failed");
                        notify("Windows не вернула список аудиоустройств", true);
                    }
                    continue;
                };
                let was_applied = state.applied.is_some();
                if !state.should_apply(endpoints.as_deref().unwrap_or(&[]), mic) {
                    continue;
                }
                if was_applied {
                    fast = 32;
                    request.confirmed.store(false, Ordering::Release);
                    notify(
                        if mic {
                            "Ожидаем микрофон"
                        } else {
                            "Ожидаем аудиовыход"
                        },
                        false,
                    );
                }
                let ok = if id.is_empty() {
                    route
                        .restore
                        .as_ref()
                        .is_some_and(|ids| restore_verified(ids, mic, request))
                } else if let Some(e) = endpoint {
                    let result = select_verified(&e.id, mic, route.communications, request);
                    if result && !mic {
                        if let Some(v) = route
                            .profile
                            .volume
                            .or_else(|| route.volumes.get(&e.id).copied())
                        {
                            fade(&e.id, v, route.smooth, request.clone())
                        }
                    }
                    result
                } else {
                    false
                };
                if request.cancelled() {
                    continue;
                }
                if ok {
                    log(if mic {
                        "INFO microphone routed"
                    } else {
                        "INFO sound routed"
                    });
                    state.applied = Some(endpoint.map(|e| e.id.clone()).unwrap_or_default());
                    request.confirmed.store(true, Ordering::Release);
                    notify(
                        if mic {
                            "Windows подтвердила микрофон"
                        } else {
                            "Windows подтвердила аудиовыход"
                        },
                        false,
                    );
                } else {
                    state.retries = state.retries.saturating_add(1);
                    if state.retries == WARN_AFTER {
                        let fallback = endpoints
                            .as_ref()
                            .ok()
                            .and_then(|list| resolve_endpoint(list, route.profile.alt(mic), mic))
                            .filter(|e| e.active)
                            .is_some_and(|e| {
                                select_verified(&e.id, mic, route.communications, request)
                            });
                        log(&format!(
                            "WARN route unavailable mic={mic} fallback={fallback}"
                        ));
                        notify(
                            if fallback {
                                if mic {
                                    "Включён запасной микрофон"
                                } else {
                                    "Включён запасной аудиовыход"
                                }
                            } else if id.is_empty() || endpoint.is_some() {
                                if mic {
                                    "Не удалось подтвердить переключение микрофона"
                                } else {
                                    "Не удалось подтвердить переключение аудиовыхода"
                                }
                            } else if mic {
                                "Микрофон недоступен"
                            } else {
                                "Аудиовыход недоступен"
                            },
                            true,
                        );
                    }
                }
            }
        }
        unsafe { CoUninitialize() }
    });
    Router {
        tx,
        rx: events,
        requests: Default::default(),
    }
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

#[cfg(test)]
mod route_verification_tests {
    use super::*;
    fn ep(id: &str, mic: bool, active: bool) -> Endpoint {
        Endpoint {
            id: id.into(),
            name: format!("Endpoint {id}"),
            mic,
            active,
        }
    }
    #[test]
    fn case_only_variant_uses_canonical_endpoint_in_requested_flow() {
        let list = vec![
            ep("Endpoint-AbC", false, true),
            ep("ENDPOINT-ABC", true, true),
        ];
        let mut route = Route::default();
        route.profile.output = "endpoint-abc".into();
        assert_eq!(route.target(&list, false).unwrap().id, "Endpoint-AbC");
        assert_eq!(title(&list, "endpoint-abc", false), "Endpoint Endpoint-AbC");
        assert!(!route.awaits_endpoint(&list));
        assert!(route.target(&list, true).is_none());
    }
    #[test]
    fn exact_match_has_priority_and_ambiguous_variants_are_rejected() {
        let list = vec![
            ep("Device-ABC", false, false),
            ep("Device-abc", false, true),
        ];
        assert_eq!(
            resolve_endpoint(&list, "Device-ABC", false).unwrap().id,
            "Device-ABC"
        );
        assert!(resolve_endpoint(&list, "device-abc", false).is_none());
        let mut route = Route::default();
        route.profile.output = "Device-ABC".into();
        assert!(route.target(&list, false).is_none());
        assert!(route.awaits_endpoint(&list));
        route.profile.output = "device-abc".into();
        assert!(route.target(&list, false).is_none());
    }
    #[test]
    fn fallback_resolution_is_canonical_and_does_not_cross_flow_or_select_unknown() {
        let list = vec![ep("Backup-A", false, true), ep("Backup-M", true, true)];
        assert_eq!(
            resolve_endpoint(&list, "backup-a", false).unwrap().id,
            "Backup-A"
        );
        assert!(resolve_endpoint(&list, "backup-m", false).is_none());
        assert!(resolve_endpoint(&list, "missing", false).is_none());
        assert!(resolve_endpoint(&list, "", false).is_none());
    }
    #[test]
    fn default_role_verification_requires_every_requested_role() {
        let mut actual = ["tv", "tv", "chat", "mic", "mic", "mic"].map(str::to_owned);
        assert!(selected_roles_match(&actual, "tv", false, false));
        assert!(!selected_roles_match(&actual, "tv", false, true));
        assert!(selected_roles_match(&actual, "mic", true, true));
        assert!(!selected_roles_match(&actual, "tv", true, false));
        actual[1] = "other".into();
        assert!(!selected_roles_match(&actual, "tv", false, false));
    }
    #[test]
    fn restoration_is_verified_per_original_role_and_skips_unknown_roles() {
        let saved = ["pc", "pc", "chat", "mic", "mic", ""].map(str::to_owned);
        let mut actual = saved.clone();
        actual[5] = "other".into();
        assert!(restored_roles_match(&actual, &saved, true));
        actual[0] = "tv".into();
        assert!(!restored_roles_match(&actual, &saved, false));
        actual[0] = "pc".into();
        assert!(restored_roles_match(&actual, &saved, false));
        actual[3] = String::new();
        assert!(!restored_roles_match(&actual, &saved, true));
        let mut route = Route::default();
        assert!(!route.needs(false) && !route.needs(true));
        route.restore = Some(["pc", "", "", "", "", ""].map(str::to_owned));
        assert!(route.needs(false) && !route.needs(true));
    }

    #[test]
    fn screen_waits_for_one_active_render_endpoint() {
        let mut route = Route::default();
        route.label = "Panel".into();
        route.profile.output = "@screen".into();
        let mut endpoints = vec![ep("Panel-mic", true, true), ep("Panel-1", false, false)];
        assert!(route.awaits_endpoint(&endpoints));
        endpoints[1].active = true;
        assert_eq!(route.target(&endpoints, false).unwrap().id, "Panel-1");
        endpoints.push(ep("Panel-2", false, true));
        assert!(route.awaits_endpoint(&endpoints));
    }

    #[test]
    fn failed_inventory_does_not_reapply_confirmed_output_after_manual_change() {
        let mut state = Progress {
            applied: Some("HDMI".into()),
            ..Default::default()
        };
        for _ in 0..30 {
            assert!(!state.enumeration_failed());
        }
        assert!(!state.should_apply(&[ep("HDMI", false, true)], false));
        // A successful scan proving disconnection re-enables hotplug retries.
        assert!(state.should_apply(&[ep("HDMI", false, false)], false));
        assert!(state.should_apply(&[ep("HDMI", false, true)], false));
        assert_eq!(state.retries, 0);
    }

    #[test]
    fn inventory_errors_warn_once_without_triggering_fallback() {
        let mut state = Progress::default();
        assert_eq!(
            (1..=35)
                .filter(|_| state.enumeration_failed())
                .collect::<Vec<_>>(),
            [26]
        );
        assert_eq!(state.retries, 0);
        assert!(state.should_apply(&[ep("HDMI", false, true)], false));
        assert_eq!(state.errors, 0);
    }

    #[test]
    fn rapid_switch_drops_stale_success_and_warning_but_keeps_other_flow() {
        let (tx, commands) = channel();
        let (events, rx) = channel();
        let mut router = Router {
            tx,
            rx,
            requests: Default::default(),
        };
        let route = Route::default();
        assert!(router.submit(&route, [true, true]));
        let first = commands.recv().unwrap().1;
        events.send((first[0].clone(), "old", false)).unwrap();
        assert!(router.submit(&route, [true, false]));
        let second = commands.recv().unwrap().1;
        assert!(first[0].cancelled());
        assert!(Arc::ptr_eq(&first[1], &second[1]));
        events.send((first[0].clone(), "late", true)).unwrap();
        events.send((first[1].clone(), "mic", false)).unwrap();
        assert_eq!(router.next(), Some(("mic", false)));
        assert!(router.submit(&route, [true, true]));
        assert!(second.iter().all(|r| r.cancelled()));
        events.send((second[1].clone(), "late", true)).unwrap();
        assert_eq!(router.next(), None);
    }

    #[test]
    fn repeated_home_preserves_only_unfinished_restore_roles() {
        let (tx, _commands) = channel();
        let (_events, rx) = channel();
        let router = Router {
            tx,
            rx,
            requests: Default::default(),
        };
        let mut route = Route::default();
        route.restore = Some(["pc", "pc", "chat", "mic", "mic", "call"].map(str::to_owned));
        assert_eq!(router.pending_restore(&route), route.restore);
        router.requests[0].confirmed.store(true, Ordering::Release);
        assert_eq!(
            router.pending_restore(&route).unwrap(),
            ["", "", "", "mic", "mic", "call"]
        );
        route.profile.mic = "new".into();
        assert!(router.pending_restore(&route).is_none());
    }
}
