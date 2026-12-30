//! Explicit, opt-in removal of Orbit's per-user data. Never read the game list.
use std::{
    ffi::c_void,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
    time::Duration,
};

#[link(name = "kernel32")]
extern "system" {
    fn SetFileInformationByHandle(
        handle: *mut c_void,
        class: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
}

const FILES: [&str; 4] = ["games.txt", "motion.txt", "player.html", "downloads.txt"];
const PROFILES: [&str; 3] = ["Web", "Player", "Internet"];

fn unexpected() -> io::Error {
    ErrorKind::InvalidData.into()
}

// Deny rename/delete sharing while inspecting a node or descending through it.
// FILE_FLAG_OPEN_REPARSE_POINT makes metadata describe the link itself.
fn open(path: &Path, directory: bool, delete: bool) -> io::Result<Option<File>> {
    const READ_ATTRIBUTES: u32 = 0x80;
    const DELETE: u32 = 0x10000;
    const BACKUP_SEMANTICS: u32 = 0x02000000;
    const OPEN_REPARSE_POINT: u32 = 0x00200000;
    let file = match OpenOptions::new()
        .access_mode(READ_ATTRIBUTES | if delete { DELETE } else { 0 })
        .share_mode(3)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if meta.file_attributes() & 0x400 != 0
        || meta.is_dir() != directory
        || (!directory && !meta.is_file())
    {
        return Err(unexpected());
    }
    Ok(Some(file))
}

// Delete by the same handle we checked. The OS only removes empty directories.
fn remove(file: File) -> io::Result<()> {
    const FILE_DISPOSITION_INFO: u32 = 4;
    let delete = 1u8;
    let ok = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FILE_DISPOSITION_INFO,
            (&delete as *const u8).cast(),
            1,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn remove_if_empty(dir: File, path: &Path) -> io::Result<()> {
    if fs::read_dir(path)?.next().transpose()?.is_some() {
        return Ok(());
    }
    match remove(dir) {
        Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => Ok(()),
        result => result,
    }
}

// Only the EBWebView subtrees can be walked recursively. Keep the handles of
// every ancestor open, reject reparse points inside the cache, and use a stack
// instead of recursive calls for deep Chromium profile paths.
fn remove_profile(dir: &Path) -> io::Result<()> {
    let Some(parent) = open(dir, true, true)? else {
        return Ok(());
    };
    let profile = dir.join("EBWebView");
    if let Some(root) = open(&profile, true, true)? {
        let mut stack = vec![(root, fs::read_dir(&profile)?)];
        while let Some((_, entries)) = stack.last_mut() {
            let Some(entry) = entries.next().transpose()? else {
                let (folder, entries) = stack.pop().unwrap();
                drop(entries);
                remove(folder)?;
                continue;
            };
            let path = entry.path();
            let is_dir = entry.file_type()?.is_dir();
            let Some(child) = open(&path, is_dir, true)? else {
                continue;
            };
            if is_dir {
                stack.push((child, fs::read_dir(&path)?));
            } else {
                remove(child)?;
            }
        }
    }
    remove_if_empty(parent, dir)
}

fn attempt(local: &Path) -> io::Result<()> {
    let mut parts = local.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(unexpected());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(unexpected());
    };
    if !matches!(parts.next(), Some(Component::RootDir))
        || !matches!(
            unsafe { GetDriveTypeW([letter as u16, 58, 92, 0].as_ptr()) },
            2 | 3
        )
    {
        return Err(unexpected());
    }
    let mut base = PathBuf::from(format!("{}:\\", letter as char));
    let mut ancestors = Vec::new();
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(unexpected());
        };
        if name.encode_wide().any(|c| c == 0 || c == 58) {
            return Err(unexpected());
        }
        base.push(name);
        let Some(folder) = open(&base, true, false)? else {
            return Ok(());
        };
        ancestors.push(folder);
    }
    if ancestors.is_empty() {
        return Err(unexpected());
    }
    let path = base.join("OrbitTV");
    let Some(root) = open(&path, true, true)? else {
        return Ok(());
    };
    for name in FILES {
        if let Some(file) = open(&path.join(name), false, true)? {
            remove(file)?;
        }
    }
    for name in PROFILES {
        remove_profile(&path.join(name))?;
    }
    remove_if_empty(root, &path)
}

fn clear_at(local: &Path) -> bool {
    // Chromium can keep files locked for a moment after its host window closes.
    for delay in [0, 100, 200, 400, 800, 1200, 1500] {
        if delay != 0 {
            std::thread::sleep(Duration::from_millis(delay));
        }
        match attempt(local) {
            Ok(()) => return true,
            Err(err) if err.kind() == ErrorKind::InvalidData => return false,
            Err(_) => continue,
        }
    }
    false
}

pub fn clear() -> bool {
    #[cfg(not(test))]
    {
        std::env::var_os("LOCALAPPDATA").is_some_and(|path| clear_at(Path::new(&path)))
    }
    #[cfg(test)]
    {
        // Unit tests must never obtain the real user's application data location.
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_is_limited_to_orbit_data() {
        assert!(!clear());
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let target = std::env::current_dir().unwrap().join("target");
        let local = target.join(format!("orbit-cleanup-{}-{id}", std::process::id()));
        fs::create_dir(&local).unwrap();
        let app = local.join("OrbitTV");
        assert!(clear_at(&local));
        fs::create_dir(&app).unwrap();
        let foreign = app.join("other.txt");
        fs::write(&foreign, b"keep").unwrap();
        for name in FILES {
            fs::write(app.join(name), b"test").unwrap();
        }
        for name in PROFILES {
            let cache = app.join(name).join("EBWebView/Default/Cache");
            fs::create_dir_all(&cache).unwrap();
            fs::write(cache.join("cache.bin"), b"test").unwrap();
        }
        let sibling = app.join("Web/keep.dat");
        fs::write(&sibling, b"keep").unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(app.join("Player/EBWebView/Default/Cache/cache.bin"))
            .unwrap();
        assert!(attempt(&local).is_err());
        drop(lock);
        assert!(clear_at(&local));
        assert!(clear_at(&local));
        assert_eq!(fs::read(&foreign).unwrap(), b"keep");
        assert_eq!(fs::read(&sibling).unwrap(), b"keep");
        assert!(!app.join("Web/EBWebView").exists());
        assert!(!app.join("Player").exists());
        for name in FILES {
            assert!(!app.join(name).exists());
        }
        let unexpected = app.join("games.txt");
        fs::create_dir(&unexpected).unwrap();
        assert!(!clear_at(&local));
        assert!(unexpected.is_dir());
        fs::remove_dir(unexpected).unwrap();
        let link = app.join("Player");
        if std::os::windows::fs::symlink_dir(app.join("Web"), &link).is_ok() {
            assert!(!clear_at(&local));
            assert!(sibling.exists());
            fs::remove_dir(&link).unwrap();
        }
        fs::remove_file(sibling).unwrap();
        fs::remove_file(foreign).unwrap();
        assert!(clear_at(&local));
        assert!(!app.exists());
        fs::remove_dir(local).unwrap();
    }
}
