use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::OnceLock,
};

static DATA: OnceLock<PathBuf> = OnceLock::new();
const DATA_DIR: &str = "data";
const CHANNEL_OFFER: &str = "NexPad.channel";
const ROOT_SETTINGS: &str = "NexPad.data-root.json";
pub fn record(path: &Path, kind: &str) -> io::Result<()> {
    crate::ownership::remember(path, kind)
}

pub fn can_claim(path: &Path) -> bool {
    program_root().is_ok_and(|root| crate::ownership::can_replace(&root, path))
}

pub fn forget(path: &Path) {
    crate::ownership::forget(path);
}
pub fn program_root() -> io::Result<PathBuf> {
    std::env::current_exe()?
        .parent()
        .map(Path::to_owned)
        .ok_or_else(|| io::Error::other("Нет папки NexPad"))
}

fn default_data(root: &Path) -> PathBuf {
    let packaged = root.join(DATA_DIR);
    if crate::ownership::is_installed(root)
        || packaged.is_dir()
        || root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("NexPad"))
    {
        packaged
    } else {
        root.join("NexPad").join(DATA_DIR)
    }
}

fn stored_root(root: &Path) -> io::Result<Option<PathBuf>> {
    match fs::read(root.join(ROOT_SETTINGS)) {
        Ok(bytes) => {
            let path: PathBuf = serde_json::from_slice(&bytes)?;
            if !path.is_absolute() {
                return Err(io::Error::other("Путь к данным должен быть абсолютным"));
            }
            Ok(Some(path))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn move_data(target: &Path) -> io::Result<bool> {
    let source = data();
    let target = target.join("NexPad").join(DATA_DIR);
    if source == target {
        return Ok(false);
    }
    let root = program_root()?;
    verify_writable(&root)?;
    if target.exists() {
        if target.canonicalize()? == source.canonicalize()? {
            return Ok(false);
        }
        return Err(io::Error::other(
            "В выбранной папке уже есть хранилище NexPad",
        ));
    }
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("Нет папки назначения"))?;
    verify_writable(parent)?;
    let stage = parent.join(format!(
        ".nexpad-data-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&stage)?;
    for name in [
        "profiles.json",
        "settings",
        "log-folder.json",
        "profiles-invalid.json",
    ] {
        let path = source.join(name);
        if path.is_file() {
            copy_new(&path, &stage.join(name))?;
        }
    }
    let copied: Vec<_> = [
        "profiles.json",
        "settings",
        "log-folder.json",
        "profiles-invalid.json",
    ]
    .into_iter()
    .filter(|name| stage.join(name).is_file())
    .collect();
    let source_logs = source.join("logs");
    let logs = if source_logs.is_dir() {
        crate::journal::copy_default_logs(&source_logs, &stage.join("logs"))?
    } else {
        Vec::new()
    };
    fs::rename(&stage, &target)?;

    let locator = root.join(ROOT_SETTINGS);
    let known_locator = can_claim(&locator);
    let staged = root.join(format!(
        "NexPad.data-root.{}.tmp",
        crate::ownership::new_id()?
    ));
    fs::write(&staged, serde_json::to_vec(&target)?)?;
    fs::rename(&staged, &locator)?;
    for name in copied {
        let _ = record(&target.join(name), "settings");
    }
    for name in logs {
        let _ = record(&target.join("logs").join(name), "journal");
    }
    if known_locator {
        let _ = record(&locator, "settings");
    }
    Ok(true)
}

fn channel_offer(text: &str) -> crate::updates::Channel {
    use crate::updates::Channel;

    match text.trim() {
        "dev" => Channel::Dev,
        "test" => Channel::Test,
        _ => Channel::Main,
    }
}

pub fn offered_channel() -> crate::updates::Channel {
    use crate::updates::Channel;

    let Ok(root) = program_root() else {
        return Channel::Main;
    };
    let Ok(file) = File::open(root.join(CHANNEL_OFFER)) else {
        return Channel::Main;
    };
    let mut buffer = String::new();
    if file.take(17).read_to_string(&mut buffer).is_err() || buffer.len() > 16 {
        return Channel::Main;
    }
    channel_offer(&buffer)
}

#[test]
fn package_offer_only_accepts_known_channel_ids() {
    use crate::updates::Channel;

    assert_eq!(channel_offer("dev\r\n"), Channel::Dev);
    assert_eq!(channel_offer("test"), Channel::Test);
    for value in ["main", "", "preview", "TEST", "dev test", "test\nmain"] {
        assert_eq!(channel_offer(value), Channel::Main);
    }
}

pub fn initialized() -> bool {
    DATA.get().is_some()
}

pub fn data() -> &'static Path {
    DATA.get().expect("data directory initialized")
}

pub fn copy_new(source: &Path, target: &Path) -> io::Result<()> {
    let mut input = File::open(source)?;
    let _guards = crate::ownership::pin_directory(
        target
            .parent()
            .ok_or_else(|| io::Error::other("Нет папки назначения"))?,
    )?;
    let mut output = File::create_new(target)?;
    let id = crate::ownership::file_id(&output).ok();
    let result = io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
    drop(output);
    if result.is_err() {
        if let Some(id) = id {
            let _ = crate::ownership::remove_identified(target, id);
        }
    }
    result
}

pub fn verify_writable(folder: &Path) -> io::Result<()> {
    let ancestor = folder
        .ancestors()
        .find(|p| p.symlink_metadata().is_ok())
        .ok_or_else(|| io::Error::other("Исходный каталог недоступен"))?;
    let _parents = crate::ownership::pin_directory(ancestor)?;
    fs::create_dir_all(folder)?;
    let _guards = crate::ownership::pin_directory(folder)?;
    let probe = folder.join(format!(
        ".nexpad-write-check-{}",
        crate::ownership::new_id()?
    ));
    let _probe = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE)
        .open(probe)?;
    Ok(())
}
fn prepare(root: &Path) -> io::Result<PathBuf> {
    verify_writable(root)?;
    let data = root.join(DATA_DIR);
    verify_writable(&data)?;
    Ok(data)
}

fn legacy() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("NexPad");
    (path.join("profiles.json").is_file() || path.join("settings").is_file()).then_some(path)
}

fn migrate(data: &Path, old: &Path) -> io::Result<()> {
    for name in ["profiles.json", "settings"] {
        let src = old.join(name);
        if src.is_file() {
            let target = data.join(name);
            match copy_new(&src, &target) {
                Ok(()) => {
                    let _ = record(&target, "settings");
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(())
}

pub fn initialize() -> io::Result<bool> {
    let exe = std::env::current_exe()?;
    let root = exe
        .parent()
        .ok_or_else(|| io::Error::other("Нет папки NexPad"))?;
    let data = match stored_root(root)? {
        Some(configured) => {
            if !configured.is_dir() {
                return Err(io::Error::other(format!(
                    "Папка данных недоступна. Подключите прежний диск и повторите запуск. {}",
                    configured.display()
                )));
            }
            verify_writable(&configured)?;
            configured
        }
        None => {
            let default = default_data(root);
            match verify_writable(&default) {
                Ok(()) => default,
                Err(error) if crate::ownership::is_installed(root) => return Err(error),
                Err(initial_error) => loop {
                    crate::shell::message(
                        &format!(
                            "Нет доступа к папке данных. {}\n{initial_error}",
                            default.display()
                        ),
                        false,
                    );
                    match crate::shell::storage_choice(root) {
                        6 => match verify_writable(&default) {
                            Ok(()) => break default,
                            Err(_) => continue,
                        },
                        7 => {
                            let Some(folder) =
                                crate::shell::choose_folder("Куда поместить NexPad?")
                            else {
                                continue;
                            };
                            let folder = folder.join("NexPad");
                            let target = folder.join("NexPad_Portable_Launcher.exe");
                            let relocate = || {
                                prepare(&folder)?;
                                copy_new(&exe, &target)?;
                                let offer = root.join(CHANNEL_OFFER);
                                if offer.is_file() && !folder.join(CHANNEL_OFFER).exists() {
                                    if let Err(error) =
                                        copy_new(&offer, &folder.join(CHANNEL_OFFER))
                                    {
                                        let _ = fs::remove_file(&target);
                                        return Err(error);
                                    }
                                }
                                std::process::Command::new(&target)
                                    .args(std::env::args_os().skip(1))
                                    .spawn()?;
                                Ok::<_, io::Error>(())
                            };
                            match relocate() {
                                Ok(()) => return Ok(false),
                                Err(error) => {
                                    crate::shell::message(
                                        &format!("Не удалось разместить NexPad. {error}"),
                                        false,
                                    );
                                }
                            }
                        }
                        _ => return Ok(false),
                    }
                },
            }
        }
    };
    if !data.join("profiles.json").exists() {
        if let Some(old) = legacy() {
            if crate::shell::message(
                "Перенести прежние настройки NexPad? Исходные файлы сохранятся.",
                true,
            ) == 6
            {
                migrate(&data, &old)?;
            }
        }
    }
    let _ = DATA.set(data);
    Ok(true)
}
