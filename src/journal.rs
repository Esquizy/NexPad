use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

use crate::ownership::{self, FileId};
const MIB: u64 = 1024 * 1024;
const DAY: u64 = 24 * 60 * 60;
const PREFIX: &str = "NexPad-journal-";
const MAX_EXPORT: u64 = 5 * MIB - 1;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub days: u32,
    pub file_mib: u32,
    pub total_mib: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            days: 7,
            file_mib: 1,
            total_mib: 16,
        }
    }
}

impl Policy {
    pub fn bounded(self) -> Self {
        let file_mib = self.file_mib.clamp(1, 16);
        Self {
            days: self.days.clamp(1, 30),
            file_mib,
            total_mib: self.total_mib.clamp(file_mib * 2, 128),
        }
    }
}

struct Journal {
    folder: PathBuf,
    policy: Policy,
    active: Option<(String, FileId)>,
    write_failed: bool,
}

static JOURNAL: Mutex<Option<Journal>> = Mutex::new(None);

fn epoch(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn directory(path: &Path) -> io::Result<()> {
    if path.file_name().is_none() {
        return Err(io::Error::other("Выберите отдельную папку журналов"));
    }
    ownership::pin_directory(path).map(|_| ())
}
#[derive(Clone)]
struct Entry {
    name: String,
    created: u64,
    size: u64,
    id: FileId,
}

fn signature(name: &str) -> String {
    format!("NexPad journal v1 · {name}\n")
}

fn identified(file: &mut File, name: &str) -> io::Result<bool> {
    let meta = file.metadata()?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Ok(false);
    }
    let marker = signature(name);
    let mut buffer = vec![0; marker.len()];
    match file.read_exact(&mut buffer) {
        Ok(()) => Ok(buffer == marker.as_bytes()),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}

fn open_log(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

fn entries(folder: &Path) -> io::Result<Vec<Entry>> {
    directory(folder)?;
    let _guards = ownership::pin_directory(folder)?;
    let mut entries = Vec::new();
    for item in fs::read_dir(folder)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        let Some((created, unique)) = name
            .strip_prefix(PREFIX)
            .and_then(|name| name.strip_suffix(".log"))
            .and_then(|name| name.split_once('-'))
        else {
            continue;
        };
        let Ok(created) = created.parse::<u64>() else {
            continue;
        };
        if unique.parse::<u128>().is_err() {
            continue;
        }
        let Ok(mut file) = open_log(&item.path()) else {
            continue;
        };
        let Ok(id) = ownership::file_id(&file) else {
            continue;
        };
        if identified(&mut file, &name)? {
            entries.push(Entry {
                name,
                created,
                size: file.metadata()?.len(),
                id,
            });
        }
    }
    entries.sort_by(|a, b| a.created.cmp(&b.created).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}

impl Journal {
    fn write(&mut self, line: &str, time: SystemTime) -> io::Result<()> {
        let result = self.append(line, time);
        self.write_failed = result.is_err();
        result
    }

    fn check_write(&mut self) -> io::Result<()> {
        // Keep the existing directory open so the probe cannot recreate a missing path.
        let result = if self.folder.file_name().is_none() {
            Err(io::Error::other("Выберите отдельную папку журналов"))
        } else {
            ownership::pin_directory(&self.folder)
                .and_then(|_parents| crate::storage::verify_writable(&self.folder))
        };
        self.write_failed = result.is_err();
        result
    }
    fn append(&mut self, line: &str, time: SystemTime) -> io::Result<()> {
        let now = epoch(time);
        let line = line.replace(['\r', '\n'], " ");
        let entry_size = line.len() as u64 + 1;
        let mut existing = entries(&self.folder)?;
        let owned = crate::storage::initialized().then(ownership::owned_logs);
        let known = |entry: &Entry| {
            owned
                .as_ref()
                .is_none_or(|owned| owned.get(&self.folder.join(&entry.name)) == Some(&entry.id))
        };
        existing.retain(|entry| {
            known(entry)
                || self
                    .active
                    .as_ref()
                    .is_some_and(|(name, id)| *name == entry.name && *id == entry.id)
        });
        let file_limit = u64::from(self.policy.file_mib) * MIB;
        let disk_limit = u64::from(self.policy.total_mib) * MIB;
        let max_age = u64::from(self.policy.days) * DAY;
        let active = existing
            .iter()
            .find(|e| {
                self.active
                    .as_ref()
                    .is_some_and(|(name, id)| *name == e.name && *id == e.id)
            })
            .filter(|e| now.saturating_sub(e.created) < DAY && e.size + entry_size <= file_limit);
        let new_name = format!(
            "{PREFIX}{now}-{}.log",
            time.duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let name = active.map_or(new_name.as_str(), |e| e.name.as_str());
        let marker = signature(name);
        let new_bytes = if active.is_none() {
            entry_size + marker.len() as u64
        } else {
            entry_size
        };
        if new_bytes > file_limit {
            return Err(io::Error::other("Запись журнала слишком велика"));
        }

        let mut used = existing.iter().map(|e| e.size).sum::<u64>();
        for entry in &existing {
            if known(entry)
                && entry.name != name
                && (now.saturating_sub(entry.created) >= max_age || used + new_bytes > disk_limit)
                && ownership::remove_identified(&self.folder.join(&entry.name), entry.id).is_ok()
            {
                used -= entry.size;
                if crate::storage::initialized() {
                    crate::storage::forget(&self.folder.join(&entry.name));
                }
            }
        }
        if used + new_bytes > disk_limit {
            return Err(io::Error::other("Достигнут общий лимит журналов"));
        }

        let _guards = ownership::pin_directory(&self.folder)?;
        let path = self.folder.join(name);
        let mut options = OpenOptions::new();
        options
            .append(true)
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        if active.is_none() {
            options.create_new(true);
        }
        let mut file = options.open(&path)?;
        if active.is_none() {
            file.write_all(marker.as_bytes())?;
        } else if !identified(&mut file, name)?
            || active.is_some_and(|previous| ownership::file_id(&file).ok() != Some(previous.id))
        {
            return Err(io::Error::other("Файл журнала был заменён"));
        }
        writeln!(file, "{line}")?;
        self.active = Some((name.to_owned(), ownership::file_id(&file)?));
        drop(file);
        if active.is_none() && crate::storage::initialized() {
            let _ = crate::storage::record(&path, "journal");
        }
        Ok(())
    }
}

pub fn folder() -> PathBuf {
    JOURNAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map_or_else(|| crate::file("logs"), |state| state.folder.clone())
}

pub fn copy_default_logs(from: &Path, to: &Path) -> io::Result<Vec<String>> {
    let _guard = JOURNAL
        .lock()
        .map_err(|_| io::Error::other("Журнал занят"))?;
    let inventory = entries(from)?;
    crate::storage::verify_writable(to)?;
    directory(to)?;
    let mut names = Vec::new();
    for item in inventory {
        crate::storage::copy_new(&from.join(&item.name), &to.join(&item.name))?;
        names.push(item.name);
    }
    Ok(names)
}

pub fn set_policy(policy: Policy) {
    if let Some(state) = JOURNAL.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        state.policy = policy.bounded();
    }
}

pub fn write_failed() -> bool {
    JOURNAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|state| state.write_failed)
}

pub fn check_write() -> io::Result<()> {
    JOURNAL
        .lock()
        .map_err(|_| io::Error::other("Журнал занят"))?
        .as_mut()
        .ok_or_else(|| io::Error::other("Журнал недоступен"))?
        .check_write()
}

#[derive(Debug, PartialEq, Eq)]
pub enum FolderChange {
    Complete,
    NeedsConfirmation,
}

pub fn change_folder(target: &Path, allow_without_copy: bool) -> io::Result<FolderChange> {
    let mut guard = JOURNAL
        .lock()
        .map_err(|_| io::Error::other("Журнал занят"))?;
    let state = guard
        .as_mut()
        .ok_or_else(|| io::Error::other("Журнал недоступен"))?;
    change_folder_to(
        state,
        target,
        &crate::file("log-folder.json"),
        allow_without_copy,
    )
}

fn change_folder_to(
    state: &mut Journal,
    target: &Path,
    settings: &Path,
    allow_without_copy: bool,
) -> io::Result<FolderChange> {
    directory(target)?;
    if state.folder.canonicalize().ok().as_deref() == Some(target.canonicalize()?.as_path()) {
        state.check_write()?;
        return Ok(FolderChange::Complete);
    }
    let inventory = match entries(&state.folder) {
        Ok(inventory) => inventory,
        Err(_) if allow_without_copy => Vec::new(),
        Err(_) => return Ok(FolderChange::NeedsConfirmation),
    };
    let _parents = ownership::pin_directory(target)?;
    crate::storage::verify_writable(target)?;
    let mut created = Vec::new();
    let result = (|| {
        for entry in inventory {
            let from = state.folder.join(&entry.name);
            let to = target.join(&entry.name);
            crate::storage::copy_new(&from, &to)?;
            let file = open_log(&to)?;
            created.push((entry.name, ownership::file_id(&file)?));
        }
        let bytes = serde_json::to_vec(target)?;

        let staged = settings.with_extension(format!("{}.tmp", std::process::id()));
        let claim = crate::storage::initialized() && crate::storage::can_claim(settings);
        fs::write(&staged, bytes)?;
        fs::rename(&staged, settings)?;
        if claim {
            let _ = crate::storage::record(settings, "settings");
        }
        Ok(())
    })();
    if let Err(error) = result {
        for (name, id) in created {
            let _ = ownership::remove_identified(&target.join(name), id);
        }
        return Err(error);
    }
    if crate::storage::initialized() {
        for (name, _) in created {
            let _ = crate::storage::record(&target.join(name), "journal");
        }
    }

    state.folder = target.to_owned();
    state.active = None;
    state.write_failed = false;
    Ok(FolderChange::Complete)
}

pub fn log(msg: &str) {
    let Ok(mut guard) = JOURNAL.try_lock() else {
        return;
    };
    let Some(state) = guard.as_mut() else { return };
    let time = SystemTime::now();
    let _ = state.write(&format!("{} [NexPad] {msg}", epoch(time)), time);
}

pub fn init(policy: Policy) {
    let configured = fs::read(crate::file("log-folder.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PathBuf>(&bytes).ok())
        .filter(|path| path.is_absolute());
    let folder = configured.unwrap_or_else(|| {
        let path = crate::file("logs");
        if directory(crate::storage::data()).is_ok() {
            let _ = fs::create_dir(&path);
        }
        path
    });
    *JOURNAL.lock().unwrap_or_else(|e| e.into_inner()) = Some(Journal {
        folder,
        policy: policy.bounded(),
        active: None,
        write_failed: false,
    });
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if let Some(location) = p.location() {
            log(&format!(
                "ERROR panic {}:{}",
                Path::new(location.file())
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
                location.line()
            ));
        }
        original(p);
    }));
    log(&format!("INFO startup v{}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn unavailable_log_folder_recovers_at_the_same_path() {
    let root = std::env::temp_dir().join(format!(
        "nexpad-log-missing-{}",
        ownership::new_id().unwrap()
    ));
    fs::create_dir(&root).unwrap();
    let folder = root.join("Внешние журналы");
    let mut journal = Journal {
        folder: folder.clone(),
        policy: Policy::default(),
        active: None,
        write_failed: false,
    };

    assert!(journal.write("missing", SystemTime::now()).is_err());
    assert!(journal.write_failed);
    assert!(journal.check_write().is_err());
    assert!(!folder.exists());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);

    fs::create_dir(&folder).unwrap();
    journal.write("reconnected", SystemTime::now()).unwrap();
    assert!(!journal.write_failed);
    assert_eq!(journal.folder, folder);
    assert_eq!(entries(&folder).unwrap().len(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unsuitable_log_path_requires_consent_before_changing_location() {
    let root = std::env::temp_dir().join(format!(
        "nexpad-log-switch-{}",
        ownership::new_id().unwrap()
    ));
    fs::create_dir(&root).unwrap();
    let blocked = root.join("Выбранная папка");
    let settings = root.join("log-folder.json");
    let target = root.join("Новые журналы");
    fs::write(&blocked, "посторонний файл").unwrap();
    fs::write(&settings, serde_json::to_vec(&blocked).unwrap()).unwrap();
    fs::create_dir(&target).unwrap();
    let mut journal = Journal {
        folder: blocked.clone(),
        policy: Policy::default(),
        active: None,
        write_failed: false,
    };

    assert!(journal.write("blocked", SystemTime::now()).is_err());
    assert!(journal.write_failed);
    assert_eq!(
        change_folder_to(&mut journal, &target, &settings, false).unwrap(),
        FolderChange::NeedsConfirmation
    );
    assert_eq!(journal.folder, blocked);
    assert_eq!(
        serde_json::from_slice::<PathBuf>(&fs::read(&settings).unwrap()).unwrap(),
        blocked
    );
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);

    assert_eq!(
        change_folder_to(&mut journal, &target, &settings, true).unwrap(),
        FolderChange::Complete
    );
    assert!(!journal.write_failed);
    assert_eq!(
        serde_json::from_slice::<PathBuf>(&fs::read(&settings).unwrap()).unwrap(),
        target
    );
    journal.write("new location", SystemTime::now()).unwrap();
    assert_eq!(fs::read_to_string(blocked).unwrap(), "посторонний файл");
    assert_eq!(entries(&target).unwrap().len(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rotates_owned_logs_and_preserves_foreign_files() {
    let now = SystemTime::now();
    let root = std::env::temp_dir().join(format!(
        "nexpad-log-test-{}-{}",
        std::process::id(),
        now.duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let foreign = root.join(format!("{PREFIX}1-1.log"));
    fs::write(&foreign, "Чужой файл").unwrap();
    let mut journal = Journal {
        folder: root.clone(),
        policy: Policy {
            days: 1,
            file_mib: 1,
            total_mib: 2,
        },
        active: None,
        write_failed: false,
    };
    journal.append(&"x".repeat(900_000), now).unwrap();
    journal
        .append(
            &"y".repeat(900_000),
            now + std::time::Duration::from_secs(1),
        )
        .unwrap();
    journal
        .append("ok\nnext", now + std::time::Duration::from_secs(DAY + 2))
        .unwrap();
    let owned = entries(&root).unwrap();
    assert_eq!(owned.len(), 1);
    assert!(fs::read_to_string(root.join(&owned[0].name))
        .unwrap()
        .ends_with("ok next\n"));
    assert_eq!(fs::read_to_string(foreign).unwrap(), "Чужой файл");
    fs::remove_dir_all(root).unwrap();
}

const SHAREABLE_EVENTS: &[&str] = &[
    "INFO display profile applied",
    "INFO exact desktop restored",
    "WARN HDR change rejected",
    "WARN emergency single monitor",
    "INFO requested configured refresh again",
    "INFO game foreground verified",
    "INFO game placement verified",
    "INFO game placement stopped",
    "WARN game placement unconfirmed",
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

pub fn shareable_latest() -> io::Result<String> {
    let guard = JOURNAL
        .lock()
        .map_err(|_| io::Error::other("Журнал занят"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| io::Error::other("Журнал недоступен"))?;
    let inventory = entries(&state.folder)?;
    let mut remaining = MAX_EXPORT / 4;
    let mut fragments = Vec::new();
    for entry in inventory.iter().rev() {
        if remaining == 0 {
            break;
        }
        let mut file = open_log(&state.folder.join(&entry.name))?;
        if !identified(&mut file, &entry.name)? {
            continue;
        }
        let mut bytes = Vec::new();
        file.take(remaining).read_to_end(&mut bytes)?;
        remaining -= bytes.len() as u64;
        fragments.push(
            String::from_utf8_lossy(&bytes)
                .lines()
                .map(shareable_event)
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    fragments.reverse();
    let mut output = fragments.join("\n");
    if output.len() as u64 > MAX_EXPORT {
        let mut boundary = MAX_EXPORT as usize;
        while !output.is_char_boundary(boundary) {
            boundary -= 1;
        }
        output.truncate(boundary);
    }
    Ok(output)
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
