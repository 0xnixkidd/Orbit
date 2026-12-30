use super::*;

fn wifi(protection: Security) -> Keyboard {
    Keyboard::wifi(network::fixture("Orbit 5G", protection))
}

fn type_text(k: &mut Keyboard, value: &str) {
    for unit in value.encode_utf16() {
        k.text(unit as usize);
    }
}

fn click(k: &mut Keyboard, kind: Key) {
    let cap = (0..if k.private() { 6 } else { 5 })
        .flat_map(|row| k.line(row))
        .find(|c| c.kind == kind)
        .expect("key missing from this layout");
    k.click(cap.center(), cap.y + k.offset() + cap.h / 2.);
}

#[test]
fn search_uses_both_layouts_and_one_shot_shift() {
    let mut k = Keyboard::search();
    assert!(k.animate());
    k.tick(0.04, true);
    click(&mut k, Key::Shift);
    click(&mut k, Key::Char('Ё'));
    click(&mut k, Key::Char('ж'));
    click(&mut k, Key::Space);
    click(&mut k, Key::Language);
    click(&mut k, Key::Char('a'));
    click(&mut k, Key::Char('2'));
    k.key(113); // F2
    click(&mut k, Key::Char('?'));
    k.key(9); // Tab returns to Russian
    click(&mut k, Key::Char('я'));
    assert_eq!(k.shown(), "Ёж a2?я│");
    click(&mut k, Key::Done);
    assert_eq!(k.done, Some(true));
}

#[test]
fn physical_utf16_cursor_and_delete_use_characters() {
    let mut k = Keyboard::search();
    type_text(&mut k, "игра🎮\r\n\t!");
    assert_eq!(k.length(), 6);
    click(&mut k, Key::Left);
    k.key(8);
    assert_eq!(k.shown(), "игра│!");
    type_text(&mut k, "😀");
    k.key(46);
    assert_eq!(k.shown(), "игра😀│");
    k.key(36);
    k.key(8);
    click(&mut k, Key::Right);
    k.key(46);
    assert_eq!(k.shown(), "и│ра😀");
    k.key(35);
    k.key(46);
    k.key(13);
    assert_eq!(k.done, Some(true));
}

#[test]
fn pad_selects_edits_and_cancels_without_submitting() {
    let mut k = Keyboard::search();
    for buttons in [0x100, 0x200, 0x1000, 8, 0x1000, 0x8000, 0x4000] {
        k.pad(buttons);
    }
    assert_eq!(k.shown(), "Qw│");
    k.key(37);
    k.key(13);
    assert_eq!(k.shown(), "Qwq│");
    assert_eq!(k.done, None);
    k.pad(0x2000);
    assert_eq!(k.done, Some(false));

    let mut k = wifi(Security::Wpa2);
    for buttons in [0x100, 0x1000, 1, 1, 0x1000] {
        k.pad(buttons);
    }
    assert!(
        matches!(&k.entry, Entry::Wifi { remember: true, password, .. }
        if password.as_str() == "!")
    );
    k.pad(0x20);
    assert!(matches!(
        k.entry,
        Entry::Wifi {
            remember: false,
            ..
        }
    ));
    k.pad(0x2000);
    assert_eq!(k.done, Some(false));
}

#[test]
fn wifi_caps_cover_every_printable_ascii_byte() {
    let mut k = wifi(Security::Wpa2);
    let mut chars = std::collections::BTreeSet::new();
    for mode in [None, Some(Key::Shift), Some(Key::Symbols)] {
        if let Some(key) = mode {
            click(&mut k, key);
        }
        for cap in (0..5).flat_map(|row| k.line(row)) {
            match cap.kind {
                Key::Char(ch) => {
                    chars.insert(ch);
                }
                Key::Space => {
                    chars.insert(' ');
                }
                Key::Language => panic!("unexpected language key in password mode"),
                _ => {}
            }
        }
    }
    assert_eq!(chars, (' '..='~').collect());
}

#[test]
fn wifi_masks_edits_clears_and_only_remembers_on_request() {
    let mut k = wifi(Security::Wpa2);
    assert!(matches!(
        k.entry,
        Entry::Wifi {
            remember: false,
            ..
        }
    ));
    type_text(&mut k, "пароль");
    assert_eq!(k.length(), 0);
    assert!(!k.error.is_empty());
    type_text(&mut k, "abcd 12");
    click(&mut k, Key::Done);
    assert_eq!(k.done, None);
    assert!(!k.error.is_empty());
    k.key(9);
    click(&mut k, Key::Left);
    click(&mut k, Key::Char('&'));
    assert_eq!(k.shown(), "•••••••│•");
    assert!(k.error.is_empty());
    k.key(46);
    click(&mut k, Key::Back);
    assert!(matches!(&k.entry, Entry::Wifi { password, .. }
        if password.as_str() == "abcd 1" && password.bytes[6..].iter().all(|b| *b == 0)));
    click(&mut k, Key::Clear);
    assert!(matches!(&k.entry, Entry::Wifi { password, .. }
        if password.bytes.iter().all(|b| *b == 0)));
    assert_eq!(k.cursor, 0);
    click(&mut k, Key::Save);
    k.key(115);
    assert!(matches!(
        k.entry,
        Entry::Wifi {
            remember: false,
            ..
        }
    ));
    type_text(&mut k, "abcd1234");
    k.pad(0x10);
    assert_eq!(k.done, Some(true));
}

#[test]
fn length_limits_distinguish_search_passphrase_and_raw_key() {
    let mut search = Keyboard::search();
    type_text(&mut search, &"ё".repeat(151));
    assert_eq!(search.length(), 150);
    assert!(!search.error.is_empty());
    assert!(search.shown().starts_with('…'));

    let mut sae = wifi(Security::Wpa3);
    type_text(&mut sae, &"a".repeat(64));
    assert_eq!(sae.length(), 63);
    assert!(!sae.error.is_empty());
    sae.pad(0x10);
    assert_eq!(sae.done, None);
    sae.pad(0x4000);
    sae.pad(0x10);
    assert_eq!(sae.done, Some(true));

    let mut psk = wifi(Security::Wpa2);
    type_text(&mut psk, &"x".repeat(64));
    psk.key(13);
    assert_eq!(psk.done, None);
    assert!(!psk.error.is_empty());
    click(&mut psk, Key::Clear);
    type_text(&mut psk, &"f".repeat(64));
    psk.key(13);
    assert_eq!(psk.done, Some(true));
}

#[test]
fn keyboard_frames() {
    let _engine = crate::gfx::Engine::init();
    let canvas = Canvas::new();
    let shot = |mut k: Keyboard, name: &str| {
        k.tick(0.0, false);
        assert!(!k.animate());
        k.render(&canvas, true);
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            let path = std::path::PathBuf::from(dir).join(format!("keyboard-{name}.png"));
            canvas.save(path.to_str().unwrap());
        }
    };
    let mut k = Keyboard::search();
    type_text(&mut k, "Большой Барьерный риф");
    k.key(39);
    shot(k, "youtube");
    let mut k = wifi(Security::Wpa3);
    type_text(&mut k, "Orbit!2026");
    k.key(40);
    k.key(39);
    shot(k, "wifi");
}
