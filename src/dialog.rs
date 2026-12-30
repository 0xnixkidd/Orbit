impl Menu {
    fn dialog(&self, c: &Canvas) {
        let (w, h) = self.box_size();
        let a = fade(self.mov.sheet);
        if a <= 0.01 {
            return;
        }
        let slide = 28. * (1. - a);
        let top = 450. - h * 0.5 + slide;
        let x = 400.;
        c.fill(0., 0., 1600., 900., alpha(0xa0000000, a));
        c.fill(x, top, w, h, 0xff303135);
        c.outline(x, top, w, h, 1., 1., 0x55ffffff);
        let title = match self.panel {
            Panel::SearchBox => "Поиск на YouTube",
            Panel::Settings => "Настройки",
            Panel::Exit => "Закрыть Orbit?",
            Panel::Uninstall if self.installed => "Удалить Orbit?",
            Panel::Uninstall => "Сбросить данные Orbit?",
            Panel::Help => "Управление",
            _ => "Убрать игру из списка?",
        };
        c.label(title, 442., top + 20., 670., 65., 38., 6, WHITE, 0);
        c.icon('\u{e711}', 1151., top + 53., 23., TEXT);
        c.line(450., top + 98., 1150., top + 98., 1., 0x30ffffff);
        match self.panel {
            Panel::SearchBox => {
                c.fill(450., top + 125., 700., 71., 0xff202124);
                let typed = if self.query.is_empty() {
                    "Название ролика или канала".to_string()
                } else {
                    self.query
                        .chars()
                        .rev()
                        .take(34)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<String>()
                        + "│"
                };
                c.text(
                    &typed,
                    469.,
                    top + 125.,
                    663.,
                    69.,
                    26.,
                    false,
                    if self.query.is_empty() { DIM } else { WHITE },
                    0,
                );
                c.line(450., top + 196., 1150., top + 196., 2., SKY);
            }
            Panel::Help => {
                for (i, (a, b)) in [
                    ("←   →", "Сменить плитку"),
                    ("↑   ↓", "Перейти к функциям или действиям"),
                    ("Enter   /   A", "Выбрать"),
                    ("Esc   /   B", "Назад"),
                    ("Tab   /   LB и RB", "Сменить раздел"),
                    ("Y   /   F", "YouTube или поиск по сайту"),
                    ("F11   /   X", "Переключить полный экран"),
                ]
                .iter()
                .enumerate()
                {
                    c.text(
                        a,
                        449.,
                        top + 111. + i as f32 * 42.,
                        220.,
                        41.,
                        23.,
                        false,
                        SKY,
                        0,
                    );
                    c.label(
                        b,
                        674.,
                        top + 111. + i as f32 * 42.,
                        497.,
                        41.,
                        23.,
                        6,
                        WHITE,
                        0,
                    );
                }
            }
            Panel::Settings => {}
            Panel::Uninstall => {
                let lines = if self.installed {
                    [
                        "Программа, её ярлыки и автозапуск будут удалены.",
                        "Игры, видео и музыка останутся на диске.",
                        "Данные Orbit — настройки, список игр и сеанс YouTube.",
                        "Если Orbit заменяет Проводник, сначала верни его.",
                    ]
                } else {
                    [
                        "Настройки, список игр и сеанс YouTube будут удалены",
                        "для всех копий Orbit в этой учётной записи.",
                        "Игры, видео и музыка останутся на диске.",
                        "После выхода можно удалить сам файл Orbit.exe.",
                    ]
                };
                for (i, line) in lines.into_iter().enumerate() {
                    c.label(
                        line,
                        446.,
                        top + 111. + i as f32 * 34.,
                        710.,
                        34.,
                        23.,
                        6,
                        if i == 3 { SKY } else { TEXT },
                        0,
                    );
                }
            }
            _ => c.label(
                if self.panel == Panel::Exit {
                    "Игры и настройки останутся в библиотеке."
                } else {
                    "Файлы игры останутся на диске."
                },
                443.,
                top + 109.,
                700.,
                58.,
                25.,
                6,
                TEXT,
                0,
            ),
        }
        for i in 0..self.count() {
            let y = self.row_y(i) + slide;
            let label = match self.panel {
                Panel::Settings => [
                    "Автозапуск при входе",
                    "Полный экран",
                    "Анимации меню",
                    "Системные настройки",
                    "Обновить список игр",
                    "Управление",
                    if self.installed {
                        "Удалить Orbit"
                    } else {
                        "Сбросить данные Orbit"
                    },
                    "Закрыть Orbit",
                ][i],
                Panel::Uninstall if self.installed => {
                    ["Отмена", "Также удалить данные Orbit", "Удалить Orbit"][i]
                }
                Panel::Uninstall => ["Отмена", "Сбросить данные и выйти"][i],
                Panel::SearchBox => ["Искать на YouTube", "Отмена"][i],
                Panel::Remove => ["Оставить", "Убрать из библиотеки"][i],
                Panel::Exit => ["Продолжить", "Закрыть Orbit"][i],
                _ => "Назад",
            };
            let on = self.focus == Target::Choice(i);
            c.fill(450., y, 700., 62., if on { 0xff515459 } else { 0x09ffffff });
            if on {
                c.outline(447., y - 3., 706., 68., 0., 2., WHITE);
            }
            c.label(
                label,
                466.,
                y - 1.,
                564.,
                63.,
                25.,
                if on { 0 } else { 6 },
                WHITE,
                0,
            );
            if self.panel == Panel::Settings && i < 3
                || self.panel == Panel::Uninstall && self.installed && i == 1
            {
                let v = if self.panel == Panel::Uninstall {
                    self.erase
                } else {
                    [self.autorun, self.fullscreen, self.motion][i]
                };
                c.outline(1082., y + 18., 26., 26., 0., 2., WHITE);
                if v {
                    c.stroke(1087., y + 30., 1094., y + 37., 3., WHITE);
                    c.stroke(1094., y + 37., 1110., y + 16., 3., WHITE)
                }
            } else {
                c.icon('\u{e76c}', 1098., y + 31., 18., TEXT);
            }
        }
        if a < 1. {
            c.fill(x - 1., top - 1., w + 2., h + 2., alpha(BG, 1. - a));
        }
    }
}
