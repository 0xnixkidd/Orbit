use super::*;
fn sample() -> Bluetooth {
    Bluetooth {
        active: true,
        near: true,
        list: true,
        row: 1,
        devices: [
            ("Геймпад", true, true, true),
            ("Наушники", false, false, false),
            ("Клавиатура", false, false, true),
            ("Колонка", true, false, false),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, paired, connected, le))| Device {
            id: HSTRING::from(format!("test-{i}")),
            name: name.to_owned(),
            address: format!("02:00:00:00:00:{i:02}"),
            le,
            paired,
            connected,
            pairable: !paired,
            container: None,
        })
        .collect(),
        ..Default::default()
    }
}
#[test]
fn bluetooth_requires_positive_selection() {
    let mut b = sample();
    b.key(13);
    assert!(matches!(b.dialog,Some(Dialog::Choose(ref device)) if !device.paired));
    assert!(!b.confirm);
    b.key(13);
    assert!(b.dialog.is_none() && b.task.is_none());
    b.click(637., TOP + 3. * STEP + 12.);
    assert!(matches!(b.dialog,Some(Dialog::Choose(ref device)) if device.paired));
    b.key(39);
    assert!(b.confirm);
    b.key(27);
    assert!(!b.confirm && b.task.is_none());
    b.click(180., NAV + 2. * NAV_STEP + 35.);
    assert_eq!(b.dialog, Some(Dialog::Settings));
    b.key(13);
    assert!(b.dialog.is_none() && b.task.is_none());
}
#[test]
fn bluetooth_preserves_focus_by_id() {
    let mut b = sample();
    let mut list = b.devices.clone();
    list.reverse();
    b.replace(list);
    assert_eq!(b.row, 2);
    assert!(b.list);
    b.replace(vec![]);
    assert!(!b.list && b.row == 0);
}
#[test]
fn bluetooth_shutdown_stops_scans_without_pairing() {
    let mut b = sample();
    let (_tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    b.task = Some(Task {
        job: Job::Scan,
        rx,
        cancel: cancel.clone(),
        start: Instant::now(),
    });
    b.key(13);
    assert!(cancel.load(Ordering::Acquire));
    b.key(27);
    b.key(27);
    b.key(27);
    assert!(!b.active && b.task.is_none());
}
#[test]
fn bluetooth_frames() {
    let _engine = crate::gfx::Engine::init();
    let c = Canvas::new();
    let mut b = sample();
    for name in ["bluetooth", "bluetooth-pair"] {
        b.render(&c, true);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            c.save(
                std::path::PathBuf::from(dir)
                    .join(format!("{name}.png"))
                    .to_str()
                    .unwrap(),
            );
        }
        b.key(13);
    }
}
