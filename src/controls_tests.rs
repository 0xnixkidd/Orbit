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
    c.click(603., 370.);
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
        if tab != Tab::Sound {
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
