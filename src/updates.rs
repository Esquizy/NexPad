use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs,
    io::{self, Read, Write},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::Receiver,
        Arc,
    },
};
use windows_sys::Win32::Networking::WinHttp::*;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const DATA_ROOT_MINIMUM: Version = Version::new(0, 2, 4);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Main,
    Dev,
    Test,
}

impl Channel {
    pub const ALL: [Self; 3] = [Self::Main, Self::Dev, Self::Test];

    pub fn label(self) -> &'static str {
        match self {
            Self::Main => "Стабильная",
            Self::Dev => "Предрелизная",
            Self::Test => "Экспериментальная",
        }
    }

    pub fn installed() -> Self {
        match env!("NP_CHANNEL") {
            "dev" => Self::Dev,
            "test" => Self::Test,
            _ => Self::Main,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Public,
    Experimental,
}

impl Source {
    pub const ALL: [Self; 2] = [Self::Public, Self::Experimental];

    pub fn for_channel(channel: Channel) -> Self {
        match channel {
            Channel::Main | Channel::Dev => Self::Public,
            Channel::Test => Self::Experimental,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Public => 0,
            Self::Experimental => 1,
        }
    }

    pub fn repository(self) -> &'static str {
        match self {
            Self::Public => "Esquizy/NexPad",
            Self::Experimental => "Esquizy/NexPad-Test",
        }
    }

    fn accepts(self, channel: Channel) -> bool {
        self == Self::for_channel(channel)
    }
}

pub fn installed_version() -> Version {
    let mut version = Version::parse(VERSION).unwrap();
    let prefix = match Channel::installed() {
        Channel::Main => return version,
        Channel::Dev => "dev",
        Channel::Test => "test",
    };
    version.pre = semver::Prerelease::new(&format!("{prefix}.{}", env!("NP_BUILD"))).unwrap();
    version
}
#[test]
fn experimental_ci_version_matches_the_installed_version() {
    if let Ok(expected) = std::env::var("NEXPAD_EXPECTED_TEST_VERSION") {
        assert_eq!(Channel::installed(), Channel::Test);
        assert_eq!(installed_version().to_string(), expected);
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Release {
    pub tag_name: String,
    pub prerelease: bool,
    pub draft: bool,
    pub published_at: Option<String>,
    pub body: Option<String>,
    assets: Vec<Asset>,
    #[serde(skip)]
    pub source: Source,
}
#[derive(Deserialize, Clone, Debug)]
struct Asset {
    name: String,
    digest: Option<String>,
    size: u64,
    browser_download_url: String,
}
impl Release {
    fn version(&self) -> Option<Version> {
        let v = Version::parse(self.tag_name.strip_prefix('v')?).ok()?;
        if !v.build.is_empty() || self.prerelease != (!v.pre.is_empty()) || self.draft {
            return None;
        }
        Some(v)
    }
    pub fn channel(&self) -> Option<Channel> {
        let version = self.version()?;
        if version.pre.is_empty() {
            return Some(Channel::Main);
        }
        let (prefix, number) = version.pre.as_str().split_once('.')?;
        number.parse::<u64>().ok()?;
        if !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        match prefix {
            "dev" => Some(Channel::Dev),
            "test" => Some(Channel::Test),
            _ => None,
        }
    }

    pub fn compatible(&self) -> bool {
        self.version().is_some_and(|v| {
            (v.major, v.minor, v.patch)
                >= (
                    DATA_ROOT_MINIMUM.major,
                    DATA_ROOT_MINIMUM.minor,
                    DATA_ROOT_MINIMUM.patch,
                )
        })
    }

    pub fn older(&self) -> bool {
        self.version().is_some_and(|v| v < installed_version())
    }

    pub fn available(&self, channel: Channel) -> bool {
        self.available_from(channel, Channel::installed(), &installed_version())
    }

    fn available_from(&self, channel: Channel, installed: Channel, current: &Version) -> bool {
        self.channel() == Some(channel)
            && self.source.accepts(channel)
            && self.compatible()
            && self.asset().is_ok()
            && self
                .version()
                .is_some_and(|v| &v > current || (channel != installed && &v < current))
    }

    fn can_install(
        &self,
        channel: Channel,
        installed: Channel,
        current: &Version,
        allow_downgrade: bool,
    ) -> bool {
        self.available_from(channel, installed, current)
            && (allow_downgrade || self.version().is_some_and(|v| &v > current))
    }

    pub fn has_verified_asset(&self) -> bool {
        self.asset().is_ok()
    }

    fn asset(&self) -> Result<&Asset, String> {
        if !self
            .channel()
            .is_some_and(|channel| self.source.accepts(channel))
        {
            return Err("Выпуск не соответствует источнику обновлений".into());
        }
        let url = format!(
            "https://github.com/{}/releases/download/{}/NexPad.exe",
            self.source.repository(),
            self.tag_name
        );
        self.assets
            .iter()
            .find(|a| {
                a.name == "NexPad.exe"
                    && a.browser_download_url == url
                    && (100000..=100_000_000).contains(&a.size)
                    && a.digest.as_ref().is_some_and(|s| {
                        s.strip_prefix("sha256:").is_some_and(|hex| {
                            hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
                        })
                    })
            })
            .ok_or_else(|| "Нет проверяемого EXE в выпуске".into())
    }
}
pub fn install_candidate(releases: &[Release], channel: Channel) -> Option<&Release> {
    match channel {
        Channel::Test => releases
            .iter()
            .find(|release| {
                release.source == Source::Experimental && release.channel() == Some(channel)
            })
            .filter(|release| release.available(channel)),
        _ => releases.iter().find(|release| release.available(channel)),
    }
}

struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Result<Self, String> {
        if h.is_null() {
            Err("Не удалось подключиться к GitHub".into())
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Redirects {
    System,
    Block,
    GitHubAsset,
}

fn asset_redirect(location: &str) -> Option<(&str, &str)> {
    if !location
        .bytes()
        .all(|b| b.is_ascii_graphic() && b != b'\\' && b != b'#')
    {
        return None;
    }
    let rest = location.strip_prefix("https://")?;
    let (host, _) = rest.split_once('/')?;
    match host {
        "release-assets.githubusercontent.com" | "objects.githubusercontent.com" => {
            Some((host, &rest[host.len()..]))
        }
        _ => None,
    }
}

fn download(
    host: &str,
    path: &str,
    limit: usize,
    progress: &AtomicU32,
    redirects: Redirects,
) -> Result<Vec<u8>, String> {
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w("NexPad/Windows").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 6000, 8000, 10000, 20000);
        let connect = Handle::new(WinHttpConnect(session.0, w(host).as_ptr(), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            connect.0,
            w("GET").as_ptr(),
            w(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if redirects != Redirects::System {
            let disable = WINHTTP_DISABLE_REDIRECTS;
            if WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disable as *const u32).cast(),
                size_of::<u32>() as u32,
            ) == 0
            {
                return Err("Не удалось ограничить переадресацию GitHub".into());
            }
        }
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err("GitHub недоступен. Проверьте подключение.".into());
        }
        let mut status = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            null_mut(),
        );
        if status == 302 && redirects == Redirects::GitHubAsset {
            let mut location = [0u16; 8192];
            let mut bytes = size_of_val(&location) as u32;
            if WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                location.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            ) == 0
            {
                return Err("GitHub не прислал адрес файла".into());
            }
            let len = location
                .iter()
                .position(|&n| n == 0)
                .unwrap_or(location.len());
            let location = String::from_utf16(&location[..len])
                .map_err(|_| "Некорректный адрес файла GitHub")?;
            let (host, path) =
                asset_redirect(&location).ok_or("Недопустимый адрес файла GitHub")?;
            return download(host, path, limit, progress, Redirects::Block);
        }
        if status == 404 && host == "api.github.com" && redirects == Redirects::Block {
            return Err("Репозиторий экспериментальных выпусков недоступен".into());
        }
        if status != 200 {
            return Err(format!("Ответ GitHub: {status}"));
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 65536];
        loop {
            let mut n = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as _, &mut n) == 0 {
                return Err("Загрузка прервана".into());
            }
            if n == 0 {
                break;
            }
            if data.len() + n as usize > limit {
                return Err("Превышен размер файла".into());
            }
            data.extend_from_slice(&buf[..n as usize]);
            progress.store((data.len() * 100 / limit) as _, Ordering::Relaxed)
        }
        Ok(data)
    }
}
fn parse_releases(source: Source, bytes: &[u8]) -> Result<Vec<Release>, String> {
    let mut releases: Vec<Release> =
        serde_json::from_slice(bytes).map_err(|_| "Неизвестный ответ GitHub".to_string())?;
    releases.retain(|release| {
        release
            .channel()
            .is_some_and(|channel| source.accepts(channel))
    });
    for release in &mut releases {
        release.source = source;
    }
    releases.sort_by_key(|release| std::cmp::Reverse(release.version()));
    Ok(releases)
}

pub fn check(source: Source) -> Receiver<Result<Vec<Release>, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let redirects = match source {
            Source::Public => Redirects::System,
            Source::Experimental => Redirects::Block,
        };
        let result = download(
            "api.github.com",
            &format!("/repos/{}/releases?per_page=30", source.repository()),
            2_000_000,
            &AtomicU32::new(0),
            redirects,
        )
        .and_then(|bytes| parse_releases(source, &bytes));
        let _ = tx.send(result);
    });
    rx
}
pub fn install(
    release: Release,
    channel: Channel,
    allow_downgrade: bool,
    keep_backup: bool,
    progress: Arc<AtomicU32>,
) -> Receiver<Result<(), String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(replace(
            &release,
            channel,
            allow_downgrade,
            keep_backup,
            &progress,
        ));
    });
    rx
}
fn verify_download(asset: &Asset, data: &[u8]) -> Result<(), String> {
    if data.len() != asset.size as usize {
        return Err("Размер файла обновления не совпадает".into());
    }
    let digest = format!("sha256:{:x}", Sha256::digest(data));
    if !asset
        .digest
        .as_ref()
        .is_some_and(|expected| expected.eq_ignore_ascii_case(&digest))
    {
        return Err("Проверка SHA-256 не пройдена".into());
    }
    if !data.starts_with(b"MZ") {
        return Err("Загруженный файл не является EXE".into());
    }
    Ok(())
}

fn replace(
    r: &Release,
    channel: Channel,
    allow_downgrade: bool,
    keep_backup: bool,
    progress: &AtomicU32,
) -> Result<(), String> {
    if !r.can_install(
        channel,
        Channel::installed(),
        &installed_version(),
        allow_downgrade,
    ) {
        return Err("Проверьте канал и версию".into());
    }
    if r.version()
        .is_none_or(|v| (v.major, v.minor, v.patch) < (0, 2, 8))
    {
        return Err("Эта сборка слишком стара для безопасной замены. Скачайте её из выпуска GitHub для ручной установки.".into());
    }
    let asset = r.asset()?;
    let data = download(
        "github.com",
        asset
            .browser_download_url
            .strip_prefix("https://github.com")
            .unwrap(),
        asset.size as _,
        progress,
        match r.source {
            Source::Public => Redirects::System,
            Source::Experimental => Redirects::GitHubAsset,
        },
    )?;
    verify_download(asset, &data)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = exe.parent().ok_or("Не найдена папка NexPad")?;
    let _root = crate::ownership::pin_directory(root).map_err(|e| e.to_string())?;
    let original = crate::ownership::update_file_id(&exe).map_err(|e| e.to_string())?;
    let track_program = crate::storage::can_claim(&exe);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let tmp = exe.with_extension(format!("{stamp}.part"));
    let backup = exe.with_extension(format!("{stamp}.update-old"));
    if r.older() {
        let profiles = crate::file("profiles.json");
        let copy = profiles.with_extension(format!("{stamp}.before-downgrade.json"));
        crate::storage::copy_new(&profiles, &copy)
            .map_err(|e| format!("Не удалось сохранить копию профилей. {e}"))?;
        let _ = crate::storage::record(&copy, "settings");
    }
    let mut stage = fs::File::create_new(&tmp).map_err(|_| "Не удалось создать файл обновления")?;
    let written = stage.write_all(&data).and_then(|_| stage.sync_all());
    drop(stage);
    let stage_id = crate::ownership::update_file_id(&tmp).map_err(|e| e.to_string())?;
    let pending = Pending {
        stamp,
        original,
        replacement: stage_id,
        replacement_digest: Sha256::digest(&data).into(),
        keep_backup,
        track_program,
    };
    let marker = pending_path(&exe);
    let mut marker_id = None;
    let result = written.map_err(|e| e.to_string()).and_then(|()| {
        let bytes = serde_json::to_vec(&pending).map_err(|e| e.to_string())?;
        crate::ownership::write_new(&marker, &bytes).map_err(|e| e.to_string())?;
        marker_id = Some(crate::ownership::update_file_id(&marker).map_err(|e| e.to_string())?);
        swap_executable(&exe, &tmp, &backup, || restart_updated(&exe))
    });
    if result.is_err() {
        if let Some(id) = marker_id {
            if crate::ownership::update_file_id(&exe).is_ok_and(|id| id.same_file(original)) {
                let _ = crate::ownership::remove_identified(&marker, id);
            }
            if crate::shell::remove_registered_for(&exe).is_err() {
                crate::log("WARN failed to disable NexPad autostart after update failure");
            }
        }
        if let Ok(actual) = crate::ownership::update_file_id(&tmp) {
            if actual.same_file(stage_id) {
                let _ = crate::ownership::remove_identified(&tmp, actual);
            }
        }
    }
    result
}
#[derive(Deserialize, Serialize)]
struct Pending {
    stamp: u128,
    original: crate::ownership::FileId,
    replacement: crate::ownership::FileId,
    replacement_digest: [u8; 32],
    keep_backup: bool,
    track_program: bool,
}

impl Pending {
    fn previous(&self, exe: &std::path::Path) -> std::path::PathBuf {
        exe.with_extension(format!("{}.update-old", self.stamp))
    }
    fn saved(&self, exe: &std::path::Path) -> std::path::PathBuf {
        exe.with_file_name(format!("NexPad.{}.bak", self.stamp))
    }
}

fn pending_path(exe: &std::path::Path) -> std::path::PathBuf {
    exe.with_extension("update.json")
}

fn load_pending(exe: &std::path::Path) -> io::Result<(Pending, crate::ownership::FileId)> {
    let marker = pending_path(exe);
    let (bytes, id) = crate::ownership::read_update_marker(&marker)?;
    Ok((serde_json::from_slice(&bytes)?, id))
}

fn restart_updated(exe: &std::path::Path) -> io::Result<()> {
    use std::{
        process::{Command, Stdio},
        sync::mpsc,
        time::Duration,
    };

    let mut child = Command::new(exe)
        .args(["--updated", "--confirm-update"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut output = child.stdout.take().unwrap();
    let mut input = child.stdin.take().unwrap();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut ready = [0];
        let result = output.read_exact(&mut ready).map(|_| ready == [1]);
        let _ = send.send(result);
    });
    let accepted = matches!(receive.recv_timeout(Duration::from_secs(8)), Ok(Ok(true)));
    if accepted && input.write_all(&[1]).is_ok() {
        return Ok(());
    }
    drop(input);
    let _ = child.kill();
    child.wait()?;
    Err(io::Error::other(
        "Новая сборка не подтвердила запуск обновления",
    ))
}

pub fn confirm_handoff() -> io::Result<()> {
    confirm_handoff_at(
        &std::env::current_exe()?,
        io::stdin().lock(),
        io::stdout().lock(),
    )
}

fn confirm_handoff_at(
    exe: &std::path::Path,
    mut input: impl Read,
    mut output: impl Write,
) -> io::Result<()> {
    let (pending, _) = load_pending(exe)?;
    if !crate::ownership::matches_update_image(
        exe,
        pending.replacement,
        pending.replacement_digest,
    )? || crate::ownership::update_file_id(&pending.previous(exe))? != pending.original
    {
        return Err(io::Error::other("Файлы обновления изменились"));
    }

    output.write_all(&[1])?;
    output.flush()?;
    let mut proceed = [0];
    input.read_exact(&mut proceed)?;
    if proceed == [1] {
        Ok(())
    } else {
        Err(io::Error::other("Обновление отменено"))
    }
}

pub fn finish_pending() -> io::Result<()> {
    finish_pending_at(&std::env::current_exe()?)
}

pub fn cleanup_pending() -> bool {
    std::env::current_exe().is_ok_and(|exe| pending_path(&exe).exists())
}

fn finish_pending_at(exe: &std::path::Path) -> io::Result<()> {
    use crate::ownership as owned;
    let (pending, marker) = match load_pending(exe) {
        Ok(value) => value,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let current = owned::update_file_id(exe)?;
    let backup = pending.previous(exe);
    if current.same_file(pending.original) && !backup.exists() {
        let stage = exe.with_extension(format!("{}.part", pending.stamp));
        match owned::remove_identified(&stage, pending.replacement) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        return owned::remove_identified(&pending_path(exe), marker);
    }
    if !owned::matches_update_image(exe, pending.replacement, pending.replacement_digest)? {
        return Err(io::Error::other(
            "Текущая сборка не совпадает с файлом обновления",
        ));
    }
    match owned::update_file_id(&backup) {
        Ok(id) if id == pending.original => {
            if pending.keep_backup {
                owned::retain_update_copy(&backup, pending.original, &pending.saved(exe))?;
            }
            owned::remove_identified(&backup, pending.original)?;
        }
        Ok(_) => return Err(io::Error::other("Временная копия обновления была заменена")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if pending.track_program {
        crate::storage::record(exe, "program")?;
    }
    owned::remove_identified(&pending_path(exe), marker)
}

fn swap_executable(
    exe: &std::path::Path,
    stage: &std::path::Path,
    backup: &std::path::Path,
    restart: impl FnOnce() -> std::io::Result<()>,
) -> Result<(), String> {
    if backup.exists() {
        return Err("Резервная копия приложения уже существует".into());
    }
    fs::rename(exe, backup).map_err(|e| e.to_string())?;
    let update = fs::rename(stage, exe).and_then(|()| {
        if let Err(error) = restart() {
            fs::rename(exe, stage).map_err(|e| {
                std::io::Error::other(format!(
                    "Ошибка запуска: {error}. Ошибка перемещения нового EXE: {e}"
                ))
            })?;
            return Err(error);
        }
        Ok(())
    });
    if let Err(error) = update {
        return match fs::rename(backup, exe) {
            Ok(()) => Err(format!("Восстановлена предыдущая версия. {error}")),
            Err(restore) => Err(format!(
                "Не удалось восстановить EXE. Резервная копия находится в {}. {error}. {restore}",
                backup.display()
            )),
        };
    }
    Ok(())
}

#[test]
fn update_cleanup_retries_locks_and_verifies_identity() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = std::env::temp_dir().join(crate::ownership::new_id().unwrap());
    fs::create_dir(&root).unwrap();
    let exe = root.join("NexPad.exe");
    let previous = exe.with_extension("1.update-old");
    let unrelated = root.join("NexPad.99.bak");
    let profiles = root.join("profiles.json");
    let journal = root.join("NexPad.log");
    fs::write(&profiles, b"preserve profiles").unwrap();
    fs::write(&journal, b"preserve journal").unwrap();
    fs::write(&exe, b"new").unwrap();
    fs::write(&previous, b"old").unwrap();
    fs::write(&unrelated, b"unrelated").unwrap();
    let pending = Pending {
        stamp: 1,
        original: crate::ownership::update_file_id(&previous).unwrap(),
        replacement: crate::ownership::update_file_id(&exe).unwrap(),
        replacement_digest: Sha256::digest(fs::read(&exe).unwrap()).into(),
        keep_backup: false,
        track_program: false,
    };
    fs::write(pending_path(&exe), serde_json::to_vec(&pending).unwrap()).unwrap();
    let mut answered = Vec::new();
    assert!(confirm_handoff_at(&exe, &[0][..], &mut answered).is_err());
    assert_eq!(answered, [1]);
    answered.clear();
    confirm_handoff_at(&exe, &[1][..], &mut answered).unwrap();
    assert_eq!(answered, [1]);

    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&previous)
        .unwrap();
    assert!(finish_pending_at(&exe).is_err());
    assert!(previous.exists());
    assert!(pending_path(&exe).exists());
    drop(lock);
    let renamed = root.join("test-original");
    fs::rename(&previous, &renamed).unwrap();
    fs::write(&previous, b"foreign").unwrap();
    assert!(finish_pending_at(&exe).is_err());
    assert_eq!(fs::read(&previous).unwrap(), b"foreign");
    fs::remove_file(&previous).unwrap();
    fs::rename(&renamed, &previous).unwrap();
    finish_pending_at(&exe).unwrap();
    assert!(!previous.exists());
    assert!(!pending_path(&exe).exists());
    assert_eq!(fs::read(&exe).unwrap(), b"new");
    assert_eq!(fs::read(&unrelated).unwrap(), b"unrelated");
    assert_eq!(fs::read(&profiles).unwrap(), b"preserve profiles");
    assert_eq!(fs::read(&journal).unwrap(), b"preserve journal");
    fs::remove_file(profiles).unwrap();
    fs::remove_file(journal).unwrap();
    fs::remove_file(unrelated).unwrap();
    fs::remove_file(exe).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn updater_process_fixture() {
    if std::env::var_os("NEXPAD_UPDATER_MAPPED_FIXTURE").is_some() {
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}

#[test]
fn update_restarts_canonical_path_and_cleans_running_image_after_exit() {
    use std::process::{Command, Stdio};
    let root = std::env::temp_dir().join(crate::ownership::new_id().unwrap());
    fs::create_dir(&root).unwrap();
    let exe = root.join("NexPad.exe");
    let stage = exe.with_extension("1.part");
    let previous = exe.with_extension("1.update-old");
    let image = std::env::current_exe().unwrap();
    fs::copy(&image, &exe).unwrap();
    fs::copy(&image, &stage).unwrap();
    let pending = Pending {
        stamp: 1,
        original: crate::ownership::update_file_id(&exe).unwrap(),
        replacement: crate::ownership::update_file_id(&stage).unwrap(),
        replacement_digest: Sha256::digest(fs::read(&stage).unwrap()).into(),
        keep_backup: false,
        track_program: false,
    };
    fs::write(pending_path(&exe), serde_json::to_vec(&pending).unwrap()).unwrap();
    let mut previous_process = Command::new(&exe)
        .args(["--exact", "updates::updater_process_fixture"])
        .env("NEXPAD_UPDATER_MAPPED_FIXTURE", "1")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let result = swap_executable(&exe, &stage, &previous, || {
        let status = Command::new(&exe)
            .args(["--exact", "updates::updater_process_fixture"])
            .stdout(Stdio::null())
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("fixture did not start"))
        }
    });
    let _ = previous_process.kill();
    let _ = previous_process.wait();
    result.unwrap();
    finish_pending_at(&exe).unwrap();
    assert!(crate::ownership::matches_update_image(
        &exe,
        pending.replacement,
        pending.replacement_digest
    )
    .unwrap());
    assert!(!previous.exists());
    assert!(!pending_path(&exe).exists());
    fs::remove_file(exe).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn failed_restart_restores_previous_executable() {
    let path = std::env::temp_dir().join(format!(
        "nexpad-update-swap-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    let exe = path.join("fixture.exe");
    let stage = path.join("fixture.part");
    let backup = path.join("fixture.bak");
    fs::write(&exe, b"old").unwrap();
    fs::write(&stage, b"new").unwrap();
    let observed = swap_executable(&exe, &stage, &backup, || {
        assert_eq!(fs::read(&exe)?, b"new");
        Err(std::io::Error::other("synthetic start failure"))
    });
    assert!(observed.is_err());
    assert_eq!(fs::read(&exe).unwrap(), b"old");
    assert_eq!(fs::read(&stage).unwrap(), b"new");
    assert!(!backup.exists());
    swap_executable(&exe, &stage, &backup, || Ok(())).unwrap();
    assert_eq!(fs::read(&exe).unwrap(), b"new");
    assert_eq!(fs::read(&backup).unwrap(), b"old");
    fs::remove_file(exe).unwrap();
    fs::remove_file(backup).unwrap();
    fs::remove_dir(path).unwrap();
}

#[test]
fn rejects_other_asset() {
    let a = Release {
        tag_name: "v999.0.0-dev.42".into(),
        prerelease: true,
        draft: false,
        published_at: None,
        body: None,
        source: Source::Public,
        assets: vec![Asset {
            name: "NexPad.exe".into(),
            size: 8000000,
            digest: Some(format!("sha256:{}", "a".repeat(64))),
            browser_download_url: "https://example.com/NexPad.exe".into(),
        }],
    };
    assert!(!a.available(Channel::Main));
    assert_eq!(a.channel(), Some(Channel::Dev));
    assert!(!a.available(Channel::Dev));
    let mut older = a.clone();
    older.tag_name = "v0.2.3".into();
    older.prerelease = false;
    assert!(!older.compatible());
    assert!(!older.available(Channel::Main));
    older.prerelease = true;
    older.tag_name = "v0.2.4-test.4".into();
    assert_eq!(older.channel(), Some(Channel::Test));
    assert!(!older.available(Channel::Test));
    older.tag_name = "v0.2.4-rc.4".into();
    assert_eq!(older.channel(), None);
    assert!(a.asset().is_err());
}
#[cfg(test)]
fn release_fixture(tag: &str, repo: &str) -> serde_json::Value {
    serde_json::json!({
        "tag_name": tag,
        "prerelease": tag.contains('-'),
        "draft": false,
        "published_at": "2027-01-03T00:00:00Z",
        "body": "Сведения о выпуске",
        "source": "Public",
        "assets": [{
            "name": "NexPad.exe",
            "size": 8_000_000,
            "digest": format!("sha256:{}", "a".repeat(64)),
            "browser_download_url": format!("https://github.com/{repo}/releases/download/{tag}/NexPad.exe")
        }]
    })
}

#[cfg(test)]
fn mock_feed(source: Source, releases: &[serde_json::Value]) -> Vec<Release> {
    parse_releases(source, &serde_json::to_vec(releases).unwrap()).unwrap()
}

#[test]
fn repositories_keep_channels_and_release_notes_separate() {
    use Channel::*;
    let public = Source::Public.repository();
    let experimental = Source::Experimental.repository();
    assert_eq!(public, "Esquizy/NexPad");
    assert_eq!(experimental, "Esquizy/NexPad-Test");
    let mut draft = release_fixture("v0.2.4-test.11", experimental);
    draft["draft"] = true.into();
    let input = [
        release_fixture("v0.2.4-test.2", experimental),
        release_fixture("v0.2.4-dev.3", public),
        release_fixture("v0.2.4", public),
        release_fixture("v0.2.4-test.10", experimental),
        release_fixture("v0.2.4-rc.12", experimental),
        release_fixture("v0.2.4-test.4.extra", experimental),
        release_fixture("v0.2.4-test.04", experimental),
        draft,
    ];
    let public = mock_feed(Source::Public, &input);
    assert_eq!(
        public.iter().map(Release::channel).collect::<Vec<_>>(),
        [Some(Main), Some(Dev)]
    );
    let experimental = mock_feed(Source::Experimental, &input);
    assert_eq!(
        experimental
            .iter()
            .map(|r| r.tag_name.as_str())
            .collect::<Vec<_>>(),
        ["v0.2.4-test.10", "v0.2.4-test.2"]
    );
    assert_eq!(experimental[0].source, Source::Experimental);
    assert_eq!(experimental[0].body.as_deref(), Some("Сведения о выпуске"));
    assert_eq!(
        experimental[0].published_at.as_deref(),
        Some("2027-01-03T00:00:00Z")
    );
    assert!(parse_releases(Source::Experimental, b"[]")
        .unwrap()
        .is_empty());
    assert!(parse_releases(Source::Experimental, br#"{"message":"Not Found"}"#).is_err());
}

#[test]
fn experimental_requires_exact_release_asset_metadata() {
    let source = Source::Experimental;
    let valid = release_fixture("v0.2.4-test.8", source.repository());
    assert!(mock_feed(source, &[valid.clone()])[0].has_verified_asset());
    for (field, value) in [
        ("name", "NexPad_Setup.exe".into()),
        ("size", 0.into()),
        ("size", 100_000_001.into()),
        ("digest", serde_json::Value::Null),
        ("digest", "sha256:1234".into()),
        ("digest", format!("sha256:{}", "z".repeat(64)).into()),
        (
            "browser_download_url",
            "https://github.com/Esquizy/NexPad/releases/download/v0.2.4-test.8/NexPad.exe".into(),
        ),
        (
            "browser_download_url",
            "https://github.com/other/NexPad-Test/releases/download/v0.2.4-test.8/NexPad.exe"
                .into(),
        ),
        (
            "browser_download_url",
            "https://github.com/Esquizy/NexPad-Test/releases/download/v0.2.4-test.9/NexPad.exe"
                .into(),
        ),
    ] {
        let mut invalid = valid.clone();
        invalid["assets"][0][field] = value;
        assert!(
            !mock_feed(source, &[invalid])[0].has_verified_asset(),
            "{field}"
        );
    }
}

#[test]
fn version_gate_covers_v024_migration_experimental_updates_and_channel_changes() {
    use Channel::*;
    let release = |channel, tag| {
        let source = Source::for_channel(channel);
        mock_feed(source, &[release_fixture(tag, source.repository())]).remove(0)
    };
    let stable = release(Main, "v0.2.4");
    let preview = release(Dev, "v0.2.4-dev.8");
    let experimental = release(Test, "v0.2.4-test.9");
    let old = release(Main, "v0.2.3");
    let stable_v024 = Version::parse("0.2.4").unwrap();
    let test_v024 = Version::parse("0.2.4-test.6").unwrap();
    assert_eq!(Channel::default(), Main);
    assert!(experimental.available_from(Test, Test, &test_v024));
    assert!(!experimental.available_from(Dev, Dev, &test_v024));
    assert!(!experimental.available_from(Test, Test, &Version::parse("0.2.4-test.9").unwrap()));
    assert!(!experimental.available_from(Test, Test, &Version::parse("0.2.4-test.10").unwrap()));
    assert!(experimental.available_from(Test, Main, &stable_v024));
    assert!(stable.available_from(Main, Test, &test_v024));
    assert!(preview.available_from(Dev, Test, &test_v024));
    assert!(!old.available_from(Main, Test, &test_v024));
}

#[test]
fn stable_bootstrap_to_experimental_requires_explicit_downgrade() {
    use Channel::*;
    let v024 = Version::new(0, 2, 4);
    let v025 = Version::new(0, 2, 5);
    let public = Source::Public;
    let experimental = Source::Experimental;
    let stable = release_fixture("v0.2.5", public.repository());
    let preview = release_fixture("v0.2.5-dev.42", public.repository());
    let test = release_fixture("v0.2.4-test.25", experimental.repository());
    let input = [stable, preview, test];
    let releases = mock_feed(public, &input);
    assert_eq!(releases.len(), 2);
    assert!(releases[0].can_install(Main, Main, &v024, false));
    assert!(releases[1].can_install(Dev, Main, &v024, false));
    assert!(!releases[1].can_install(Main, Main, &v024, false));
    let releases_test = mock_feed(experimental, &input);
    assert_eq!(releases_test.len(), 1);
    let release = &releases_test[0];
    assert!(!release.can_install(Main, Main, &v025, true));
    assert!(!release.can_install(Dev, Main, &v025, true));
    assert!(!release.can_install(Test, Main, &v025, false));
    assert!(release.can_install(Test, Main, &v025, true));
    let older_test = Version::parse("0.2.4-test.25").unwrap();
    assert!(releases[0].can_install(Main, Test, &older_test, false));
}

#[test]
fn checks_exact_download_size_digest_and_exe_header() {
    let bytes = b"MZfixture";
    let mut asset = Asset {
        name: "NexPad.exe".into(),
        digest: Some(format!("sha256:{:x}", Sha256::digest(bytes))),
        size: bytes.len() as u64,
        browser_download_url: String::new(),
    };
    assert!(verify_download(&asset, bytes).is_ok());
    assert!(verify_download(&asset, b"MZfix").is_err());
    assert!(verify_download(&asset, b"MZtamper!").is_err());
    let other = b"XXfixture";
    asset.digest = Some(format!("sha256:{:x}", Sha256::digest(other)));
    assert!(verify_download(&asset, other).is_err());
}

#[test]
fn experimental_asset_redirect_is_restricted_to_github_cdn() {
    assert_eq!(
        asset_redirect("https://release-assets.githubusercontent.com/path?token=a%2Bb"),
        Some(("release-assets.githubusercontent.com", "/path?token=a%2Bb"))
    );
    for location in [
        "http://objects.githubusercontent.com/path",
        "https://objects.githubusercontent.com.invalid/path",
        "https://objects.githubusercontent.com:443/path",
        "https://objects.githubusercontent.com@invalid/path",
        "https://github.com/path",
        "https://objects.githubusercontent.com/path\\other",
        "https://objects.githubusercontent.com/path\r\nInjected",
    ] {
        assert!(asset_redirect(location).is_none(), "{location}");
    }
}

#[test]
fn unavailable_latest_experimental_release_does_not_fall_back() {
    let source = Source::Experimental;
    let valid = release_fixture("v999.0.0-test.8", source.repository());
    assert!(install_candidate(&mock_feed(source, &[valid.clone()]), Channel::Test).is_some());
    let mut invalid = release_fixture("v999.0.0-test.9", source.repository());
    invalid["assets"][0]["digest"] = serde_json::Value::Null;
    let releases = mock_feed(source, &[valid, invalid]);
    assert!(install_candidate(&releases, Channel::Test).is_none());
}

#[test]
#[ignore = "Read public NexPad release metadata"]
fn releases() {
    let v = check(Source::Public).recv().unwrap().unwrap();
    assert!(!v.is_empty());
    assert!(v.iter().any(|r| r.asset().is_ok()))
}
