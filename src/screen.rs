fn alpha(col: u32, weight: f32) -> u32 {
    col & 0x00ffffff | ((((col >> 24) as f32 * weight.clamp(0., 1.)).round() as u32) << 24)
}
fn tile_color(card: Card) -> (u32, u32) {
    match card {
        Library => (0xff288bf3, 0xff104bba),
        YouTube => (0xffff2535, 0xffd60619),
        Steam => (0xff1d81af, 0xff0a1934),
        Web => (0xff12bfea, 0xff164dd5),
        Downloads => (0xff47bc86, 0xff046952),
        Video => (0xffae6aff, 0xff563bd1),
        Music => (0xff20c2b8, 0xff017970),
        Search => (0xffffa354, 0xffe3433c),
        Add => (0xff6c7179, 0xff454952),
        Scan => (0xff4072a2, 0xff18345c),
        Game(k) => [
            (0xff677cd6, 0xff323667),
            (0xff098b9b, 0xff135364),
            (0xffb86659, 0xff472a46),
        ][k % 3],
    }
}
fn chevron(c: &Canvas, x: f32, y: f32, size: f32, color: u32) {
    c.stroke(x - size, y - size * 0.26, x, y + size * 0.35, 2.5, color);
    c.stroke(x, y + size * 0.35, x + size, y - size * 0.26, 2.5, color);
}
fn saturn(c: &Canvas, x: f32, y: f32, size: f32) {
    c.disc(x, y, size * 0.7, WHITE);
    c.stroke(
        x - size,
        y + size * 0.54,
        x + size,
        y - size * 0.69,
        size * 0.22,
        BG,
    );
    c.stroke(
        x - size,
        y + size * 0.62,
        x + size,
        y - size * 0.56,
        size * 0.126,
        WHITE,
    );
}
fn draw_icon(c: &Canvas, card: Card, x: f32, y: f32, s: f32) {
    let w = WHITE;
    match card {
        YouTube => {
            let a = s * 0.251;
            c.round(x - a, y - a * 0.7, 2. * a, 1.4 * a, 0.34 * a, w);
            c.poly(
                &[
                    (x - 0.19 * a, y - 0.315 * a),
                    (x - 0.19 * a, y + 0.315 * a),
                    (x + 0.348 * a, y),
                ],
                0xffed1023,
            );
        }
        Steam => {
            let r = s * 0.283;
            let ink = 0xff174264;
            c.disc(x, y, r, w);
            let (ax, ay) = (x + 0.34 * r, y - 0.302 * r);
            let (bx, by) = (x - 0.272 * r, y + 0.357 * r);
            c.poly(
                &[
                    (ax - 0.441 * r, ay),
                    (ax, ay + 0.444 * r),
                    (bx + 0.334 * r, by),
                    (bx, by - 0.338 * r),
                ],
                ink,
            );
            c.disc(ax, ay, 0.446 * r, ink);
            c.disc(ax, ay, 0.3 * r, w);
            c.disc(ax, ay, 0.222 * r, ink);
            c.disc(bx, by, 0.324 * r, ink);
            c.disc(bx, by, 0.234 * r, w);
            c.line(x - r - 0.008 * r, y + 0.046 * r, bx, by, 0.312 * r, ink);
            c.disc(bx, by, 0.156 * r, ink);
        }
        Web => {
            let r = s * 0.242;
            let pen = r * 0.112;
            c.ring(x, y, r, pen, w);
            // The meridians share the same outline at both poles. Draw each as
            // one tapered strip so the curves stay smooth at television scale.
            for dir in [-1., 1.] {
                let arc = |i: i32, edge: f32| {
                    let t = i as f32 / 12.;
                    (x + dir * (0.476 * r * (1. - t * t) + edge), y + t * r)
                };
                let points: Vec<_> = (-12..=12)
                    .map(|i| arc(i, pen * 0.5))
                    .chain((-12..=12).rev().map(|i| arc(i, -pen * 0.5)))
                    .collect();
                c.poly(&points, w);
                let at = y + dir * r * 0.33;
                c.line(x - r * 0.94, at, x + r * 0.94, at, pen, w);
            }
        }
        Downloads => {
            let r = s * 0.226;
            let pen = r * 0.152;
            let tip = y + 0.38 * r;
            let base = y + 0.93 * r;
            c.stroke(x, y - r, x, tip, pen, w);
            c.stroke(x - r, base, x + r, base, pen, w);
            for dir in [-1., 1.] {
                c.stroke(x, tip, x + dir * r * 0.57, tip - r * 0.56, pen, w);
                let side = x + dir * r;
                c.stroke(side, base, side, base - r * 0.49, pen, w);
            }
        }
        Library => {
            let a = s * 0.236;
            for (i, k) in [0., 0.353, 0.718].iter().enumerate() {
                let dx = x - a + k * 2.04 * a;
                let shift = if i == 2 { a * 0.24 } else { 0. };
                let yy = y - a * 0.91;
                c.poly(
                    &[
                        (dx + shift, yy),
                        (dx + 0.515 * a + shift, yy),
                        (dx + 0.515 * a, yy + 1.82 * a),
                        (dx, yy + 1.82 * a),
                    ],
                    w,
                );
                let ink = 0xff2165cc;
                c.line(
                    dx + 0.085 * a + shift * 0.85,
                    yy + 0.25 * a,
                    dx + 0.432 * a + shift * 0.85,
                    yy + 0.25 * a,
                    0.067 * a,
                    ink,
                );
                c.disc(dx + 0.26 * a + shift * 0.17, yy + 1.51 * a, 0.097 * a, ink);
            }
        }
        Video => {
            let a = s * 0.255;
            let ink = 0xff793fe5;
            c.round(x - a, y - a * 0.72, a * 2., a * 1.44, a * 0.085, w);
            for i in 0..4 {
                for dir in [-1., 1.] {
                    c.fill(
                        x + dir * a * 0.82 - a * 0.077,
                        y - a * 0.6 + i as f32 * 0.34 * a,
                        a * 0.154,
                        a * 0.19,
                        ink,
                    );
                }
            }
            c.poly(
                &[
                    (x - 0.249 * a, y - 0.395 * a),
                    (x - 0.249 * a, y + 0.395 * a),
                    (x + 0.39 * a, y),
                ],
                ink,
            );
        }
        Music => {
            let a = s * 0.251;
            c.poly(
                &[
                    (x - a * 0.49, y - a * 0.69),
                    (x + a * 0.89, y - a * 1.01),
                    (x + a * 0.89, y + a * 0.48),
                    (x + a * 0.77, y + a * 0.48),
                    (x + a * 0.77, y - a * 0.56),
                    (x - a * 0.37, y - a * 0.29),
                    (x - a * 0.37, y + a * 0.755),
                    (x - a * 0.49, y + a * 0.755),
                ],
                w,
            );
            for (px, py) in [(-0.694, 0.69), (0.564, 0.402)] {
                let pts: Vec<_> = (0..32)
                    .map(|i| {
                        let t = i as f32 * std::f32::consts::TAU / 32.;
                        (
                            x + a * (px + t.cos() * 0.327),
                            y + a * (py + t.sin() * 0.257 - t.cos() * 0.082),
                        )
                    })
                    .collect();
                c.poly(&pts, w);
            }
        }
        Search => {
            let r = s * 0.162;
            let (cx, cy) = (x - r * 0.29, y - r * 0.29);
            c.ring(cx, cy, r, 0.033 * s, w);
            c.stroke(
                cx + r * 0.74,
                cy + r * 0.74,
                x + s * 0.21,
                y + s * 0.21,
                0.042 * s,
                w,
            );
            c.poly(
                &[
                    (cx - r * 0.26, cy - r * 0.46),
                    (cx - r * 0.26, cy + r * 0.46),
                    (cx + r * 0.49, cy),
                ],
                w,
            );
        }
        Add => {
            for (a, b) in [(s * 0.2, 0.), (0., s * 0.2)] {
                c.stroke(x - a, y - b, x + a, y + b, 0.022 * s, w)
            }
        }
        Scan => c.icon('\u{e72c}', x, y, s * 0.43, w),
        Game(_) => c.icon('\u{e7fc}', x, y, s * 0.44, w),
    }
}
impl Menu {
    fn art_path(&self, card: Card) -> Option<&PathBuf> {
        if let Game(i) = card {
            let g = &self.games[i];
            g.art.as_ref().or(match &g.kind {
                GameKind::Local(p) => Some(p),
                _ => None,
            })
        } else {
            None
        }
    }
    pub fn render(&mut self, c: &Canvas) {
        let cards = self.cards();
        let tiles = self.tiles();
        let current = cards[self.index];
        let mut covers = std::mem::take(&mut self.covers);
        covers.retain(|p, _| {
            tiles
                .iter()
                .any(|t| self.art_path(cards[t.index]) == Some(p))
        });
        for t in &tiles {
            if let Some(p) = self.art_path(cards[t.index]) {
                covers.entry(p.clone()).or_insert_with(|| {
                    if p.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                    {
                        Image::exe_icon(p)
                    } else {
                        Image::file(p)
                    }
                });
            }
        }
        self.covers = covers;
        c.fill(0., 0., 1600., 900., BG);
        self.header(c);
        for t in &tiles {
            self.tile(c, cards[t.index], t)
        }
        c.fill(0., 174., 72., 510., BG);
        c.fill(1528., 174., 72., 510., BG);
        let m = self.mov;
        let reveal = fade((m.content - 0.54) / 0.46);
        let alpha_text = reveal * fade(m.intro) * (1. - m.top * 0.68);
        let focus_x = if cards.len() >= 7 || self.index > 0 {
            LEFT + PITCH
        } else {
            LEFT
        };
        let (title, _, subtitle) = self.info(current);
        let x = focus_x + REST + EXTRA + 28. + (1. - reveal) * 70.;
        let y = TOP + 194. + 64. * m.top - 20. * m.low + (1. - alpha_text) * 22.;
        let size = match title.chars().count() {
            0..=17 => 66.,
            18..=30 => 53.,
            _ => 42.,
        };
        c.label(
            title,
            x - 7.,
            y,
            1518. - x,
            94.,
            size,
            5,
            alpha(WHITE, alpha_text),
            0,
        );
        c.label(
            subtitle,
            x,
            y + 92.,
            1518. - x,
            45.,
            25.,
            0,
            alpha(TEXT, alpha_text),
            0,
        );
        self.shortcuts(c);
        self.footer(c);
        if m.intro < 1. {
            c.fill(0., 0., 1600., 900., alpha(BG, 1. - fade(m.intro)));
        }
        if self.panel != Panel::Home {
            self.dialog(c)
        }
        if let Some((msg, time)) = &self.toast {
            let remain = time.saturating_duration_since(Instant::now()).as_secs_f32();
            let a = if self.motion {
                fade((3.2 - remain) * 6.).min(fade(remain * 5.))
            } else {
                1.
            };
            c.round(
                278.,
                805. + 14. * (1. - a),
                1044.,
                83.,
                5.,
                alpha(0xff18191b, a),
            );
            c.text(
                msg,
                295.,
                809. + 14. * (1. - a),
                1010.,
                73.,
                23.,
                false,
                alpha(WHITE, a),
                1,
            );
        }
    }
    fn tile(&self, c: &Canvas, card: Card, t: &Tile) {
        let Rect { x, y, w: s, h } = t.rect;
        let show = t.emphasis;
        let (start, end) = tile_color(card);
        let hi = matches!(self.focus, Target::Tile(_));
        // Per-tile geometry is local to the tile. The desktop is a solid colour.
        let (a, b) = (x + s * 0.5, y + s * 0.5);
        if show > 0. {
            for (d, k) in [(10., 0x0a000000), (6., 0x0e000000), (3., 0x15000000)] {
                c.fill(x - d, y - d * 0.35, s + d * 2., h + d * 2., alpha(k, show));
            }
        }
        c.fade(x, y, s, s, start, end, 2);
        let picture = self
            .art_path(card)
            .and_then(|p| self.covers.get(p))
            .and_then(|v| v.as_ref());
        if let Some(pic) = picture {
            let icon = matches!(card,Game(i) if self.games[i].art.is_none());
            if icon {
                c.picture(pic, a - s * 0.19, b - s * 0.19, s * 0.38, s * 0.38)
            } else {
                c.picture(pic, x, y, s, s)
            }
        } else {
            if !matches!(card, YouTube | Steam | Add) {
                c.clip(x, y, s, s, 0.);
                for j in 0..6 {
                    c.ring(
                        x + s * 1.19,
                        y + s * 1.34,
                        s * (0.82 + j as f32 * 0.044),
                        s * 0.004,
                        0x18ffffff,
                    )
                }
                c.reset();
            }
            draw_icon(c, card, a, b, s);
            if let Game(i) = card {
                c.text(
                    &self.games[i].title,
                    x + 8.,
                    y + s * 0.754,
                    s - 16.,
                    s * 0.22,
                    18.,
                    true,
                    WHITE,
                    1,
                );
            }
        }
        c.outline(x + 0.5, y + 0.5, s - 1., s - 1., 0., 1., 0x20ffffff);
        if show > 0.001 {
            let bar = BAR * show;
            c.fill(x, y + s - 0.2, s, bar + 0.2, 0xff535558);
            if bar >= 34. {
                c.label(
                    self.info(card).1,
                    x,
                    y + s - 2.,
                    s,
                    bar + 1.,
                    27.,
                    0,
                    alpha(WHITE, (show - 0.60) * 2.5),
                    1,
                );
            }
            c.outline(
                x - 3.5,
                y - 3.5,
                s + 7.,
                h + 7.,
                1.,
                2.8,
                alpha(WHITE, show * if hi { 1. } else { 0.3 }),
            );
        }
        if self.mov.top > 0. || self.mov.low > 0. {
            c.fill(
                x - 5.,
                y - 5.,
                s + 10.,
                h + 10.,
                alpha(BG, self.mov.top * 0.49 + self.mov.low * 0.16),
            );
        }
    }
    fn header(&self, c: &Canvas) {
        let top = self.mov.top;
        saturn(c, 111., 73., 27.);
        c.label("O R B I T", 150., 42., 186., 60., 25., 4, WHITE, 0);
        let labels = [
            "Главная",
            "Игры",
            "Медиа",
            "Поиск YouTube",
            "Управление",
            "Настройки",
            "Выход",
        ];
        let icons = [
            '\u{e80f}', '\u{e7fc}', '\u{e8b2}', '\u{e721}', '\u{e897}', '\u{e713}', '\u{e7e8}',
        ];
        for (i, ico) in icons.iter().enumerate() {
            let x = TOOL_X + i as f32 * TOOL_STEP;
            let h = top * (1. - (self.mov.spot - i as f32).abs()).max(0.);
            let y = 74. + 19. * top;
            if h > 0.1 {
                c.disc(x, y, 39., alpha(0x24ffffff, h));
            }
            c.icon(
                *ico,
                x,
                y,
                32. + 9. * h,
                if i == self.page || h > 0.15 {
                    WHITE
                } else {
                    0xffd6d8dc
                },
            );
            if i == self.page {
                c.round(x - 12., y + 32., 24., 3., 1.5, alpha(WHITE, 1. - top));
            }
            if let Target::Tool(idx) = self.focus {
                if idx == i {
                    c.label(
                        labels[i],
                        x - 165.,
                        y + 46.,
                        330.,
                        52.,
                        27.,
                        6,
                        alpha(WHITE, top),
                        1,
                    )
                }
            }
        }
        c.icon(
            if self.pad { '\u{e7fc}' } else { '\u{e765}' },
            1325.,
            74.,
            31.,
            WHITE,
        );
        c.disc(1350., 59., 4.5, 0xff71e4a9);
        c.label(&self.time, 1378., 36., 142., 70., 36., 6, WHITE, 2);
    }
    fn shortcuts(&self, c: &Canvas) {
        let a = fade(self.mov.content) * (1. - self.mov.top);
        if a <= 0.01 {
            return;
        }
        let y = 605. + (1. - a) * 10. + self.mov.top * 52.;
        chevron(c, SHORT_X + 12., y + 3., 10., alpha(DIM, a));
        c.label(
            "Быстрые действия",
            SHORT_X + 33.,
            y - 22.,
            470.,
            47.,
            23.,
            6,
            alpha(TEXT, a),
            0,
        );
        for (i, q) in self.quick().iter().enumerate() {
            let Rect { x, y, w, h } = Self::shortcut(i);
            let (ch, label) = q.spec();
            let y = y + (1. - a) * 14. + self.mov.top * 52.;
            let on = self.focus == Target::Quick(i);
            c.fill(
                x,
                y,
                w,
                h,
                alpha(if on { 0xffe9edf1 } else { 0x13ffffff }, a),
            );
            if on {
                c.outline(x - 4., y - 4., w + 8., h + 8., 0., 2., WHITE)
            }
            let col = alpha(if on { INK } else { WHITE }, a);
            if matches!(q, Quick::Subs) {
                let (cx, cy) = (x + 41., y + h * 0.5);
                c.outline(cx - 13., cy - 6., 26., 19., 2., 1.8, col);
                c.stroke(cx - 9., cy - 10.5, cx + 9., cy - 10.5, 1.75, col);
                c.stroke(cx - 6., cy - 14.5, cx + 6., cy - 14.5, 1.75, col);
                c.poly(
                    &[(cx - 3., cy - 1.), (cx - 3., cy + 8.), (cx + 5., cy + 3.5)],
                    col,
                );
            } else {
                c.icon(ch, x + 42., y + h * 0.5, 27., col);
            }
            c.label(label, x + 68., y - 1., w - 76., h, 23., 0, col, 0);
        }
    }
    fn footer(&self, c: &Canvas) {
        let (a, b) = if self.panel != Panel::Home {
            ("Выбрать", "Назад")
        } else if matches!(self.focus, Target::Tile(_)) {
            (
                "Открыть",
                if self.page == 0 {
                    "Выход"
                } else {
                    "Назад"
                },
            )
        } else {
            ("Выбрать", "Назад")
        };
        let keys = if self.pad {
            [("A", a), ("B", b), ("LB  RB", "Разделы"), ("Y", "YouTube")]
        } else {
            [
                ("Enter", a),
                ("Esc", b),
                ("Tab", "Разделы"),
                ("F11", "Полный экран"),
            ]
        };
        let mut x = LEFT;
        for (i, (key, label)) in keys.iter().enumerate() {
            let w = if key.len() == 1 {
                33.
            } else if key.len() <= 3 {
                52.
            } else {
                72.
            };
            if self.pad && key.len() == 1 {
                let col = [0xff9cebb1, 0xffff9996, WHITE, 0xffffdb8b][i];
                c.ring(x + 16., 846., 15., 2., col);
                c.text(key, x, 828., 32., 34., 18., true, col, 1)
            } else {
                c.outline(x, 831., w, 30., 4., 1.5, 0xe2e5e8ea);
                c.text(key, x, 827., w, 36., 18., false, WHITE, 1);
            }
            c.label(label, x + w + 9., 819., 213., 50., 21., 6, WHITE, 0);
            x += w + [141., 115., 143., 160.][i];
        }
        let len = self.cards().len();
        if len <= 12 {
            for i in 0..len {
                let selected = self.index == i;
                c.disc(
                    1509. - (len - 1 - i) as f32 * 23.,
                    846.,
                    if selected { 5.3 } else { 3.4 },
                    if selected { WHITE } else { 0x66ffffff },
                );
            }
        } else {
            c.label(
                &format!("{}  /  {}", self.index + 1, len),
                1300.,
                818.,
                222.,
                50.,
                22.,
                0,
                WHITE,
                2,
            );
        }
    }
}
include!("dialog.rs");
