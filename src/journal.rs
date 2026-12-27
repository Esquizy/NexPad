use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::Mutex,
};
static LOCK: Mutex<()> = Mutex::new(());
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
        &crate::file("logs"),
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
