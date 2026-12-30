const WHITE: u32 = 0xfffafbfc;
const DIM: u32 = 0xffc7cbd2;
const SKY: u32 = 0xffa3dfff;
const DARK: u32 = 0xff25282d;
impl Keyboard {
    fn shown(&self) -> String {
        let mut buf = match &self.entry {
            Entry::Search(s) | Entry::Address(s) => s.chars().collect::<Vec<_>>(),
            Entry::Wifi { password, .. } => vec!['•'; password.len],
        };
        buf.insert(self.cursor, '│');
        let start = self.cursor.saturating_sub(26);
        let mut shown = String::new();
        if start > 0 {
            shown.push('…');
        }
        shown.extend(buf.iter().skip(start).take(39));
        if start + 39 < buf.len() {
            shown.push('…');
        }
        shown
    }
    pub fn render(&self, c: &Canvas, pad: bool) {
        let wifi = self.private();
        let address = matches!(self.entry, Entry::Address(_));
        let slide = self.offset();
        c.fill(0., 0., 1600., 900., 0xff37383b);
        c.icon('\u{e72b}', 96., 74., 32., WHITE);
        c.label(
            if wifi {
                "Подключение к Wi-Fi"
            } else if address {
                "Браузер"
            } else {
                "Поиск на YouTube"
            },
            143.,
            19.,
            795.,
            98.,
            49.,
            5,
            WHITE,
            0,
        );
        c.icon('\u{e711}', 1488., 74., 25., DIM);
        if let Entry::Wifi { target, .. } = &self.entry {
            c.label(&target.name, 861., 23., 555., 94., 29., 4, SKY, 2);
        }
        let y = 136. + slide;
        c.fill(LEFT, y, WIDTH, 89., 0xff242528);
        c.icon(
            if wifi { '\u{e72e}' } else { '\u{e721}' },
            LEFT + 46.,
            y + 44.,
            31.,
            SKY,
        );
        let text = if self.length() == 0 {
            if wifi {
                "Пароль сети".into()
            } else if address {
                "Адрес сайта или поисковый запрос".into()
            } else {
                "Название видео или канала".into()
            }
        } else {
            self.shown()
        };
        c.label(
            &text,
            LEFT + 86.,
            y,
            1078.,
            87.,
            34.,
            6,
            if self.length() == 0 { DIM } else { WHITE },
            0,
        );
        c.label(
            &format!("{} / {}", self.length(), self.cap()),
            LEFT + 1160.,
            y,
            149.,
            87.,
            23.,
            6,
            DIM,
            2,
        );
        c.line(LEFT, y + 89., LEFT + WIDTH, y + 89., 3., SKY);
        let note = if !self.error.is_empty() {
            self.error.as_str()
        } else if wifi {
            "Латиница, цифры и символы"
        } else if self.symbols {
            "Символы"
        } else if self.ru {
            "Русский"
        } else {
            "English"
        };
        c.label(
            note,
            if wifi { 568. } else { LEFT - 3. },
            y + 92.,
            if wifi { 903. } else { WIDTH },
            62.,
            23.,
            6,
            if self.error.is_empty() {
                DIM
            } else {
                0xffffc28d
            },
            if wifi { 2 } else { 0 },
        );
        if let Entry::Wifi { remember, .. } = &self.entry {
            if self.row == 5 {
                c.outline(LEFT, 236. + slide, 422., 48., 0., 2., WHITE);
            }
            c.outline(LEFT + 15., 248. + slide, 23., 23., 0., 2., DIM);
            if *remember {
                c.icon('\u{e73e}', LEFT + 27., 259. + slide, 21., SKY);
            }
            c.label(
                "Запомнить сеть",
                LEFT + 52.,
                229. + slide,
                250.,
                60.,
                24.,
                6,
                WHITE,
                0,
            );
            c.label(
                if pad { "Back" } else { "F4" },
                LEFT + 315.,
                229. + slide,
                84.,
                60.,
                20.,
                4,
                SKY,
                2,
            );
        }
        for row in 0..5 {
            for (col, key) in self.line(row).into_iter().enumerate() {
                use Key::*;
                let selected = self.row == row && self.col == col;
                let (x, y, w, h) = (key.x, key.y + slide, key.w, key.h);
                let main = key.kind == Done;
                let special = !matches!(key.kind, Char(_));
                let fill = if selected {
                    WHITE
                } else if main {
                    0xff196bc2
                } else if self.upper && key.kind == Shift {
                    0xff3c668b
                } else if special {
                    0xff41444a
                } else {
                    0xff52565d
                };
                let fg = if selected { DARK } else { WHITE };
                c.fill(x, y, w, h, fill);
                if selected {
                    c.outline(x - 3.5, y - 3.5, w + 7., h + 7., 0., 2., SKY);
                }
                let icon = match key.kind {
                    Back => Some('\u{e750}'),
                    Shift if !self.symbols => Some('\u{e752}'),
                    Left => Some('\u{e72b}'),
                    Right => Some('\u{e72a}'),
                    _ => None,
                };
                if let Some(ic) = icon {
                    c.icon(ic, x + w / 2., y + h / 2., 30., fg);
                    continue;
                }
                let label = match key.kind {
                    Char(ch) => ch.to_string(),
                    Shift | Symbols if self.symbols => if self.ru { "АБВ" } else { "ABC" }.into(),
                    Language => if self.ru { "EN" } else { "РУС" }.into(),
                    Symbols => "#+=".into(),
                    Space => "Пробел".into(),
                    Clear => "Очистить".into(),
                    Done => if wifi {
                        "Подключиться"
                    } else if address {
                        "Открыть"
                    } else {
                        "Найти"
                    }
                    .into(),
                    _ => String::new(),
                };
                c.label(
                    &label,
                    x,
                    y,
                    w,
                    h,
                    if special { 26. } else { 36. },
                    if main || selected { 4 } else { 0 },
                    fg,
                    1,
                );
            }
        }
        c.line(84., 805., 1516., 805., 1., 0x42ffffff);
        let s = if pad {
            if wifi {
                "A   Ввод       X   Стереть       Y   Пробел       LB   Символы       RB   Регистр       Start   Готово       B   Назад"
            } else {
                "A   Ввод       X   Стереть       Y   Пробел       LB   Язык       RB   Регистр       Start   Готово       B   Назад"
            }
        } else if wifi {
            "Стрелки   Выбор       Enter   Ввод       Tab   Символы       Backspace   Стереть       Esc   Назад"
        } else {
            "Стрелки   Выбор       Enter   Ввод       Tab   Язык       F2   Символы       Backspace   Стереть       Esc   Назад"
        };
        c.label(s, 85., 812., 1430., 63., 22., 6, LIGHT_HINT, 1);
    }
}
const LIGHT_HINT: u32 = 0xffdfe2e6;
