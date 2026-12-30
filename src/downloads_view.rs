const PAGE: usize = 5;
const TOP: f32 = 211.;
const STEP: f32 = 110.;
const WHITE: u32 = 0xffffffff;
const LIGHT: u32 = 0xffdedfe3;
const DIM: u32 = 0xffbfc3cb;
const SKY: u32 = 0xffa3dfff;
const AMBER: u32 = 0xffffcd91;
fn units(n: u64) -> String {
    match n {
        0 => "Размер неизвестен".into(),
        1..=1023 => format!("{n} Б"),
        1024..=1_048_575 => format!("{} КБ", n.div_ceil(1024)),
        1_048_576..=1_073_741_823 => format!("{:.1} МБ", n as f64 / 1048576.),
        _ => format!("{:.2} ГБ", n as f64 / 1_073_741_824.),
    }
}
fn format_kind(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_uppercase())
        .unwrap_or_default()
}
fn highlight(c: &Canvas, x: f32, y: f32, w: f32, h: f32, focus: bool) {
    c.fill(x, y, w, h, if focus { 0xff415b76 } else { 0x10ffffff });
    if focus {
        c.outline(x - 3., y - 3., w + 6., h + 6., 0., 2.5, WHITE);
    }
}
fn lines(c: &Canvas, text: &str, cy: f32, color: u32) {
    if let Some((at, _)) = text.char_indices().nth(56) {
        for (i, line) in [&text[..at], &text[at..]].into_iter().enumerate() {
            c.label(
                line,
                191.,
                cy - 32. + 32. * i as f32,
                1218.,
                32.,
                21.,
                6,
                color,
                1,
            );
        }
    } else {
        c.label(text, 191., cy - 33., 1218., 66., 26., 6, color, 1);
    }
}
impl Downloads {
    fn modal(&self, c: &Canvas, d: Dialog) {
        let (name, host, total) = if let Some(p) = self.pending.as_ref() {
            (p.name.as_str(), p.host.as_str(), p.total)
        } else if let Some(e) = self.rows.get(self.row) {
            (e.target.name.as_str(), e.target.host.as_str(), e.total)
        } else {
            return;
        };
        let archive = kind(name) == Some(Kind::Archive);
        let (heading, left, right, help) = match d {
            Dialog::Save => (
                "Скачать файл?",
                "Отмена",
                "Скачать",
                "Файл будет сохранён в папке «Загрузки → Orbit».",
            ),
            Dialog::Cancel => (
                "Остановить загрузку?",
                "Продолжить",
                "Остановить",
                "Чтобы скачать файл заново, вернись на сайт.",
            ),
            Dialog::Open if archive => (
                "Открыть архив?",
                "Отмена",
                "Открыть",
                "Распакуй только доверенный архив и выбери папку в «Добавить игры».",
            ),
            Dialog::Open => (
                "Запустить файл?",
                "Отмена",
                "Запустить",
                "Запускай файл, только если доверяешь сайту и издателю.",
            ),
        };
        c.fill(0., 0., 1600., 900., 0xb0000000);
        c.fill(168., 171., 1264., 552., 0xff303135);
        c.outline(168., 171., 1264., 552., 0., 1., 0x60ffffff);
        c.label(heading, 190., 188., 1220., 77., 42., 5, WHITE, 1);
        c.line(230., 277., 1370., 277., 1., 0x35ffffff);
        lines(c, name, 326., WHITE);
        lines(c, host, 400., SKY);
        c.label(
            &format!("{}    ·    {}", format_kind(name), units(total)),
            193.,
            436.,
            1214.,
            53.,
            24.,
            4,
            LIGHT,
            1,
        );
        c.label(
            help,
            194.,
            498.,
            1212.,
            55.,
            24.,
            6,
            if d == Dialog::Open { AMBER } else { LIGHT },
            1,
        );
        for (x, title, focus) in [(420., left, !self.yes), (820., right, self.yes)] {
            highlight(c, x, 588., 360., 74., focus);
            c.label(title, x, 588., 360., 74., 27., 4, WHITE, 1);
        }
    }
    pub fn render(&self, c: &Canvas, pad: bool) {
        c.fill(0., 0., 1600., 900., 0xff37383b);
        c.icon('\u{e72b}', 96., 74., 32., WHITE);
        c.label("Загрузки", 143., 20., 680., 97., 51., 5, WHITE, 0);
        c.icon('\u{e711}', 1488., 74., 25., LIGHT);
        c.line(84., 134., 1516., 134., 1., 0x42ffffff);
        c.label("Загрузки   ›   Orbit", 85., 142., 920., 54., 26., 6, SKY, 0);
        if self.rows.is_empty() {
            c.icon('\u{e896}', 800., 367., 70., SKY);
            c.label(
                "Загрузок пока нет",
                120.,
                421.,
                1360.,
                75.,
                41.,
                5,
                WHITE,
                1,
            );
            c.label(
                "Найди игру в браузере и выбери файл для Windows или архив.",
                90.,
                502.,
                1420.,
                65.,
                26.,
                6,
                DIM,
                1,
            );
        } else {
            c.label(
                &format!("{}   /   {}", self.row + 1, self.rows.len()),
                1190.,
                142.,
                318.,
                54.,
                24.,
                6,
                DIM,
                2,
            );
        }
        for (i, e) in self.rows.iter().enumerate().skip(self.first).take(PAGE) {
            let y = TOP + (i - self.first) as f32 * STEP;
            highlight(c, 86., y, 1406., 96., i == self.row);
            let (label, action, color) = match &e.state {
                State::Failed(reason) => (reason.to_string(), "Прервано".to_owned(), AMBER),
                State::Ready(_) => (
                    format!("{}    ·    {}", e.target.host, units(e.total)),
                    if kind(&e.target.name) == Some(Kind::Archive) {
                        "Открыть архив"
                    } else {
                        "Запустить"
                    }
                    .into(),
                    SKY,
                ),
                State::Checking(_) => (e.target.host.clone(), "Проверка…".into(), DIM),
                State::Running(_) => {
                    let action = if e.total > 0 {
                        let ratio = (e.received as f64 / e.total as f64).clamp(0., 1.) as f32;
                        c.fill(86., y + 92., 1406., 4., 0x40ffffff);
                        c.fill(86., y + 92., 1406. * ratio, 4., SKY);
                        format!("{} %", (100. * ratio) as u32)
                    } else {
                        "Загрузка…".into()
                    };
                    let received = if e.received == 0 {
                        "0 Б".to_string()
                    } else {
                        units(e.received)
                    };
                    (
                        format!(
                            "{}    /    {}    ·    {}",
                            received,
                            units(e.total),
                            e.target.host
                        ),
                        action,
                        SKY,
                    )
                }
            };
            c.label(
                &format_kind(&e.target.name),
                102.,
                y,
                100.,
                94.,
                23.,
                4,
                SKY,
                1,
            );
            c.line(212., y + 19., 212., y + 75., 1., 0x40ffffff);
            c.label(&e.target.name, 240., y + 3., 918., 47., 28., 6, WHITE, 0);
            c.label(
                &label,
                241.,
                y + 48.,
                932.,
                39.,
                21.,
                6,
                if matches!(e.state, State::Failed(_)) {
                    AMBER
                } else {
                    LIGHT
                },
                0,
            );
            c.label(&action, 1163., y, 287., 93., 25., 4, color, 2);
        }
        if self.rows.len() > PAGE {
            let h = 536. * PAGE as f32 / self.rows.len() as f32;
            c.fill(1510., TOP, 5., 536., 0x30ffffff);
            c.fill(
                1510.,
                TOP + (536. - h) * self.first as f32 / (self.rows.len() - PAGE) as f32,
                5.,
                h,
                SKY,
            );
        }
        let note=self.notice.unwrap_or_else(||if self.count_active()>0{
            "Можно вернуться на сайт. Чтобы закрыть браузер, дождись завершения загрузок или отмени их."
        }else{
            "Установленные и распакованные игры можно добавить в библиотеку через «Добавить игры»."
        });
        c.label(
            note,
            82.,
            752.,
            1434.,
            55.,
            22.,
            6,
            if self.notice.is_some() { AMBER } else { DIM },
            0,
        );
        c.line(84., 810., 1516., 810., 1., 0x35ffffff);
        let running = self
            .rows
            .get(self.row)
            .is_some_and(|e| matches!(e.state, State::Running(_)));
        let select = if running {
            "Остановить загрузку"
        } else {
            "Выбрать"
        };
        let keys = if pad {
            format!("A   {select}        B   Назад")
        } else {
            format!("Enter   {select}        Esc   Назад")
        };
        c.label(&keys, 80., 813., 900., 70., 22., 6, LIGHT, 0);
        if self.rows.len() > PAGE {
            c.label(
                if pad {
                    "LB  /  RB   Страница"
                } else {
                    "PgUp  /  PgDn   Страница"
                },
                980.,
                813.,
                535.,
                70.,
                22.,
                6,
                DIM,
                2,
            );
        }
        if let Some(d) = self.dialog {
            self.modal(c, d);
        }
    }
}
