use super::*;

fn example() -> Center {
    let info=Info{
        history:(1..=20).map(|n|format!("01.12.2026 · Установлено · Обновление системы безопасности Windows 10 №{n}")).collect(),
        available:vec![
            Item{title:"Накопительное обновление для Windows 10 Version 21H2 для систем на базе процессоров x64".into(),size:412_200_820,allowed:true,..Default::default()},
            Item{title:"Обновление платформы .NET Framework".into(),size:37_012_334,reason:"Требуется принять условия лицензии.".into(),..Default::default()},
        ],
        ..Default::default()
    };
    Center {
        active: true,
        info,
        checked: Some("14:25".into()),
        ..Default::default()
    }
}
#[test]
fn explicitly_confirm_or_go_back() {
    let mut c = example();
    for k in [40, 13, 13] {
        c.key(k);
    }
    assert!(c.detail && !c.confirm && c.installable());
    c.key(13);
    assert!(!c.detail && c.task.is_none());
    c.key(13);
    c.key(39);
    assert!(c.confirm);
    c.key(27);
    c.key(40);
    c.key(13);
    c.key(39);
    assert!(c.detail && !c.confirm && !c.installable());
    c.key(13);
    assert!(c.task.is_none());
    c.info.reboot = true;
    c.click(523., 240.);
    assert!(c.detail && !c.installable());
    c.click(732., 619.);
    assert!(!c.detail && c.task.is_none());
    c.key(27);
    assert!(c.page == Page::Home && c.row == 1);
    c.key(27);
    assert!(!c.active);
}
#[test]
fn history_is_read_only_and_pages() {
    let mut c = example();
    c.click(500., 613.);
    assert!(c.page == Page::History);
    c.key(34);
    c.key(35);
    assert_eq!((c.row, c.first), (19, 14));
    c.key(13);
    assert!(c.detail && !c.installable());
    c.key(13);
    assert!(!c.detail && c.task.is_none());
    c.key(36);
    assert_eq!((c.row, c.first), (0, 0));
}
#[test]
fn no_worker_restart_during_install_and_no_false_success() {
    let mut c = example();
    let (tx, rx) = mpsc::channel();
    c.task = Some(Request {
        kind: Job::Install,
        rx,
    });
    c.key(27);
    assert!(!c.active && c.installing());
    c.open();
    c.key(13);
    assert!(c.installing());
    assert!(!c.tick());
    assert!(tx
        .send(ResultMsg::Installation(Err("Отменено".into()), None))
        .is_ok());
    assert!(c.tick());
    assert!(!c.installing() && c.warning && c.checked.is_none());
    assert!(c.info.available.is_empty());
    assert_eq!(c.notice, "Отменено");
}
#[test]
fn reopening_shows_the_result_of_a_background_check() {
    let mut c = Center::default();
    let (tx, rx) = mpsc::channel();
    c.task = Some(Request {
        kind: Job::Check,
        rx,
    });
    assert!(tx
        .send(ResultMsg::Snapshot(Err("Нет подключения".into())))
        .is_ok());
    assert!(!c.tick());
    c.open();
    assert!(c.active && c.warning && c.task.is_none());
    assert_eq!(c.notice, "Нет подключения");
}
#[test]
fn local_status_does_not_masquerade_as_online_scan() {
    let mut c = Center {
        active: true,
        ..Default::default()
    };
    for kind in [Job::Status, Job::Check] {
        let (tx, rx) = mpsc::channel();
        c.task = Some(Request { kind, rx });
        assert!(tx.send(ResultMsg::Snapshot(Ok(Info::default()))).is_ok());
        assert!(c.tick());
        assert_eq!(c.checked.is_some(), kind == Job::Check);
    }
    assert_eq!(volume(0), "Размер неизвестен");
    assert_eq!(volume(1_048_577), "до 2 МБ");
}
#[test]
fn update_frames() {
    let _engine = crate::gfx::Engine::init();
    let canvas = Canvas::new();
    let save = |c: &Center, name: &str| {
        c.render(&canvas, false);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            canvas.save(
                std::path::PathBuf::from(dir)
                    .join(format!("{name}.png"))
                    .to_str()
                    .unwrap(),
            );
        }
    };
    let mut c = example();
    c.key(40);
    save(&c, "updates");
    c.key(13);
    save(&c, "update-list");
    c.key(13);
    save(&c, "update-confirm");
    c.key(27);
    c.key(27);
    c.key(40);
    c.key(13);
    save(&c, "update-history");
}
