use super::*;
fn example(tab: Tab) -> Controls {
    let mut p = Controls::blank(0);
    p.enter = 1.;
    p.tab = tab;
    p.audio = Some(Sound {
        name: "Телевизор · HDMI".into(),
        volume: 38,
        muted: false,
    });
    p.power = Power {
        screen: Some(900),
        sleep: Some(1800),
        lid: Some(1),
        plugged: Some(true),
        battery: Some(86),
    };
    p.screen = Some(display::fixture());
    p.net = Network {
        online: Some(true),
        connected: Some("Home".into()),
        profiles: vec!["Home".into(), "Гости".into(), "Studio".into()],
        message: String::new(),
    };
    p
}
#[test]
fn screen_order_and_refresh_rate() {
    let d = display::fixture();
    let a = mode_choices(&d, true);
    assert_eq!(a.len(), 2);
    assert_eq!(a[1].change, Change::Screen(d.current));
    let b = mode_choices(&d, false);
    assert_eq!(b.len(), 2);
    assert_eq!(b[0].title, "50 Гц");
}
#[test]
fn cancel_returns_to_same_page() {
    let mut c = example(Tab::Power);
    for k in [13, 40, 40, 13, 38, 13] {
        assert!(!c.key(k, false));
    }
    assert!(matches!(
        c.modal,
        Some(Modal::Ask {
            change: Change::Power(2, 0),
            yes: false
        })
    ));
    c.key(13, false);
    assert!(c.modal.is_none());
    assert_eq!(c.power.lid, Some(1));
    assert!(!c.key(27, false));
    assert!(c.key(27, false));
}
#[test]
fn network_actions_require_explicit_approval() {
    let mut c = example(Tab::Network);
    c.click(603., 456.);
    c.key(40, false);
    c.key(13, false);
    assert!(matches!(
        c.modal,
        Some(Modal::Ask {
            change: Change::Wifi(_, true),
            yes: false
        })
    ));
    c.key(27, false);
    c.key(40, false);
    c.key(13, false);
    assert!(matches!(
        c.modal,
        Some(Modal::Ask {
            change: Change::Wifi(_, false),
            yes: false
        })
    ));
    c.key(13, false);
    assert!(c.task.is_none());
}
fn sample_networks(c: &mut Controls) {
    let mut home = network::fixture("Home", Security::Wpa2);
    home.saved = Some("Home".into());
    home.signal = 100;
    let mut other = network::fixture("Студия", Security::Wpa2);
    other.saved = Some("Studio".into());
    other.signal = 62;
    let mut open = network::fixture("Гости", Security::Open);
    open.signal = 44;
    let mut closed = network::fixture("Office", Security::Unsupported);
    closed.signal = 23;
    let (tx, rx) = mpsc::channel();
    c.modal = Some(Modal::Scanning(rx));
    tx.send(Ok(vec![
        home,
        network::fixture("Orbit 5G", Security::Wpa3),
        other,
        open,
        closed,
    ]))
    .unwrap();
    assert!(c.tick(0.01, false, true));
}
#[test]
fn nearby_signal_and_picker_cancel() {
    let mut c = example(Tab::Network);
    assert!(matches!(c.rows()[0].action, Command::Nearby));
    c.nav = false;
    // A background status read can be pending while the scan finishes.
    let (_sender, read) = mpsc::channel();
    c.task = Some(read);
    sample_networks(&mut c);
    c.key(13, false);
    assert!(c.take_wifi().is_none());
    assert!(matches!(c.modal, Some(Modal::Pick(_))));
    c.key(40, false);
    c.key(13, false);
    assert_eq!(c.take_wifi().unwrap().name, "Orbit 5G");
    assert!(c.take_wifi().is_none());
    c.wifi_cancel();
    assert!(matches!(
        c.modal,
        Some(Modal::Pick(Picker { index: 1, .. }))
    ));
    assert!(!c.changing_network);
    c.key(27, false);
    assert!(c.modal.is_none());
}
#[test]
fn saved_open_and_unsupported_networks_require_no_password() {
    let mut c = example(Tab::Network);
    c.nav = false;
    sample_networks(&mut c);
    c.click(710., OPTIONS + LINE * 2. + 23.);
    assert!(
        matches!(&c.modal,Some(Modal::Ask{change:Change::Wifi(name,true), yes:false}) if name=="Studio")
    );
    assert!(c.take_wifi().is_none());
    c.key(27, false);
    c.key(40, false);
    c.key(13, false);
    assert!(
        matches!(&c.modal,Some(Modal::Ask{change:Change::Nearby(n),yes:false}) if n.protection==Security::Open)
    );
    c.key(13, false);
    c.key(40, false);
    c.key(13, false);
    assert!(c.take_wifi().is_none());
    assert!(c.task.is_none());
    assert!(matches!(
        c.modal,
        Some(Modal::Pick(Picker { index: 4, .. }))
    ));
}
#[test]
fn scan_errors_are_visible_and_back_dismisses_scan() {
    let mut c = example(Tab::Network);
    let (tx, rx) = mpsc::channel();
    c.modal = Some(Modal::Scanning(rx));
    tx.send(Err("Тестовая ошибка".to_owned())).unwrap();
    c.tick(0.01, false, true);
    assert!(c.modal.is_none());
    assert_eq!(c.note.as_ref().unwrap().0, "Тестовая ошибка");
    let (tx, rx) = mpsc::channel();
    c.modal = Some(Modal::Scanning(rx));
    assert!(!c.key(27, false));
    assert!(c.modal.is_none());
    assert!(tx.send(Ok(Vec::new())).is_err());
}
#[test]
fn preview_times_out_or_loses_focus() {
    for active in [true, false] {
        let mut c = example(Tab::Display);
        for k in [13, 13, 38, 13] {
            c.key(k, false);
        }
        assert!(c.preview.is_some());
        if let Some(Modal::Trial { until, yes, .. }) = &mut c.modal {
            assert!(!*yes);
            if active {
                *until = Instant::now();
            }
        } else {
            panic!()
        }
        c.tick(0.02, false, active);
        assert!(c.preview.is_none());
        assert!(c.refit);
        assert!(c.modal.is_none());
    }
}
#[test]
fn control_frames() {
    let _engine = crate::gfx::Engine::init();
    let canvas = Canvas::new();
    let save = |p: &Controls, name: &str| {
        p.render(&canvas, false);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            canvas.save(
                std::path::PathBuf::from(dir)
                    .join(format!("{name}.png"))
                    .to_str()
                    .unwrap(),
            );
        }
    };
    for (tab, name) in [
        (Tab::Sound, "sound"),
        (Tab::Display, "display"),
        (Tab::Network, "network"),
        (Tab::Power, "power"),
    ] {
        let mut c = example(tab);
        c.nav = false;
        save(&c, name);
        if tab == Tab::Network {
            sample_networks(&mut c);
            c.key(40, false);
            save(&c, "nearby");
            c.key(40, false);
            c.key(40, false);
            c.key(13, false);
            save(&c, "open-wifi");
            c.key(27, false);
            c.key(27, false);
            c.key(40, false);
            c.key(13, false);
            save(&c, "network-list");
        } else if tab != Tab::Sound {
            c.key(13, false);
            save(&c, &format!("{name}-list"));
        }
    }
    let mut c = example(Tab::Power);
    for k in [13, 40, 40, 13, 38, 13] {
        c.key(k, false);
    }
    save(&c, "lid");
    let mut c = example(Tab::Display);
    for k in [13, 13, 38, 13] {
        c.key(k, false);
    }
    save(&c, "trial");
}
