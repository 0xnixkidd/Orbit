use super::*;
use crate::gfx::Engine;
#[test]
fn nav_keyboard_and_search() {
    let _engine = Engine::init();
    let mut t = Controller::new();
    assert_eq!(t.app.current(), Card::Helios);
    assert_eq!(t.key(89, false), Action::Do(Card::YouTube));
    t.key(39, false);
    assert_eq!(t.key(13, false), Action::Do(Card::YouTube));
    assert_eq!(t.app.hit(333., 690.), Some(Target::Tile(1)));
    t.key(38, false);
    t.key(39, false);
    t.key(13, false);
    assert_eq!(t.app.panel, Panel::SearchBox);
    for c in "Ютуб Y?".chars() {
        t.text(c as usize)
    }
    assert_eq!(t.app.query, "Ютуб Y?");
    t.key(8, false);
    assert_eq!(t.app.query, "Ютуб Y");
    assert_eq!(t.key(13, false), Action::Submit);
    t.key(27, false);
    t.key(9, false);
    assert_eq!(t.app.page, 1);
    assert_eq!(t.app.current(), Card::Add);
    t.key(9, false);
    assert_eq!(t.app.current(), Card::YouTube);
    t.key(27, false);
    assert_eq!(t.app.page, 0);
    t.key(13, false);
    assert!(t.app.playing);
    t.key(13, false);
    t.tick(false, None);
    t.key(27, false);
    assert!(!t.app.playing);
    assert_eq!(t.key(122, false), Action::Fullscreen);
    t.key(27, false);
    assert_eq!(t.app.panel, Panel::Exit);
    t.key(40, false);
    assert_eq!(t.key(13, false), Action::Quit);
}
#[test]
fn xinput_edge_and_disconnect() {
    let _engine = Engine::init();
    let mut t = Controller::new();
    t.tick(true, Some(8));
    assert_eq!(t.app.index, 1);
    t.tick(true, Some(8));
    assert_eq!(t.app.index, 1);
    assert_eq!(t.tick(true, Some(0x1000)).1, Action::Do(Card::YouTube));
    assert_eq!(t.tick(true, Some(0x1000)).1, Action::None);
    assert_eq!(t.tick(true, Some(0x8000)).1, Action::Do(Card::YouTube));
    t.tick(true, Some(0x200));
    assert_eq!(t.app.page, 1);
    t.tick(true, None);
    assert!(!t.app.pad);
}
#[test]
fn paging_and_settings() {
    let _engine = Engine::init();
    let mut t = Controller::new();
    t.app.library(
        (0..15)
            .map(|i| library::Game {
                title: format!("Тестовый образец {i}"),
                kind: library::GameKind::Steam(i),
                art: None,
            })
            .collect(),
    );
    t.app.goto(1);
    t.key(37, false);
    assert_eq!(t.app.index, 18);
    t.key(39, false);
    assert_eq!(t.app.index, 0);
    for _ in 0..7 {
        t.key(39, false);
    }
    assert_eq!(t.app.hit(400., 700.), Some(Target::Tile(7)));
    assert_eq!(t.key(13, false), Action::Do(Card::Game(7)));
    t.app.activate(Target::Tool(1));
    assert_eq!(t.key(13, false), Action::Auto);
    t.key(40, false);
    assert_eq!(t.key(13, false), Action::Fullscreen);
    t.key(27, false);
    assert_eq!(t.app.index, 7);
}
#[test]
fn frames() {
    let _engine = Engine::init();
    let mut m = Menu::new();
    let c = Canvas::new();
    let render = |m: &mut Menu, name: &str| {
        m.render(&c);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            let p = std::path::PathBuf::from(dir).join(format!("{name}.png"));
            c.save(p.to_str().unwrap());
        }
    };
    render(&mut m, "home");
    m.choose(1);
    render(&mut m, "youtube");
    m.open(Panel::SearchBox);
    m.query = "Космос в 4K".into();
    render(&mut m, "search");
    m.close();
    m.open(Panel::Settings);
    m.autorun = true;
    render(&mut m, "settings");
    m.close();
    m.goto(1);
    m.pad = true;
    render(&mut m, "games");
    m.goto(2);
    render(&mut m, "media");
    m.goto(0);
    m.activate(Target::Primary);
    render(&mut m, "hel-start");
    m.flight.action();
    for _ in 0..67 {
        m.flight.tick(0.02, 0., 0.)
    }
    render(&mut m, "flight");
    m.flight.pause();
    render(&mut m, "pause");
}
#[test]
fn win32_hidden_window() {
    let _engine = Engine::init();
    let c = Canvas::new();
    let mut m = Menu::new();
    m.render(&c);
    unsafe {
        let hwnd = create(&w("OrbitTVTestOnly"), &c);
        assert_ne!(hwnd, 0);
        let (width, height) = size(hwnd);
        assert!(width > 0 && height > 0);
        set_full(hwnd, false);
        let small = size(hwnd);
        assert!(small.0 < width && small.1 < height);
        set_full(hwnd, true);
        assert_eq!(size(hwnd), (width, height));
        assert_ne!(DestroyWindow(hwnd), 0);
        SCREEN.set(null());
    }
}
