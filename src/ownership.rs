use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
    sync::Mutex,
};
use windows_sys::Win32::{
    Foundation::GENERIC_READ,
    Storage::FileSystem::{
        FileDispositionInfo, FileIdInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, DELETE,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
        FILE_SHARE_WRITE,
    },
    System::Com::CoCreateGuid,
};

pub const PROGRAM: &str = "NexPad.exe";
pub const MAINTENANCE: &str = "NexPad.maintenance";
const INDEX: &str = ".nexpad-ownership.json";
const MAX_INDEX: u64 = 8 * 1024 * 1024;
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct FileId {
    volume: u64,
    id: [u8; 16],
    created: u64,
}

impl FileId {
    // NTFS can inherit the previous name's creation time during a replacement.
    pub fn same_file(self, other: Self) -> bool {
        self.volume == other.volume && self.id == other.id
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct Stamp {
    id: FileId,
    digest: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
enum Kind {
    Program,
    Shortcut,
    Data,
    Journal,
}

#[derive(Clone, Deserialize, Serialize)]
struct Receipt {
    id: FileId,
    kind: Kind,
    digest: Option<[u8; 32]>,
}

#[derive(Deserialize, Serialize)]
struct Index {
    install: String,
    root_id: FileId,
    installed: bool,
    files: BTreeMap<PathBuf, Receipt>,
    autostart: bool,
}

#[derive(Deserialize, Serialize)]
struct Plan {
    install: String,
    full: bool,
    files: BTreeMap<PathBuf, Stamp>,
    index: Option<Stamp>,
    autostart: bool,
    skipped: usize,
}

fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}

pub fn new_id() -> io::Result<String> {
    let mut id = unsafe { std::mem::zeroed() };
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return Err(invalid("Не удалось создать идентификатор NexPad"));
    }
    let tail: String = id.data4.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!(
        "{:08x}{:04x}{:04x}{tail}",
        id.data1, id.data2, id.data3
    ))
}

fn local_path(path: &Path) -> bool {
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        && matches!(parts.next(), Some(Component::RootDir))
        && parts.all(|part| {
            matches!(part, Component::Normal(name) if {
                let name = name.to_string_lossy();
                !name.contains(':') && !name.ends_with([' ', '.'])
            })
        })
}

fn id(file: &File, directory: bool) -> io::Result<FileId> {
    let meta = file.metadata()?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || if directory {
            !meta.is_dir()
        } else {
            !meta.is_file()
        }
    {
        return Err(invalid("Небезопасный тип файла или каталога"));
    }
    let handle = file.as_raw_handle().cast();
    let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    if unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            (&mut info as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if !directory {
        let mut attributes: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(handle, &mut attributes) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if attributes.nNumberOfLinks != 1 {
            return Err(invalid("Файл имеет несколько жёстких ссылок"));
        }
    }
    Ok(FileId {
        volume: info.VolumeSerialNumber,
        id: info.FileId.Identifier,
        created: meta.creation_time(),
    })
}

// Pin each ancestor before opening its child. A parent cannot be renamed while
// these handles omit FILE_SHARE_DELETE, and a reparse point is never followed.
pub fn pin_directory(path: &Path) -> io::Result<Vec<File>> {
    if !local_path(path) {
        return Err(invalid("Выберите локальный каталог Windows"));
    }
    let ancestors: Vec<_> = path.ancestors().filter(|p| p.has_root()).collect();
    let mut guards = Vec::new();
    for dir in ancestors.into_iter().rev() {
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(dir)?;
        let meta = file.metadata()?;
        if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(invalid("Небезопасный тип каталога"));
        }
        guards.push(file);
    }
    Ok(guards)
}

fn open(path: &Path, delete: bool) -> io::Result<(Vec<File>, File)> {
    if !local_path(path) || path.file_name().is_none() {
        return Err(invalid("Ожидался полный путь к файлу"));
    }
    let guards = pin_directory(path.parent().unwrap())?;
    let file = OpenOptions::new()
        .access_mode(GENERIC_READ | if delete { DELETE } else { 0 })
        .share_mode(if delete {
            0
        } else {
            FILE_SHARE_READ | FILE_SHARE_WRITE
        })
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    id(&file, false)?;
    Ok((guards, file))
}

pub fn file_id(file: &File) -> io::Result<FileId> {
    id(file, false)
}

fn digest(file: &mut File) -> io::Result<[u8; 32]> {
    let mut sha = Sha256::new();
    io::copy(file, &mut sha)?;
    Ok(sha.finalize().into())
}

fn stamp(file: &mut File) -> io::Result<Stamp> {
    Ok(Stamp {
        id: id(file, false)?,
        digest: digest(file)?,
    })
}

fn set_delete(file: &File, delete: bool) -> io::Result<()> {
    let disposition = FILE_DISPOSITION_INFO {
        DeleteFile: delete.into(),
    };
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle().cast(),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn update_file_id(path: &Path) -> io::Result<FileId> {
    let (_parents, file) = open(path, false)?;
    id(&file, false)
}

pub fn matches_update_image(path: &Path, expected: FileId, hash: [u8; 32]) -> io::Result<bool> {
    let (_parents, mut file) = open(path, false)?;
    let actual = stamp(&mut file)?;
    Ok(actual.id.same_file(expected) && actual.digest == hash)
}

pub fn read_update_marker(path: &Path) -> io::Result<(Vec<u8>, FileId)> {
    let (_parents, file) = open(path, false)?;
    let id = id(&file, false)?;
    let mut bytes = Vec::new();
    file.take(4097).read_to_end(&mut bytes)?;
    if bytes.len() > 4096 {
        return Err(invalid("Слишком большой файл состояния обновления"));
    }
    Ok((bytes, id))
}

pub fn retain_update_copy(source: &Path, expected: FileId, target: &Path) -> io::Result<()> {
    let (_parents, mut original) = open(source, false)?;
    if id(&original, false)? != expected {
        return Err(invalid("Исходный файл обновления изменился"));
    }
    let root = crate::storage::program_root()?;
    if can_replace_known(&root, target).unwrap_or(false) {
        let (_parents, mut existing) = open(target, false)?;
        return if digest(&mut existing)? == digest(&mut original)? {
            Ok(())
        } else {
            Err(invalid("Резервная копия обновления изменена"))
        };
    }
    let _target_parents = pin_directory(
        target
            .parent()
            .ok_or_else(|| invalid("Не найдена папка копии"))?,
    )?;
    let mut copy = File::create_new(target)?;
    let copy_id = id(&copy, false)?;
    let result = io::copy(&mut original, &mut copy).and_then(|_| copy.sync_all());
    drop(copy);
    let result = result.and_then(|_| remember(target, "settings"));
    if result.is_err() {
        let _ = remove_identified(target, copy_id);
    }
    result
}

#[derive(Clone)]
pub struct UpdateBackup {
    pub path: PathBuf,
    stamp: Stamp,
}

fn update_backup_name(root: &Path, path: &Path) -> bool {
    path.parent() == Some(root)
        && path
            .file_name()
            .and_then(OsStr::to_str)
            .and_then(|name| name.strip_prefix("NexPad.")?.strip_suffix(".bak"))
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

fn owned_update_backups(root: &Path) -> io::Result<Vec<UpdateBackup>> {
    let list = match load(root) {
        Ok(list) => list,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    Ok(list
        .files
        .into_iter()
        .filter_map(|(path, known)| {
            if known.kind != Kind::Data || !update_backup_name(root, &path) {
                return None;
            }
            let (_parents, mut file) = open(&path, false).ok()?;
            let stamp = stamp(&mut file).ok()?;
            matches(&known, &stamp).then_some(UpdateBackup { path, stamp })
        })
        .collect())
}

pub fn update_backups() -> io::Result<Vec<UpdateBackup>> {
    owned_update_backups(&crate::storage::program_root()?)
}

fn delete_update_backup(root: &Path, backup: &UpdateBackup) -> io::Result<()> {
    with_lock(|| {
        let mut list = load(root)?;
        if !update_backup_name(root, &backup.path)
            || !list
                .files
                .get(&backup.path)
                .is_some_and(|known| known.kind == Kind::Data && matches(known, &backup.stamp))
        {
            return Err(invalid("Файл больше не числится резервной копией NexPad"));
        }
        let (_parents, mut file) = open(&backup.path, true)?;
        if stamp(&mut file)? != backup.stamp {
            return Err(invalid("Резервная копия изменилась"));
        }
        let mut obsolete_links = Vec::new();
        for (path, receipt) in &list.files {
            if receipt.kind != Kind::Shortcut || !allowed(root, path, Kind::Shortcut) {
                continue;
            }
            let Ok((_parents, mut link)) = open(path, false) else {
                continue;
            };
            let Ok(before) = stamp(&mut link) else {
                continue;
            };
            if matches(receipt, &before)
                && crate::shell::shortcut_raw_target(path).as_deref() == Some(backup.path.as_path())
            {
                obsolete_links.push((path.clone(), before));
            }
        }
        set_delete(&file, true)?;
        drop(file);
        for (path, before) in obsolete_links {
            if delete_checked(&path, &before).is_ok() {
                list.files.remove(&path);
            }
        }
        list.files.remove(&backup.path);
        save(root, &list)
    })
}

pub fn remove_update_backup(backup: &UpdateBackup) -> io::Result<()> {
    delete_update_backup(&crate::storage::program_root()?, backup)
}

pub fn export_update_backup(backup: &UpdateBackup, target: &Path) -> io::Result<()> {
    let (_parents, mut file) = open(&backup.path, false)?;
    if stamp(&mut file)? != backup.stamp {
        return Err(invalid("Резервная копия изменилась"));
    }
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0))?;
    let _target_parents = pin_directory(
        target
            .parent()
            .ok_or_else(|| invalid("Не найдена папка копии"))?,
    )?;
    let mut copy = File::create_new(target)?;
    let id = id(&copy, false)?;
    let result = io::copy(&mut file, &mut copy).and_then(|_| copy.sync_all());
    drop(copy);
    if result.is_err() {
        let _ = remove_identified(target, id);
    }
    result
}

pub fn remove_identified(path: &Path, expected: FileId) -> io::Result<()> {
    let (_guards, file) = open(path, true)?;
    if id(&file, false)? != expected {
        return Err(invalid("Файл журнала был заменён"));
    }
    set_delete(&file, true)
}

fn root_id(root: &Path) -> io::Result<FileId> {
    if root.file_name().is_none() {
        return Err(invalid(
            "Корень диска нельзя использовать для установки NexPad",
        ));
    }
    let guards = pin_directory(root)?;
    id(
        guards
            .last()
            .ok_or_else(|| invalid("Нет каталога NexPad"))?,
        true,
    )
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    let (_guards, f) = open(path, false)?;
    let mut bytes = Vec::new();
    f.take(MAX_INDEX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INDEX {
        return Err(invalid("Список файлов слишком велик"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn load(root: &Path) -> io::Result<Index> {
    let list: Index = read_json(&root.join(INDEX))?;
    if list.root_id != root_id(root)? {
        return Err(invalid("Папка NexPad была заменена или перенесена"));
    }
    Ok(list)
}

fn save(root: &Path, list: &Index) -> io::Result<()> {
    let _guards = pin_directory(root)?;
    let staged = root.join(format!(".nexpad-{}.tmp", new_id()?));
    let bytes = serde_json::to_vec_pretty(list)?;
    if bytes.len() as u64 > MAX_INDEX {
        return Err(invalid("Список файлов слишком велик"));
    }
    let mut f = File::create_new(&staged)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(staged, root.join(INDEX))
}

fn with_lock<T>(action: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let _lock = LOCK.lock().map_err(|_| invalid("Список файлов занят"))?;
    action()
}

fn ensure(root: &Path, installed: bool) -> io::Result<Index> {
    match load(root) {
        Ok(mut list) => {
            list.installed |= installed;
            Ok(list)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Index {
            install: new_id()?,
            root_id: root_id(root)?,
            installed,
            files: BTreeMap::new(),
            autostart: false,
        }),
        Err(error) if !installed && error.kind() == io::ErrorKind::Other => {
            // A Portable folder may move to another volume. Old receipts are
            // kept unclaimed; new files can receive identities on this volume.
            let previous: Index = read_json(&root.join(INDEX))?;
            if previous.installed || previous.root_id == root_id(root)? {
                return Err(error);
            }
            Ok(Index {
                install: new_id()?,
                root_id: root_id(root)?,
                installed: false,
                files: BTreeMap::new(),
                autostart: false,
            })
        }
        Err(error) => Err(error),
    }
}

fn allowed(root: &Path, path: &Path, kind: Kind) -> bool {
    let Some(name) = path.file_name().and_then(OsStr::to_str) else {
        return false;
    };
    if !local_path(path) || name.chars().any(char::is_control) {
        return false;
    }
    match kind {
        Kind::Program => path.parent() == Some(root) && [PROGRAM, MAINTENANCE].contains(&name),
        Kind::Shortcut => name.starts_with("NexPad") && name.ends_with(".lnk"),
        Kind::Journal => name.starts_with("NexPad-journal-") && name.ends_with(".log"),
        Kind::Data => {
            matches!(
                name,
                "profiles.json" | "settings" | "log-folder.json" | "profiles-invalid.json"
            ) || (path.parent() == Some(root) && name == "NexPad.data-root.json")
                || (path.parent() == Some(root)
                    && name.starts_with("NexPad.")
                    && name.ends_with(".bak"))
                || (name.starts_with("profiles.") && name.ends_with(".before-downgrade.json"))
        }
    }
}

fn receipt(root: &Path, path: &Path, kind: Kind) -> io::Result<Receipt> {
    if !allowed(root, path, kind) {
        return Err(invalid("Неизвестный тип файла NexPad"));
    }
    let (_guards, mut file) = open(path, false)?;
    Ok(Receipt {
        id: id(&file, false)?,
        kind,
        digest: if kind == Kind::Journal {
            None
        } else {
            Some(digest(&mut file)?)
        },
    })
}

pub fn remember(path: &Path, kind: &str) -> io::Result<()> {
    let root = crate::storage::program_root()?;
    let kind = match kind {
        "shortcut" => Kind::Shortcut,
        "journal" => Kind::Journal,
        "program" => Kind::Program,
        _ => Kind::Data,
    };
    with_lock(|| {
        let mut list = ensure(&root, false)?;
        list.files
            .insert(path.to_owned(), receipt(&root, path, kind)?);
        save(&root, &list)
    })
}

fn matches(receipt: &Receipt, stamp: &Stamp) -> bool {
    receipt.id == stamp.id && receipt.digest.is_none_or(|hash| hash == stamp.digest)
}

pub fn can_replace(root: &Path, path: &Path) -> bool {
    if fs::symlink_metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
        return true;
    }
    can_replace_known(root, path).unwrap_or(false)
}

fn can_replace_known(root: &Path, path: &Path) -> io::Result<bool> {
    let _root = pin_directory(root)?;
    let list = load(root)?;
    let Some(receipt) = list.files.get(path) else {
        return Ok(false);
    };
    let (_guards, mut file) = open(path, false)?;
    Ok(matches(receipt, &stamp(&mut file)?))
}

pub fn owned_logs() -> BTreeMap<PathBuf, FileId> {
    let Ok(root) = crate::storage::program_root() else {
        return BTreeMap::new();
    };
    load(&root)
        .map(|list| {
            list.files
                .into_iter()
                .filter(|(_, receipt)| receipt.kind == Kind::Journal)
                .map(|(path, receipt)| (path, receipt.id))
                .collect()
        })
        .unwrap_or_default()
}
pub fn forget(path: &Path) {
    let _ = with_lock(|| {
        let root = crate::storage::program_root()?;
        let mut list = load(&root)?;
        list.files.remove(path);
        save(&root, &list)
    });
}

pub fn autostart(created: bool) -> io::Result<()> {
    with_lock(|| {
        let root = crate::storage::program_root()?;
        let mut list = ensure(&root, false)?;
        list.autostart = created;
        save(&root, &list)
    })
}

pub fn is_installed(root: &Path) -> bool {
    load(root).is_ok_and(|list| list.installed)
}

fn check_install_root(root: &Path) -> io::Result<()> {
    if !local_path(root) || root.file_name().is_none() {
        return Err(invalid("Для NexPad нужна отдельная локальная папка"));
    }
    let ancestor = root
        .ancestors()
        .find(|p| p.symlink_metadata().is_ok())
        .ok_or_else(|| invalid("Каталог установки недоступен"))?;
    let _guards = pin_directory(ancestor)?;
    for folder in [root.to_owned(), root.join("data"), root.join("data/logs")] {
        match folder.symlink_metadata() {
            Ok(_) => {
                pin_directory(&folder)?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    for name in [PROGRAM, MAINTENANCE] {
        let path = root.join(name);
        if path.symlink_metadata().is_ok() && (!is_installed(root) || !can_replace(root, &path)) {
            return Err(invalid("В папке уже есть неподтверждённая копия NexPad"));
        }
    }
    Ok(())
}

fn register(root: &Path, expected_hash: Option<&str>) -> io::Result<()> {
    with_lock(|| {
        let mut list = ensure(root, true)?;
        for name in [PROGRAM, MAINTENANCE] {
            let path = root.join(name);
            let known = receipt(root, &path, Kind::Program)?;
            if let Some(expected) = expected_hash {
                let actual: String = known
                    .digest
                    .unwrap()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                if !actual.eq_ignore_ascii_case(expected) {
                    return Err(invalid("Содержимое программы отличается от пакета Setup"));
                }
            }
            list.files.insert(path, known);
        }
        save(root, &list)
    })
}

fn selected(kind: Kind, full: bool) -> bool {
    full || matches!(kind, Kind::Program | Kind::Shortcut)
}

fn preview(root: &Path, full: bool) -> io::Result<Plan> {
    let _root = pin_directory(root)?;
    let list = load(root)?;
    if !list.installed {
        return Err(invalid(
            "Этот каталог не зарегистрирован как установка NexPad Setup",
        ));
    }
    let mut plan = Plan {
        install: list.install,
        full,
        files: BTreeMap::new(),
        index: None,
        autostart: list.autostart && crate::shell::registered_for(&root.join(PROGRAM)),
        skipped: 0,
    };
    for (path, receipt) in &list.files {
        if !selected(receipt.kind, full) {
            continue;
        }
        if !allowed(root, path, receipt.kind) {
            plan.skipped += 1;
            continue;
        }
        match open(path, true).and_then(|(_guards, mut f)| stamp(&mut f)) {
            Ok(stamp) if matches(receipt, &stamp) => {
                plan.files.insert(path.clone(), stamp);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => plan.skipped += 1,
        }
    }
    if full && plan.skipped == 0 {
        let (_guards, mut file) = open(&root.join(INDEX), true)?;
        plan.index = Some(stamp(&mut file)?);
    }
    Ok(plan)
}

fn delete_checked(path: &Path, expected: &Stamp) -> io::Result<()> {
    let (_guards, mut file) = open(path, true)?;
    if stamp(&mut file)? != *expected {
        return Err(invalid("Файл изменился после предварительного просмотра"));
    }
    set_delete(&file, true)
}

fn finish_cleanup(
    helper: &Path,
    helper_stamp: Option<&Stamp>,
    index: &Path,
    index_stamp: Option<&Stamp>,
) -> io::Result<()> {
    let checked = |path: &Path, expected: &Stamp| {
        let (parents, mut file) = open(path, true)?;
        if stamp(&mut file)? != *expected {
            return Err(invalid("Служебный файл был заменён"));
        }
        Ok((parents, file))
    };
    let helper = helper_stamp
        .map(|value| checked(helper, value))
        .transpose()?;
    let index = index_stamp.map(|value| checked(index, value)).transpose()?;
    if let Some((_, file)) = &helper {
        set_delete(file, true)?;
    }
    if let Some((_, file)) = &index {
        if let Err(error) = set_delete(file, true) {
            if let Some((_, file)) = &helper {
                let _ = set_delete(file, false);
            }
            return Err(error);
        }
    }
    Ok(())
}

fn apply(root: &Path, plan: &Plan) -> io::Result<usize> {
    let _root = pin_directory(root)?;
    let list = load(root)?;
    if !list.installed || list.install != plan.install {
        return Err(invalid("План относится к другой установке NexPad"));
    }
    let mut skipped = plan.skipped;
    let helper = root.join(MAINTENANCE);
    for (path, receipt) in &list.files {
        if path == &helper || !selected(receipt.kind, plan.full) {
            continue;
        }
        let Some(expected) = plan.files.get(path) else {
            // A file registered after preview was not confirmed for removal.
            if plan.skipped == 0 && fs::symlink_metadata(path).is_ok() {
                skipped += 1;
            }
            continue;
        };
        if !allowed(root, path, receipt.kind)
            || !matches(receipt, expected)
            || delete_checked(path, expected).is_err()
        {
            skipped += 1;
        }
    }
    if plan.autostart
        && list.autostart
        && crate::shell::remove_registered_for(&root.join(PROGRAM)).is_err()
    {
        skipped += 1;
    }
    if skipped == 0 {
        let helper_stamp = plan.files.get(&helper);
        let index_stamp = if plan.full { plan.index.as_ref() } else { None };
        if helper_stamp.is_some_and(|expected| {
            !list
                .files
                .get(&helper)
                .is_some_and(|receipt| matches(receipt, expected))
        }) || finish_cleanup(&helper, helper_stamp, &root.join(INDEX), index_stamp).is_err()
        {
            skipped += 1;
        }
    }
    Ok(skipped)
}

pub fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let _guards = pin_directory(path.parent().ok_or_else(|| invalid("Нет выходной папки"))?)?;
    File::create_new(path)?.write_all(bytes)
}

fn plan_text(root: &Path, plan: &Plan) -> String {
    let mut text = String::new();
    for path in plan.files.keys() {
        text.push_str(&format!("{}\r\n", path.display()));
    }
    if plan.index.is_some() {
        text.push_str(&format!("{}\r\n", root.join(INDEX).display()));
    }
    if plan.autostart {
        text.push_str("Автозапуск текущего пользователя · NexPad\r\n");
    }
    if plan.skipped > 0 {
        text.push_str(&format!(
            "\r\nБудут сохранены недоступные, изменённые или занятые файлы: {}\r\n",
            plan.skipped
        ));
    }
    text
}

// Installer entry points run before tray handling, config migration or display enumeration.
pub fn maintenance(args: &[OsString]) -> Option<i32> {
    let command = args.first()?.to_str()?;
    if !matches!(
        command,
        "--setup-check" | "--setup-register" | "--setup-preview" | "--setup-remove"
    ) {
        return None;
    }
    let result = (|| {
        let root = Path::new(
            args.get(1)
                .ok_or_else(|| invalid("Нет каталога установки"))?,
        );
        if crate::shell::present() {
            return Err(invalid("Сначала выйдите из NexPad"));
        }
        match (command, args.len()) {
            ("--setup-check", 2) => {
                check_install_root(root)?;
                Ok(0)
            }
            ("--setup-register", 3 | 4) => {
                let sha = args[2]
                    .to_str()
                    .filter(|text| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| invalid("Ожидалась контрольная сумма пакета"))?;
                register(root, Some(sha))?;
                if args.get(3).is_some_and(|arg| arg == "--shortcut") {
                    let executable = root.join(PROGRAM);
                    unsafe {
                        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 2);
                    }
                    let link = crate::shell::shortcut_for(None, &executable)
                        .map_err(|error| invalid(&error.to_string()))?;
                    let mut list = load(root)?;
                    list.files
                        .insert(link.clone(), receipt(root, &link, Kind::Shortcut)?);
                    save(root, &list)?;
                }
                Ok(0)
            }
            ("--setup-preview", 5) => {
                let full = match args[2].to_str() {
                    Some("full") => true,
                    Some("standard") => false,
                    _ => return Err(invalid("Неизвестный режим удаления")),
                };
                let plan = preview(root, full)?;
                write_new(Path::new(&args[3]), &serde_json::to_vec(&plan)?)?;
                let mut utf8 = vec![0xef, 0xbb, 0xbf];
                utf8.extend_from_slice(plan_text(root, &plan).as_bytes());
                write_new(Path::new(&args[4]), &utf8)?;
                Ok(0)
            }
            ("--setup-remove", 3) => {
                let plan = read_json(Path::new(&args[2]))?;
                Ok(if apply(root, &plan)? == 0 { 0 } else { 1 })
            }
            _ => Err(invalid("Неверные параметры обслуживания NexPad")),
        }
    })();
    Some(result.unwrap_or(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("NexPad проверка {}", new_id().unwrap()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn setup(&self, name: &str) -> PathBuf {
            let root = self.0.join(name);
            check_install_root(&root).unwrap();
            fs::create_dir_all(root.join("data/logs")).unwrap();
            fs::write(root.join(PROGRAM), "synthetic binary").unwrap();
            fs::write(root.join(MAINTENANCE), "synthetic maintenance").unwrap();
            assert!(check_install_root(&root).is_err());
            register(&root, None).unwrap();
            check_install_root(&root).unwrap();
            root
        }

        fn own(&self, root: &Path, path: &Path, kind: Kind, content: &str) {
            fs::write(path, content).unwrap();
            let mut list = load(root).unwrap();
            list.files
                .insert(path.to_owned(), receipt(root, path, kind).unwrap());
            save(root, &list).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // The UUID root was created by this fixture.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn update_backup_preview_and_delete_preserve_unmanaged_files() {
        let fixture = Fixture::new();
        let root = fixture.setup("NexPad");
        let managed = root.join("NexPad.123.bak");
        let unmanaged = root.join("NexPad.456.bak");
        fixture.own(&root, &managed, Kind::Data, "known backup");
        fs::write(&unmanaged, "foreign backup").unwrap();
        let preview = owned_update_backups(&root).unwrap();
        assert_eq!(preview.len(), 1);
        assert!(managed.exists());
        fs::write(&managed, "changed after preview").unwrap();
        assert!(delete_update_backup(&root, &preview[0]).is_err());
        assert_eq!(
            fs::read_to_string(&managed).unwrap(),
            "changed after preview"
        );
        fixture.own(&root, &managed, Kind::Data, "known backup");
        let preview = owned_update_backups(&root).unwrap();
        delete_update_backup(&root, &preview[0]).unwrap();
        assert!(!managed.exists());
        assert_eq!(fs::read_to_string(&unmanaged).unwrap(), "foreign backup");
        assert!(root.join(PROGRAM).exists());
    }

    #[test]
    fn standard_keeps_data_full_previews_exact_paths() {
        let fixture = Fixture::new();
        let root = fixture.setup("NexPad");
        let data = root.join("data/profiles.json");
        fixture.own(&root, &data, Kind::Data, "profiles");
        let external = fixture.0.join("NexPad (2).lnk");
        fixture.own(&root, &external, Kind::Shortcut, "link");
        let logs = fixture.0.join("Журналы пользователя");
        fs::create_dir(&logs).unwrap();
        let own_log = logs.join("NexPad-journal-1-2.log");
        fixture.own(&root, &own_log, Kind::Journal, "journal");
        let foreign = logs.join("keep.txt");
        fs::write(&foreign, "keep").unwrap();

        let full = preview(&root, true).unwrap();
        let displayed = plan_text(&root, &full);
        for path in [&data, &external, &own_log] {
            assert!(displayed.contains(&*path.to_string_lossy()));
        }
        assert!(!displayed.contains("keep.txt"));
        let normal = preview(&root, false).unwrap();
        assert_eq!(apply(&root, &normal).unwrap(), 0);
        assert!(data.exists() && own_log.exists() && foreign.exists());
        assert!(!root.join(PROGRAM).exists() && !external.exists());

        let full = preview(&root, true).unwrap();
        assert_eq!(apply(&root, &full).unwrap(), 0);
        assert!(!data.exists() && !own_log.exists() && !root.join(INDEX).exists());
        assert!(logs.is_dir() && foreign.exists());
    }

    #[test]
    fn rejects_other_install_and_revalidates_edited_replaced_and_locked_files() {
        let fixture = Fixture::new();
        let root = fixture.setup("Первая копия");
        let other = fixture.setup("Вторая копия");
        let profile = root.join("data/profiles.json");
        let link = fixture.0.join("NexPad.lnk");
        let log = root.join("data/logs/NexPad-journal-1-2.log");
        fixture.own(&root, &profile, Kind::Data, "original profile");
        fixture.own(&root, &link, Kind::Shortcut, "original shortcut");
        fixture.own(&root, &log, Kind::Journal, "original log");
        let plan = preview(&root, true).unwrap();
        assert!(apply(&other, &plan).is_err());

        fs::write(&profile, "changed in place").unwrap();
        fs::rename(&link, fixture.0.join("original-file.txt")).unwrap();
        fs::write(&link, "replacement shortcut").unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&log)
            .unwrap();
        assert_eq!(apply(&root, &plan).unwrap(), 3);
        drop(lock);
        assert!(root.join(INDEX).exists() && root.join(MAINTENANCE).exists());
        assert_eq!(fs::read_to_string(&profile).unwrap(), "changed in place");
        assert_eq!(fs::read_to_string(&link).unwrap(), "replacement shortcut");
        assert_eq!(fs::read_to_string(&log).unwrap(), "original log");
    }

    #[test]
    fn skips_hard_links_and_junctions() {
        use std::os::windows::process::CommandExt;

        let fixture = Fixture::new();
        let root = fixture.setup("Root");
        let target = fixture.0.join("Цель");
        fs::create_dir(&target).unwrap();
        let profile = target.join("profiles.json");
        fixture.own(&root, &profile, Kind::Data, "profile");
        let plan = preview(&root, true).unwrap();

        let link = fixture.0.join("Связь");
        let status = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .creation_flags(0x0800_0000)
            .output()
            .unwrap();
        assert!(status.status.success(), "fixture junction was not created");
        assert!(pin_directory(&link).is_err());
        assert!(open(&link.join("profiles.json"), true).is_err());
        fs::remove_dir(&link).unwrap();

        let alias = fixture.0.join("Hardlink.txt");
        fs::hard_link(&profile, &alias).unwrap();
        assert_eq!(apply(&root, &plan).unwrap(), 1);
        assert!(profile.exists() && alias.exists());
    }
}
