//! Local Steam manifests and explicitly selected Windows games.
use std::{
    env, fs,
    io::Read,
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
fn youtube_url(query: &str) -> String {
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
pub fn youtube(query: &str) -> Result<(), String> {
    open_uri(&youtube_url(query))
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
    let mut d = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(65536)
        .read_to_end(&mut d)
        .ok()?;
    if d.starts_with(b"\x89PNG") && d.len() >= 24 {
        return Some((
            u32::from_be_bytes(d[16..20].try_into().ok()?),
            u32::from_be_bytes(d[20..24].try_into().ok()?),
        ));
    }
    if d.starts_with(b"\xff\xd8") {
        let h = d
            .windows(9)
            .find(|s| s[0] == 255 && (192..=195).contains(&s[1]) && s[2] == 0 && s[4] == 8)?;
        return Some((
            u16::from_be_bytes([h[7], h[8]]) as u32,
            u16::from_be_bytes([h[5], h[6]]) as u32,
        ));
    }
    None
}
fn rank(path: &Path) -> u64 {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if name.contains("blur")
        || name.contains("logo")
        || name.contains("icon")
        || ![".jpg", ".jpeg", ".png", ".webp"]
            .iter()
            .any(|s| name.ends_with(s))
    {
        return 0;
    }
    if name.contains("library_hero") {
        return 10_000;
    }
    if name.contains("header") {
        return 2000;
    }
    if name.contains("600x900") {
        return 1000;
    }
    // New Steam versions often use opaque hashes instead of descriptive names.
    match dimensions(path) {
        Some((w, h)) if w > h => 3000 + u64::from(w.min(6000)),
        Some((w, h)) if w < h => 900,
        _ => 0,
    }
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
        .filter_map(|p| {
            let score = rank(&p);
            (score > 0 && p.is_file()).then_some((score, p))
        })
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
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}
fn check(path: &Path) -> Result<(), String> {
    if valid(path) && path.is_file() {
        let mut header = [0; 2];
        if fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut header))
            .is_ok()
            && header == *b"MZ"
        {
            return Ok(());
        }
    }
    Err("Выберите существующий файл игры .exe на локальном диске.".into())
}
fn saved(file: &Path) -> Result<Vec<PathBuf>, String> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(text
            .lines()
            .map(PathBuf::from)
            .filter(|p| valid(p))
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err("Не удалось прочитать список игр.".into()),
    }
}
fn update(file: &Path, path: &Path, adding: bool) -> Result<(), String> {
    if adding {
        check(path)?;
    }
    let mut items = saved(file)?;
    items.retain(|p| p != path);
    if adding {
        items.push(path.to_owned())
    }
    let lines = items
        .iter()
        .filter_map(|p| p.to_str())
        .collect::<Vec<_>>()
        .join("\n");
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir_all(file.parent().unwrap())
        .and_then(|_| fs::write(&temp, lines))
        .and_then(|_| fs::rename(&temp, file))
        .map_err(|_| "Не удалось сохранить список игр.".to_owned())
}
pub fn add(path: &Path) -> Result<(), String> {
    update(&store()?, path, true)
}
pub fn forget(path: &Path) -> Result<(), String> {
    update(&store()?, path, false)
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
    for path in store().and_then(|file| saved(&file)).unwrap_or_default() {
        let title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        games.push(Game {
            title,
            kind: GameKind::Local(path),
            art: None,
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
    #[test]
    fn search_url() {
        assert_eq!(youtube_url(" "), "https://www.youtube.com/");
        assert_eq!(
            youtube_url(" Я & + "),
            "https://www.youtube.com/results?search_query=%D0%AF%20%26%20%2B"
        );
    }
    #[test]
    fn fixture() {
        let root = env::temp_dir().join(format!(
            "orbit-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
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
        fs::write(&hero, b"fixture").unwrap();
        let mut items = Vec::new();
        scan(&root, &mut items);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Пример");
        assert_eq!(items[0].art.as_ref(), Some(&hero));
        let exe = root.join("Игра.exe");
        fs::write(&exe, b"MZfixture").unwrap();
        let file = root.join("OrbitTV/games.txt");
        assert!(update(&file, Path::new("game.bat"), true).is_err());
        update(&file, &exe, true).unwrap();
        update(&file, &exe, true).unwrap();
        assert_eq!(saved(&file).unwrap(), vec![exe.clone()]);
        update(&file, &exe, false).unwrap();
        assert!(saved(&file).unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
