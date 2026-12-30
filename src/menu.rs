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
const TEXT: u32 = 0xffdfe0e3;
const DIM: u32 = 0xffc0c2c5;
const BG: u32 = 0xff37383b;
const INK: u32 = 0xff212225;
const SKY: u32 = 0xffa3dfff;
const TOP: f32 = 204.;
const LEFT: f32 = 84.;
const PITCH: f32 = 190.;
const REST: f32 = 174.;
const EXTRA: f32 = 118.;
const BAR: f32 = 58.;
const SHORT_X: f32 = 274.;
const SHORT_Y: f32 = 655.;
const TOOL_X: f32 = 475.;
const TOOL_STEP: f32 = 108.;
const TOOLS: usize = 7;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Card {
    Library,
    YouTube,
    Steam,
    Web,
    Downloads,
    Video,
    Music,
    Add,
    Search,
    Scan,
    Game(usize),
}
use Card::*;
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Panel {
    Home,
    Settings,
    Exit,
    Help,
    Remove,
    Uninstall,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Target {
    Tool(usize),
    Tile(usize),
    Quick(usize),
    Choice(usize),
    Close,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Action {
    None,
    Quit,
    Uninstall { erase: bool },
    Fullscreen,
    Do(Card),
    Site(&'static str),
    Auto,
    System,
    Bluetooth,
    Forget,
    OpenSearch,
    Updates,
    Subscriptions,
    History,
    Motion,
}
#[derive(Clone, Copy)]
enum Quick {
    Find,
    Subs,
    History,
    All,
    New,
    Refresh,
    Big,
    Videos,
    Tracks,
    Detach,
    Keys,
    Media,
    SteamStore,
    Itch,
    Gog,
    Browse,
}
impl Quick {
    fn spec(self) -> (char, &'static str) {
        match self {
            Self::Find => ('\u{e721}', "Найти видео"),
            Self::Subs => ('\u{e8f7}', "Подписки"),
            Self::History => ('\u{e81c}', "История"),
            Self::All => ('\u{e8a9}', "Библиотека"),
            Self::New => ('\u{e710}', "Добавить игру"),
            Self::Refresh => ('\u{e72c}', "Обновить"),
            Self::Big => ('\u{e7fc}', "Steam"),
            Self::Videos => ('\u{e8b2}', "Открыть видео"),
            Self::Tracks => ('\u{e8d6}', "Открыть музыку"),
            Self::Detach => ('\u{e74d}', "Убрать из списка"),
            Self::Keys => ('\u{e765}', "Управление"),
            Self::Media => ('\u{e768}', "Мультимедиа"),
            Self::SteamStore => ('\u{e7fc}', "Магазин Steam"),
            Self::Itch => ('\u{e719}', "itch.io"),
            Self::Gog => ('\u{e719}', "GOG"),
            Self::Browse => ('\u{e774}', "Браузер"),
        }
    }
}
#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Rect {
    fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}
#[derive(Clone, Copy)]
struct Tile {
    index: usize,
    rect: Rect,
    emphasis: f32,
}
fn fade(v: f32) -> f32 {
    let t = v.clamp(0., 1.);
    1. - (1. - t).powi(3)
}
// A moving focus position drives both tile size and placement. Reversing a
// scroll starts at its present visual position, including during key repeat.
#[derive(Clone, Copy)]
struct Motion {
    start: f32,
    cursor: f32,
    goal: f32,
    travel: f32,
    top: f32,
    low: f32,
    content: f32,
    sheet: f32,
    page: f32,
    intro: f32,
    spot: f32,
}
impl Motion {
    fn new(index: usize) -> Self {
        let v = index as f32;
        Self {
            start: v,
            cursor: v,
            goal: v,
            travel: 1.,
            top: 0.,
            low: 0.,
            content: 1.,
            sheet: 1.,
            page: 1.,
            intro: 1.,
            spot: 0.,
        }
    }
    fn focus(&mut self, index: usize, n: usize) {
        let mut v = index as f32;
        if n >= 7 {
            let len = n as f32;
            v += ((self.cursor - v) / len).round() * len;
        }
        self.start = self.cursor;
        self.goal = v;
        self.travel = 0.;
        self.content = 0.;
        if (v - self.start).abs() > 3.5 {
            self.start = v;
            self.cursor = v;
            self.page = 0.;
        }
    }
}
fn approach(x: &mut f32, target: f32, dt: f32) -> bool {
    if *x == target {
        return false;
    }
    *x += (target - *x) * (1. - (-dt * 21.).exp());
    if (*x - target).abs() < 0.006 {
        *x = target
    }
    true
}
fn clock(x: &mut f32, dt: f32) -> bool {
    if *x >= 1. {
        false
    } else {
        *x = (*x + dt).min(1.);
        true
    }
}
pub struct Menu {
    pub page: usize,
    pub index: usize,
    pub panel: Panel,
    pub focus: Target,
    pub fullscreen: bool,
    pub autorun: bool,
    pub installed: bool,
    pub erase: bool,
    pub pad: bool,
    pub time: String,
    pub toast: Option<(String, Instant)>,
    pub games: Vec<LibraryGame>,
    covers: HashMap<PathBuf, Option<Image>>,
    mov: Motion,
    pub motion: bool,
}
impl Menu {
    pub fn new() -> Self {
        Self {
            page: 0,
            index: 1,
            panel: Panel::Home,
            focus: Target::Tile(1),
            fullscreen: true,
            autorun: false,
            installed: false,
            erase: false,
            pad: false,
            time: system::time(),
            toast: None,
            games: vec![],
            covers: HashMap::new(),
            mov: Motion::new(1),
            motion: true,
        }
    }
    pub fn intro(&mut self) {
        if self.motion {
            self.mov.intro = 0.
        }
    }
    pub fn settle(&mut self) {
        self.mov = Motion::new(self.index);
        if let Target::Tool(i) = self.focus {
            self.mov.top = 1.;
            self.mov.spot = i as f32
        }
        if matches!(self.focus, Target::Quick(_)) {
            self.mov.low = 1.
        }
    }
    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.motion {
            self.settle();
            return false;
        }
        let m = &mut self.mov;
        let mut change = false;
        if clock(&mut m.travel, dt / 0.245) {
            let p = m.travel;
            m.cursor = m.start + (m.goal - m.start) * (p * p * (3. - 2. * p));
            if m.travel == 1. {
                m.cursor = self.index as f32;
                m.goal = m.cursor;
                m.start = m.cursor;
            }
            change = true;
        }
        let top = if let Target::Tool(i) = self.focus {
            change |= approach(&mut m.spot, i as f32, dt);
            1.
        } else {
            0.
        };
        change |= approach(&mut m.top, top, dt);
        change |= approach(
            &mut m.low,
            if matches!(self.focus, Target::Quick(_)) {
                1.
            } else {
                0.
            },
            dt,
        );
        change |= clock(&mut m.content, dt / 0.28);
        change |= clock(&mut m.sheet, dt / 0.19);
        change |= clock(&mut m.page, dt / 0.26);
        change |= clock(&mut m.intro, dt / 0.46);
        change
    }
    pub fn animating(&self) -> bool {
        let m = &self.mov;
        let (top, spot) = if let Target::Tool(i) = self.focus {
            (1., i as f32)
        } else {
            (0., m.spot)
        };
        self.motion
            && (m.travel < 1.
                || m.content < 1.
                || m.sheet < 1.
                || m.page < 1.
                || m.intro < 1.
                || m.top != top
                || m.spot != spot
                || m.low
                    != if matches!(self.focus, Target::Quick(_)) {
                        1.
                    } else {
                        0.
                    })
    }
    pub fn library(&mut self, list: Vec<LibraryGame>) {
        let old = self.current();
        let prev_idx = self.index;
        let id = if let Game(i) = old {
            Some(self.games[i].title.clone())
        } else {
            None
        };
        self.games = list;
        self.covers.clear();
        let v = self.cards();
        self.index = v
            .iter()
            .position(|&k| match k {
                Game(i) => id.as_ref() == Some(&self.games[i].title),
                _ => k == old,
            })
            .unwrap_or(0);
        if self.index != prev_idx || self.current() != old {
            if matches!(self.focus, Target::Tile(_) | Target::Quick(_)) {
                self.focus = Target::Tile(self.index);
            }
            self.settle()
        }
    }
    pub fn notice(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now() + Duration::from_millis(3200)))
    }
    pub fn cards(&self) -> Vec<Card> {
        match self.page {
            0 => [Library, YouTube, Steam, Web, Downloads]
                .into_iter()
                .chain((0..self.games.len().min(5)).map(Game))
                .chain([Video, Music, Search, Add])
                .collect(),
            1 => (0..self.games.len())
                .map(Game)
                .chain([Add, Steam, Scan])
                .collect(),
            _ => vec![YouTube, Video, Music, Search, Web, Downloads],
        }
    }
    pub fn current(&self) -> Card {
        self.cards()[self.index]
    }
    fn info(&self, card: Card) -> (&str, &str, &str) {
        match card {
            Library => (
                "Библиотека игр",
                "Открыть",
                "Игры Steam и добавленные вручную",
            ),
            YouTube => ("YouTube", "Запуск", "Видео и прямые трансляции"),
            Steam => ("Steam", "Запуск", "Режим Big Picture"),
            Web => (
                "Браузер",
                "Открыть",
                "Введи адрес сайта или найди игру в интернете",
            ),
            Downloads => (
                "Загрузки",
                "Открыть",
                "Ход загрузки, скачанные игры и установщики",
            ),
            Video => ("Видео", "Открыть", "Фильмы и видео на компьютере"),
            Music => ("Музыка", "Открыть", "Аудиофайлы на компьютере"),
            Search => (
                "Поиск на YouTube",
                "Искать",
                "По названию ролика или канала",
            ),
            Add => (
                "Добавить игры",
                "Выбрать",
                "Выбери папку для поиска игр или отдельный файл .exe",
            ),
            Scan => (
                "Обновить библиотеку",
                "Обновить",
                "Поиск установленных игр Steam",
            ),
            Game(i) => (
                &self.games[i].title,
                "Запуск",
                if matches!(self.games[i].kind, GameKind::Steam(_)) {
                    "Игра Steam"
                } else {
                    "Игра на компьютере"
                },
            ),
        }
    }
    fn quick(&self) -> [Quick; 3] {
        use Quick::*;
        match self.current() {
            YouTube | Search => [Find, Subs, History],
            Steam => [All, New, Refresh],
            Web => [SteamStore, Itch, Gog],
            Downloads => [New, All, Browse],
            Video => [Tracks, Find, Media],
            Music => [Videos, Find, Media],
            Library => [New, Big, Refresh],
            Add => [All, Big, Refresh],
            Scan => [All, Big, New],
            Game(i) if matches!(self.games[i].kind, GameKind::Local(_)) => [All, Detach, Keys],
            Game(_) => [All, Big, New],
        }
    }
    pub fn goto(&mut self, p: usize) {
        self.page = p % 3;
        self.index = if self.page == 0 { 1 } else { 0 };
        self.focus = Target::Tile(self.index);
        self.mov = Motion::new(self.index);
        if self.motion {
            self.mov.page = 0.;
            self.mov.content = 0.;
        }
    }
    pub fn choose(&mut self, k: usize) {
        let n = self.cards().len();
        let k = k % n;
        if k != self.index {
            self.mov.focus(k, n);
        }
        self.index = k;
        self.focus = Target::Tile(k);
        if !self.motion {
            self.settle()
        }
    }
    pub fn close(&mut self) {
        self.panel = Panel::Home;
        self.focus = Target::Tile(self.index);
        self.mov.sheet = 1.
    }
    pub fn open(&mut self, p: Panel) {
        self.panel = p;
        self.toast = None;
        self.focus = Target::Choice(0);
        if self.motion {
            self.mov.sheet = 0.;
        }
        if p == Panel::Uninstall {
            self.erase = false;
        }
    }
    fn count(&self) -> usize {
        match self.panel {
            Panel::Settings => 10,
            Panel::Uninstall if self.installed => 3,
            Panel::Uninstall => 2,
            Panel::Remove | Panel::Exit => 2,
            _ => 1,
        }
    }
    pub fn navigate(&mut self, dx: i32, dy: i32) {
        use Target::*;
        let next = |i: usize, n: usize| ((i as i32 + dx + dy).rem_euclid(n as i32)) as usize;
        if self.panel != Panel::Home {
            self.focus = Choice(next(
                if let Choice(i) = self.focus { i } else { 0 },
                self.count(),
            ));
            return;
        }
        match self.focus {
            Tile(_) if dy < 0 => {
                self.mov.spot = self.page as f32;
                self.focus = Tool(self.page)
            }
            Tile(_) if dy > 0 => self.focus = Quick(0),
            Tile(_) => self.step(dx),
            Tool(i) if dx != 0 => {
                let k = next(i, TOOLS);
                if k.abs_diff(i) > 1 {
                    self.mov.spot = k as f32;
                }
                self.focus = Tool(k);
            }
            Quick(i) if dx != 0 => self.focus = Quick(next(i, 3)),
            Tool(_) if dy > 0 => self.focus = Tile(self.index),
            Quick(_) if dy < 0 => self.focus = Tile(self.index),
            _ => {}
        }
        if !self.motion {
            self.settle()
        }
    }
    pub fn step(&mut self, d: i32) {
        self.choose((self.index as i32 + d).rem_euclid(self.cards().len() as i32) as usize)
    }
    pub fn back(&mut self) {
        if self.panel != Panel::Home || !matches!(self.focus, Target::Tile(_)) {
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
                (Panel::Settings, 2) => return Action::Motion,
                (Panel::Settings, 3) => return Action::System,
                (Panel::Settings, 4) => return Action::Bluetooth,
                (Panel::Settings, 5) => return Action::Updates,
                (Panel::Settings, 6) => {
                    self.close();
                    self.goto(1);
                    return Action::Do(Scan);
                }
                (Panel::Settings, 7) => self.open(Panel::Help),
                (Panel::Settings, 8) => self.open(Panel::Uninstall),
                (Panel::Settings, 9) => self.open(Panel::Exit),
                (Panel::Uninstall, 0) => {
                    self.open(Panel::Settings);
                    self.focus = Choice(8);
                }
                (Panel::Uninstall, 1) if self.installed => {
                    self.erase = !self.erase;
                    self.focus = Choice(1);
                }
                (Panel::Uninstall, 1 | 2) => {
                    return Action::Uninstall {
                        erase: self.erase || !self.installed,
                    }
                }
                (Panel::Exit, 1) => return Action::Quit,
                (Panel::Remove, 1) => return Action::Forget,
                _ => self.close(),
            },
            Tool(i) => match i {
                0..=2 => self.goto(i),
                3 => return Action::OpenSearch,
                4 => self.open(Panel::Help),
                5 => self.open(Panel::Settings),
                _ => self.open(Panel::Exit),
            },
            Tile(i) => {
                if i != self.index || !matches!(self.focus, Target::Tile(_)) {
                    self.choose(i);
                    return Action::None;
                }
                self.choose(i);
                match self.current() {
                    Library => self.goto(1),
                    Search => return Action::OpenSearch,
                    c => return Action::Do(c),
                }
            }
            Quick(i) => match self.quick()[i] {
                self::Quick::Find => return Action::OpenSearch,
                self::Quick::Subs => return Action::Subscriptions,
                self::Quick::History => return Action::History,
                self::Quick::SteamStore => return Action::Site("https://store.steampowered.com/"),
                self::Quick::Itch => return Action::Site("https://itch.io/games/platform-windows"),
                self::Quick::Gog => return Action::Site("https://www.gog.com/"),
                self::Quick::All => self.goto(1),
                self::Quick::Media => self.goto(2),
                self::Quick::Keys => self.open(Panel::Help),
                self::Quick::Detach => self.remove(),
                q => {
                    return Action::Do(match q {
                        self::Quick::New => Add,
                        self::Quick::Refresh => Scan,
                        self::Quick::Big => Steam,
                        self::Quick::Browse => Web,
                        self::Quick::Videos => Video,
                        _ => Music,
                    })
                }
            },
        }
        Action::None
    }
    fn tiles(&self) -> Vec<Tile> {
        let len = self.cards().len();
        let wrap = len >= 7;
        let mut out = vec![];
        let m = self.mov;
        let centre = m.cursor;
        let offset = if wrap {
            centre - 1.
        } else {
            (centre - 1.).max(0.)
        };
        let start = if wrap { centre.floor() as i32 - 2 } else { 0 };
        let stop = if wrap { start + 9 } else { len as i32 };

        let pivot = centre.floor();
        for j in start..stop {
            let index = j.rem_euclid(len as i32) as usize;
            let t = (1. - (j as f32 - centre).abs()).max(0.);
            let extra = if j as f32 > pivot + 0.5 {
                if (j as f32 - pivot) < 1.5 {
                    1. - (centre - pivot)
                } else {
                    1.
                }
            } else {
                0.
            };
            let x = LEFT + (j as f32 - offset) * PITCH + extra * EXTRA;
            let intro = fade((m.intro * 1.4 - 0.048 * (j - start) as f32).clamp(0., 1.));
            let side = REST + t * EXTRA;
            let y = TOP + m.top * 64. - m.low * 20. + (1. - intro) * 85.;
            let rect = Rect {
                x: x + (1. - fade(m.page)) * 58.,
                y,
                w: side,
                h: side + BAR * t,
            };
            if x + side > 72. && x < 1528. {
                out.push(Tile {
                    index,
                    rect,
                    emphasis: t,
                })
            }
        }
        out
    }
    fn shortcut(i: usize) -> Rect {
        Rect {
            x: SHORT_X + 306. * i as f32,
            y: SHORT_Y,
            w: 286.,
            h: 76.,
        }
    }
    fn box_size(&self) -> (f32, f32) {
        (
            800.,
            match self.panel {
                Panel::Settings => 831.,
                Panel::Uninstall => 530.,
                Panel::Help => 540.,
                _ => 370.,
            },
        )
    }
    fn dialog_slide(&self) -> f32 {
        28. * (1. - fade(self.mov.sheet))
    }
    fn dialog_row(&self, i: usize) -> Rect {
        let pitch = if self.panel == Panel::Settings {
            67.
        } else {
            73.
        };
        Rect {
            x: 450.,
            y: 450. + self.box_size().1 * 0.5 - 42. - (self.count() - i) as f32 * pitch
                + self.dialog_slide(),
            w: 700.,
            h: pitch - 11.,
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Target> {
        use Target::*;
        if self.panel != Panel::Home {
            let top = 450. - self.box_size().1 * 0.5 + self.dialog_slide();
            if (1122.0..1189.).contains(&x) && (top + 8.0..top + 77.).contains(&y) {
                return Some(Close);
            }
            for i in 0..self.count() {
                if self.dialog_row(i).has(x, y) {
                    return Some(Choice(i));
                }
            }
            return None;
        }
        if (26.0..163.).contains(&y) {
            for i in 0..TOOLS {
                if (x - TOOL_X - i as f32 * TOOL_STEP).abs() < 51. {
                    return Some(Tool(i));
                }
            }
        }
        for t in self.tiles() {
            if (72.0..1528.).contains(&x) && t.rect.has(x, y) {
                return Some(Tile(t.index));
            }
        }
        for i in 0..3 {
            if self.mov.top < 0.85 && Self::shortcut(i).has(x, y - self.mov.top * 52.) {
                return Some(Quick(i));
            }
        }
        None
    }
}
include!("screen.rs");
