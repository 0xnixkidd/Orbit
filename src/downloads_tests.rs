use super::*;

fn sample(name: &str) -> Entry {
    let id = Identity {
        volume: 1,
        index: 12,
        written: 123,
        size: 924_500_857,
    };
    Entry {
        target: Target {
            key: "a1b2c3d4e5f61234".into(),
            name: name.into(),
            host: "downloads.example.org".into(),
        },
        total: id.size,
        received: id.size,
        state: State::Ready(id),
    }
}
fn examples() -> Downloads {
    let mut d = Downloads {
        rows: vec![
            sample("Орбита 2 - Игра.zip"),
            sample("Space-Race-Setup-x64.exe"),
            sample("Космос 1.3.4.msi"),
        ],
        loaded: true,
        ..Default::default()
    };
    d.open();
    d
}
#[test]
fn host_must_be_https_without_credentials_or_ambiguous_authority() {
    assert_eq!(
        origin("https://cdn.example.org:8443/games/x?token=secret"),
        Some("cdn.example.org:8443")
    );
    assert_eq!(
        origin("https://example.org?ticket=123"),
        Some("example.org")
    );
    for bad in [
        "https://example.org:abc",
        "https://user@bad.test/",
        "https://foo.org\\@evil.org/",
        "https://a\nb.test/",
        "https://..",
        "http://example.org/foo.exe",
        "blob:https://foo.org/123",
        "data:text/html,test",
        "file:///C:/test.exe",
    ] {
        assert!(origin(bad).is_none(), "{bad}");
    }
}
#[test]
fn games_have_a_single_safe_windows_basename() {
    for name in [
        "game.exe",
        "Игра-72 x64.zip",
        "File (1).7Z",
        "a.RAR",
        "x86_setup.MSI",
    ] {
        assert!(kind(name).is_some(), "{name}");
    }
    for name in [
        "file.",
        "game.zip.exe",
        "game.txt.exe",
        "NUL.exe",
        "con.old.zip",
        "LPT¹.zip",
        "..\\foo.exe",
        "../x.zip",
        "C:\\x.exe",
        "bad:fork.exe",
        "setup.exe.",
        "..exe",
        "fake\u{202e}exe.zip",
        "bad.lnk",
        "script.cmd",
        "x.exe\0.zip",
        "a.zip ",
    ] {
        assert!(kind(name).is_none(), "{name}");
    }
}
#[test]
fn launch_always_starts_on_cancel_and_navigation_does_not_change_the_target() {
    let mut d = examples();
    d.key(40);
    d.key(13);
    assert!(d.dialog == Some(Dialog::Open) && !d.yes);
    d.key(40);
    assert_eq!(d.row, 1);
    d.key(13);
    assert!(d.dialog.is_none());
    d.key(13);
    d.key(39);
    assert!(d.yes);
    d.key(27);
    assert!(d.dialog.is_none() && !d.yes);
    d.click(485., TOP + 12.);
    assert!(d.dialog == Some(Dialog::Open) && !d.yes);
    assert_eq!(d.row, 0);
    d.click(560., 628.);
    assert!(d.dialog.is_none());
    d.key(27);
    assert!(!d.active);
}
#[test]
fn an_unverified_file_cannot_be_opened() {
    let mut d = examples();
    let (tx, rx) = mpsc::channel();
    d.rows[0].state = State::Checking(rx);
    assert!(d.busy());
    d.key(13);
    assert!(d.dialog.is_none());
    assert!(tx.send(Err(files::CHECK_FAILED)).is_ok());
    assert!(d.tick());
    d.key(13);
    assert!(!d.busy() && d.dialog.is_none());
    assert_eq!(d.notice, Some(files::CHECK_FAILED));
}
#[test]
fn only_completed_entries_survive_a_restart() {
    let mut d = examples();
    d.rows[1].state = State::Failed(files::CHECK_FAILED);
    files::remember(&d.rows).unwrap();
    let mut reopened = Downloads::default();
    reopened.open();
    assert_eq!(reopened.rows.len(), 2);
    assert_eq!(reopened.rows[1].target.name, "Космос 1.3.4.msi");
    assert!(!reopened.busy());
}
#[test]
fn downloads_frames() {
    let _engine = crate::gfx::Engine::init();
    let canvas = Canvas::new();
    let save = |d: &Downloads, name: &str| {
        d.render(&canvas, true);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            canvas.save(
                std::path::PathBuf::from(dir)
                    .join(format!("{name}.png"))
                    .to_str()
                    .unwrap(),
            );
        }
    };
    let mut d = examples();
    d.key(40);
    save(&d, "downloads");
    d.key(13);
    save(&d, "download-open");
    d.dialog = Some(Dialog::Save);
    save(&d, "download-save");
}
