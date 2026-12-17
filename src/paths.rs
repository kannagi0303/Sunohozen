use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const SONGS: &str = "Songs";
pub const GROUPS: &str = "Data/Families";
pub const SETTINGS: &str = concat!(env!("CARGO_BIN_NAME"), ".yaml");

fn root_for(exe: &Path) -> io::Result<&Path> {
    let bin = exe.parent().ok_or(io::ErrorKind::NotFound)?;
    if matches!(
        bin.file_name().and_then(|s| s.to_str()),
        Some("debug" | "release")
    ) && let Some(target) = bin.parent()
        && target.file_name().is_some_and(|n| n == "target")
        && let Some(project) = target.parent()
        && project.join("src/main.rs").is_file()
        && fs::read_to_string(project.join("Cargo.toml")).is_ok_and(|m| {
            m.lines()
                .any(|l| l.trim() == concat!("name = \"", env!("CARGO_PKG_NAME"), "\""))
        })
    {
        return Ok(project);
    }
    Ok(bin)
}

pub fn root() -> io::Result<PathBuf> {
    Ok(root_for(&std::env::current_exe()?)?.to_owned())
}

pub fn prepare(root: &Path) -> io::Result<()> {
    for dir in [SONGS, "Data/Cache"] {
        fs::create_dir_all(root.join(dir))?;
    }
    let file = root.join(SETTINGS);
    if !file.try_exists()? {
        let mut tmp = tempfile::NamedTempFile::new_in(root)?;
        use std::io::Write;
        match fs::File::open(root.join("SunoLibrary.yaml")) {
            Ok(mut previous) => {
                io::copy(&mut previous, &mut tmp)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                tmp.write_all(b"volume: 70\ngrid_columns: 0\nskip_connection: 0\n")?;
            }
            Err(e) => return Err(e),
        }
        if let Err(e) = tmp.persist_noclobber(file)
            && e.error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e.error);
        }
    }
    Ok(())
}

pub fn write_lock(root: &Path) -> Result<fs::File, &'static str> {
    let data = root.join("Data");
    fs::create_dir_all(&data).map_err(|_| "無法建立資料目錄")?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data.join(".backup.lock"))
        .map_err(|_| "無法開啟備份鎖")?;
    lock.try_lock().map_err(|_| "其他程序正在保存資料")?;
    Ok(lock)
}

// Keep the handle for the lifetime of this portable instance. A stale file is harmless.
pub(crate) fn instance_lock(root: &Path) -> Result<fs::File, &'static str> {
    let dir = root.join("Data");
    fs::create_dir_all(&dir).map_err(|_| "OpenLibraryFailed")?;
    let file = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(".instance.lock"))
        .map_err(|_| "OpenLibraryFailed")?;
    file.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => "AlreadyRunning",
        _ => "OpenLibraryFailed",
    })?;
    Ok(file)
}
