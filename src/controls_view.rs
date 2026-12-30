const WHITE: u32 = 0xffffffff;
const LIGHT: u32 = 0xffdedfe3;
const DIM: u32 = 0xffbfc3cb;
const SKY: u32 = 0xffa3dfff;
const NAV_TOP: f32 = 194.;
const ROW_TOP: f32 = 340.;
const PITCH: f32 = 86.;
const OPTIONS: f32 = 246.;
const LINE: f32 = 72.;
fn heading(t: Tab) -> (&'static str, char) {
    match t {
        Tab::Sound => ("Звук", '\u{e767}'),
        Tab::Display => ("Экран", '\u{e7f4}'),
        Tab::Network => ("Сеть", '\u{e701}'),
        Tab::Power => ("Питание", '\u{e945}'),
    }
}
fn picked(c: &Canvas, x: f32, y: f32, w: f32, h: f32, focus: bool, selected: bool) {
    c.fill(
        x,
        y,
        w,
        h,
        if focus {
            0xff415b76
        } else if selected {
            0xff50555d
        } else {
            0x0dffffff
        },
    );
    if focus {
        c.outline(x - 3., y - 3., w + 6., h + 6., 0., 2.5, WHITE);
    } else if selected {
        c.fill(x, y, 4., h, SKY);
    }
}
fn split_note(line: &str, n: usize) -> (String, String) {
    let text = line.replace(['\r', '\n'], " ");
    if text.chars().count() <= n {
        return (text, String::new());
    }
    let split = text
        .char_indices()
        .nth(n)
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    let boundary = text[..split].rfind(' ').unwrap_or(split);
    (text[..boundary].into(), text[boundary..].trim().into())
}
impl Controls {
    fn summary(&self) -> String {
        match self.tab {
            Tab::Sound => self
                .audio
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "Устройство вывода не найдено".into()),
            Tab::Display => self
                .screen
                .as_ref()
                .map(|d| format!("{}   ·   {}", size(d.current), rate(d.current)))
                .unwrap_or_else(|| "Параметры дисплея недоступны".into()),
            Tab::Network => {
                if self.changing_network {
                    return "Ожидаю подтверждения подключения…".into();
                }
                if self.task.is_some() {
                    return "Обновление состояния подключения…".into();
                }
                let status = match self.net.online {
                    Some(true) => "Интернет доступен",
                    Some(false) => "Нет доступа к интернету",
                    None => "Статус интернета неизвестен",
                };
                self.net
                    .connected
                    .as_ref()
                    .map(|name| format!("{status}   ·   {name}"))
                    .unwrap_or_else(|| status.into())
            }
            Tab::Power => {
                let source = match self.power.plugged {
                    Some(true) => "Питание от сети",
                    Some(false) => "Сейчас от батареи",
                    None => "Активная схема питания",
                };
                self.power
                    .battery
                    .map(|level| format!("{source}   ·   Заряд {level} %"))
                    .unwrap_or_else(|| source.into())
            }
        }
    }
    fn description(&self) -> &str {
        match self.tab{
            Tab::Sound if self.audio.is_none()=>"Проверь подключение динамиков или телевизора и обнови список.",
            Tab::Sound=>"Меняется общая громкость текущего устройства вывода, включая игры и видео.",
            Tab::Display=>"Выбери режим для экрана с Orbit. Без подтверждения прежнее изображение вернётся через 15 секунд.",
            Tab::Network if !self.net.message.is_empty()=>&self.net.message,
            Tab::Network=>"Выбери «Доступные сети Wi-Fi», чтобы найти новую сеть и ввести пароль с экранной клавиатуры.",
            Tab::Power=>"Эти настройки действуют при подключении к розетке. При работе от батареи параметры не изменятся.",
        }
    }
    pub fn render(&self, c: &Canvas, pad: bool) {
        let slide = 20. * (1. - self.enter).powi(3);
        c.fill(0., 0., 1600., 900., 0xff37383b);
        c.icon('\u{e72b}', 96., 74., 32., WHITE);
        c.label(
            "Системные настройки",
            143.,
            20.,
            1030.,
            97.,
            51.,
            5,
            WHITE,
            0,
        );
        c.icon('\u{e711}', 1488., 74., 25., LIGHT);
        c.line(84., 134., 1516., 134., 1., 0x42ffffff);
        for (i, &tab) in TABS.iter().enumerate() {
            let y = NAV_TOP + i as f32 * PITCH;
            let (name, glyph) = heading(tab);
            let here = self.tab == tab;
            picked(c, 85., y, 362., 72., self.nav && here, here);
            c.icon(glyph, 133., y + 36., 31., if here { WHITE } else { DIM });
            c.label(
                name,
                176.,
                y,
                252.,
                72.,
                29.,
                if here { 4 } else { 6 },
                WHITE,
                0,
            );
        }
        c.line(493., 192., 493., 770., 1., 0x35ffffff);
        let x = 547. + slide;
        let (title, _) = heading(self.tab);
        c.label(title, x - 5., 176., 920., 76., 49., 5, WHITE, 0);
        c.label(&self.summary(), x - 2., 251., 956., 55., 26., 6, SKY, 0);
        for (i, row) in self.rows().iter().enumerate() {
            let y = ROW_TOP + i as f32 * PITCH;
            let focus = !self.nav && i == self.row;
            picked(c, x, y, 966., 72., focus, false);
            let fg = if matches!(row.action, Command::None) {
                DIM
            } else {
                WHITE
            };
            c.label(
                row.title,
                x + 19.,
                y,
                460.,
                72.,
                27.,
                if focus { 4 } else { 6 },
                fg,
                0,
            );
            if matches!(row.action, Command::Level) {
                let n = self.audio.as_ref().map_or(0, |a| a.volume);
                let left = x + 375.;
                let len = 378.;
                let v = f32::from(n) / 100.;
                c.icon('\u{e738}', left - 39., y + 36., 22., WHITE);
                c.line(left, y + 36., left + len, y + 36., 5., 0x50ffffff);
                if n != 0 {
                    c.line(left, y + 36., left + v * len, y + 36., 5., SKY);
                }
                c.disc(left + v * len, y + 36., 10., WHITE);
                c.icon('\u{e710}', left + len + 39., y + 36., 22., WHITE);
                c.label(&row.value, x + 820., y, 122., 72., 27., 4, WHITE, 2);
            } else {
                c.label(&row.value, x + 465., y, 423., 72., 26., 6, fg, 2);
                if !matches!(row.action, Command::None) {
                    let icon = if matches!(row.action, Command::Refresh) {
                        '\u{e72c}'
                    } else {
                        '\u{e76c}'
                    };
                    c.icon(icon, x + 925., y + 36., 21., fg);
                }
            }
        }
        let (desc, tint) = if let Some((message, _)) = &self.note {
            (message.as_str(), SKY)
        } else {
            (self.description(), DIM)
        };
        let (a, b) = split_note(desc, 67);
        c.label(&a, 548., 705., 963., 39., 23., 6, tint, 0);
        c.label(&b, 548., 743., 963., 39., 23., 6, tint, 0);
        c.line(84., 810., 1516., 810., 1., 0x35ffffff);
        let hints = if pad {
            "A   Выбрать        B   Назад        LB  /  RB   Разделы"
        } else {
            "Enter   Выбрать        Esc   Назад        Tab   Разделы        F5   Обновить"
        };
        c.label(hints, 80., 813., 1000., 70., 22., 6, LIGHT, 0);
        if self.tab == Tab::Sound && !self.nav && self.row == 0 && self.audio.is_some() {
            c.label(
                "←    →    Громкость",
                1000.,
                813.,
                518.,
                70.,
                22.,
                6,
                SKY,
                2,
            );
        }
        match &self.modal {
            Some(Modal::Scanning(_)) => {
                c.fill(0., 0., 1600., 900., 0xb0000000);
                c.fill(360., 280., 880., 340., 0xff303135);
                c.outline(360., 280., 880., 340., 0., 1., 0x60ffffff);
                c.icon('\u{e701}', 800., 352., 55., SKY);
                c.label(
                    "Поиск сетей Wi-Fi…",
                    390.,
                    387.,
                    820.,
                    78.,
                    35.,
                    6,
                    WHITE,
                    1,
                );
                picked(c, 610., 498., 380., 72., true, false);
                c.label(
                    if pad {
                        "B   Назад"
                    } else {
                        "Esc   Назад"
                    },
                    610.,
                    498.,
                    380.,
                    72.,
                    27.,
                    4,
                    WHITE,
                    1,
                );
            }
            Some(Modal::Pick(p)) => self.picker(c, p, pad),
            Some(Modal::Ask { change, yes }) => {
                let (title, detail, ok) = match change {
                    Change::Wifi(name, true) => {
                        ("Подключиться к Wi-Fi?", name.clone(), "Подключиться")
                    }
                    Change::Wifi(name, false) => {
                        ("Отключиться от сети?", name.clone(), "Отключиться")
                    }
                    Change::Nearby(n) => (
                        "Подключиться без шифрования?",
                        format!("Открытая сеть   ·   {}", n.name),
                        "Подключиться",
                    ),
                    Change::Power(i, v) => {
                        let label = ["Выключать экран", "Переходить в сон", "Закрытие крышки"][*i];
                        (
                            "Сохранить настройку?",
                            format!("{label}   ·   {}", power_label(*i, *v)),
                            "Сохранить",
                        )
                    }
                    _ => return,
                };
                self.question(c, title, &detail, ok, *yes);
            }
            Some(Modal::Trial { seconds, yes, .. }) => self.question(
                c,
                "Оставить новый режим?",
                &format!("Возврат к прежнему изображению через {seconds} с"),
                "Оставить",
                *yes,
            ),
            None => {}
        }
    }
    fn picker(&self, c: &Canvas, p: &Picker, pad: bool) {
        let n = p.choices.len();
        c.fill(0., 0., 1600., 900., 0xaf000000);
        c.fill(375., 137., 850., 644., 0xff303135);
        c.outline(375., 137., 850., 644., 0., 1., 0x60ffffff);
        c.label(&p.title, 414., 153., 665., 79., 37., 6, WHITE, 0);
        if p.nearby() {
            c.icon('\u{e72c}', 1082., 192., 24., LIGHT);
        }
        c.icon('\u{e711}', 1163., 192., 22., LIGHT);
        for (i, option) in p.choices.iter().enumerate().skip(p.first()).take(VISIBLE) {
            let y = OPTIONS + (i - p.first()) as f32 * LINE;
            let selected = match &option.change {
                Change::Power(i, n) => self.power_value(*i) == Some(*n),
                Change::Wifi(s, _) => self.net.connected.as_ref() == Some(s),
                Change::Nearby(n) => self.connected_to(n),
                Change::Screen(m) => self.screen.as_ref().is_some_and(|d| d.current == *m),
            };
            picked(c, 418., y, 764., 60., p.index == i, false);
            if let Change::Nearby(network) = &option.change {
                let strength = network.signal.min(100);
                for bar in 0..4 {
                    let height = 9. + bar as f32 * 7.;
                    let color = if bar * 25 < strength { SKY } else { 0x40ffffff };
                    c.fill(440. + bar as f32 * 10., y + 45. - height, 7., height, color);
                }
                let kind = network.protection.label();
                let status = if selected {
                    "Подключено"
                } else if network.saved.is_some() {
                    "Сохранена"
                } else {
                    ""
                };
                let title = if status.is_empty() {
                    kind.to_owned()
                } else {
                    format!("{kind}   ·   {status}")
                };
                c.label(&option.title, 495., y - 1., 518., 35., 24., 4, WHITE, 0);
                c.label(&title, 495., y + 30., 518., 28., 19., 6, LIGHT, 0);
                c.label(
                    &format!("{strength} %"),
                    1015.,
                    y,
                    102.,
                    60.,
                    22.,
                    6,
                    LIGHT,
                    2,
                );
                if !selected && matches!(network.protection, Security::Wpa2 | Security::Wpa3) {
                    c.icon('\u{e72e}', 1142., y + 30., 21., LIGHT);
                }
            } else {
                c.label(&option.title, 437., y, 655., 60., 26., 6, WHITE, 0);
            }
            if selected {
                c.icon('\u{e73e}', 1142., y + 30., 23., SKY);
            }
        }
        let hints = if let Change::Nearby(n) = &p.choices[p.index].change {
            let message = if self.connected_to(n) {
                "Устройство уже подключено к этой сети."
            } else if n.saved.is_some() {
                "Будет использован сохранённый профиль Wi-Fi."
            } else {
                match n.protection {
                    Security::Unsupported => "Для этого типа сети подключение в Orbit недоступно.",
                    Security::Open => "Открытая сеть без шифрования. Пароль не нужен.",
                    _ => "Выбери сеть, чтобы ввести пароль.",
                }
            };
            c.label(message, 414., 675., 770., 34., 21., 6, SKY, 0);
            if pad {
                "A   Выбрать       X   Обновить       B   Назад"
            } else {
                "Enter   Выбрать       F5   Обновить       Esc   Назад"
            }
        } else if pad {
            "A   Выбрать        B   Назад"
        } else {
            "Enter   Выбрать        Esc   Назад"
        };
        c.label(hints, 414., 709., 594., 58., 22., 6, DIM, 0);
        c.label(
            &format!("{}  /  {n}", p.index + 1),
            1001.,
            709.,
            183.,
            58.,
            22.,
            6,
            SKY,
            2,
        );
    }
    fn question(&self, c: &Canvas, title: &str, detail: &str, ok: &str, yes: bool) {
        c.fill(0., 0., 1600., 900., 0xb0000000);
        c.fill(360., 280., 880., 340., 0xff303135);
        c.outline(360., 280., 880., 340., 0., 1., 0x60ffffff);
        c.label(title, 401., 302., 792., 76., 39., 6, WHITE, 0);
        c.label(detail, 403., 384., 793., 73., 27., 6, LIGHT, 0);
        for (i, label) in ["Отмена", ok].iter().enumerate() {
            let x = 405. + i as f32 * 409.;
            let on = (i == 1) == yes;
            picked(c, x, 498., 381., 72., on, false);
            c.label(
                label,
                x,
                498.,
                381.,
                72.,
                27.,
                if on { 4 } else { 6 },
                WHITE,
                1,
            );
        }
    }
    pub fn click(&mut self, x: f32, y: f32) -> bool {
        if let Some(m) = &mut self.modal {
            match m {
                Modal::Scanning(_) => {
                    if (610. ..990.).contains(&x) && (498. ..570.).contains(&y) {
                        self.modal_input(27);
                    }
                }
                Modal::Pick(p) => {
                    if (1120. ..1210.).contains(&x) && (149. ..232.).contains(&y) {
                        self.modal = None;
                    } else if p.nearby()
                        && (1040. ..1120.).contains(&x)
                        && (149. ..232.).contains(&y)
                    {
                        self.modal_input(116);
                    } else if (418. ..1182.).contains(&x)
                        && (OPTIONS..OPTIONS + LINE * VISIBLE as f32).contains(&y)
                    {
                        let i = p.first() + ((y - OPTIONS) / LINE) as usize;
                        if i < p.choices.len() && (y - OPTIONS) % LINE < 60. {
                            p.index = i;
                            self.modal_input(13);
                        }
                    }
                }
                Modal::Ask { yes, .. } | Modal::Trial { yes, .. } => {
                    if (498. ..570.).contains(&y)
                        && ((405. ..786.).contains(&x) || (814. ..1195.).contains(&x))
                    {
                        *yes = x >= 814.;
                        self.modal_input(13);
                    }
                }
            }
            return false;
        }
        if (26. ..120.).contains(&y) {
            if (50. ..147.).contains(&x) || (1440. ..1530.).contains(&x) {
                return true;
            }
        } else if (85. ..447.).contains(&x) && (NAV_TOP..NAV_TOP + 4. * PITCH).contains(&y) {
            let tab = TABS[((y - NAV_TOP) / PITCH) as usize];
            self.select(tab);
            self.nav = false;
        } else if (547. ..1513.).contains(&x) && y >= ROW_TOP && (y - ROW_TOP) % PITCH < 72. {
            let i = ((y - ROW_TOP) / PITCH) as usize;
            if let Some(row) = self.rows().get(i) {
                self.nav = false;
                self.row = i;
                if matches!(row.action, Command::Level) {
                    if (916. ..1305.).contains(&x) {
                        self.volume(Some(
                            ((x - 922.) / 378. * 100.).clamp(0., 100.).round() as u8
                        ));
                    } else if (846. ..916.).contains(&x) {
                        self.key(37, false);
                    } else if (1305. ..1375.).contains(&x) {
                        self.key(39, false);
                    }
                } else {
                    self.activate();
                }
            }
        }
        false
    }
}
