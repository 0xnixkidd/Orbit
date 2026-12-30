fn tail(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.into();
    }
    let end = s
        .chars()
        .rev()
        .take(n - 2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<String>();
    format!("…{end}")
}
fn folder(c: &Canvas, x: f32, y: f32, k: f32, col: u32) {
    c.round(x, y, k * 0.46, k * 0.3, k * 0.042, col);
    c.round(x, y + k * 0.105, k, k * 0.648, k * 0.045, col);
    c.line(
        x + k * 0.04,
        y + k * 0.247,
        x + k * 0.96,
        y + k * 0.247,
        k * 0.032,
        0x80212b3a,
    );
}
fn media_icon(c: &Canvas, x: f32, y: f32, r: f32, music: bool, col: u32) {
    if music {
        c.poly(
            &[
                (x - 0.5 * r, y - 0.68 * r),
                (x + 0.82 * r, y - 0.98 * r),
                (x + 0.82 * r, y + 0.38 * r),
                (x + 0.66 * r, y + 0.38 * r),
                (x + 0.66 * r, y - 0.48 * r),
                (x - 0.34 * r, y - 0.25 * r),
                (x - 0.34 * r, y + 0.64 * r),
                (x - 0.5 * r, y + 0.64 * r),
            ],
            col,
        );
        c.disc(x - 0.63 * r, y + 0.63 * r, 0.29 * r, col);
        c.disc(x + 0.53 * r, y + 0.37 * r, 0.29 * r, col);
    } else {
        c.poly(
            &[
                (x - 0.54 * r, y - 0.88 * r),
                (x + 0.85 * r, y),
                (x - 0.54 * r, y + 0.88 * r),
            ],
            col,
        );
    }
}
impl Browser {
    pub fn render(&self, c: &Canvas, pad: bool) {
        let root = self.dir.is_none();
        let mode = self.mode;
        let found = mode == Mode::Found;
        let path = self
            .dir
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Этот компьютер".to_owned());
        let selected = self.mark_count();
        let delta = 22. * (1. - self.enter).powi(3);
        let busy = matches!(mode, Mode::Reading | Mode::Scanning | Mode::Saving);
        let title = match self.music {
            Some(true) => "Музыка",
            Some(false) => "Видео",
            None => "Добавить игры",
        };
        let (heading, label, detail, button) = match mode {
            Mode::Reading => (
                title,
                "Чтение папки",
                "Загружаю список…".into(),
                "Отмена".into(),
            ),
            Mode::Saving => (
                "Добавить игры",
                "Сохранение",
                "Обновляю библиотеку…".into(),
                String::new(),
            ),
            Mode::Scanning => (
                "Поиск игр",
                "Поиск в подпапках",
                format!("Проверено папок — {}", self.progress.0),
                "Отмена".into(),
            ),
            Mode::Found => (
                "Добавить игры",
                "Результаты поиска",
                format!("Выбрано {} из {}", selected, self.checks.len()),
                if self.checks.is_empty() {
                    "К папке".to_string()
                } else {
                    format!("Добавить   ({selected})")
                },
            ),
            Mode::List if root => (
                title,
                "Этот компьютер",
                "Выбери локальный диск".into(),
                "Обновить".into(),
            ),
            Mode::List if self.music.is_some() => (
                title,
                "Обзор папок",
                if self.music == Some(true) {
                    "Выбери аудиофайл"
                } else {
                    "Выбери видео"
                }
                .into(),
                "Обновить список".into(),
            ),
            Mode::List => (
                "Добавить игры",
                "Обзор папок",
                "Открой папку с играми".into(),
                "Искать в этой папке".into(),
            ),
        };
        c.fill(0., 0., 1600., 900., 0xff37383b);
        c.icon('\u{e72b}', 99., 75., 33., WHITE);
        c.label(heading, 146., 28., 974., 86., 49., 5, WHITE, 0);
        if mode != Mode::Saving {
            c.icon('\u{e711}', 1491., 72., 28., WHITE)
        }
        c.line(83., 133., 1516., 133., 1., 0x50ffffff);
        // Selection summary at left, dense file rows at right.
        let (start, end) = match self.music {
            Some(true) => (0xff20c2b8, 0xff017970),
            Some(false) => (0xffae6aff, 0xff563bd1),
            None => (0xff217ee8, 0xff1642ad),
        };
        c.fade(85., 180., 372., 222., start, end, 2);
        c.clip(85., 180., 372., 222., 0.);
        for j in 0..9 {
            c.ring(460., 516., (j as f32) * 14. + 188., 1.25, 0x28ffffff)
        }
        c.reset();
        if found {
            c.icon('\u{e7fc}', 271., 287., 119., WHITE)
        } else if busy {
            c.ring(270., 290., 51., 5., 0x59ffffff);
            for j in 0..26 {
                let t = (self.spinner + j as f32 / 104.) * std::f32::consts::TAU;
                c.disc(270. + t.cos() * 51., 290. + t.sin() * 51., 3., WHITE)
            }
        } else if let Some(music) = self.music {
            media_icon(c, 271., 290., 56., music, WHITE);
        } else if root {
            c.icon('\u{e7f8}', 271., 288., 105., WHITE)
        } else {
            folder(c, 213., 246., 116., WHITE)
        }
        c.label(label, 78., 421., 398., 62., 35., 6, WHITE, 0);
        c.label(&detail, 80., 488., 396., 40., 25., 0, DIM, 0);
        let hint = match mode {
            Mode::Found if !self.checks.is_empty() => {
                "Отмечены вероятные игры.\nПроверь файлы перед\nдобавлением."
            }
            Mode::Found => "Попробуй другую папку\nили выбери .exe вручную.",
            Mode::List if self.music == Some(true) => {
                "Открой папку с музыкой.\nВ списке видны MP3, FLAC,\nWAV и другие аудиофайлы."
            }
            Mode::List if self.music == Some(false) => {
                "Открой папку с видео.\nВ списке видны MP4, MKV,\nAVI и другие видеофайлы."
            }
            Mode::List if root => "Перейди к папке, чтобы\nнайти игры во всех\nеё подпапках.",
            Mode::List => "Можно добавить сразу\nнесколько игр или выбрать\nотдельный файл .exe.",
            Mode::Scanning => "Файлы не запускаются.\nПоиск можно отменить.",
            _ => "",
        };
        for (i, s) in hint.lines().enumerate() {
            c.label(s, 80., 537. + i as f32 * 31., 391., 36., 22., 6, DIM, 0);
        }
        if found && !self.checks.is_empty() {
            c.label(
                if selected == self.checks.len() {
                    "Снять все отметки"
                } else {
                    "Отметить все"
                },
                80.,
                631.,
                389.,
                41.,
                22.,
                0,
                BLUE,
                0,
            );
        }
        if !button.is_empty() {
            let bright = !root && (mode == Mode::List || selected > 0 && found);
            c.fill(
                85.,
                687.,
                372.,
                72.,
                if bright { 0xffeff2f7 } else { 0xff505256 },
            );
            c.label(
                &button,
                86.,
                684.,
                370.,
                75.,
                25.,
                4,
                if bright { 0xff24272c } else { WHITE },
                1,
            );
        }
        c.label(
            &tail(&path, 61),
            L - 5.,
            149.,
            W - 16.,
            64.,
            28.,
            6,
            WHITE,
            0,
        );
        let count = self.count();
        if busy {
            c.label(
                if mode == Mode::Scanning {
                    "Ищу игры во вложенных папках"
                } else {
                    "Подожди немного…"
                },
                L,
                354.,
                W,
                75.,
                41.,
                5,
                WHITE,
                1,
            );
            if mode == Mode::Scanning {
                c.text(
                    &format!("Найдено файлов — {}", self.progress.1),
                    L,
                    444.,
                    W,
                    55.,
                    27.,
                    false,
                    BLUE,
                    1,
                );
            }
        } else if count == 0 {
            let empty = match (root, self.music) {
                (false, Some(true)) => "В этой папке нет аудиофайлов",
                (false, Some(false)) => "В этой папке нет видеофайлов",
                _ => "Нет доступных дисков",
            };
            c.label(empty, L, FIRST, W, 74., 30., 6, WHITE, 0)
        } else {
            for i in self.offset..(self.offset + VISIBLE).min(count) {
                let y = FIRST + (i - self.offset) as f32 * ROW + delta;
                let on = i == self.selected;
                let col = if on { WHITE } else { TEXT };
                let muted = if on { 0xffe1edff } else { DIM };
                c.fill(L, y, W, 62., if on { 0xff435d79 } else { 0x09ffffff });
                if on {
                    c.outline(L - 3., y - 3., W + 6., 68., 1., 2.3, WHITE);
                }
                let left = L + 79.;
                if found {
                    if i == 0 {
                        let msg = if self.checks.is_empty() {
                            "Новых игр не найдено. Вернуться"
                        } else {
                            "Добавить выбранные игры"
                        };
                        c.icon(
                            if self.checks.is_empty() {
                                '\u{e72b}'
                            } else {
                                '\u{e73e}'
                            },
                            L + 38.,
                            y + 31.,
                            25.,
                            WHITE,
                        );
                        c.label(msg, left, y - 1., 674., 63., 24., 4, col, 0);
                        c.text(
                            &format!("Выбрано  {selected}"),
                            L + W - 240.,
                            y,
                            216.,
                            62.,
                            20.,
                            false,
                            muted,
                            2,
                        );
                    } else if let Some(r) = &self.found {
                        let item = &r.matches[i - 1];
                        let mark = self.checks[i - 1];
                        c.outline(
                            L + 25.,
                            y + 18.,
                            26.,
                            26.,
                            1.,
                            1.8,
                            if mark { WHITE } else { DIM },
                        );
                        if mark {
                            c.stroke(L + 30., y + 30., L + 37., y + 38., 3., WHITE);
                            c.stroke(L + 37., y + 38., L + 54., y + 15., 3., WHITE);
                        }
                        let display = library::candidate_title(&item.path);
                        let rel = self
                            .dir
                            .as_ref()
                            .and_then(|p| item.path.strip_prefix(p).ok())
                            .unwrap_or(&item.path)
                            .to_string_lossy();
                        c.label(&display, left, y + 1., W - 98., 33., 23., 4, WHITE, 0);
                        c.text(
                            &tail(&rel, 80),
                            left + 1.,
                            y + 31.,
                            W - 98.,
                            28.,
                            18.,
                            false,
                            muted,
                            0,
                        );
                    }
                } else if self.search_row() && i == 0 {
                    c.icon('\u{e721}', L + 38., y + 31., 26., WHITE);
                    c.label(
                        "Поиск игр в этой папке",
                        left,
                        y - 2.,
                        620.,
                        64.,
                        25.,
                        4,
                        col,
                        0,
                    );
                    c.label(
                        "Включая подпапки",
                        L + W - 298.,
                        y - 2.,
                        272.,
                        64.,
                        21.,
                        6,
                        muted,
                        2,
                    );
                } else if let Some(it) = self.entry_at(i) {
                    let name = it
                        .path
                        .file_name()
                        .unwrap_or(it.path.as_os_str())
                        .to_string_lossy();
                    let media_file = !it.is_folder && self.music.is_some();
                    let title = if root {
                        format!("Диск  {}", name.trim_end_matches('\\'))
                    } else if media_file {
                        it.path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    } else {
                        name.to_string()
                    };
                    if root {
                        c.icon('\u{eda2}', L + 38., y + 31., 28., WHITE)
                    } else if it.is_folder {
                        folder(
                            c,
                            L + 23.,
                            y + 20.,
                            31.,
                            if on { WHITE } else { 0xffb0d8ff },
                        );
                    } else if let Some(music) = self.music {
                        media_icon(c, L + 38., y + 31., 14., music, WHITE);
                    } else {
                        c.icon('\u{e7fc}', L + 38., y + 31., 27., WHITE)
                    }
                    let ext;
                    let kind = if root {
                        "Диск"
                    } else if it.is_folder {
                        "Папка"
                    } else if media_file {
                        ext = it
                            .path
                            .extension()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_ascii_uppercase();
                        &ext
                    } else {
                        "Программа"
                    };
                    c.label(
                        &title,
                        left,
                        y - 2.,
                        if media_file { W - 222. } else { W - 298. },
                        64.,
                        25.,
                        if on { 4 } else { 0 },
                        col,
                        0,
                    );
                    c.label(kind, L + W - 207., y - 1., 181., 63., 20., 6, muted, 2);
                }
            }
            if count > VISIBLE {
                let height = ROW * VISIBLE as f32 - 8.;
                let size = (height * VISIBLE as f32 / count as f32).max(19.);
                let off = (height - size) * self.offset as f32 / (count - VISIBLE) as f32;
                c.fill(1530., FIRST, 4., height, 0x25ffffff);
                c.fill(1530., FIRST + off, 4., size, 0xffe6e6e6);
            }
        }
        if !self.error.is_empty() {
            c.fill(82., 801., 1431., 71., 0xff58383b);
            c.text(&self.error, 100., 802., 1401., 67., 23., false, WHITE, 0);
        } else {
            let hints = if mode == Mode::Saving {
                ""
            } else if busy {
                if pad {
                    "B   Отменить"
                } else {
                    "Esc   Отменить"
                }
            } else if found {
                if pad {
                    "A   Выбор       X   Добавить       Y   Отметить все       B   Назад"
                } else {
                    "Enter   Выбор       X   Добавить       Y   Отметить все       Esc   Назад"
                }
            } else if self.music.is_some() {
                let file = self.entry_at(self.selected).is_some_and(|it| !it.is_folder);
                match (pad, count == 0, file) {
                    (true, true, _) => "X   Обновить       B   Назад",
                    (false, true, _) => "F5   Обновить       Esc   Назад",
                    (true, _, true) => "A   Воспроизвести       X   Обновить       B   Назад",
                    (false, _, true) => {
                        "Enter   Воспроизвести       F5   Обновить       Esc   Назад"
                    }
                    (true, _, _) => "A   Открыть       X   Обновить       B   Назад",
                    (false, _, _) => "Enter   Открыть       F5   Обновить       Esc   Назад",
                }
            } else if root {
                if pad {
                    "A   Открыть диск       B   Назад"
                } else {
                    "Enter   Открыть диск       F5   Обновить       Esc   Назад"
                }
            } else if pad {
                "A   Открыть       X   Искать здесь       B   Назад"
            } else {
                "Enter   Открыть       X   Искать здесь       Esc   Назад"
            };
            c.label(hints, 79., 810., 1180., 59., 22., 0, TEXT, 0);
            if let Some(r) = &self.found {
                if r.skipped > 0 {
                    c.text(
                        &format!("Пропущено — {}", r.skipped),
                        1200.,
                        810.,
                        310.,
                        59.,
                        20.,
                        false,
                        DIM,
                        2,
                    )
                }
            } else if !busy && count > 0 {
                c.text(
                    &format!("{}  /  {}", self.selected + 1, count),
                    1260.,
                    810.,
                    250.,
                    59.,
                    20.,
                    false,
                    DIM,
                    2,
                );
            }
        }
    }
}
const TEXT: u32 = 0xffe5e7ed;
