use crate::{
    gfx::{Canvas, Image},
    library::{Game as LibraryGame, GameKind},
    system,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

const WHITE: u32 = 0xffffffff;
const ICE: u32 = 0xff9eeaff;
const DIM: u32 = 0xffc0d0df;
const INK: u32 = 0xff08192c;
const BASE: u32 = 0xff060f1b;
const X: f32 = 85.;
const STEP: f32 = 241.;
const TW: f32 = 224.;
const TY: f32 = 643.;
const TH: f32 = 135.;
const LOGO: &[u8] = include_bytes!("../assets/helios.png");
include!("screen.rs");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    Helios,
    YouTube,
    Steam,
    Video,
    Music,
    Library,
    Search,
    Add,
    Scan,
    Game(usize),
}
use Card::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Home,
    Settings,
    SearchBox,
    Exit,
    Help,
    Remove,
    Playing,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Tab(usize),
    Tool(usize),
    Tile(usize),
    Primary,
    Secondary,
    Choice(usize),
    Prev,
    Next,
    Close,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    None,
    Quit,
    Fullscreen,
    Do(Card),
    Auto,
    Forget,
    Submit,
}
struct Info<'a> {
    title: &'a str,
    desc: &'a str,
    theme: &'a str,
    verb: &'a str,
    icon: char,
    colors: (u32, u32),
}
pub struct Menu {
    pub page: usize,
    pub index: usize,
    pub panel: Panel,
    pub focus: Target,
    pub fullscreen: bool,
    pub autorun: bool,
    pub query: String,
    pub pad: bool,
    pub time: String,
    pub toast: Option<(String, Instant)>,
    pub games: Vec<LibraryGame>,
    pub flight: crate::helios::Helios,
    art: Image,
    covers: HashMap<PathBuf, Option<Image>>,
    pub playing: bool,
}
impl Menu {
    pub fn new() -> Self {
        Self {
            page: 0,
            index: 0,
            panel: Panel::Home,
            focus: Target::Tile(0),
            fullscreen: true,
            autorun: false,
            query: String::new(),
            pad: false,
            time: system::time(),
            toast: None,
            games: vec![],
            flight: crate::helios::Helios::new(),
            art: Image::from_bytes(LOGO),
            covers: HashMap::new(),
            playing: false,
        }
    }
    pub fn library(&mut self, list: Vec<LibraryGame>) {
        self.games = list;
        self.covers.clear();
        if self.page == 1 {
            self.goto(1)
        }
    }
    pub fn notice(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now() + Duration::from_millis(3900)))
    }
    fn info(&self, t: Card) -> Info<'_> {
        let (title, desc, theme, verb, icon, colors) = match t {
            Helios => (
                "HELIOS",
                "Проведи корабль сквозь кольца и набери\nмаксимум очков за 60 секунд.",
                "А Р К А Д А     •     1  И Г Р О К",
                "Играть",
                '\u{e7fc}',
                (0xffee753e, 0xff14354d),
            ),
            YouTube => (
                "YouTube",
                "Открой свои подписки и рекомендации\nили найди ролик по названию.",
                "В И Д Е О     •     О Н Л А Й Н",
                "Открыть",
                '\u{e768}',
                (0xfffe3841, 0xffc40524),
            ),
            Steam => (
                "Steam",
                "Запусти Steam в режиме Big Picture\nдля управления с дивана.",
                "И Г Р Ы     •     С Т И М",
                "Открыть",
                '\u{e7fc}',
                (0xff2081ae, 0xff102650),
            ),
            Video => (
                "Видео",
                "Выбери фильм на диске. Он откроется\nв твоём видеопроигрывателе.",
                "М Е Д И А     •     В И Д Е О",
                "Выбрать",
                '\u{e8b2}',
                (0xffab76ff, 0xff5341ba),
            ),
            Music => (
                "Музыка",
                "Выбери аудиофайл для прослушивания\nв проигрывателе Windows.",
                "М Е Д И А     •     А У Д И О",
                "Выбрать",
                '\u{e8d6}',
                (0xffff9c58, 0xffcf3067),
            ),
            Library => (
                "Все игры",
                "Коллекция установленных игр Steam\nи добавленных вручную приложений.",
                "И Г Р Ы     •     К О Л Л Е К Ц И Я",
                "К играм",
                '\u{e80a}',
                (0xff416888, 0xff1c3851),
            ),
            Search => (
                "Поиск YouTube",
                "Введи название канала или ролика.\nРезультаты откроются в браузере.",
                "В И Д Е О     •     О Н Л А Й Н",
                "Искать",
                '\u{e721}',
                (0xff406887, 0xff142548),
            ),
            Add => (
                "Добавить игру",
                "Выбери файл игры с расширением .exe.\nДобавляй только знакомые программы.",
                "И Г Р Ы     •     С  Д И С К А",
                "Выбрать",
                '\u{e710}',
                (0xff347886, 0xff133448),
            ),
            Scan => (
                "Обновить",
                "Проверь установленные игры Steam\nи обнови список в Orbit.",
                "И Г Р Ы     •     С К А Н И Р О В А Н И Е",
                "Обновить",
                '\u{e72c}',
                (0xff2c475d, 0xff142b42),
            ),
            Game(i) => {
                let g = &self.games[i];
                match g.kind {
                    GameKind::Steam(_) => (
                        g.title.as_str(),
                        "Игра из твоей библиотеки Steam.",
                        "Б И Б Л И О Т Е К А     •     S T E A M",
                        "Играть",
                        '\u{e7fc}',
                        (0xff268fb3, 0xff15314d),
                    ),
                    GameKind::Local(_) => (
                        g.title.as_str(),
                        "Игра на компьютере. Нажми Delete,\nчтобы убрать её из списка.",
                        "Л О К А Л Ь Н А Я   И Г Р А",
                        "Играть",
                        '\u{e7fc}',
                        (0xff32ac93, 0xff005877),
                    ),
                }
            }
        };
        Info {
            title,
            desc,
            theme,
            verb,
            icon,
            colors,
        }
    }
    pub fn cards(&self) -> Vec<Card> {
        match self.page {
            0 => vec![Helios, YouTube, Steam, Video, Music, Library],
            1 => (0..self.games.len())
                .map(Game)
                .chain([Add, Steam, Scan, Helios])
                .collect(),
            _ => vec![YouTube, Search, Video, Music],
        }
    }
    pub fn current(&self) -> Card {
        self.cards()[self.index]
    }
    pub fn goto(&mut self, n: usize) {
        self.page = n % 3;
        self.choose(0)
    }
    pub fn choose(&mut self, i: usize) {
        self.index = i % self.cards().len();
        self.focus = Target::Tile(self.index)
    }
    pub fn close(&mut self) {
        self.panel = Panel::Home;
        self.playing = false;
        self.choose(self.index)
    }
    pub fn open(&mut self, p: Panel) {
        self.panel = p;
        self.toast = None;
        self.focus = Target::Choice(0);
        if p == Panel::SearchBox {
            self.query.clear()
        }
    }
    fn choice_count(&self) -> usize {
        match self.panel {
            Panel::Settings => 5,
            Panel::SearchBox | Panel::Remove | Panel::Exit => 2,
            _ => 1,
        }
    }
    pub fn navigate(&mut self, dx: i32, dy: i32) {
        use Target::*;
        if self.panel != Panel::Home {
            let len = self.choice_count();
            let i = if let Choice(i) = self.focus { i } else { 0 };
            self.focus = Choice((i as i32 + dx + dy).rem_euclid(len as i32) as usize);
            return;
        }
        if dy != 0 {
            self.focus = match self.focus {
                Tile(_) | Prev | Next if dy < 0 => Primary,
                Primary | Secondary if dy < 0 => Tab(self.page),
                Tab(_) | Tool(_) if dy > 0 => Primary,
                _ => Tile(self.index),
            };
            return;
        }
        match self.focus {
            Tab(_) | Tool(_) => {
                let i = match self.focus {
                    Tab(i) => i,
                    _ => {
                        if let Tool(i) = self.focus {
                            i + 3
                        } else {
                            0
                        }
                    }
                };
                let n = (i as i32 + dx).rem_euclid(6) as usize;
                self.focus = if n < 3 { Tab(n) } else { Tool(n - 3) }
            }
            Primary => self.focus = Secondary,
            Secondary => self.focus = Primary,
            _ => self.step(dx),
        }
    }
    pub fn step(&mut self, d: i32) {
        self.choose((self.index as i32 + d).rem_euclid(self.cards().len() as i32) as usize)
    }
    pub fn back(&mut self) {
        if self.panel != Panel::Home {
            self.close()
        } else if self.page != 0 {
            self.goto(0)
        } else {
            self.open(Panel::Exit)
        }
    }
    pub fn remove(&mut self) {
        if let Game(i) = self.current() {
            if matches!(self.games[i].kind, GameKind::Local(_)) {
                self.open(Panel::Remove)
            }
        }
    }
    pub fn activate(&mut self, what: Target) -> Action {
        use Target::*;
        match what {
            Close => self.close(),
            Choice(i) => match (self.panel, i) {
                (Panel::Settings, 0) => return Action::Auto,
                (Panel::Settings, 1) => return Action::Fullscreen,
                (Panel::Settings, 2) => {
                    self.close();
                    self.goto(1);
                    return Action::Do(Scan);
                }
                (Panel::Settings, 3) => self.open(Panel::Help),
                (Panel::Settings, 4) => self.open(Panel::Exit),
                (Panel::SearchBox, 0) => return Action::Submit,
                (Panel::Exit, 1) => return Action::Quit,
                (Panel::Remove, 1) => return Action::Forget,
                _ => self.close(),
            },
            Tab(i) => self.goto(i),
            Tool(i) => self.open([Panel::SearchBox, Panel::Settings, Panel::Exit][i]),
            Prev => self.step(-1),
            Next => self.step(1),
            Primary | Tile(_) => {
                if let Tile(i) = what {
                    self.choose(i)
                }
                match self.current() {
                    Library => self.goto(1),
                    Search => self.open(Panel::SearchBox),
                    Helios => {
                        self.flight = crate::helios::Helios::new();
                        self.open(Panel::Playing);
                        self.playing = true
                    }
                    t => return Action::Do(t),
                }
            }
            Secondary => match self.current() {
                YouTube => self.open(Panel::SearchBox),
                Game(i) if matches!(self.games[i].kind, GameKind::Local(_)) => self.remove(),
                _ => self.open(Panel::Help),
            },
        }
        Action::None
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Target> {
        let within = |a: f32, b: f32, w: f32, h: f32| x >= a && x < a + w && y >= b && y < b + h;
        use Target::*;
        if self.panel != Panel::Home {
            let (_, h) = self.box_size();
            let top = 450. - h / 2.;
            if within(1116., top + 16., 56., 60.) {
                return Some(Close);
            }
            for i in 0..self.choice_count() {
                if within(465., self.row_y(i), 670., 62.) {
                    return Some(Choice(i));
                }
            }
            return None;
        }
        for i in 0..3 {
            if within(307. + 155. * i as f32, 30., 148., 68.) {
                return Some(Tab(i));
            }
            if within(1190. + 64. * i as f32, 30., 58., 66.) {
                return Some(Tool(i));
            }
        }
        if within(X, 444., 215., 66.) {
            return Some(Primary);
        }
        if within(320., 444., 66., 66.) {
            return Some(Secondary);
        }
        for i in 0..6 {
            let j = i + self.index / 6 * 6;
            if j < self.cards().len() && within(X + i as f32 * STEP, TY, TW, TH) {
                return Some(Tile(j));
            }
        }
        if within(1422., 574., 41., 46.) {
            return Some(Prev);
        }
        if within(1474., 574., 41., 46.) {
            return Some(Next);
        }
        None
    }
    fn box_size(&self) -> (f32, f32) {
        (
            760.,
            match self.panel {
                Panel::Settings => 538.,
                Panel::Help => 508.,
                Panel::SearchBox => 422.,
                _ => 375.,
            },
        )
    }
    fn row_y(&self, i: usize) -> f32 {
        let (_, h) = self.box_size();
        450. + h / 2. - 47. - (self.choice_count() - i) as f32 * 74.
    }
    fn dialog(&self, c: &Canvas) {
        let (w, h) = self.box_size();
        let top = 450. - h / 2.;
        let x = 420.;
        c.fill(0., 0., 1600., 900., 0xb1030b16);
        c.round(x, top, w, h, 32., 0xff102338);
        c.outline(x, top, w, h, 32., 1.5, 0x607edafa);
        let title = match self.panel {
            Panel::SearchBox => "Поиск на YouTube",
            Panel::Settings => "Настройки",
            Panel::Exit => "Закрыть Orbit?",
            Panel::Help => "Управление",
            _ => "Убрать игру из списка?",
        };
        c.text(title, 465., top + 26., 643., 68., 38., true, WHITE, 0);
        c.icon('\u{e711}', 1144., top + 57., 23., DIM);
        if self.panel == Panel::SearchBox {
            c.round(465., top + 117., 670., 69., 14., 0xff061420);
            let typed = if self.query.is_empty() {
                "Название ролика или канала".to_string()
            } else {
                self.query
                    .chars()
                    .rev()
                    .take(38)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>()
                    + "│"
            };
            c.text(
                &typed,
                484.,
                top + 116.,
                635.,
                69.,
                26.,
                false,
                if self.query.is_empty() { DIM } else { WHITE },
                0,
            );
            c.outline(465., top + 117., 670., 69., 14., 2., ICE);
        } else if self.panel == Panel::Help {
            for (i, (a, b)) in [
                ("Стрелки или стик", "Выбор плитки"),
                ("Enter   /   A", "Открыть"),
                ("Esc   /   B", "Назад"),
                ("Tab   /   LB и RB", "Смена раздела"),
                ("Y   /   кнопка Y", "YouTube"),
                ("F11   /   кнопка X", "Во весь экран"),
            ]
            .iter()
            .enumerate()
            {
                c.text(
                    a,
                    465.,
                    top + 108. + i as f32 * 43.,
                    300.,
                    42.,
                    23.,
                    true,
                    ICE,
                    0,
                );
                c.text(
                    b,
                    776.,
                    top + 108. + i as f32 * 43.,
                    348.,
                    42.,
                    23.,
                    false,
                    WHITE,
                    0,
                );
            }
        } else if self.panel != Panel::Settings {
            c.text(
                if self.panel == Panel::Exit {
                    "Ты вернёшься на рабочий стол Windows."
                } else {
                    "Файлы игры останутся на диске."
                },
                465.,
                top + 92.,
                680.,
                48.,
                24.,
                false,
                DIM,
                0,
            );
        }
        for i in 0..self.choice_count() {
            let y = self.row_y(i);
            let text = match self.panel {
                Panel::Settings => [
                    "Автозапуск при входе в Windows",
                    "Полный экран",
                    "Обновить список игр",
                    "Управление",
                    "Закрыть Orbit",
                ][i],
                Panel::SearchBox => ["Искать на YouTube", "Отмена"][i],
                Panel::Remove => ["Оставить", "Убрать из библиотеки"][i],
                Panel::Exit => ["Продолжить", "Закрыть Orbit"][i],
                _ => "Назад",
            };
            let on = self.focus == Target::Choice(i);
            c.round(465., y, 670., 62., 14., if on { WHITE } else { 0x17bbdbef });
            c.text(
                text,
                482.,
                y,
                532.,
                60.,
                24.,
                on,
                if on { INK } else { WHITE },
                0,
            );
            if self.panel == Panel::Settings && i < 2 {
                let v = if i == 0 {
                    self.autorun
                } else {
                    self.fullscreen
                };
                c.round(
                    1032.,
                    y + 14.,
                    77.,
                    34.,
                    17.,
                    if v { 0xff217b78 } else { 0xff556575 },
                );
                c.disc(if v { 1092. } else { 1049. }, y + 31., 12., WHITE);
            } else {
                c.icon(
                    '\u{e76c}',
                    1091.,
                    y + 31.,
                    18.,
                    if on { INK } else { WHITE },
                );
            }
        }
    }
}
