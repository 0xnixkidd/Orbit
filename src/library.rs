//! Local Steam manifests and explicitly selected Windows games.
use std::{
    collections::HashSet,
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Debug)]
pub struct Game {
    pub title: String,
    pub kind: GameKind,
    pub art: Option<PathBuf>,
}
#[derive(Clone, Debug)]
pub enum GameKind {
    Steam(u32),
    Local(PathBuf),
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        sub: *const u16,
        name: *const u16,
        flags: u32,
        typ: *mut u32,
        data: *mut std::ffi::c_void,
        size: *mut u32,
    ) -> i32;
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn steam_root() -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    let hkcu = 0x80000001u32 as i32 as isize;
    // RRF_RT_REG_SZ, buffer length in bytes. No registry handles are opened here.
    let result = unsafe {
        RegGetValueW(
            hkcu,
            wide(r"Software\Valve\Steam").as_ptr(),
            wide("SteamPath").as_ptr(),
            2,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if result != 0 {
        return None;
    }
    let n = buf.iter().position(|&x| x == 0)?;
    Some(PathBuf::from(String::from_utf16(&buf[..n]).ok()?))
}

fn open_uri(uri: &str) -> Result<(), String> {
    let null = std::ptr::null();
    let result =
        unsafe { ShellExecuteW(0, wide("open").as_ptr(), wide(uri).as_ptr(), null, null, 1) };
    if result > 32 {
        Ok(())
    } else {
        Err("Не удалось открыть приложение. Проверьте его установку.".into())
    }
}
pub fn steam() -> Result<(), String> {
    open_uri("steam://open/bigpicture")
}
pub fn youtube_url(query: &str) -> String {
    let mut url = "https://www.youtube.com/".to_string();
    let query = query.trim();
    if !query.is_empty() {
        url.push_str("results?search_query=");
        for b in query.bytes() {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                url.push(b as char)
            } else {
                url.push_str(&format!("%{b:02X}"))
            }
        }
    }
    url
}

// Read quoted key/value pairs. Braces separate sections and escaped backslashes
// in paths must be decoded before accessing secondary Steam libraries.
fn pairs(path: &Path) -> Vec<(String, String)> {
    let mut result = Vec::new();
    let mut text = String::new();
    if let Ok(file) = fs::File::open(path) {
        if file
            .take(2 * 1024 * 1024)
            .read_to_string(&mut text)
            .is_err()
        {
            return result;
        }
    }
    let mut key = None;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' | '}' => key = None,
            '/' if chars.peek() == Some(&'/') => {
                chars.by_ref().take_while(|&x| x != '\n').for_each(drop);
            }
            '"' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') if matches!(chars.peek(), Some('\\' | '"')) => {
                            s.push(chars.next().unwrap())
                        }
                        Some(c) => s.push(c),
                        None => return result,
                    }
                }
                if let Some(k) = key.take() {
                    result.push((k, s))
                } else {
                    key = Some(s.to_ascii_lowercase())
                }
            }
            _ => {}
        }
    }
    result
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
}
fn dimensions(path: &Path) -> Option<(u32, u32)> {
    // Match the size limits in gfx::Image::file. Do not follow image symlinks.
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 10_000_000 {
        return None;
    }
    let mut d = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(65536)
        .read_to_end(&mut d)
        .ok()?;
    let (w, h) = if d.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") && d.len() >= 24 {
        (
            u32::from_be_bytes(d[16..20].try_into().ok()?),
            u32::from_be_bytes(d[20..24].try_into().ok()?),
        )
    } else if d.starts_with(b"\xff\xd8") {
        let h = d
            .windows(9)
            .find(|s| s[0] == 255 && (192..=195).contains(&s[1]) && s[2] == 0 && s[4] == 8)?;
        (
            u16::from_be_bytes([h[7], h[8]]) as u32,
            u16::from_be_bytes([h[5], h[6]]) as u32,
        )
    } else {
        return None;
    };
    ((1..=5000).contains(&w) && (1..=5000).contains(&h)).then_some((w, h))
}
fn rank(path: &Path) -> Option<(u8, u32)> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if name.contains("blur")
        || name.contains("logo")
        || ![".jpg", ".jpeg", ".png"].iter().any(|s| name.ends_with(s))
    {
        return None;
    }
    // Steam caches both descriptive filenames and hashes. The shorter side
    // determines resolution after cropping to a square in the launcher.
    let (w, h) = dimensions(path)?;
    let side = w.min(h);
    let priority = if side < 128 {
        0
    } else if w == h && side >= 384 {
        6
    } else if h > w && side >= 256 {
        5
    } else if h >= w || name.contains("capsule") {
        4
    } else if name.contains("library_hero") {
        3
    } else if name.contains("header") {
        1
    } else {
        2
    };
    Some((priority, side))
}
fn artwork(cache: &Path, legacy: &[PathBuf], id: u32) -> Option<PathBuf> {
    let prefix = format!("{id}_");
    let mut files: Vec<_> = legacy
        .iter()
        .filter(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .starts_with(&prefix)
        })
        .cloned()
        .collect();
    for file in entries(&cache.join(id.to_string())) {
        if file.is_dir() {
            files.extend(entries(&file))
        } else {
            files.push(file)
        }
    }
    files
        .into_iter()
        .filter_map(|p| Some((rank(&p)?, p)))
        .max()
        .map(|(_, p)| p)
}
fn scan(root: &Path, out: &mut Vec<Game>) {
    let mut dirs = vec![root.to_owned()];
    for rel in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
        for (key, value) in pairs(&root.join(rel)) {
            if key == "path" || key.parse::<u32>().is_ok() {
                let p = PathBuf::from(value);
                if p.is_absolute() && !dirs.contains(&p) {
                    dirs.push(p)
                }
            }
        }
    }
    let cache = root.join("appcache/librarycache");
    let old: Vec<_> = entries(&cache)
        .filter(|p| p.extension().is_some())
        .collect();
    for dir in dirs {
        let apps = dir.join("steamapps");
        for file in entries(&apps) {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let Some(id) = name
                .strip_prefix("appmanifest_")
                .and_then(|s| s.strip_suffix(".acf"))
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            if id == 0
                || id == 228980
                || out
                    .iter()
                    .any(|g| matches!(g.kind,GameKind::Steam(x) if x==id))
            {
                continue;
            }
            let data = pairs(&file);
            let field = |k: &str| {
                data.iter()
                    .find(|(key, _)| key == k)
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("")
            };
            let title = field("name").trim();
            let sub = field("installdir");
            if field("appid").parse::<u32>() != Ok(id)
                || field("stateflags").parse::<u32>().unwrap_or(0) & 4 == 0
                || title.is_empty()
                || [
                    "Steamworks Common",
                    "Steam Linux Runtime",
                    "Steam Runtime",
                    "Steamworks SDK",
                    "Proton ",
                ]
                .iter()
                .any(|s| title.starts_with(s))
                || sub.is_empty()
                || Path::new(sub)
                    .components()
                    .any(|c| !matches!(c, std::path::Component::Normal(_)))
                || !apps.join("common").join(sub).is_dir()
            {
                continue;
            }
            out.push(Game {
                title: title.into(),
                kind: GameKind::Steam(id),
                art: artwork(&cache, &old, id),
            });
        }
    }
}

#[cfg(test)]
pub(crate) fn store() -> Result<PathBuf, String> {
    // Tests must never use the actual user's installed games list.
    static BASE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    Ok(BASE
        .get_or_init(|| {
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            std::env::temp_dir()
                .join(format!("orbit-import-{}-{id}", std::process::id()))
                .join("games.txt")
        })
        .clone())
}
#[cfg(not(test))]
fn store() -> Result<PathBuf, String> {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("OrbitTV/games.txt"))
        .ok_or_else(|| "Не найдена папка LocalAppData.".into())
}
fn valid(path: &Path) -> bool {
    let Some(raw) = path.to_str() else {
        return false;
    };
    path.is_absolute()
        && !raw.starts_with(['\\', '/'])
        && !raw.contains(['\r', '\n', '\0', '"'])
        && !raw.chars().skip(2).any(|c| c == ':')
        && !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}
fn local_art(path: &Path) -> Option<PathBuf> {
    if !valid(path) {
        return None;
    }
    let folder = path.parent()?;
    ["jpg", "png", "jpeg"]
        .into_iter()
        .map(|ext| path.with_extension(ext))
        .chain(
            ["cover.png", "cover.jpg", "folder.jpg"]
                .into_iter()
                .map(|name| folder.join(name)),
        )
        .find(|candidate| dimensions(candidate).is_some())
}
fn check(path: &Path) -> Result<(), String> {
    if valid(path) && fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()) {
        let mut header = [0; 2];
        if fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut header))
            .is_ok()
            && header == *b"MZ"
        {
            return Ok(());
        }
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Err(format!(
        "Не удалось прочитать «{name}». Выберите файл игры .exe на локальном диске."
    ))
}

fn path_key(path: &Path) -> String {
    // Normalize slash direction, redundant separators, drive and Unicode case.
    path.components()
        .collect::<PathBuf>()
        .to_string_lossy()
        .to_lowercase()
}
fn saved(file: &Path) -> Result<Vec<PathBuf>, String> {
    let mut seen = HashSet::new();
    match fs::read_to_string(file) {
        Ok(text) => Ok(text
            .lines()
            .map(PathBuf::from)
            .filter(|p| valid(p) && seen.insert(path_key(p)))
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err("Не удалось прочитать список игр.".into()),
    }
}

fn persist(file: &Path, items: &[PathBuf]) -> std::io::Result<()> {
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = fs::File::create_new(&temp)?;
    let result = (|| {
        for path in items {
            writeln!(out, "{}", path.display())?;
        }
        out.sync_all()?;
        drop(out);
        fs::rename(&temp, file)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn update(file: &Path, additions: &[PathBuf], remove: Option<&Path>) -> Result<usize, String> {
    // Validate the whole selection before committing even the first change.
    for path in additions {
        check(path)?;
    }
    if additions.is_empty() && remove.is_none() {
        return Ok(0);
    }
    let fail = |_| "Не удалось сохранить список игр.".to_owned();
    fs::create_dir_all(file.parent().unwrap()).map_err(fail)?;
    // Lock a stable sidecar, since the data file itself is replaced on commit.
    // Two Orbit windows can then both save without overwriting each other's additions.
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file.with_extension("lock"))
        .map_err(fail)?;
    lock.lock().map_err(fail)?;
    let mut items = saved(file)?;
    let before = items.len();
    if let Some(path) = remove {
        let key = path_key(path);
        items.retain(|p| path_key(p) != key);
    }
    let mut seen: HashSet<_> = items.iter().map(|p| path_key(p)).collect();
    let kept = items.len();
    items.extend(
        additions
            .iter()
            .filter(|p| seen.insert(path_key(p)))
            .cloned(),
    );
    if kept != before || items.len() != kept {
        persist(file, &items).map_err(fail)?;
    }
    Ok(items.len() - kept)
}
pub fn registered() -> Vec<PathBuf> {
    store().and_then(|file| saved(&file)).unwrap_or_default()
}
pub fn add_many(paths: &[PathBuf]) -> Result<usize, String> {
    update(&store()?, paths, None)
}
pub fn forget(path: &Path) -> Result<(), String> {
    update(&store()?, &[], Some(path)).map(|_| ())
}

pub fn candidate_title(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut title = stem.trim();
    while let Some((head, tail)) = title.rsplit_once(['-', '_', '.', ' ']) {
        if head.is_empty()
            || !matches!(
                tail.to_ascii_lowercase().as_str(),
                "shipping" | "win64" | "win32" | "x64" | "x86" | "development" | "release"
            )
        {
            break;
        }
        title = head.trim_end_matches(['-', '_', '.', ' ']);
    }
    let token = |s: &str| s.to_ascii_lowercase().replace(['-', '_', ' '], "");
    if matches!(
        token(title).as_str(),
        "" | "game"
            | "launcher"
            | "gamelauncher"
            | "gameclient"
            | "client"
            | "start"
            | "play"
            | "run"
            | "launch"
            | "ue4game"
            | "ue5game"
            | "unrealgame"
    ) {
        for dir in path.ancestors().skip(1).filter_map(Path::file_name) {
            let name = dir.to_string_lossy();
            if !matches!(
                token(&name).as_str(),
                "bin"
                    | "bin32"
                    | "bin64"
                    | "binaries"
                    | "win32"
                    | "win64"
                    | "x86"
                    | "x64"
                    | "x8664"
                    | "amd64"
                    | "windows"
                    | "windowsnoeditor"
                    | "shipping"
                    | "release"
                    | "retail"
                    | "build"
                    | "game"
                    | "launcher"
                    | "client"
                    | "executables"
            ) {
                return name.replace('_', " ");
            }
        }
    }
    if title.is_empty() {
        "Игра".to_owned()
    } else {
        title.replace('_', " ")
    }
}
pub fn games() -> Vec<Game> {
    let mut games = Vec::new();
    let roots = steam_root().into_iter().chain(
        ["ProgramFiles(x86)", "ProgramFiles"]
            .into_iter()
            .filter_map(env::var_os)
            .map(|p| PathBuf::from(p).join("Steam")),
    );
    if let Some(root) = roots
        .into_iter()
        .find(|p| p.is_absolute() && p.join("steamapps").is_dir())
    {
        scan(&root, &mut games);
    }
    for path in registered() {
        games.push(Game {
            title: candidate_title(&path),
            art: local_art(&path),
            kind: GameKind::Local(path),
        });
    }
    games.sort_by_cached_key(|g| g.title.to_lowercase());
    games
}
pub fn launch(game: &Game) -> Result<(), String> {
    match &game.kind {
        GameKind::Steam(id) => open_uri(&format!("steam://rungameid/{id}")),
        GameKind::Local(path) => {
            check(path)?;
            Command::new(path)
                .current_dir(path.parent().unwrap())
                .spawn()
                .map(|_| ())
                .map_err(|_| "Игра не запустилась. Проверьте файл и права доступа.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_dir(label: &str) -> PathBuf {
        let root = env::temp_dir().join(format!(
            "orbit-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }
    // The library reads image headers, not decoded pixels.
    fn png(path: &Path, w: u32, h: u32) {
        let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        header.extend(w.to_be_bytes());
        header.extend(h.to_be_bytes());
        fs::write(path, header).unwrap();
    }
    fn jpeg(path: &Path) {
        fs::write(path, b"\xff\xd8\xff\xc0\0\x11\x08\x02\x6c\x07\x80").unwrap();
    }
    #[test]
    fn square_tiles() {
        let root = test_dir("tiles");
        let folder = root.join("40");
        fs::create_dir(&folder).unwrap();
        let hero = folder.join("library_hero.jpg");
        let icon = folder.join("icon.png");
        let cover = folder.join("e2a861d8.png");
        jpeg(&hero);
        png(&icon, 32, 32);
        assert_eq!(artwork(&root, &[], 40), Some(hero));
        png(&cover, 600, 900);
        png(&icon, 128, 128);
        assert_eq!(artwork(&root, &[], 40), Some(cover));
        png(&icon, 512, 512);
        assert_eq!(artwork(&root, &[], 40), Some(icon));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn adjacent_posters() {
        let root = test_dir("posters");
        let exe = root.join("Моя игра.v2.exe");
        fs::write(&exe, b"MZfixture").unwrap();
        png(&root.join("other.png"), 500, 500);
        png(&root.join("cover.png"), 9000, 9000);
        fs::write(exe.with_extension("png"), b"not an image").unwrap();
        assert_eq!(local_art(&exe), None);
        for name in [
            "folder.jpg",
            "cover.jpg",
            "cover.png",
            "Моя игра.v2.jpeg",
            "Моя игра.v2.png",
            "Моя игра.v2.jpg",
        ] {
            let path = root.join(name);
            if name.ends_with(".png") {
                png(&path, 600, 900);
            } else {
                jpeg(&path);
            }
            assert_eq!(local_art(&exe), Some(path));
        }
        assert!(local_art(&exe.with_extension("bat")).is_none());
        assert!(local_art(Path::new("relative.exe")).is_none());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn search_url() {
        assert_eq!(youtube_url(" "), "https://www.youtube.com/");
        assert_eq!(
            youtube_url(" Я & + "),
            "https://www.youtube.com/results?search_query=%D0%AF%20%26%20%2B"
        );
    }
    #[test]
    fn displayed_titles() {
        for (path, title) in [
            (r"D:\Игры\Туман-Win64-Shipping.exe", "Туман"),
            (r"C:\Games\Край_Земли-win32-shipping.EXE", "Край Земли"),
            (r"C:\Games\Звёзды\Binaries\Win64\Game.exe", "Звёзды"),
            (r"D:\Games\Космос\bin\x86\launcher.exe", "Космос"),
            (
                r"C:\Games\First Flight\bin64\Game-Win64-Shipping.exe",
                "First Flight",
            ),
            (r"C:\Games\My.Game.v2.exe", "My.Game.v2"),
        ] {
            assert_eq!(candidate_title(Path::new(path)), title);
        }
    }
    #[test]
    fn batch_is_ordered_unique_and_atomic() {
        let root = test_dir("batch");
        let file = root.join("OrbitTV/games.txt");
        let a = root.join("Вторая.exe");
        let b = root.join("Первая.exe");
        let alias = root.join("ПЕРВАЯ.EXE");
        let c = root.join("Третья.exe");
        for exe in [&a, &b, &c] {
            fs::write(exe, b"MZfixture").unwrap();
        }
        assert_eq!(update(&file, std::slice::from_ref(&a), None).unwrap(), 1);
        assert_eq!(
            update(&file, &[b.clone(), a.clone(), alias.clone()], None).unwrap(),
            1
        );
        assert_eq!(
            update(&file, std::slice::from_ref(&alias), None).unwrap(),
            0
        );
        assert_eq!(saved(&file).unwrap(), vec![a.clone(), b.clone()]);
        let original = fs::read(&file).unwrap();
        let bad = root.join("bad.exe");
        fs::write(&bad, b"broken").unwrap();
        for invalid in [bad, root.join("gone.exe"), root.join("other.cmd")] {
            assert!(update(&file, &[c.clone(), invalid], None).is_err());
            assert_eq!(fs::read(&file).unwrap(), original);
        }
        update(&file, &[], Some(&alias)).unwrap();
        assert_eq!(saved(&file).unwrap(), vec![a]);
        assert!(b.is_file());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn concurrent_imports_preserve_both_games() {
        let root = test_dir("concurrent");
        let file = root.join("OrbitTV/games.txt");
        let games = [root.join("Аврора.exe"), root.join("Восток.exe")];
        std::thread::scope(|workers| {
            for game in &games {
                fs::write(game, b"MZfixture").unwrap();
                workers.spawn(|| {
                    update(&file, std::slice::from_ref(game), None).unwrap();
                });
            }
        });
        let mut saved_games = saved(&file).unwrap();
        saved_games.sort();
        assert_eq!(saved_games, games);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn fixture() {
        let root = test_dir("library");
        let other = root.join("Игры");
        let apps = other.join("steamapps");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::create_dir_all(apps.join("common/Test")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                r#""1" {{ "path" "{}" }}"#,
                other.display().to_string().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        for (id, title, state) in [
            (20, "Пример", 4),
            (21, "Uninstalled", 1),
            (22, "Proton 9", 4),
        ] {
            fs::write(apps.join(format!("appmanifest_{id}.acf")),format!(r#""AppState" {{ "appid" "{id}" "name" "{title}" "StateFlags" "{state}" "installdir" "Test" }}"#)).unwrap();
        }
        let hero = root.join("appcache/librarycache/20/library_hero.jpg");
        fs::create_dir_all(hero.parent().unwrap()).unwrap();
        jpeg(&hero);
        let mut items = Vec::new();
        scan(&root, &mut items);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Пример");
        assert_eq!(items[0].art.as_ref(), Some(&hero));
        fs::remove_dir_all(root).unwrap();
    }
}
