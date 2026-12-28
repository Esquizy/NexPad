use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

static DATA: OnceLock<PathBuf> = OnceLock::new();
const DATA_DIR: &str = "data";

pub fn data() -> &'static Path {
    DATA.get().expect("data directory initialized")
}

pub fn copy_new(source: &Path, target: &Path) -> io::Result<()> {
    let mut input = File::open(source)?;
    let mut output = File::create_new(target)?;
    let result = io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
    drop(output);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

pub fn verify_writable(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let probe = folder.join(format!(".nexpad-write-check-{}", std::process::id()));
    File::create_new(&probe)?;
    fs::remove_file(probe)
}

fn prepare(root: &Path) -> io::Result<PathBuf> {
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
            match copy_new(&src, &data.join(name)) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                result => result?,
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
    let data = if root.join(DATA_DIR).is_dir() {
        prepare(root)?
    } else {
        loop {
            let question = format!(
                "Где хранить NexPad?\n\nДа — использовать здесь:\n{}\n\nНет — выбрать другую папку.",
                root.display()
            );
            match crate::shell::message(&question, true) {
                6 => match prepare(root) {
                    Ok(data) => break data,
                    Err(error) => {
                        crate::shell::message(&format!("Папка недоступна. {error}"), false);
                    }
                },
                7 => {
                    let Some(folder) = crate::shell::choose_folder("Где хранить NexPad?")
                    else {
                        continue;
                    };
                    if folder.canonicalize()? == root.canonicalize()? {
                        match prepare(root) {
                            Ok(data) => break data,
                            Err(error) => {
                                crate::shell::message(&format!("Папка недоступна. {error}"), false);
                                continue;
                            }
                        }
                    }
                    let target = folder.join("NexPad.exe");
                    let relocate = || {
                        prepare(&folder)?;
                        copy_new(&exe, &target)?;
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
