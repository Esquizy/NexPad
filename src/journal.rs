use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::{Mutex, RwLock},
};
static LOCK: Mutex<()> = Mutex::new(());
static LOG_FOLDER: RwLock<Option<std::path::PathBuf>> = RwLock::new(None);

pub fn folder() -> std::path::PathBuf {
    LOG_FOLDER
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .unwrap_or_else(|| crate::file("logs"))
}

pub fn change_folder(target: &Path) -> std::io::Result<()> {
    let _guard = LOCK
        .lock()
        .map_err(|_| std::io::Error::other("journal lock poisoned"))?;
    crate::storage::verify_writable(target)?;
    let source = folder();
    if !source.is_dir() && source != crate::file("logs") {
        return Err(std::io::Error::other("Исходная папка журналов недоступна"));
    }
    if source.canonicalize().ok().as_deref() == Some(target.canonicalize()?.as_path()) {
        return Ok(());
    }
    for name in ["NexPad.log", "NexPad.1.log", "NexPad.2.log", "NexPad.3.log"] {
        let log = source.join(name);
        if log.is_file() {
            crate::storage::copy_new(&log, &target.join(name))?;
        }
    }
    let bytes = serde_json::to_vec(target)?;
    let settings = crate::file("log-folder.json");
    let staged = settings.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&staged, bytes)?;
    fs::rename(&staged, settings)?;
    *LOG_FOLDER
        .write()
        .unwrap_or_else(|error| error.into_inner()) = Some(target.to_owned());
    Ok(())
}

const LIMIT: u64 = 1024 * 1024;
fn append(dir: &Path, line: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let p = dir.join("NexPad.log");
    if p.metadata().is_ok_and(|m| m.len() >= LIMIT) {
        for i in (0..3).rev() {
            let from = if i == 0 {
                p.clone()
            } else {
                dir.join(format!("NexPad.{i}.log"))
            };
            if from.exists() {
                fs::rename(from, dir.join(format!("NexPad.{}.log", i + 1)))?
            }
        }
    }
    let mut f = OpenOptions::new().create(true).append(true).open(p)?;
    writeln!(f, "{}", line.replace(['\r', '\n'], " "))
}
pub fn log(msg: &str) {
    let Ok(_guard) = LOCK.try_lock() else { return };
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTime(&mut t) };
    let _ = append(
        &folder(),
        &format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z [{}] {}",
            t.wYear,
            t.wMonth,
            t.wDay,
            t.wHour,
            t.wMinute,
            t.wSecond,
            t.wMilliseconds,
            std::process::id(),
            msg
        ),
    );
}
pub fn init() {
    if let Ok(bytes) = fs::read(crate::file("log-folder.json")) {
        if let Ok(path) = serde_json::from_slice::<std::path::PathBuf>(&bytes) {
            if path.is_absolute() {
                *LOG_FOLDER
                    .write()
                    .unwrap_or_else(|error| error.into_inner()) = Some(path);
            }
        }
    }
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if let Some(l) = p.location() {
            log(&format!(
                "ERROR panic {}:{}",
                Path::new(l.file())
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
                l.line()
            ))
        }
        original(p);
    }));
    log(&format!("INFO startup v{}", env!("CARGO_PKG_VERSION")));
}
#[test]
fn rotates_and_sanitizes() {
    let d = std::env::temp_dir().join(format!(
        "nexpad-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    for _ in 0..5 {
        append(&d, &"x".repeat(LIMIT as usize)).unwrap()
    }
    append(&d, "ok\nnext").unwrap();
    assert_eq!(
        fs::read_to_string(d.join("NexPad.log")).unwrap(),
        "ok next\n"
    );
    assert_eq!(fs::read_dir(&d).unwrap().count(), 4);
    fs::remove_dir_all(d).unwrap()
}

const SHAREABLE_EVENTS: &[&str] = &[
    "INFO display profile applied",
    "INFO exact desktop restored",
    "WARN HDR change rejected",
    "WARN emergency single monitor",
    "INFO requested configured refresh again",
    "INFO game foreground verified",
    "WARN game focus not confirmed",
    "INFO XInput connected",
    "INFO XInput disconnected",
    "INFO controller disconnected",
    "WARN WGI unavailable, using XInput",
    "WARN menu acknowledgement delayed",
    "INFO menu device changed",
    "INFO mute toggled",
    "WARN update check failed",
    "WARN install failed",
];

fn shareable_event(line: &str) -> &'static str {
    let Some((_, event)) = line.split_once("] ") else {
        return "Запись журнала скрыта";
    };
    SHAREABLE_EVENTS
        .iter()
        .copied()
        .find(|known| *known == event)
        .unwrap_or("Подробности события скрыты")
}

pub fn shareable_latest() -> std::io::Result<String> {
    use std::io::Read;

    let _guard = LOCK
        .lock()
        .map_err(|_| std::io::Error::other("journal lock poisoned"))?;
    let path = folder().join("NexPad.log");
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(LIMIT).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .map(shareable_event)
        .collect::<Vec<_>>()
        .join("\n"))
}

#[test]
fn shared_log_omits_non_allowlisted_text() {
    assert_eq!(
        shareable_event("timestamp [42] INFO display profile applied"),
        "INFO display profile applied"
    );
    for line in [
        "timestamp [42] ERROR switch failed alex@example.org",
        r"timestamp [42] INFO display profile applied C:\Users\Alex",
        "timestamp [42] token=synthetic-secret",
        "malformed synthetic-secret",
    ] {
        assert!(!shareable_event(line).contains("synthetic-secret"));
        assert!(!shareable_event(line).contains("Alex"));
        assert!(!shareable_event(line).contains("alex@example.org"));
    }
}
