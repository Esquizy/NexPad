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
fn known_roles(ids: &[String; 6], mic: bool) -> impl Iterator<Item = (usize, &String)> {
    let start = if mic { 3 } else { 0 };
    ids[start..start + 3]
        .iter()
        .enumerate()
        .filter(|(_, id)| !id.is_empty())
}
fn restore(ids: &[String; 6], mic: bool, request: &Request) {
    let Ok(obj) = policy() else { return };
    for (r, id) in known_roles(ids, mic) {
        if request.cancelled() {
            break;
        }
        let _ = set(&obj, id, r as _);
    }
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

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Confirmed,
    PartialRestore,
    Retry,
    Unavailable,
    Backup,
    RollbackFailed,
}

fn restored_roles(actual: &[String; 6], saved: &[String; 6], mic: bool) -> Outcome {
    let start = if mic { 3 } else { 0 };
    let mut result = Outcome::Confirmed;
    for i in start..start + 3 {
        if saved[i].is_empty() {
            result = Outcome::PartialRestore;
        } else if actual[i] != saved[i] {
            return Outcome::Retry;
        }
    }
    result
}

fn select_verified(id: &str, mic: bool, communications: bool, request: &Request) -> bool {
    selected_roles_match(&defaults(), id, mic, communications)
        || (select(id, communications, request).is_ok()
            && selected_roles_match(&defaults(), id, mic, communications))
}

fn restore_verified(ids: &[String; 6], mic: bool, request: &Request) -> Outcome {
    let before = restored_roles(&defaults(), ids, mic);
    if before != Outcome::Retry {
        return before;
    }
    // Read back even after a partial HRESULT failure. Only known roles are written.
    restore(ids, mic, request);
    restored_roles(&defaults(), ids, mic)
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
        !self.profile.device(mic).is_empty()
            || self
                .restore
                .as_ref()
                .is_some_and(|ids| known_roles(ids, mic).next().is_some())
    }
    fn backup<'a>(&self, list: &'a [Endpoint], mic: bool) -> Option<&'a str> {
        // A generic backup must not overwrite an unknown snapshot role.
        if self.profile.device(mic).is_empty()
            && known_roles(self.restore.as_ref()?, mic).count() < 3
        {
            return None;
        }
        resolve_endpoint(list, self.profile.alt(mic), mic)
            .filter(|e| e.active)
            .map(|e| e.id.as_str())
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
#[derive(Debug, PartialEq)]
pub struct PendingSave {
    index: usize,
    mic: bool,
    previous: String,
    id: String,
}
impl PendingSave {
    pub fn apply(self, active: Option<usize>, profiles: &mut [Profile]) {
        if let Some(profile) = profiles.get_mut(self.index) {
            if active == Some(self.index) && profile.device(self.mic) == self.previous {
                profile.set_device(self.mic, self.id);
            }
        }
    }
}

pub struct Router {
    saves: [Option<PendingSave>; 2],
    tx: Sender<(Route, Requests)>,
    rx: Receiver<Event>,
    requests: Requests,
}
impl Router {
    fn new(tx: Sender<(Route, Requests)>, rx: Receiver<Event>) -> Self {
        Self {
            tx,
            rx,
            requests: Default::default(),
            saves: Default::default(),
        }
    }
    pub fn submit(&mut self, route: &Route, reset: [bool; 2]) -> bool {
        for (i, (request, reset)) in self.requests.iter_mut().zip(reset).enumerate() {
            if reset {
                self.saves[i] = None;
                request.cancelled.store(true, Ordering::Release);
                *request = Arc::default();
            }
        }
        self.tx.send((route.clone(), self.requests.clone())).is_ok()
    }
    pub fn submit_pick(
        &mut self,
        route: &Route,
        mic: bool,
        save: Option<(usize, &Profile)>,
    ) -> bool {
        if !self.submit(route, [!mic, mic]) {
            return false;
        }
        self.saves[mic as usize] = save.map(|(index, profile)| PendingSave {
            index,
            mic,
            previous: profile.device(mic).to_owned(),
            id: route.profile.device(mic).to_owned(),
        });
        true
    }
    pub fn next(&mut self) -> Option<(&'static str, bool, Option<PendingSave>)> {
        for (request, msg, error) in self.rx.try_iter() {
            if request.cancelled() {
                continue;
            }
            let Some(i) = self.requests.iter().position(|r| Arc::ptr_eq(r, &request)) else {
                continue;
            };
            // Warnings (including fallback) retire the save intent for this generation.
            let save = self.saves[i]
                .take()
                .filter(|_| !error && request.confirmed.load(Ordering::Acquire));
            return Some((msg, error, save));
        }
        None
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
    backup: Option<String>,
    rollback_failed: bool,
    retries: u32,
    errors: u32,
}
impl Progress {
    // Core Audio writes one role at a time. A failed probe may already have
    // moved Console, so verify the previous backup again before returning.
    fn attempt(
        &mut self,
        result: Outcome,
        backup: Option<&str>,
        mut select_backup: impl FnMut(&str) -> bool,
    ) -> Outcome {
        if result != Outcome::Retry {
            self.backup = None;
            self.rollback_failed = false;
            return result;
        }
        self.retries = self.retries.saturating_add(1);
        if let Some(id) = self.backup.as_deref() {
            if !select_backup(id) {
                if !self.rollback_failed {
                    self.rollback_failed = true;
                    return Outcome::RollbackFailed;
                }
            } else if self.rollback_failed {
                self.rollback_failed = false;
                return Outcome::Backup;
            }
        } else if self.retries == WARN_AFTER {
            if let Some(id) = backup.filter(|id| select_backup(id)) {
                self.backup = Some(id.to_owned());
                return Outcome::Backup;
            }
            return Outcome::Unavailable;
        }
        Outcome::Retry
    }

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
                if !id.is_empty()
                    && endpoint.is_none()
                    && state.backup.is_some()
                    && !state.rollback_failed
                {
                    continue;
                }
                let result = if id.is_empty() {
                    restore_verified(route.restore.as_ref().unwrap(), mic, request)
                } else if endpoint
                    .is_some_and(|e| select_verified(&e.id, mic, route.communications, request))
                {
                    Outcome::Confirmed
                } else {
                    Outcome::Retry
                };
                if request.cancelled() {
                    continue;
                }
                let backup = endpoints
                    .as_ref()
                    .ok()
                    .and_then(|list| route.backup(list, mic));
                let result = state.attempt(result, backup, |alt| {
                    select_verified(alt, mic, route.communications, request)
                });
                if request.cancelled() {
                    continue;
                }
                match result {
                    Outcome::Confirmed => {
                        if let Some(e) = endpoint.filter(|_| !mic) {
                            if let Some(v) = route
                                .profile
                                .volume
                                .or_else(|| route.volumes.get(&e.id).copied())
                            {
                                fade(&e.id, v, route.smooth, request.clone())
                            }
                        }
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
                    }
                    Outcome::PartialRestore => {
                        // Known roles are done. Do not retry them over a manual change.
                        state.applied = Some(String::new());
                        log(&format!("WARN incomplete audio snapshot mic={mic}"));
                        notify(
                            if mic {
                                "Микрофон восстановлен частично: не все исходные роли известны"
                            } else {
                                "Аудиовыход восстановлен частично: не все исходные роли известны"
                            },
                            true,
                        );
                    }
                    Outcome::Retry => {}
                    Outcome::RollbackFailed => {
                        log(&format!(
                            "WARN incomplete audio route mic={mic} rollback failed"
                        ));
                        notify(
                            if mic {
                                "Не удалось вернуть все роли запасного микрофона"
                            } else {
                                "Не удалось вернуть все роли запасного аудиовыхода"
                            },
                            true,
                        );
                    }
                    Outcome::Backup => {
                        log(&format!("WARN route unavailable mic={mic} fallback=true"));
                        notify(
                            if mic {
                                "Включён запасной микрофон"
                            } else {
                                "Включён запасной аудиовыход"
                            },
                            true,
                        );
                    }
                    Outcome::Unavailable => {
                        log(&format!("WARN route unavailable mic={mic} fallback=false"));
                        notify(
                            if id.is_empty() || endpoint.is_some() {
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
    Router::new(tx, events)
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
    fn restoration_distinguishes_unknown_roles_from_full_confirmation() {
        let saved = ["pc", "pc", "chat", "mic", "mic", ""].map(str::to_owned);
        let mut actual = saved.clone();
        actual[5] = "other".into();
        assert_eq!(
            restored_roles(&actual, &saved, true),
            Outcome::PartialRestore
        );
        actual[0] = "tv".into();
        assert_eq!(restored_roles(&actual, &saved, false), Outcome::Retry);
        actual[0] = "pc".into();
        assert_eq!(restored_roles(&actual, &saved, false), Outcome::Confirmed);
        actual[3] = String::new();
        assert_eq!(restored_roles(&actual, &saved, true), Outcome::Retry);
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
        let mut router = Router::new(tx, rx);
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
        assert_eq!(router.next(), Some(("mic", false, None)));
        assert!(router.submit(&route, [true, true]));
        assert!(second.iter().all(|r| r.cancelled()));
        events.send((second[1].clone(), "late", true)).unwrap();
        assert_eq!(router.next(), None);
    }

    #[test]
    fn repeated_home_preserves_only_unfinished_restore_roles() {
        let (tx, _commands) = channel();
        let (_events, rx) = channel();
        let router = Router::new(tx, rx);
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

    #[test]
    fn failed_primary_probe_rolls_console_back_and_reports_failed_rollback() {
        let mut state = Progress::default();
        let mut roles = ["pc", "pc", "chat", "", "", ""].map(str::to_owned);
        let mut probe = |allow_rollback: bool| {
            // Console succeeds, Multimedia rejects the primary endpoint.
            roles[0] = "main".into();
            assert!(!selected_roles_match(&roles, "main", false, false));
            let result = state.attempt(Outcome::Retry, Some("Backup"), |id| {
                if allow_rollback {
                    roles[0] = id.into();
                    roles[1] = id.into();
                }
                selected_roles_match(&roles, id, false, false)
            });
            assert_eq!(roles[2], "chat");
            (result, selected_roles_match(&roles, "Backup", false, false))
        };
        for _ in 1..WARN_AFTER {
            assert_eq!(probe(true), (Outcome::Retry, false));
        }
        assert_eq!(probe(true), (Outcome::Backup, true));
        assert_eq!(probe(true), (Outcome::Retry, true));
        assert_eq!(probe(false), (Outcome::RollbackFailed, false));
        assert_eq!(probe(true), (Outcome::Backup, true));
        assert_eq!(
            state.attempt(Outcome::Confirmed, None, |_| panic!()),
            Outcome::Confirmed
        );
        assert!(state.backup.is_none());
    }

    #[test]
    fn menu_save_requires_current_confirmed_choice_and_is_consumed_once() {
        let (tx, commands) = channel();
        let (events, rx) = channel();
        let mut router = Router::new(tx, rx);
        let mut route = Route::default();
        route.profile.output = "new".into();
        let mut profiles = [Profile::default()];
        profiles[0].output = "old".into();
        let pick = |router: &mut Router, save: bool, profile: &Profile| {
            assert!(router.submit_pick(&route, false, save.then_some((0, profile))));
            commands.recv().unwrap().1[0].clone()
        };
        for output in ["old", "new"] {
            let unconfirmed = pick(&mut router, true, &profiles[0]);
            let roles = [output, "old", "chat", "", "", ""].map(str::to_owned);
            unconfirmed.confirmed.store(
                selected_roles_match(&roles, "new", false, false),
                Ordering::Release,
            );
            events.send((unconfirmed, "unverified", false)).unwrap();
            assert!(router.next().unwrap().2.is_none());
        }
        let failed = pick(&mut router, true, &profiles[0]);
        assert_eq!(profiles[0].output, "old");
        events.send((failed.clone(), "fallback", true)).unwrap();
        assert!(router.next().unwrap().2.is_none());
        failed.confirmed.store(true, Ordering::Release);
        events.send((failed, "late", false)).unwrap();
        assert!(router.next().unwrap().2.is_none());

        let stale = pick(&mut router, true, &profiles[0]);
        stale.confirmed.store(true, Ordering::Release);
        events.send((stale, "stale", false)).unwrap();
        let temporary = pick(&mut router, false, &profiles[0]);
        temporary.confirmed.store(true, Ordering::Release);
        events.send((temporary, "temporary", false)).unwrap();
        assert_eq!(router.next(), Some(("temporary", false, None)));

        let current = pick(&mut router, true, &profiles[0]);
        assert!(router.next().is_none());
        assert_eq!(profiles[0].output, "old");
        current.confirmed.store(true, Ordering::Release);
        events.send((current.clone(), "confirmed", false)).unwrap();
        router
            .next()
            .unwrap()
            .2
            .unwrap()
            .apply(Some(0), &mut profiles);
        assert_eq!(profiles[0].output, "new");
        events.send((current, "reconnected", false)).unwrap();
        assert!(router.next().unwrap().2.is_none());
    }

    #[test]
    fn missing_communications_stays_unknown_and_cannot_confirm_restore() {
        let saved = ["pc", "pc", "", "mic", "mic", "call"].map(str::to_owned);
        let mut actual = ["tv", "tv", "tv", "mic", "mic", "call"].map(str::to_owned);
        for (r, id) in known_roles(&saved, false) {
            actual[r].clone_from(id);
        }
        assert_eq!(actual[2], "tv");
        let mut state = Progress::default();
        let result = state.attempt(restored_roles(&actual, &saved, false), None, |_| panic!());
        assert_eq!(result, Outcome::PartialRestore);
        let (tx, _commands) = channel();
        let (_events, rx) = channel();
        let router = Router::new(tx, rx);
        router.requests[1].confirmed.store(true, Ordering::Release);
        let mut route = Route {
            restore: Some(saved),
            ..Default::default()
        };
        route.profile.output_alt = "alt".into();
        assert_eq!(route.backup(&[ep("alt", false, true)], false), None);
        assert_eq!(
            router.pending_restore(&route).unwrap(),
            ["pc", "pc", "", "", "", ""]
        );
    }
}
