const WHITE: u32 = 0xffffffff;
const LIGHT: u32 = 0xffdedfe3;
const DIM: u32 = 0xffc0c4cc;
const SKY: u32 = 0xffa3dfff;
const AMBER: u32 = 0xffffcd91;

fn tile(c: &Canvas, x: f32, y: f32, w: f32, h: f32, focus: bool) {
    c.fill(x, y, w, h, if focus { 0xff415b76 } else { 0x0fffffff });
    if focus {
        c.outline(x - 3., y - 3., w + 6., h + 6., 0., 2.5, WHITE);
    }
}
impl Bluetooth {
    fn hint(&self) -> String {
        let note = match self.job() {
            Some(Job::Pair) => {
                "Подтверди сопряжение в окне Windows и на устройстве, если появится запрос."
            }
            Some(Job::Connect) => {
                "Включи устройство. Геймпад или клавиатуру можно разбудить кнопкой."
            }
            Some(Job::Scan) => {
                "Включи режим сопряжения. Можно выбрать найденное устройство, пока идёт поиск."
            }
            Some(Job::Known) => "Проверяем сохранённые устройства…",
            None if !self.note.is_empty() => self.note,
            None if !self.list && self.nav == 2 => {
                "Системные параметры откроются в отдельном окне после подтверждения."
            }
            None if !self.list && self.nav == 0 => {
                "Переведи новое устройство в режим сопряжения и запусти поиск."
            }
            None if !self.list => {
                "Чтобы перейти к списку, нажми →. Для обновления выбери «Мои устройства»."
            }
            None => "Выбери устройство. Геймпад или клавиатуру сначала разбуди нажатием кнопки.",
        };
        note.into()
    }
    pub fn render(&self, c: &Canvas, pad: bool) {
        c.fill(0., 0., 1600., 900., 0xff37383b);
        c.icon('\u{e72b}', 96., 74., 32., WHITE);
        c.label("Bluetooth", 143., 20., 1030., 97., 51., 5, WHITE, 0);
        c.icon('\u{e711}', 1488., 74., 25., LIGHT);
        c.line(84., 134., 1516., 134., 1., 0x42ffffff);
        let scan = if self.job() == Some(Job::Scan) {
            "Остановить поиск"
        } else {
            "Поиск устройств"
        };
        for (i, (glyph, title)) in [
            ('\u{e721}', scan),
            ('\u{e72c}', "Мои устройства"),
            ('\u{e713}', "Параметры Windows"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = NAV + i as f32 * NAV_STEP;
            let selected = !self.list && self.nav == i && !self.working();
            tile(c, 85., y, 418., 72., selected);
            c.icon(
                glyph,
                130.,
                y + 36.,
                30.,
                if selected { WHITE } else { DIM },
            );
            c.label(title, 172., y, 321., 72., 27., 6, WHITE, 0);
        }
        c.line(534., 188., 534., 689., 1., 0x35ffffff);
        let header = match self.job() {
            Some(Job::Known) => "Мои устройства",
            Some(Job::Scan) => "Поиск устройств…",
            Some(Job::Connect) => "Подключение…",
            Some(Job::Pair) => "Сопряжение…",
            None if self.near => "Устройства поблизости",
            None => "Мои устройства",
        };
        c.label(header, 562., 164., 722., 74., 42., 5, WHITE, 0);
        let count = if self.task.is_some() {
            format!("{} с", self.seconds)
        } else if self.devices.is_empty() {
            String::new()
        } else {
            format!("{}  /  {}", self.row + 1, self.devices.len())
        };
        c.label(&count, 1274., 173., 239., 65., 24., 6, SKY, 2);
        if self.devices.is_empty() {
            c.icon('\u{e702}', 1038., 405., 72., SKY);
            c.label(
                if self.task.is_some() {
                    "Ожидание устройств…"
                } else if self.warning {
                    "Bluetooth недоступен"
                } else {
                    "Список пуст"
                },
                573.,
                474.,
                923.,
                62.,
                32.,
                6,
                LIGHT,
                1,
            );
        }
        for (offset, d) in self.devices.iter().skip(self.first).take(PAGE).enumerate() {
            let y = TOP + offset as f32 * STEP;
            let selected = self.list && self.first + offset == self.row;
            tile(c, 566., y, 947., 76., selected);
            c.icon(
                if d.connected { '\u{e73e}' } else { '\u{e702}' },
                606.,
                y + 38.,
                27.,
                if d.connected { SKY } else { LIGHT },
            );
            c.label(&d.name, 645., y, 593., 42., 27., 4, WHITE, 0);
            c.label(
                &d.subtitle(),
                645.,
                y + 39.,
                612.,
                32.,
                20.,
                6,
                if selected { LIGHT } else { DIM },
                0,
            );
            c.label(
                d.status(),
                1248.,
                y,
                227.,
                76.,
                23.,
                6,
                if d.connected { SKY } else { LIGHT },
                2,
            );
        }
        if self.devices.len() > PAGE {
            let h = 428. * PAGE as f32 / self.devices.len() as f32;
            c.fill(1528., TOP, 4., 428., 0x30ffffff);
            c.fill(
                1528.,
                TOP + (428. - h) * self.first as f32 / (self.devices.len() - PAGE) as f32,
                4.,
                h,
                SKY,
            );
        }
        c.label(
            &self.hint(),
            80.,
            712.,
            1440.,
            72.,
            25.,
            6,
            if self.warning { AMBER } else { SKY },
            0,
        );
        c.line(84., 810., 1516., 810., 1., 0x35ffffff);
        let legend = if pad {
            "A   Выбрать        B   Назад        X   Обновить        LB  /  RB   Страница"
        } else {
            "Enter   Выбрать        Esc   Назад        Tab   К списку        F5   Обновить"
        };
        c.label(legend, 80., 813., 1415., 70., 22., 6, LIGHT, 0);
        if let Some(d) = self.dialog.as_ref() {
            self.modal(c, d);
        }
    }
    fn modal(&self, c: &Canvas, dialog: &Dialog) {
        let (title, name, subtitle, hint, action) = match dialog {
            Dialog::Settings => (
                "Открыть параметры Windows?",
                "Bluetooth и устройства",
                String::new(),
                "Чтобы вернуться в Orbit, закрой системное окно.",
                "Открыть",
            ),
            Dialog::Choose(d) if d.paired => (
                "Подключить устройство?",
                d.name.as_str(),
                d.subtitle(),
                "Включи устройство рядом с ноутбуком. Подключение зависит от профиля.",
                "Подключить",
            ),
            Dialog::Choose(d) => (
                "Создать пару?",
                d.name.as_str(),
                d.subtitle(),
                "Сверь код на обоих устройствах, если Windows запросит подтверждение.",
                "Создать пару",
            ),
        };
        c.fill(0., 0., 1600., 900., 0xb0000000);
        c.fill(285., 225., 1030., 450., 0xff303135);
        c.outline(285., 225., 1030., 450., 0., 1., 0x60ffffff);
        c.label(title, 310., 241., 980., 81., 41., 5, WHITE, 1);
        c.line(341., 328., 1259., 328., 1., 0x35ffffff);
        c.label(name, 328., 349., 944., 60., 32., 4, WHITE, 1);
        c.label(&subtitle, 328., 410., 944., 39., 24., 6, SKY, 1);
        c.label(hint, 304., 460., 992., 57., 23., 6, LIGHT, 1);
        for (i, s) in ["Отмена", action].into_iter().enumerate() {
            let x = 424. + i as f32 * 394.;
            tile(c, x, 550., 358., 72., self.confirm == (i == 1));
            c.label(s, x, 550., 358., 72., 27., 4, WHITE, 1);
        }
    }
}
