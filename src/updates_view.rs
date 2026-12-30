fn volume(bytes: u64) -> String {
    match bytes {
        0 => "Размер неизвестен".into(),
        1..=1_048_575 => format!("до {} КБ", bytes.div_ceil(1024)),
        1_048_576..=1_073_741_823 => format!("до {} МБ", bytes.div_ceil(1 << 20)),
        _ => format!(
            "до {:.2} ГБ",
            (bytes as f64 * 100. / 1073741824.).ceil() / 100.
        ),
    }
}
fn tile(c: &Canvas, x: f32, y: f32, w: f32, h: f32, selected: bool) {
    c.fill(x, y, w, h, if selected { 0xff415b76 } else { 0x10ffffff });
    if selected {
        c.outline(x - 3., y - 3., w + 6., h + 6., 0., 2.5, WHITE);
    }
}
fn paragraph(c: &Canvas, s: &str) {
    let mut tail = s;
    for i in 0..5 {
        if tail.is_empty() {
            break;
        }
        let end = if i == 4 {
            tail.len()
        } else if let Some((cut, _)) = tail.char_indices().nth(49) {
            tail[..cut].rfind(' ').filter(|&p| p > 12).unwrap_or(cut)
        } else {
            tail.len()
        };
        c.label(
            &tail[..end],
            327.,
            298. + i as f32 * 36.,
            946.,
            37.,
            25.,
            6,
            WHITE,
            1,
        );
        tail = tail[end..].trim_start();
    }
}
impl Center {
    fn summary(&self) -> (String, String, u32) {
        if let Some(job) = self.busy() {
            return match job {
                Job::Status => (
                    "Чтение журнала…".into(),
                    "Загружаем сведения с этого устройства.".into(),
                    SKY,
                ),
                Job::Check => (
                    "Проверка обновлений…".into(),
                    "Можно вернуться в меню. Проверка продолжится в фоне.".into(),
                    SKY,
                ),
                Job::Install => (
                    "Загрузка и установка…".into(),
                    "Дождись окончания установки. Orbit не перезагрузит компьютер.".into(),
                    SKY,
                ),
            };
        }
        let time = self
            .checked
            .as_ref()
            .map(|t| format!("Последняя проверка в Orbit   ·   {t}"))
            .or_else(|| {
                self.info
                    .last_check
                    .as_ref()
                    .map(|t| format!("Автоматическая проверка Windows   ·   {t}"))
            })
            .unwrap_or_else(|| "Проверка запускается по твоей команде.".into());
        if self.warning {
            return (
                "Не удалось завершить операцию".into(),
                self.notice.clone(),
                AMBER,
            );
        }
        if self.info.reboot {
            return (
                "Нужна перезагрузка".into(),
                "Сохрани свои файлы и перезагрузи компьютер, когда будет удобно.".into(),
                AMBER,
            );
        }
        if !self.notice.is_empty() {
            return (self.notice.clone(), time, SKY);
        }
        if self.checked.is_none() {
            ("Обновления для этого устройства".into(), time, SKY)
        } else if self.info.available.is_empty() {
            ("Новых обязательных обновлений нет".into(), time, SKY)
        } else {
            (
                format!("Найдено обновлений   ·   {}", self.info.available.len()),
                time,
                SKY,
            )
        }
    }
    fn home(&self, c: &Canvas) {
        let (title, note, tint) = self.summary();
        c.icon(
            if tint == AMBER {
                '\u{e7ba}'
            } else {
                '\u{e895}'
            },
            301.,
            253.,
            78.,
            tint,
        );
        c.label(&title, 380., 177., 1058., 80., 43., 5, WHITE, 0);
        c.label(&note, 384., 257., 1088., 63., 24., 6, tint, 0);
        let total = if self.checked.is_some() {
            self.info.available.len().to_string()
        } else {
            "—".into()
        };
        for (i, (icon, name, value)) in [
            ('\u{e72c}', "Проверить обновления", String::new()),
            ('\u{e896}', "Доступные обновления", total),
            (
                '\u{e81c}',
                "Журнал обновлений",
                self.info.history.len().to_string(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = MAIN_TOP + i as f32 * MAIN_STEP;
            let focus = self.row == i && self.task.is_none();
            tile(c, 234., y, 1132., 90., focus);
            let tint = if self.task.is_some() { DIM } else { WHITE };
            c.icon(icon, 291., y + 45., 31., tint);
            c.label(name, 343., y, 810., 90., 31., 6, tint, 0);
            c.label(&value, 1170., y, 93., 90., 27., 4, SKY, 2);
            c.icon('\u{e76c}', 1315., y + 45., 21., tint);
        }
        let hint = match self.row {
            1 => "Выбери обновление, чтобы узнать размер и условия установки.",
            2 => "В журнале показаны последние 20 операций Windows.",
            _ => "Установка каждого обновления требует отдельного подтверждения.",
        };
        if self.task.is_none() {
            c.label(hint, 215., 706., 1170., 70., 23., 6, DIM, 1);
        } else {
            let active = 4 - (self.elapsed as i32 - 4).abs();
            for i in 0..5 {
                c.disc(
                    744. + 28. * i as f32,
                    741.,
                    if i == active { 6. } else { 4. },
                    if i == active { SKY } else { 0x66ffffff },
                );
            }
        }
    }
    fn list(&self, c: &Canvas) {
        let history = self.page == Page::History;
        let count = self.count();
        let name = if history {
            "Журнал обновлений"
        } else {
            "Доступные обновления"
        };
        c.label(name, 85., 142., 1150., 54., 28., 4, SKY, 0);
        if count == 0 {
            let empty = if history {
                "Журнал Windows пока пуст."
            } else if self.checked.is_none() {
                "Вернись назад и нажми «Проверить обновления»."
            } else {
                "Новых обязательных обновлений нет."
            };
            c.label(empty, 120., 366., 1360., 116., 34., 6, WHITE, 1);
            return;
        }
        c.label(
            &format!("{}   /   {count}", self.row + 1),
            1250.,
            142.,
            265.,
            54.,
            24.,
            6,
            DIM,
            2,
        );
        for (offset, i) in (self.first..count).take(PAGE).enumerate() {
            let y = LIST_TOP + offset as f32 * LIST_STEP;
            tile(c, 90., y, 1400., 80., i == self.row);
            if history {
                c.label(&self.info.history[i], 114., y, 1298., 80., 25., 6, WHITE, 0);
            } else {
                let item = &self.info.available[i];
                c.label(&item.title, 114., y, 1030., 80., 26., 6, WHITE, 0);
                c.label(
                    &volume(item.size),
                    1154.,
                    y,
                    247.,
                    80.,
                    24.,
                    6,
                    if item.allowed { SKY } else { DIM },
                    2,
                );
            }
            c.icon('\u{e76c}', 1443., y + 40., 20., DIM);
        }
        if count > PAGE {
            let h = 550. * PAGE as f32 / count as f32;
            c.fill(1510., LIST_TOP, 5., 550., 0x30ffffff);
            c.fill(
                1510.,
                LIST_TOP + (550. - h) * self.first as f32 / (count - PAGE) as f32,
                5.,
                h,
                SKY,
            );
        }
    }
    fn modal(&self, c: &Canvas) {
        c.fill(0., 0., 1600., 900., 0xb0000000);
        c.fill(284., 183., 1032., 534., 0xff303135);
        c.outline(284., 183., 1032., 534., 0., 1., 0x60ffffff);
        let can = self.installable();
        let heading = if can {
            "Установить обновление?"
        } else if self.page == Page::History {
            "Запись журнала"
        } else {
            "Сведения об обновлении"
        };
        c.label(heading, 310., 200., 980., 78., 39., 5, WHITE, 1);
        c.line(340., 285., 1260., 285., 1., 0x35ffffff);
        let mut note = "";
        if let Some(i) = self.selected() {
            paragraph(c, &i.title);
            c.label(&volume(i.size), 319., 478., 962., 43., 24., 4, SKY, 1);
            note = if self.info.reboot {
                "Сначала перезагрузи компьютер."
            } else if can {
                "Windows может запросить права администратора. Перезагрузка вручную."
            } else {
                &i.reason
            };
        } else if let Some(entry) = self.info.history.get(self.row) {
            paragraph(c, entry);
        }
        c.label(
            note,
            304.,
            522.,
            992.,
            48.,
            23.,
            6,
            if can { LIGHT } else { AMBER },
            1,
        );
        let button = |x, title: &str, focus| {
            tile(c, x, 593., 358., 72., focus);
            c.label(title, x, 593., 358., 72., 27., 4, WHITE, 1);
        };
        if can {
            button(424., "Отмена", !self.confirm);
            button(818., "Установить", self.confirm);
        } else {
            button(621., "Назад", true);
        }
    }
    pub fn render(&self, c: &Canvas, pad: bool) {
        c.fill(0., 0., 1600., 900., 0xff37383b);
        c.icon('\u{e72b}', 96., 74., 32., WHITE);
        c.label(
            "Центр обновления Windows",
            143.,
            20.,
            1230.,
            97.,
            51.,
            5,
            WHITE,
            0,
        );
        c.icon('\u{e711}', 1488., 74., 25., LIGHT);
        c.line(84., 134., 1516., 134., 1., 0x42ffffff);
        if self.page == Page::Home {
            self.home(c);
        } else {
            self.list(c);
        }
        c.line(84., 810., 1516., 810., 1., 0x35ffffff);
        let hint = if pad {
            "A   Выбрать        B   Назад"
        } else {
            "Enter   Выбрать        Esc   Назад"
        };
        c.label(hint, 80., 813., 900., 70., 22., 6, LIGHT, 0);
        if self.count() > PAGE {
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
        if self.detail {
            self.modal(c);
        }
    }
}
