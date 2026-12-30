use super::*;
use crate::gfx::Engine;
use std::{
    fs,
    time::{Duration, Instant},
};

// Keep fixtures in target. Windows hides the AppData ancestors of %TEMP%, so
// the same local-only policy used in the application rejects files there.
struct Fixture(PathBuf);
impl Fixture {
    fn new(label: &str) -> Self {
        let target =
            PathBuf::from(env!("CARGO_MANIFEST_DIR").trim_start_matches(r"\\?\")).join("target");
        fs::create_dir_all(&target).unwrap();
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = target.join(format!("picker-{label}-{}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn finish(b: &mut Browser) -> Option<(usize, PathBuf)> {
    let until = Instant::now() + Duration::from_secs(10);
    while b.task.is_some() {
        assert!(Instant::now() < until, "browser worker did not finish");
        if let Some(added) = b.tick(0.1, false).1 {
            return Some(added);
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(b.error.is_empty(), "{}", b.error);
    b.tick(0.1, false);
    None
}

fn shot(b: &Browser, c: &Canvas, n: &str) {
    b.render(c, false);
    if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
        let p = PathBuf::from(dir).join(format!("picker-{n}.png"));
        c.save(p.to_str().unwrap());
    }
}
fn make_list() -> Browser {
    let mut b = Browser::blank();
    let root = PathBuf::from(r"D:\Игры");
    b.dir = Some(root.clone());
    for item in [
        "Arcade",
        "City Lights",
        "Desert Race",
        "Forest",
        "Lighthouse",
        "Orbit Racers",
        "Puzzle",
        "Retro",
        "Skyline",
        "Winter Sports",
        "Ралли",
    ] {
        b.items.push(Entry {
            path: root.join(item),
            is_folder: true,
        });
    }
    b
}
#[test]
fn picker_pages_clicks_and_cancel() {
    let _g = Engine::init();
    let c = Canvas::new();
    let mut b = make_list();
    shot(&b, &c, "folders");
    assert_eq!(b.count(), 12);
    b.key(38);
    assert_eq!(b.selected, 11);
    assert_eq!(b.offset, 4);
    b.key(36);
    assert_eq!(b.offset, 0);
    b.key(40);
    assert_eq!(b.selected, 1);
    let sender = b.begin(Mode::Scanning);
    let signal = b.stop.clone();
    sender.send(Notice::Progress(17, 4)).unwrap();
    assert!(b.tick(0.04, true).0);
    assert_eq!(b.progress, (17, 4));
    shot(&b, &c, "progress");
    assert!(!b.key(27));
    assert!(signal.load(Ordering::Relaxed));
    assert_eq!(b.mode, Mode::List);
    let mut root = Browser::blank();
    for d in [r"C:\", r"D:\"] {
        root.items.push(Entry {
            path: PathBuf::from(d),
            is_folder: true,
        });
    }
    shot(&root, &c, "drives");
    assert!(root.key(27));
}
#[test]
fn picker_changes_selection_before_adding() {
    let _g = Engine::init();
    let c = Canvas::new();
    let mut b = make_list();
    b.before = 4;
    let matches = [
        r"City Lights\City Lights.exe",
        r"Desert Race\Binaries\Win64\Desert Race-Win64-Shipping.exe",
        r"Forest\Game.exe",
        r"Lighthouse\Lighthouse.exe",
        r"Ралли\Ралли.exe",
        r"Forest\Launcher.exe",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| discovery::Candidate {
        path: b.dir.as_ref().unwrap().join(name),
        recommended: i != 5,
    })
    .collect();
    b.show_results(Report {
        folders: 33,
        skipped: 2,
        matches,
    });
    b.tick(0.3, true);
    shot(&b, &c, "results");
    assert_eq!(b.mark_count(), 5);
    b.key(40);
    b.key(13);
    assert_eq!(b.mark_count(), 4);
    b.click(740., FIRST + ROW + 12.);
    assert_eq!(b.mark_count(), 5);
    b.key(89);
    assert_eq!(b.mark_count(), 6);
    b.key(89);
    assert_eq!(b.mark_count(), 0);
    b.key(88);
    assert!(!b.error.is_empty());
    b.key(27);
    assert_eq!(b.selected, 4);
    b.show_results(Report {
        folders: 19,
        skipped: 0,
        matches: vec![],
    });
    assert!(!b.key(13));
    assert_eq!(b.mode, Mode::List);
}
#[test]
fn single_exe_requires_confirmation() {
    let mut b = make_list();
    b.items.push(Entry {
        path: PathBuf::from(r"D:\Игры\Single.exe"),
        is_folder: false,
    });
    b.key(35);
    b.key(13);
    assert_eq!(b.mode, Mode::Found);
    assert_eq!(b.mark_count(), 1);
    assert_eq!(
        b.found.as_ref().unwrap().matches[0].path,
        PathBuf::from(r"D:\Игры\Single.exe")
    );
    assert!(!b.key(27));
    assert_eq!(b.mode, Mode::List);
    assert_eq!(b.selected, 12);
}

#[test]
fn music_and_video_keep_their_place() {
    let _g = Engine::init();
    let canvas = Canvas::new();
    let fixture = Fixture::new("media");
    let dir = fixture.0.join("Медиатека");
    let sub = dir.join("Избранное");
    fs::create_dir_all(&sub).unwrap();
    for name in [
        "В тишине.FLAC",
        "Звёздный дождь.mp3",
        "01 — Путь домой.MKV",
        "02 — Маяк.mp4",
        "Заставка.mp3.exe",
        "Реклама.mkv.lnk",
        "Unknown.txt",
    ] {
        fs::write(dir.join(name), b"test").unwrap();
    }
    for (music, first, last) in [
        (true, "В тишине.FLAC", "Звёздный дождь.mp3"),
        (false, "01 — Путь домой.MKV", "02 — Маяк.mp4"),
    ] {
        let mut b = Browser::blank();
        b.music = Some(music);
        b.read(Some(dir.clone()), None);
        finish(&mut b);
        assert_eq!(b.count(), 3);
        assert_eq!(b.items[0].path, sub);
        assert_eq!(b.items[1].path, dir.join(first));
        assert!(!b.key(13));
        finish(&mut b);
        assert_eq!(b.count(), 0);
        assert!(!b.key(13));
        assert_eq!(b.take_media(), None);
        assert!(!b.key(27));
        finish(&mut b);
        assert_eq!(b.selected, 0);
        assert!(!b.key(35));
        assert!(!b.key(13));
        assert_eq!(b.take_media(), Some((dir.join(last), music)));
        assert_eq!(b.take_media(), None);
        assert_eq!(b.mode, Mode::List);
        assert_eq!(b.selected, 2);
        shot(&b, &canvas, if music { "music" } else { "video" });
        assert!(!b.key(88));
        assert_eq!(b.mode, Mode::Reading);
        finish(&mut b);
        assert_eq!(b.selected, 2);
        assert!(!b.click(L + 40., FIRST + ROW + 12.));
        assert_eq!(b.take_media(), Some((dir.join(first), music)));
        assert_eq!(b.selected, 1);
        fs::remove_file(dir.join(first)).unwrap();
        assert!(!b.key(13));
        assert!(b.take_media().is_none());
        assert!(!b.error.is_empty());
        assert_eq!(b.mode, Mode::List);
    }
}

#[test]
fn recursive_import_then_duplicate_search() {
    // The test-only store must live in this process's temporary folder.
    // Check it before running a worker that can read or save selections.
    let file = library::store().unwrap();
    let parent = file.parent().unwrap();
    assert_eq!(parent.parent(), Some(std::env::temp_dir().as_path()));
    assert!(parent
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with(&format!("orbit-import-{}-", std::process::id())));
    assert_eq!(file.file_name().unwrap(), "games.txt");
    assert!(!parent.exists());
    let fixture = Fixture::new("import");
    let dir = fixture.0.join("Игры");
    let path = dir.join(r"Заря\Binaries\Win64\Заря-Win64-Shipping.exe");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"MZfixture").unwrap();
    fs::write(dir.join("unins000.exe"), b"MZfixture").unwrap();
    let mut b = Browser::blank();
    b.read(Some(dir.clone()), None);
    finish(&mut b);
    assert!(!b.key(88));
    finish(&mut b);
    assert_eq!(b.mode, Mode::Found);
    assert_eq!(b.checks, [true]);
    assert_eq!(b.mark_count(), 1);
    assert!(!file.exists());
    assert!(!b.key(13));
    assert_eq!(finish(&mut b), Some((1, path.clone())));
    assert_eq!(library::registered(), vec![path.clone()]);
    let mut again = Browser::blank();
    again.read(Some(dir), None);
    finish(&mut again);
    assert!(!again.key(13));
    finish(&mut again);
    assert_eq!(again.mode, Mode::Found);
    assert!(again.checks.is_empty());
    assert!(!again.key(13));
    assert_eq!(again.mode, Mode::List);
    assert_eq!(library::registered(), vec![path]);
    fs::remove_file(file.with_extension("lock")).unwrap();
    fs::remove_file(&file).unwrap();
    fs::remove_dir(parent).unwrap();
}
