impl Menu {
    pub fn render(&mut self, c: &Canvas) {
        if self.playing {
            self.flight.draw(c);
            return;
        }
        let active = self.current();
        let cards = self.cards();
        let from = self.index / 6 * 6;
        let visible = &cards[from..(from + 6).min(cards.len())];
        let path = |card| {
            if let Game(i) = card {
                self.games[i].art.as_ref()
            } else {
                None
            }
        };
        self.covers
            .retain(|p, _| visible.iter().any(|&k| path(k) == Some(p)));
        for &k in visible {
            if let Some(p) = path(k) {
                self.covers
                    .entry(p.clone())
                    .or_insert_with(|| Image::file(p));
            }
        }
        let cover = |card| {
            path(card)
                .and_then(|p| self.covers.get(p))
                .and_then(|img| img.as_ref())
        };
        let bg = cover(active);
        c.fill(0., 0., 1600., 900., BASE);
        c.picture(bg.unwrap_or(&self.art), 0., 0., 1600., 900.);
        if active != Helios {
            c.fill(
                0.,
                0.,
                1600.,
                900.,
                if bg.is_none() { 0xb107101f } else { 0x65040e19 },
            );
        }
        c.fade(0., 0., 970., 900., 0xce04111f, 0x00031322, 0);
        c.gradient(0., 0., 1600., 170., 0x90041525, 0x00041525);
        c.gradient(0., 387., 1600., 427., 0x00060f1b, BASE);
        c.fill(0., 813., 1600., 87., BASE);
        // Header
        c.disc(111., 65., 19., WHITE);
        c.line(89., 79., 134., 51., 5., 0xff052236);
        c.line(87., 78., 135., 50., 3.5, WHITE);
        c.disc(88., 78., 2.7, WHITE);
        c.disc(135., 50., 2.7, WHITE);
        c.text("O R B I T", 143., 36., 167., 56., 27., true, WHITE, 0);
        for (i, label) in ["Главная", "Игры", "Медиа"].iter().enumerate() {
            let x = 307. + i as f32 * 155.;
            if self.focus == Target::Tab(i) {
                c.round(x, 35., 148., 56., 28., 0x40b1ebff)
            }
            c.label(
                label,
                x,
                34.,
                148.,
                56.,
                24.,
                4,
                if self.page == i { WHITE } else { 0xd0e3eff7 },
                1,
            );
            if self.page == i {
                c.round(x + 41., 96., 66., 4., 2., WHITE);
            }
        }
        for (i, ch) in ['\u{e721}', '\u{e713}', '\u{e7e8}'].iter().enumerate() {
            let x = 1219. + i as f32 * 64.;
            if self.focus == Target::Tool(i) {
                c.disc(x, 64., 27., 0x55e0ffff)
            }
            c.icon(*ch, x, 64., 27., WHITE);
        }
        c.line(1396., 48., 1396., 80., 1., 0x80ffffff);
        c.label(&self.time, 1404., 34., 116., 58., 29., 4, WHITE, 2);
        // Main selection
        let info = self.info(active);
        c.icon(info.icon, 102., 218., 28., 0xffd4f6ff);
        c.text(info.theme, 128., 194., 780., 48., 16., true, 0xffe2f2fa, 0);
        if active == Helios {
            wordmark(c, 87., 263., 1.);
        } else {
            c.text(
                info.title,
                72.,
                238.,
                925.,
                122.,
                if info.title.chars().count() > 16 {
                    60.
                } else {
                    86.
                },
                true,
                WHITE,
                0,
            );
        }
        for (i, l) in info.desc.lines().enumerate() {
            c.text(
                l,
                81.,
                355. + i as f32 * 34.,
                717.,
                39.,
                24.,
                false,
                0xffe8f2fa,
                0,
            )
        }
        c.round(X, 444., 215., 66., 33., WHITE);
        if self.focus == Target::Primary {
            c.outline(X - 6., 438., 227., 78., 39., 3., ICE);
        }
        c.poly(&[(128., 465.), (128., 489.), (147., 477.)], INK);
        c.text(info.verb, 147., 443., 137., 66., 24., true, INK, 1);
        c.disc(353., 477., 33., 0x3da4c4c9);
        c.ring(353., 477., 32.5, 1.5, 0x40ffffff);
        if self.focus == Target::Secondary {
            c.ring(353., 477., 39., 3., ICE);
        }
        c.icon(
            match active {
                YouTube => '\u{e721}',
                Game(i) if matches!(self.games[i].kind, GameKind::Local(_)) => '\u{e74d}',
                _ => '\u{e946}',
            },
            353.,
            477.,
            29.,
            WHITE,
        );
        // Shelf
        c.label(
            ["Быстрый доступ", "Мои игры", "Медиа"][self.page],
            80.,
            569.,
            810.,
            54.,
            28.,
            4,
            WHITE,
            0,
        );
        c.text(
            &format!("{:02}  /  {:02}", self.index + 1, cards.len()),
            1232.,
            572.,
            173.,
            49.,
            18.,
            false,
            DIM,
            2,
        );
        for (i, ico) in ['\u{e76b}', '\u{e76c}'].iter().enumerate() {
            let x = 1443. + i as f32 * 52.;
            c.disc(x, 597., 19., 0x24ffffff);
            c.ring(x, 597., 19., 1., 0x30ffffff);
            c.icon(*ico, x, 597., 16., WHITE);
        }
        for (i, &k) in visible.iter().enumerate() {
            let x = X + STEP * i as f32;
            let s = self.info(k);
            let y = TY;
            let a = x + TW / 2.;
            let b = y + 52.;
            c.clip(x, y, TW, TH, 16.);
            c.fade(x - 1., y - 1., TW + 2., TH + 2., s.colors.0, s.colors.1, 2);
            if k == Helios {
                c.picture(&self.art, x, y, TW, TH);
                c.gradient(x, y + 42., TW, 93., 0x00122031, 0xe1020b16);
                wordmark(c, x + 23., y + 91., 0.355);
            } else {
                if let Some(art) = cover(k) {
                    c.picture(art, x, y, TW, TH);
                    c.gradient(x, y + 11., TW, TH - 11., 0x00050f20, 0xf0020b1b);
                } else {
                    match k {
                        YouTube => {
                            c.round(a - 34., b - 21., 68., 45., 11., WHITE);
                            c.poly(
                                &[(a - 6., b - 10.), (a - 6., b + 12.), (a + 13., b + 1.)],
                                0xffe4142b,
                            );
                        }
                        Steam => {
                            c.disc(a, b, 31., WHITE);
                            c.disc(a + 11., b - 9., 13., 0xff184470);
                            c.line(a + 10., b - 9., a - 9., b + 10., 16., 0xff184470);
                            c.disc(a + 11., b - 9., 9.5, WHITE);
                            c.disc(a + 11., b - 9., 7., 0xff184470);
                            c.disc(a - 9., b + 10., 10., 0xff184470);
                            c.disc(a - 9., b + 10., 7., WHITE);
                            c.line(a - 33., b - 1., a - 9., b + 10., 9., 0xff184470);
                            c.disc(a - 9., b + 10., 4.5, 0xff184470);
                        }
                        Library => {
                            for dx in [-23., 3.] {
                                for dy in [-23., 3.] {
                                    c.outline(a + dx, b + dy, 19., 19., 4., 3.5, WHITE);
                                }
                            }
                        }
                        _ => c.icon(s.icon, a, b, 49., WHITE),
                    }
                }
                c.text(
                    s.title,
                    x + 13.,
                    y + 82.,
                    TW - 26.,
                    45.,
                    19.,
                    true,
                    WHITE,
                    1,
                );
            }
            c.reset();
            c.outline(x, y, TW, TH, 16., 1., 0x36ffffff);
            if k == active {
                let focused = matches!(self.focus, Target::Tile(_));
                c.outline(
                    x - 6.,
                    y - 6.,
                    TW + 12.,
                    TH + 12.,
                    21.,
                    if focused { 3.5 } else { 2. },
                    if focused { WHITE } else { 0x75ffffff },
                );
            }
        }
        c.line(85., 815., 1515., 815., 1., 0x36d2e5f6);
        let tips = if self.pad {
            [
                ("◀ ▶", "Выбор"),
                ("A", "Открыть"),
                ("B", "Назад"),
                ("Y", "YouTube"),
                ("LB RB", "Разделы"),
            ]
        } else {
            [
                ("←  →", "Выбор"),
                ("Enter", "Открыть"),
                ("Esc", "Назад"),
                ("Y", "YouTube"),
                ("F11", "Экран"),
            ]
        };
        let mut x = 85.;
        for (i, (key, text)) in tips.iter().enumerate() {
            let w = match key.len() {
                1 => 34.,
                3 => 50.,
                5 => 64.,
                _ => 62.,
            };
            c.round(x, 841., w, 31., 7., 0x12d4f7ff);
            c.outline(x, 841., w, 31., 7., 1., 0x70c1deed);
            c.text(key, x, 840., w, 31., 16., true, WHITE, 1);
            c.text(text, x + w + 8., 834., 128., 43., 18., false, DIM, 0);
            x += w + [100., 120., 99., 124., 104.][i];
        }
        c.icon(
            if self.pad { '\u{e7fc}' } else { '\u{e765}' },
            if self.pad { 1399. } else { 1367. },
            855.,
            27.,
            DIM,
        );
        c.text(
            if self.pad {
                "Геймпад"
            } else {
                "Клавиатура"
            },
            1390.,
            834.,
            128.,
            43.,
            18.,
            false,
            DIM,
            2,
        );
        if self.panel != Panel::Home {
            self.dialog(c)
        }
        if let Some((msg, _)) = &self.toast {
            c.round(278., 812., 1044., 70., 24., 0xfe18384c);
            c.outline(278., 812., 1044., 70., 24., 1., 0x9998eafe);
            c.text(msg, 295., 813., 1010., 64., 23., true, WHITE, 1);
        }
    }
}
fn wordmark(c: &Canvas, x: f32, y: f32, s: f32) {
    let poly = |pts: &[(i32, i32)]| {
        let q = pts
            .iter()
            .map(|&(a, b)| {
                (
                    x + (a as f32 + 0.19 * (72 - b) as f32) * s,
                    y + b as f32 * s,
                )
            })
            .collect::<Vec<_>>();
        c.poly(&q, WHITE);
    };
    poly(&[
        (0, 0),
        (17, 0),
        (17, 28),
        (63, 28),
        (63, 0),
        (80, 0),
        (80, 72),
        (63, 72),
        (63, 42),
        (17, 42),
        (17, 72),
        (0, 72),
    ]);
    poly(&[(97, 0), (173, 0), (173, 14), (97, 14)]);
    poly(&[
        (97, 29),
        (165, 29),
        (165, 42),
        (113, 42),
        (113, 58),
        (173, 58),
        (173, 72),
        (97, 72),
    ]);
    poly(&[
        (190, 0),
        (207, 0),
        (207, 58),
        (263, 58),
        (263, 72),
        (190, 72),
    ]);
    poly(&[(278, 0), (295, 0), (295, 72), (278, 72)]);
    poly(&[
        (312, 14),
        (326, 0),
        (388, 0),
        (402, 14),
        (402, 58),
        (388, 72),
        (326, 72),
        (312, 58),
        (312, 13),
        (329, 13),
        (329, 52),
        (335, 58),
        (379, 58),
        (385, 52),
        (385, 20),
        (379, 14),
        (329, 14),
    ]);
    poly(&[
        (500, 0),
        (430, 0),
        (418, 12),
        (418, 31),
        (430, 43),
        (482, 43),
        (485, 46),
        (485, 55),
        (482, 58),
        (417, 58),
        (417, 72),
        (489, 72),
        (502, 59),
        (502, 40),
        (490, 28),
        (437, 28),
        (434, 25),
        (434, 17),
        (437, 14),
        (500, 14),
    ]);
}
