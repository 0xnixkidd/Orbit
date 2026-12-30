//! Only locally completed files are launch candidates. Persist plain components,
//! never executable command lines, full URLs, or absolute paths from the web.
use super::{kind, origin, Entry, Outcome, State};
#[cfg(not(test))]
use ::windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
use ::windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            GetDriveTypeW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        },
        System::Com::{
            CoCreateGuid, CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::{
            Shell::{AttachmentServices, IAttachmentExecute, ShellExecuteW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};
#[cfg(not(test))]
use webview2_com::CoTaskMemPWSTR;

pub(super) const CHECK_FAILED: &str = "Не удалось проверить файл. Запуск в Orbit недоступен.";
const ZONE_ERROR: &str = "Windows не подтвердила метку интернет-зоны. Запуск в Orbit недоступен.";
const FOLDER: &str = "Проверь доступ к локальной папке «Загрузки» и свободное место.";
const CHANGED: &str = "Файл изменился или был перемещён. Загрузи его заново.";
const NO_LINK: u32 = 0x0020_0000;
const DIRECTORY: u32 = 0x0200_0000;
const REPARSE: u32 = 0x400;
const LIMIT: usize = 512;
pub(super) type Guard = Vec<File>;

#[derive(Clone)]
pub(super) struct Target {
    pub key: String,
    pub name: String,
    pub host: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Identity {
    pub volume: u32,
    pub index: u64,
    pub written: u64,
    pub size: u64,
}
fn combine(hi: u32, lo: u32) -> u64 {
    (u64::from(hi) << 32) | u64::from(lo)
}
fn identify(file: &File) -> Outcome<Identity> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(|_| CHANGED)?;
    if info.dwFileAttributes & (REPARSE | 0x10) != 0 || info.nNumberOfLinks != 1 {
        return Err(CHANGED);
    }
    Ok(Identity {
        volume: info.dwVolumeSerialNumber,
        index: combine(info.nFileIndexHigh, info.nFileIndexLow),
        written: combine(
            info.ftLastWriteTime.dwHighDateTime,
            info.ftLastWriteTime.dwLowDateTime,
        ),
        size: combine(info.nFileSizeHigh, info.nFileSizeLow),
    })
}
#[cfg(test)]
fn downloads() -> Outcome<PathBuf> {
    let folder = std::env::current_dir()
        .map_err(|_| FOLDER)?
        .join("target")
        .join(format!("orbit-test-downloads-{}", std::process::id()));
    let _locks = guard(&folder, true)?;
    Ok(folder.join("Orbit"))
}
#[cfg(not(test))]
fn downloads() -> Outcome<PathBuf> {
    let ptr = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) }
        .map_err(|_| FOLDER)?;
    let folder = PathBuf::from(CoTaskMemPWSTR::from(ptr).to_string());
    Ok(folder.join("Orbit"))
}
// Keep the hierarchy stable even if the user has redirected a known folder.
// No UNC paths, mapped network drives, symlinks or junctions.
fn guard(path: &Path, create_last: bool) -> Outcome<Guard> {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(FOLDER);
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(FOLDER);
    };
    if parts.next() != Some(Component::RootDir) {
        return Err(FOLDER);
    }
    let mut base = PathBuf::from(format!("{}:\\", letter as char));
    if !matches!(
        unsafe { GetDriveTypeW(&HSTRING::from(base.as_os_str())) },
        2 | 3
    ) {
        return Err(FOLDER);
    }
    let mut locks = vec![];
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(FOLDER);
        };
        base.push(name);
        if create_last && base == path {
            match fs::create_dir(&base) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                _ => return Err(FOLDER),
            }
        }
        let handle = OpenOptions::new()
            .access_mode(0x80)
            .share_mode(3)
            .custom_flags(NO_LINK | DIRECTORY)
            .open(&base)
            .map_err(|_| FOLDER)?;
        let meta = handle.metadata().map_err(|_| FOLDER)?;
        if !meta.is_dir() || meta.file_attributes() & REPARSE != 0 {
            return Err(FOLDER);
        }
        locks.push(handle);
    }
    Ok(locks)
}
fn data_file(path: &Path) -> Outcome<File> {
    let f = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(NO_LINK)
        .open(path)
        .map_err(|_| CHANGED)?;
    identify(&f)?;
    Ok(f)
}
fn internet_zone(data: &str) -> bool {
    let mut lines = data.trim_start_matches('\u{feff}').lines();
    if lines.next() != Some("[ZoneTransfer]") {
        return false;
    }
    let mut ids = lines.filter_map(|line| line.trim().strip_prefix("ZoneId="));
    matches!(ids.next(), Some("3" | "4")) && ids.next().is_none()
}
fn has_zone(path: &Path) -> bool {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let Ok(f) = OpenOptions::new()
        .read(true)
        .custom_flags(NO_LINK)
        .open(Path::new(&stream))
    else {
        return false;
    };
    let mut bytes = Vec::new();
    if f.take(65536).read_to_end(&mut bytes).is_err() {
        return false;
    }
    internet_zone(&String::from_utf8_lossy(&bytes))
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
fn mark_if_missing(path: &Path, host: &str) -> Outcome<()> {
    if has_zone(path) {
        return Ok(());
    }
    // The browser normally sets MOTW itself. If missing, ask Attachment
    // Services to run the system policy and record provenance. Never strip it.
    let call = || unsafe {
        let attachment: IAttachmentExecute =
            CoCreateInstance(&AttachmentServices, None, CLSCTX_INPROC_SERVER)?;
        attachment.SetLocalPath(&HSTRING::from(path.as_os_str()))?;
        attachment.SetSource(&HSTRING::from(format!("https://{host}/")))?;
        attachment.Save()
    };
    call().map_err(|_| ZONE_ERROR)?;
    if !has_zone(path) {
        return Err(ZONE_ERROR);
    }
    Ok(())
}

impl Target {
    fn valid(&self) -> bool {
        self.key.len() == 16
            && self.key.bytes().all(|b| b.is_ascii_hexdigit())
            && kind(&self.name).is_some()
            && origin(&format!("https://{}/", self.host)) == Some(self.host.as_str())
    }
    fn under(&self, base: &Path) -> Outcome<PathBuf> {
        if !self.valid() {
            return Err(FOLDER);
        }
        let slug = self.name.chars().take(16).collect::<String>();
        let path = base.join(format!("{slug} - {}", self.key)).join(&self.name);
        if path.as_os_str().len() > 240 {
            return Err("Слишком длинное имя файла или путь загрузки.");
        }
        Ok(path)
    }
    pub fn path(&self) -> Outcome<PathBuf> {
        self.under(&downloads()?)
    }
    pub fn reserve(name: &str, host: &str) -> Outcome<(Self, PathBuf, Guard)> {
        let key = unsafe { CoCreateGuid() }.map_err(|_| FOLDER)?.to_u128();
        let target = Self {
            key: format!("{:016x}", key as u64),
            name: name.to_owned(),
            host: host.to_owned(),
        };
        let root = downloads()?;
        let path = target.under(&root)?;
        let parent = path.parent().ok_or(FOLDER)?;
        let _base = guard(&root, true)?;
        // WebView2 can replace an existing destination. Every download gets a
        // freshly created private directory, even for repeated identical names.
        fs::create_dir(parent).map_err(|_| FOLDER)?;
        let locks = guard(parent, false)?;
        if !matches!(fs::symlink_metadata(&path),Err(ref e) if e.kind()==std::io::ErrorKind::NotFound)
        {
            return Err(FOLDER);
        }
        Ok((target, path, locks))
    }
    pub fn verify(&self, expected_path: &Path, received: u64) -> Outcome<Identity> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }.map_err(|_| CHECK_FAILED)?;
        let _apartment = Apartment;
        let path = self.path()?;
        if expected_path != path {
            return Err(CHANGED);
        }
        let _locks = guard(path.parent().ok_or(FOLDER)?, false)?;
        let before = identify(&data_file(&path)?)?;
        if received == 0 || before.size != received {
            return Err(CHECK_FAILED);
        }
        mark_if_missing(&path, &self.host)?;
        let id = identify(&data_file(&path)?)?;
        if before.index != id.index || before.volume != id.volume || before.size != id.size {
            return Err(CHANGED);
        }
        Ok(id)
    }
    pub fn launch(&self, expected: Identity) -> Outcome<()> {
        let path = self.path()?;
        let dir = path.parent().ok_or(FOLDER)?;
        let _locks = guard(dir, false)?;
        // Re-open without delete or write sharing, check the stored file's
        // identity and MOTW again, and keep this handle through ShellExecute.
        let f = data_file(&path)?;
        if identify(&f)? != expected || expected.size == 0 {
            return Err(CHANGED);
        }
        if !has_zone(&path) {
            return Err(ZONE_ERROR);
        }
        let code = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(path.as_os_str()),
                PCWSTR::null(),
                &HSTRING::from(dir.as_os_str()),
                SW_SHOWNORMAL,
            )
        };
        if code.0 as isize <= 32 {
            return Err("Windows не открыла файл. Для архива может понадобиться архиватор.");
        }
        Ok(())
    }
}
fn history_path() -> Outcome<PathBuf> {
    #[cfg(test)]
    let base = std::env::current_dir()
        .map_err(|_| FOLDER)?
        .join("target")
        .join(format!(
            "test-dl-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
    #[cfg(not(test))]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(FOLDER)?).join("OrbitTV");
    Ok(base.join("downloads.txt"))
}
fn serialize(t: &Target, id: Identity) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        t.key, t.name, t.host, id.volume, id.index, id.written, id.size
    )
}
fn parse(line: &str) -> Option<Entry> {
    let mut p = line.split('\t');
    let target = Target {
        key: p.next()?.into(),
        name: p.next()?.into(),
        host: p.next()?.into(),
    };
    if !target.valid() {
        return None;
    }
    let id = Identity {
        volume: p.next()?.parse().ok()?,
        index: p.next()?.parse().ok()?,
        written: p.next()?.parse().ok()?,
        size: p.next()?.parse().ok()?,
    };
    if p.next().is_some() || id.size == 0 {
        return None;
    }
    Some(Entry {
        target,
        total: id.size,
        received: id.size,
        state: State::Ready(id),
    })
}
pub(super) fn history() -> Vec<Entry> {
    fn read() -> Outcome<Vec<Entry>> {
        let p = history_path()?;
        let _locks = guard(p.parent().ok_or(FOLDER)?, false)?;
        let f = data_file(&p)?;
        let mut buf = String::new();
        f.take(512 * 1024)
            .read_to_string(&mut buf)
            .map_err(|_| FOLDER)?;
        Ok(buf.lines().filter_map(parse).take(LIMIT).collect())
    }
    read().unwrap_or_default()
}
pub(super) fn remember(rows: &[Entry]) -> Outcome<()> {
    let p = history_path()?;
    let _locks = guard(p.parent().ok_or(FOLDER)?, true)?;
    let mut data = String::new();
    for (t, id) in rows
        .iter()
        .filter_map(|r| {
            if let State::Ready(id) = r.state {
                Some((&r.target, id))
            } else {
                None
            }
        })
        .take(LIMIT)
    {
        data.push_str(&serialize(t, id));
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(NO_LINK)
        .open(&p)
        .map_err(|_| FOLDER)?;
    identify(&file)?;
    file.set_len(0)
        .and_then(|()| file.write_all(data.as_bytes()))
        .map_err(|_| FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_cannot_supply_a_path_or_alternate_stream() {
        let t = Target {
            key: "1122334455667788".into(),
            name: "Игра 2.exe".into(),
            host: "cdn.example.org".into(),
        };
        let id = Identity {
            volume: 1,
            index: 12,
            written: 123,
            size: 456,
        };
        let row = serialize(&t, id);
        let parsed = parse(row.trim_end()).unwrap();
        assert_eq!(parsed.target.name, t.name);
        assert!(matches!(parsed.state,State::Ready(r) if r==id));
        for bad in [
            "a.exe:stream",
            "..\\evil.exe",
            "C:\\game.msi",
            "game.vbs",
            "evil\t.exe",
        ] {
            assert!(parse(row.trim_end().replace(&t.name, bad).as_str()).is_none());
        }
        assert!(parse(row.trim_end().replace(&t.key, "..").as_str()).is_none());
        assert!(parse(row.trim_end().replace(&t.host, "other.org/path").as_str()).is_none());
    }
    #[test]
    fn a_missing_or_ambiguous_zone_blocks_launch() {
        assert!(internet_zone(
            "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://site.example"
        ));
        for sample in [
            "",
            "ZoneId=3",
            "[ZoneTransfer]\nZoneId=0",
            "[ZoneTransfer]\nZoneId=3\nZoneId=2",
        ] {
            assert!(!internet_zone(sample));
        }
    }
}
