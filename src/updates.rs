use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs,
    io::Write,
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
#[derive(Deserialize, Clone, Debug)]
pub struct Release {
    pub tag_name: String,
    pub prerelease: bool,
    pub draft: bool,
    pub published_at: Option<String>,
    pub body: Option<String>,
    assets: Vec<Asset>,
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
        self.channel() == Some(channel)
            // CI artifacts on test are internal and have no installation source.
            && channel != Channel::Test
            && self.compatible()
            && self.asset().is_ok()
            && self.version().is_some_and(|v| {
                let current = installed_version();
                v > current || (channel != Channel::installed() && v < current)
            })
    }
    fn asset(&self) -> Result<&Asset, String> {
        let url = format!(
            "https://github.com/Esquizy/NexPad/releases/download/{}/NexPad.exe",
            self.tag_name
        );
        self.assets
            .iter()
            .find(|a| {
                a.name == "NexPad.exe"
                    && a.browser_download_url == url
                    && (100000..=100_000_000).contains(&a.size)
                    && a.digest
                        .as_ref()
                        .is_some_and(|s| s.starts_with("sha256:") && s.len() == 71)
            })
            .ok_or_else(|| "Нет проверяемого EXE в выпуске".into())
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
fn download(host: &str, path: &str, limit: usize, progress: &AtomicU32) -> Result<Vec<u8>, String> {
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
pub fn check() -> Receiver<Result<Vec<Release>, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = download(
            "api.github.com",
            "/repos/Esquizy/NexPad/releases?per_page=30",
            2_000_000,
            &AtomicU32::new(0),
        )
        .and_then(|b| {
            let mut v = serde_json::from_slice::<Vec<Release>>(&b)
                .map_err(|_| "Неизвестный ответ GitHub".to_string())?;
            v.retain(|x| x.channel().is_some_and(|c| c != Channel::Test));
            v.sort_by_key(|r| std::cmp::Reverse(r.version()));
            Ok(v)
        });
        let _ = tx.send(r);
    });
    rx
}
pub fn install(
    release: Release,
    channel: Channel,
    allow_downgrade: bool,
    progress: Arc<AtomicU32>,
) -> Receiver<Result<(), String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(replace(&release, channel, allow_downgrade, &progress));
    });
    rx
}
fn replace(
    r: &Release,
    channel: Channel,
    allow_downgrade: bool,
    progress: &AtomicU32,
) -> Result<(), String> {
    if !r.available(channel) || (r.older() && !allow_downgrade) {
        return Err("Проверьте канал и версию".into());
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
    )?;
    if data.len() != asset.size as usize
        || asset.digest.as_deref() != Some(&format!("sha256:{:x}", Sha256::digest(&data)))
        || !data.starts_with(b"MZ")
    {
        return Err("Проверка SHA-256 не пройдена".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let track_program = crate::storage::can_claim(&exe);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let tmp = exe.with_extension(format!("{stamp}.part"));
    let backup = exe.with_extension(format!("{stamp}.bak"));
    let mut f = fs::File::create_new(&tmp).map_err(|_| "Нет прав на запись в папку приложения")?;
    f.write_all(&data)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())?;
    drop(f);
    if r.older() {
        let profiles = crate::file("profiles.json");
        let copy = profiles.with_extension(format!("{stamp}.before-downgrade.json"));
        crate::storage::copy_new(&profiles, &copy)
            .map_err(|e| format!("Не удалось сохранить копию профилей. {e}"))?;
        let _ = crate::storage::record(&copy, "settings");
    }
    fs::rename(&exe, &backup).map_err(|e| e.to_string())?;
    if let Err(err) = fs::rename(&tmp, &exe) {
        let _ = fs::rename(&backup, &exe);
        return Err(err.to_string());
    }
    if let Err(e) = std::process::Command::new(&exe).arg("--updated").spawn() {
        let _ = fs::rename(&exe, &tmp);
        let _ = fs::rename(&backup, &exe);
        return Err(format!("Откат обновления: {e}"));
    }
    if track_program {
        let _ = crate::storage::record(&backup, "settings");
        let _ = crate::storage::record(&exe, "program");
    }
    Ok(())
}
#[test]
fn rejects_other_asset() {
    let a = Release {
        tag_name: "v999.0.0-dev.42".into(),
        prerelease: true,
        draft: false,
        published_at: None,
        body: None,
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
#[test]
#[ignore = "Read public NexPad release metadata"]
fn releases() {
    let v = check().recv().unwrap().unwrap();
    assert!(!v.is_empty());
    assert!(v.iter().any(|r| r.asset().is_ok()))
}
