use super::*;
use crate::gfx::Engine;

// Optional runtime checks. A separate profile always stays in the build tree.
fn runtime_check(page: Page, title: &str, script: &str) {
    use ::windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW as dispatch, PeekMessageW, TranslateMessage as translate, MSG, PM_REMOVE,
    };
    unsafe {
        assert!(CoInitializeEx(0, 2) >= 0);
        let _engine = Engine::init();
        let canvas = Canvas::new();
        let hwnd = create(&w(title), &canvas);
        assert_ne!(hwnd, 0);
        let youtube = matches!(&page, Page::Site(_));
        let mut v = Viewer::open(hwnd, page);
        let start = Instant::now();
        let mut m = MSG::default();
        let mut probe = None;
        let mut observed = String::new();
        let mut success = false;
        v.render(&canvas, false);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            canvas.save(
                std::path::PathBuf::from(dir)
                    .join(format!("{title}.png"))
                    .to_str()
                    .unwrap(),
            );
        }
        while start.elapsed() < Duration::from_secs(39) {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = translate(&m);
                dispatch(&m);
            }
            if v.tick() {
                v.layout(1280, 720, false);
            }
            if let Some(error) = v.failure() {
                observed = error.to_string();
                break;
            }
            if youtube && observed == "true" {
                if v.take_search() {
                    v.pause_for_keyboard();
                    v.layout(1280, 720, false);
                    v.finish_search(None);
                    v.layout(1280, 720, false);
                    v.key(114);
                    assert!(v.take_search());
                    success = true;
                    break;
                }
            } else if probe.is_none() {
                probe = v.probe(script);
            }
            if let Some(Ok(value)) = probe.as_ref().map(Receiver::try_recv) {
                observed = value;
                if observed == "true" && !youtube {
                    success = true;
                    break;
                }
                probe = None;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        if success {
            v.key(122);
            v.layout(1280, 720, false);
            v.key(27);
            assert!(!v.close);
            v.key(27);
            assert!(v.close);
        }
        drop(v);
        DestroyWindow(hwnd);
        SCREEN.set(null());
        CoUninitialize();
        assert!(success, "The embedded player did not load: {observed}");
    }
}
#[test]
#[ignore = "Requires a desktop and the installed WebView2 Runtime"]
fn real_local_player() {
    let p = std::env::current_dir()
        .unwrap()
        .join(format!("target/Тишина + 100% #{}.wav", std::process::id()));
    // Eight seconds of PCM silence. No audio content or user files.
    let mut f = b"RIFF".to_vec();
    f.extend_from_slice(&64036u32.to_le_bytes());
    f.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data");
    f.extend_from_slice(&64000u32.to_le_bytes());
    f.resize(64044, 128);
    std::fs::write(&p, f).unwrap();
    runtime_check(
        Page::Media(p.clone(), true),
        "OrbitTestPlayer",
        r#"(()=>{const m=document.getElementById('music');return (m.readyState>=2 && m.duration===8 && m.currentTime>0 && document.querySelector('#track').textContent.startsWith('Тишина + 100%')) || [m.readyState,m.error?.code,document.getElementById('faultTitle').textContent]})()"#,
    );
    std::fs::remove_file(p).unwrap();
}
#[test]
#[ignore = "Requests the public YouTube home page using an isolated test profile"]
fn real_youtube_home() {
    runtime_check(
        Page::Site(library::youtube_url("")),
        "OrbitTestYouTube",
        r#"(() => {
          if(location.hostname!=='www.youtube.com' || !document.querySelector('ytd-app') ||
             !document[Symbol.for('orbit.youtube.search')]) return false;
          window.chrome.webview.postMessage('orbit.youtube.search');
          return true;
        })()"#,
    );
}
#[test]
#[ignore = "Opens the public itch.io catalogue in a separate test profile, no game downloads"]
fn real_game_catalogue() {
    let d = crate::downloads::Downloads::default();
    runtime_check(
        Page::Internet("https://itch.io/games/platform-windows".into(), d.sink()),
        "OrbitTestStore",
        r#"location.hostname==='itch.io' && document.links.length>1 && document.readyState==='complete'"#,
    );
    assert!(!d.busy());
}
fn finish(c: &mut Controller) {
    for _ in 0..45 {
        c.app.tick(0.016);
    }
    assert!(!c.app.animating())
}
#[test]
fn keyboard_focus_and_search() {
    let _e = Engine::init();
    let mut c = Controller::new();
    assert_eq!(c.app.current(), Card::YouTube);
    assert_eq!(c.key(13, false), Action::Do(Card::YouTube));
    assert_eq!(c.key(89, false), Action::Do(Card::YouTube));
    c.key(38, false);
    assert_eq!(c.app.focus, Target::Tool(0));
    c.key(39, false);
    c.key(13, false);
    assert_eq!(c.app.page, 1);
    c.key(9, false);
    assert_eq!(c.app.page, 2);
    c.key(27, false);
    assert_eq!(c.app.page, 0);
    c.key(40, false);
    assert_eq!(c.app.focus, Target::Quick(0));
    c.key(39, false);
    assert_eq!(c.key(13, false), Action::Subscriptions);
    c.key(39, false);
    assert_eq!(c.key(13, false), Action::History);
    c.key(39, false);
    let action = c.key(13, false);
    assert_eq!(action, Action::OpenSearch);
    assert!(!c.execute(0, action));
    for unit in "Привет мир".encode_utf16() {
        c.text(unit as usize);
    }
    c.key(8, false);
    assert!(matches!(
        c.keyboard.as_ref().map(|k| &k.entry),
        Some(Entry::Search(s)) if s == "Привет ми"
    ));
    assert_eq!(c.key(13, false), Action::None);
    assert_eq!(c.keyboard.as_ref().unwrap().done, Some(true));
    // Stop before the event handler opens WebView2.
    c.keyboard = None;
    c.app.close();
    assert_eq!(c.app.current(), Card::YouTube);
    assert_eq!(c.key(122, false), Action::Fullscreen);
    c.key(27, false);
    c.key(40, false);
    assert_eq!(c.key(13, false), Action::Quit);
}
#[test]
fn uninstall_is_explicit_and_data_is_opt_in() {
    let _engine = Engine::init();
    let mut c = Controller::new();
    let canvas = Canvas::new();
    let shot = |c: &mut Controller, name: &str| {
        finish(c);
        c.app.render(&canvas);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            canvas.save(
                std::path::PathBuf::from(dir)
                    .join(format!("{name}.png"))
                    .to_str()
                    .unwrap(),
            );
        }
    };
    c.app.installed = true;
    c.app.open(Panel::Settings);
    assert_eq!(c.app.activate(Target::Choice(8)), Action::None);
    assert_eq!(c.app.panel, Panel::Uninstall);
    assert_eq!(c.app.focus, Target::Choice(0));
    assert!(!c.app.erase);
    assert_eq!(
        c.app.activate(Target::Choice(2)),
        Action::Uninstall { erase: false }
    );
    assert_eq!(c.app.activate(Target::Choice(1)), Action::None);
    assert!(c.app.erase);
    shot(&mut c, "uninstall");
    assert_eq!(
        c.app.activate(Target::Choice(2)),
        Action::Uninstall { erase: true }
    );
    c.key(27, false);
    assert_eq!(c.app.panel, Panel::Home);
    c.app.open(Panel::Uninstall);
    assert!(!c.app.erase);
    c.key(13, false);
    assert_eq!(c.app.panel, Panel::Settings);
    assert_eq!(c.app.focus, Target::Choice(8));
    shot(&mut c, "installed-settings");
    c.app.installed = false;
    c.app.activate(Target::Choice(8));
    assert_eq!(c.app.focus, Target::Choice(0));
    c.key(40, false);
    shot(&mut c, "portable-reset");
    assert_eq!(c.key(13, false), Action::Uninstall { erase: true });
}
#[test]
fn controller_no_duplicate_and_buttons() {
    let _e = Engine::init();
    let mut c = Controller::new();
    c.tick(true, Some(8));
    c.tick(true, Some(8));
    assert_eq!(c.app.current(), Card::Steam);
    assert_eq!(c.tick(true, Some(0x1000)).1, Action::Do(Card::Steam));
    assert_eq!(c.tick(true, Some(0x1000)).1, Action::None);
    assert_eq!(c.tick(true, Some(0x8000)).1, Action::Do(Card::YouTube));
    c.tick(true, Some(0x200));
    assert_eq!(c.app.page, 1);
    c.tick(true, Some(0x100));
    assert_eq!(c.app.page, 0);
    c.tick(true, None);
    assert!(!c.app.pad);
}
#[test]
fn list_wrap_and_motion() {
    let _e = Engine::init();
    let mut c = Controller::new();
    c.app.library(
        (0..29)
            .map(|i| library::Game {
                title: format!("Пример {i}"),
                kind: library::GameKind::Steam(i),
                art: None,
            })
            .collect(),
    );
    c.app.goto(1);
    c.key(37, false);
    assert_eq!(c.app.current(), Card::Scan);
    assert!(c.app.animating());
    finish(&mut c);
    c.key(39, false);
    assert_eq!(c.app.current(), Card::Game(0));
    for _ in 0..23 {
        c.key(39, false);
        c.app.tick(0.06);
    }
    c.key(37, false);
    finish(&mut c);
    assert_eq!(c.key(13, false), Action::Do(Card::Game(22)));
    assert_eq!(c.app.hit(340., 260.), Some(Target::Tile(22)));
    c.app.activate(Target::Tool(5));
    assert_eq!(c.key(13, false), Action::Auto);
    c.key(40, false);
    assert_eq!(c.key(13, false), Action::Fullscreen);
    c.key(40, false);
    assert_eq!(c.key(13, false), Action::Motion);
    c.key(40, false);
    assert_eq!(c.key(13, false), Action::System);
    c.key(40, false);
    assert_eq!(c.key(13, false), Action::Bluetooth);
    c.key(40, false);
    assert_eq!(c.key(13, false), Action::Updates);
    c.app.motion = false;
    c.app.settle();
    c.key(27, false);
    c.key(39, false);
    assert!(!c.app.animating());
    assert_eq!(c.app.hit(340., 260.), Some(Target::Tile(23)));
}
#[test]
#[ignore = "Reads only volume, current display mode and AC plan. Does not change settings."]
fn real_controls_read_only() {
    unsafe {
        assert!(CoInitializeEx(0, 2) >= 0);
        let _e = Engine::init();
        let canvas = Canvas::new();
        let hwnd = create(&w("OrbitSettingsReadTest"), &canvas);
        assert_ne!(hwnd, 0);
        let mut ctl = Controller::new();
        ctl.app.open(Panel::Settings);
        for _ in 0..3 {
            ctl.key(40, false);
        }
        let action = ctl.key(13, false);
        assert_eq!(action, Action::System);
        assert!(!ctl.execute(hwnd, action));
        assert!(ctl.controls.is_some());
        ctl.key(27, false);
        assert!(ctl.controls.is_none());
        assert_eq!(ctl.app.focus, Target::Choice(3));
        let d = crate::display::read(hwnd);
        let a = crate::sound::read();
        let p = crate::power::read();
        eprintln!(
            "Display readable = {}, sound endpoint present = {}, AC screen timeout supported = {}",
            d.is_ok(),
            a.is_some(),
            p.screen.is_some()
        );
        if let Some(sound) = a {
            assert!(sound.volume <= 100);
        }
        if let Ok(screen) = d {
            assert!(screen.modes.contains(&screen.current));
        }
        DestroyWindow(hwnd);
        SCREEN.set(null());
        CoUninitialize();
    }
}
#[test]
fn win32_hidden_window() {
    let _e = Engine::init();
    let canvas = Canvas::new();
    let mut m = Menu::new();
    m.render(&canvas);
    unsafe {
        let hwnd = create(&w("OrbitTVTestOnlyV2"), &canvas);
        assert_ne!(hwnd, 0);
        let (a, b) = size(hwnd);
        assert!(a > 0 && b > 0);
        set_full(hwnd, false);
        let small = size(hwnd);
        assert!(small.0 < a && small.1 < b);
        set_full(hwnd, true);
        assert_eq!(size(hwnd), (a, b));
        assert_ne!(DestroyWindow(hwnd), 0);
        SCREEN.set(null());
    }
}
#[test]
fn frames() {
    let _e = Engine::init();
    let mut c = Controller::new();
    let canvas = Canvas::new();
    let shot = |c: &mut Controller, n: &str| {
        finish(c);
        c.app.render(&canvas);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            let path = std::path::PathBuf::from(dir).join(format!("{n}.png"));
            canvas.save(path.to_str().unwrap());
        }
    };
    shot(&mut c, "home");
    c.key(39, false);
    shot(&mut c, "steam");
    c.key(38, false);
    c.key(37, false);
    c.key(37, false);
    shot(&mut c, "top");
    c.key(13, false);
    shot(&mut c, "settings");
    c.key(27, false);
    c.key(37, false);
    c.key(40, false);
    c.key(39, false);
    shot(&mut c, "actions");
    c.key(27, false);
    let action = c.key(70, false);
    assert_eq!(action, Action::OpenSearch);
    assert!(!c.execute(0, action));
    assert_eq!(c.key(27, false), Action::None);
    assert!(c.keyboard_events(0));
    assert!(c.keyboard.is_none() && c.viewer.is_none());
    c.key(9, false);
    shot(&mut c, "games");
    c.key(9, false);
    c.app.pad = true;
    shot(&mut c, "media");
    c.app.open(Panel::Help);
    shot(&mut c, "help");
}

#[test]
fn mouse_selects_before_launch_and_returns_to_previous() {
    let _e = Engine::init();
    let mut c = Controller::new();
    let t = c.app.hit(645., 256.).unwrap();
    assert_eq!(t, Target::Tile(2));
    assert_eq!(c.app.activate(t), Action::None);
    assert!(c.app.animating());
    c.app.tick(0.12);
    assert!(c.app.animating());
    finish(&mut c);
    let t = c.app.hit(388., 265.).unwrap();
    assert_eq!(c.app.activate(t), Action::Do(Card::Steam));
    c.key(37, false);
    c.app.tick(0.09);
    c.key(39, false);
    finish(&mut c);
    assert_eq!(c.app.current(), Card::Steam);
    c.key(38, false);
    c.key(27, false);
    finish(&mut c);
    assert_eq!(c.app.focus, Target::Tile(2));
    assert!(!c.app.tick(0.1));
}

#[test]
fn browser_does_not_mix_address_and_youtube() {
    let _e = Engine::init();
    let mut ctl = Controller::new();
    ctl.key(39, false);
    ctl.key(39, false);
    let action = ctl.key(13, false);
    assert_eq!(action, Action::Do(Card::Web));
    assert!(!ctl.execute(0, action));
    assert!(ctl.viewer.as_ref().unwrap().desk.home);
    ctl.key(13, false);
    assert!(ctl.keyboard_events(0));
    assert!(matches!(
        &ctl.keyboard.as_ref().unwrap().entry,
        Entry::Address(_)
    ));
    for unit in "file:///games/".encode_utf16() {
        ctl.text(unit as usize);
    }
    ctl.key(13, false);
    assert!(!ctl.keyboard_events(0));
    ctl.key(27, false);
    assert!(ctl.keyboard_events(0));
    ctl.key(117, false);
    assert!(ctl.viewer.as_ref().unwrap().desk.show_downloads);
    ctl.key(27, false);
    assert!(ctl.viewer.as_ref().unwrap().close);
}

#[test]
#[ignore = "Hidden WebView2 with an in-memory website and empty ZIP, no file launch"]
fn real_web_download() {
    use ::windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW as dispatch, PeekMessageW, TranslateMessage as translate, MSG, PM_REMOVE,
    };
    unsafe {
        assert!(CoInitializeEx(0, 2) >= 0);
        let _engine = Engine::init();
        let canvas = Canvas::new();
        let hwnd = create(&w("OrbitWebDownloadTest"), &canvas);
        assert_ne!(hwnd, 0);
        let mut d = crate::downloads::Downloads::default();
        let mut v = Viewer::open(
            hwnd,
            Page::Internet("https://orbit.invalid/".into(), d.sink()),
        );
        let start = Instant::now();
        let mut msg = MSG::default();
        let mut clicked = false;
        let mut consent = false;
        while start.elapsed() < Duration::from_secs(18) {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = translate(&msg);
                dispatch(&msg);
            }
            if v.tick() {
                v.layout(1280, 720, false);
            }
            if !clicked && v.desk.address == "https://orbit.invalid/" {
                clicked = v.pointer(0, 0x1000, 0.04);
            }
            d.tick();
            if d.prompt() && !consent {
                assert!(d.busy() && !d.complete());
                v.cover(true);
                d.key(39);
                d.key(13);
                consent = true;
            }
            if d.complete() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let status = d.diagnostic();
        let success = d.complete() && consent && clicked;
        let fail = v.failure().map(str::to_owned);
        drop(d);
        drop(v);
        DestroyWindow(hwnd);
        SCREEN.set(null());
        CoUninitialize();
        assert!(
            success,
            "Selected = {clicked}, consent = {consent}, {status}, web = {fail:?}"
        );
    }
}
