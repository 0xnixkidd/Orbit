//! Local-only file picker and read-only game discovery for Windows.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    io::Read,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, PathBuf, Prefix},
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(
        root: *const u16,
        available: *mut u64,
        total: *mut u64,
        free: *mut u64,
    ) -> i32;
    fn SetThreadErrorMode(mode: u32, previous: *mut u32) -> i32;
    fn GetThreadErrorMode() -> u32;
}

pub struct Report {
    pub folders: usize,
    pub skipped: usize,
    pub matches: Vec<Candidate>,
}
pub struct Candidate {
    pub path: PathBuf,
    pub recommended: bool,
}

// Suppress the Windows "insert a disk" prompt while querying an empty card reader.
struct QuietDriveErrors(u32);
impl QuietDriveErrors {
    fn new() -> Self {
        unsafe {
            let previous = GetThreadErrorMode();
            SetThreadErrorMode(previous | 1, null_mut());
            Self(previous)
        }
    }
}
impl Drop for QuietDriveErrors {
    fn drop(&mut self) {
        unsafe {
            SetThreadErrorMode(self.0, null_mut());
        }
    }
}

fn local_ready(letter: u8) -> bool {
    let root = [letter as u16, 58, 92, 0];
    let mut bytes = 0;
    unsafe {
        matches!(GetDriveTypeW(root.as_ptr()), 2 | 3)
            && GetDiskFreeSpaceExW(root.as_ptr(), &mut bytes, null_mut(), null_mut()) != 0
    }
}
pub fn drives() -> Vec<PathBuf> {
    let _quiet = QuietDriveErrors::new();
    let mask = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|&d| mask & (1u32 << (d - b'A')) != 0 && local_ready(d))
        .map(|d| PathBuf::from(format!("{}:\\", d as char)))
        .collect()
}

// Hidden, system, reparse point, offline, recall-on-open and recall-on-data-access.
const IGNORE: u32 = 0x2 | 0x4 | 0x400 | 0x1000 | 0x40000 | 0x400000;
fn local_folder(dir: &Path) -> bool {
    let mut parts = dir.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    if !matches!(parts.next(), Some(Component::RootDir)) || !local_ready(letter) {
        return false;
    }
    // Reject an ancestor junction before ever looking up anything below it.
    let mut path = PathBuf::from(format!("{}:\\", letter as char));
    for part in parts {
        let Component::Normal(name) = part else {
            return false;
        };
        if name.encode_wide().any(|unit| unit == 0 || unit == 58) {
            return false;
        }
        path.push(name);
        if !fs::symlink_metadata(&path)
            .is_ok_and(|m| m.is_dir() && m.file_attributes() & IGNORE == 0)
        {
            return false;
        }
    }
    true
}
fn exe(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
}
fn key(path: &Path) -> String {
    path.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('/', "\\")
        .to_lowercase()
}
fn compact(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}
fn folder_name(path: &Path) -> String {
    compact(&path.file_name().unwrap_or_default().to_string_lossy())
}

pub fn list(dir: &Path) -> Result<Vec<PathBuf>, String> {
    list_matching(dir, exe)
}

const VIDEO: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "m4v", "webm", "wmv", "mpg", "mpeg", "ogv", "m2ts", "flv",
];
const AUDIO: &[&str] = &[
    "mp3", "flac", "wav", "m4a", "aac", "ogg", "opus", "wma", "aiff", "aif", "alac",
];

fn media_extension(path: &Path, music: bool) -> bool {
    let extensions = if music { AUDIO } else { VIDEO };
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| extensions.iter().any(|item| item.eq_ignore_ascii_case(ext)))
        && path
            .file_name()
            .is_some_and(|name| !name.encode_wide().any(|c| c == 0 || c == 58))
}

pub fn media_list(dir: &Path, music: bool) -> Result<Vec<PathBuf>, String> {
    list_matching(dir, |path| media_extension(path, music))
}

/// Recheck entries saved in the library before playback, including each parent directory.
pub fn media_allowed(path: &Path, music: bool) -> bool {
    if !media_extension(path, music) {
        return false;
    }
    let _quiet = QuietDriveErrors::new();
    path.parent().is_some_and(local_folder)
        && fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && m.file_attributes() & IGNORE == 0)
}

fn list_matching(dir: &Path, accepts: impl Fn(&Path) -> bool) -> Result<Vec<PathBuf>, String> {
    let _quiet = QuietDriveErrors::new();
    if !local_folder(dir) {
        return Err("Выберите доступную папку на локальном диске.".into());
    }
    let entries =
        fs::read_dir(dir).map_err(|_| "Не удалось открыть папку. Проверьте доступ к диску.")?;
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.file_attributes() & IGNORE != 0 {
            continue;
        }
        let path = entry.path();
        if meta.is_dir() || (meta.is_file() && accepts(&path)) {
            items.push((
                !meta.is_dir(),
                entry.file_name().to_string_lossy().to_lowercase(),
                path,
            ));
        }
    }
    items.sort_unstable();
    Ok(items.into_iter().map(|(_, _, path)| path).collect())
}

fn skip_folder(name: &str) -> bool {
    matches!(
        name,
        "windows"
            | "windowsold"
            | "programdata"
            | "appdata"
            | "recyclebin"
            | "systemvolumeinformation"
            | "windowsapps"
            | "wpsystem"
            | "system32"
            | "syswow64"
            | "winsxs"
            | "recovery"
            | "perflogs"
            | "msocache"
            | "windowsbt"
            | "windowsws"
            | "winreagent"
            | "configmsi"
            | "commonfiles"
            | "windowskits"
            | "redist"
            | "redistributables"
            | "commonredist"
            | "vcredist"
            | "dotnet"
            | "dotnetfx"
            | "directx"
            | "directxredist"
            | "dxredist"
            | "prerequisites"
            | "prereqs"
            | "installers"
            | "installer"
            | "uninstall"
            | "uninstaller"
            | "easyanticheat"
            | "easyanticheateos"
            | "battleye"
            | "anticheat"
            | "crashreporter"
            | "crashpad"
            | "crashreports"
            | "support"
            | "tools"
            | "helpers"
            | "services"
            | "steamworkscommonredistributables"
            | "shadercache"
            | "depotcache"
            | "downloading"
            | "webcache"
            | "nodemodules"
            | "monobleedingedge"
            | "engineextras"
    )
}
fn skip_file(stem: &str) -> bool {
    stem.is_empty()
        || [
            "unins",
            "unwise",
            "install",
            "reinstall",
            "setup",
            "dxsetup",
            "vcredist",
            "vcdistributable",
            "dotnetfx",
            "ue4prereq",
            "ueprereq",
            "crashhandler",
            "crashreport",
            "crashpad",
            "unitycrashhandler",
            "easyanticheat",
            "battleye",
            "beservice",
            "eadesktop",
            "ealauncher",
            "prereqsetup",
            "steamwebhelper",
            "cefsharp",
            "eosoverlay",
            "reportcrash",
            "ndp4",
            "wmfdist",
            "physxsetup",
            "directx",
            "dotnetruntime",
            "windowsdesktopruntime",
        ]
        .iter()
        .any(|&prefix| stem.starts_with(prefix))
        || [
            "uninstaller",
            "installer",
            "crashsender",
            "crashhandler",
            "crashreporter",
            "crashreportclient",
            "crashpadhandler",
            "anticheat",
            "service",
            "helper",
            "webhelper",
            "subprocess",
            "updater",
            "patcher",
            "diagnostics",
            "configtool",
            "configurator",
            "dedicatedserver",
            "redist",
        ]
        .iter()
        .any(|&suffix| stem.ends_with(suffix))
        || matches!(
            stem,
            "steam"
                | "epicgameslauncher"
                | "galaxyclient"
                | "orbit"
                | "updatetool"
                | "support"
                | "repair"
                | "register"
                | "activation"
                | "settings"
                | "config"
                | "errorreport"
                | "benchmark"
                | "update"
                | "dxwebsetup"
                | "eosbootstrapper"
                | "splashscreen"
                | "7z"
                | "7za"
        )
}

fn library(name: &str) -> bool {
    matches!(
        name,
        "games"
            | "mygames"
            | "goggames"
            | "epicgames"
            | "xboxgames"
            | "eagames"
            | "origingames"
            | "игры"
            | "моиигры"
            | "videogames"
            | "pcgames"
    )
}
fn install_dir(path: &Path) -> &Path {
    let parent = path.parent().unwrap_or(path);
    // Group Steam and other store libraries at their actual per-game directory.
    for dir in parent.ancestors() {
        if let Some(base) = dir.parent() {
            let base_name = folder_name(base);
            if library(&base_name)
                || (base_name == "common"
                    && base.parent().is_some_and(|p| folder_name(p) == "steamapps"))
            {
                return dir;
            }
        }
    }
    let mut dir = parent;
    while matches!(
        folder_name(dir).as_str(),
        "bin"
            | "bin64"
            | "bin32"
            | "binaries"
            | "win64"
            | "win32"
            | "x64"
            | "x86"
            | "x8664"
            | "windows64"
            | "windows32"
            | "windowsnoeditor"
            | "release"
            | "retail"
            | "shipping"
            | "executables"
            | "client"
    ) {
        let Some(up) = dir.parent() else { break };
        dir = up;
    }
    dir
}

// File size is only a tie breaker. Small bootstrap EXEs and standalone games are valid.
fn score(path: &Path, game: &Path, root: &Path, stem: &str, bytes: u64) -> i32 {
    let folder = folder_name(game);
    let base = game.parent().map(folder_name).unwrap_or_default();
    let store = library(&base) || base == "common" || library(&folder);
    let shipping = stem.ends_with("shipping");
    let generic = matches!(stem, "game" | "play" | "startgame" | "rungame");
    let mut rank = if store { 35 } else { 0 };
    if !folder.is_empty() && stem == folder {
        rank += 55;
    } else if folder.len() >= 4
        && (stem.starts_with(&folder) || (stem.len() >= 4 && folder.starts_with(stem)))
    {
        rank += 28;
    }
    if generic {
        rank += 43;
    }
    if shipping {
        rank += 48;
    }
    if path.parent() == Some(game) {
        rank += 10;
    }
    if stem.contains("launcher") {
        rank -= 25;
    }
    if [
        "editor",
        "test",
        "server",
        "tool",
        "benchmark",
        "debug",
        "config",
        "modmanager",
        "sdk",
    ]
    .iter()
    .any(|&s| stem.contains(s))
    {
        rank -= 80;
    }
    if stem.ends_with("64") {
        rank += 3;
    }
    if bytes > 1_000_000 {
        rank += 2;
    }
    // A whole-drive scan should not preselect ordinary applications solely on a name match.
    if !store
        && !shipping
        && !generic
        && (root.parent().is_none()
            || game.ancestors().any(|d| {
                matches!(
                    folder_name(d).as_str(),
                    "programfiles" | "programfilesx86" | "users"
                )
            }))
    {
        rank -= 40;
    }
    rank
}

pub fn search(
    root: &Path,
    registered: &[PathBuf],
    cancelled: &AtomicBool,
    progress: impl Fn(usize, usize),
) -> Result<Report, String> {
    let _quiet = QuietDriveErrors::new();
    if cancelled.load(Ordering::Relaxed) {
        return Err("Поиск отменён.".into());
    }
    if !local_folder(root) || root.ancestors().any(|p| skip_folder(&folder_name(p))) {
        return Err("Выберите доступную папку с играми на локальном диске.".into());
    }
    scan_folder(root, registered, cancelled, progress)
}

fn scan_folder(
    root: &Path,
    registered: &[PathBuf],
    cancelled: &AtomicBool,
    progress: impl Fn(usize, usize),
) -> Result<Report, String> {
    let start =
        fs::read_dir(root).map_err(|_| "Не удалось прочитать папку. Проверьте доступ к диску.")?;
    let known: HashSet<_> = registered.iter().map(|p| key(p)).collect();
    let known_dirs: HashSet<_> = registered.iter().map(|p| key(install_dir(p))).collect();
    let mut report = Report {
        folders: 1,
        skipped: 0,
        matches: Vec::new(),
    };
    // Keep one iterator per nesting level instead of collecting every entry in a large folder.
    let mut stack = vec![start];
    let mut found = BTreeMap::<String, Candidate>::new();
    let mut winners = HashMap::<String, (i32, String)>::new();
    let mut last = Instant::now();
    progress(1, 0);
    while let Some(items) = stack.last_mut() {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Поиск отменён.".into());
        }
        if last.elapsed() >= Duration::from_millis(100) {
            progress(report.folders, found.len());
            last = Instant::now();
        }
        let Some(next) = items.next() else {
            stack.pop();
            continue;
        };
        let Ok(entry) = next else {
            report.skipped += 1;
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            report.skipped += 1;
            continue;
        };
        if meta.file_attributes() & IGNORE != 0 {
            report.skipped += usize::from(meta.is_dir());
            continue;
        }
        let path = entry.path();
        if meta.is_dir() {
            if skip_folder(&folder_name(&path)) {
                report.skipped += 1;
                continue;
            }
            match fs::read_dir(path) {
                Ok(sub) => {
                    stack.push(sub);
                    report.folders += 1;
                }
                Err(_) => report.skipped += 1,
            }
            continue;
        }
        if !meta.is_file() || !exe(&path) {
            continue;
        }
        let stem = compact(&path.file_stem().unwrap_or_default().to_string_lossy());
        if skip_file(&stem) {
            continue;
        }
        let id = key(&path);
        if known.contains(&id) {
            continue;
        }
        let mut signature = [0u8; 2];
        if File::open(&path)
            .and_then(|mut f| f.read_exact(&mut signature))
            .is_err()
            || signature != *b"MZ"
        {
            report.skipped += 1;
            continue;
        }
        let game = install_dir(&path);
        let group = key(game);
        if !known_dirs.contains(&group) {
            let rank = score(&path, game, root, &stem, meta.len());
            if rank >= 40
                && winners.get(&group).is_none_or(|(best, previous)| {
                    rank > *best || (rank == *best && &id < previous)
                })
            {
                winners.insert(group, (rank, id.clone()));
            }
        }
        found.insert(
            id,
            Candidate {
                path,
                recommended: false,
            },
        );
    }
    for (_, id) in winners.into_values() {
        if let Some(candidate) = found.get_mut(&id) {
            candidate.recommended = true;
        }
    }
    report.matches.reserve(found.len());
    let mut alternatives = Vec::new();
    for candidate in found.into_values() {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Поиск отменён.".into());
        }
        if candidate.recommended {
            report.matches.push(candidate);
        } else {
            alternatives.push(candidate);
        }
    }
    report.matches.append(&mut alternatives);
    progress(report.folders, report.matches.len());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn media_extensions_are_separate_and_case_insensitive() {
        for (music, extensions) in [(true, AUDIO), (false, VIDEO)] {
            for ext in extensions {
                let file = PathBuf::from(format!("Музыка и кино.{}", ext.to_ascii_uppercase()));
                assert!(media_extension(&file, music));
                assert!(!media_extension(&file, !music));
            }
            for name in [
                "file",
                "song.mp3.lnk",
                "film.mkv.exe",
                "mix.m3u",
                "track.url",
                "name:temp.mp3",
                "name:temp.mkv",
                "show\0.mp4",
            ] {
                assert!(!media_extension(Path::new(name), music));
            }
        }
    }

    #[test]
    fn local_fixture_only() {
        // The user's temp directory can be nested under hidden AppData. Test the walker
        // directly and only against our newly created directory, never its ancestors.
        let tmp = std::env::temp_dir();
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let folder = tmp.join(format!("orbit-test-{}-{id}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let root = folder.join("Games");
        let game = root.join("Comet");
        let sub = game.join(r"Binaries\Win64");
        let redist = game.join("_CommonRedist");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir(&redist).unwrap();
        let main = game.join("Comet.EXE");
        for path in [
            main.clone(),
            sub.join("Comet-Win64-Shipping.exe"),
            game.join("unins000.exe"),
            game.join("UnityCrashHandler64.exe"),
            redist.join("other.exe"),
            game.join("fake.exe.lnk"),
        ] {
            fs::write(path, b"MZ").unwrap();
        }
        fs::write(game.join("broken.exe"), b"bad").unwrap();
        let cancel = AtomicBool::new(false);
        let last = Cell::new((0, 0));
        let result = scan_folder(&root, &[], &cancel, |d, n| last.set((d, n))).unwrap();
        assert_eq!(last.get(), (4, 2));
        assert_eq!(result.matches.len(), 2);
        assert!(result.matches[0].recommended);
        assert!(!result.matches[1].recommended);
        let result = scan_folder(&root, &[game.join("comet.exe")], &cancel, |_, _| {}).unwrap();
        assert_eq!(result.matches.len(), 1);
        assert!(!result.matches[0].recommended);
        assert!(scan_folder(&root, &[], &cancel, |_, _| cancel
            .store(true, Ordering::Relaxed))
        .is_err());
        assert_eq!(folder.parent(), Some(tmp.as_path()));
        fs::remove_dir_all(folder).unwrap();
    }
}
