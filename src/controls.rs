//! Console controls for Windows. System writes are confined to explicit actions.
//! Display changes use a temporary mode with a confirmation countdown.
use crate::{
    display::{self, Display, Mode, Preview},
    gfx::Canvas,
    keyboard::Secret,
    network::{self, Nearby, Network, Security},
    power::{self, Power},
    sound::{self, Sound},
};
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Tab {
    Sound,
    Display,
    Network,
    Power,
}
const TABS: [Tab; 4] = [Tab::Sound, Tab::Display, Tab::Network, Tab::Power];
const TIMERS: &[u32] = &[
    0, 60, 120, 300, 600, 900, 1200, 1800, 2700, 3600, 7200, 10800, 14400, 18000,
];
const TIMEOUT: u64 = 15;
const VISIBLE: usize = 6;
#[derive(Clone, Debug)]
enum Command {
    Level,
    Mute,
    Resolution,
    Rate,
    Nearby,
    Connect,
    Disconnect(String),
    Power(usize),
    Refresh,
    None,
}
#[derive(Clone, Debug, PartialEq)]
enum Change {
    Screen(Mode),
    Power(usize, u32),
    Wifi(String, bool),
    Nearby(Nearby),
}
struct Choice {
    title: String,
    change: Change,
}
struct Picker {
    title: String,
    choices: Vec<Choice>,
    index: usize,
}
impl Picker {
    fn nearby(&self) -> bool {
        self.choices
            .first()
            .is_some_and(|c| matches!(c.change, Change::Nearby(_)))
    }
    fn first(&self) -> usize {
        self.index
            .saturating_sub(VISIBLE / 2)
            .min(self.choices.len().saturating_sub(VISIBLE))
    }
}
enum Modal {
    Scanning(Receiver<Result<Vec<Nearby>, String>>),
    Pick(Picker),
    Ask {
        change: Change,
        yes: bool,
    },
    Trial {
        until: Instant,
        seconds: u64,
        yes: bool,
    },
}
struct Row {
    title: &'static str,
    value: String,
    action: Command,
}
impl Row {
    fn new(title: &'static str, value: impl Into<String>, action: Command) -> Self {
        Self {
            title,
            value: value.into(),
            action,
        }
    }
}
fn timer_label(v: u32) -> String {
    match v {
        0 => "Никогда".to_owned(),
        _ if v.is_multiple_of(3600) => format!("{} ч", v / 3600),
        _ if v.is_multiple_of(60) => format!("{} мин", v / 60),
        _ => format!("{v} с"),
    }
}
fn lid_label(v: u32) -> String {
    match v {
        0 => "Ничего не делать",
        1 => "Сон",
        2 => "Гибернация",
        3 => "Завершение работы",
        _ => "Другой режим",
    }
    .into()
}
fn power_label(i: usize, v: u32) -> String {
    if i == 2 {
        lid_label(v)
    } else {
        timer_label(v)
    }
}
fn size(m: Mode) -> String {
    format!("{} × {}", m.w, m.h)
}
fn rate(m: Mode) -> String {
    format!("{} Гц", m.hz)
}
fn mode_choices(d: &Display, resolution: bool) -> Vec<Choice> {
    let now = d.current;
    let mut modes = d.modes.clone();
    modes.push(now);
    if resolution {
        modes.sort_by_key(|m| (m.w as u64 * m.h as u64, m.w, m.h, m.hz.abs_diff(now.hz)));
        modes.dedup_by_key(|m| (m.w, m.h));
    } else {
        modes.retain(|m| m.w == now.w && m.h == now.h);
        modes.sort_by_key(|m| m.hz);
        modes.dedup();
    }
    modes
        .into_iter()
        .map(|m| Choice {
            title: if resolution { size(m) } else { rate(m) },
            change: Change::Screen(m),
        })
        .collect()
}
fn wrap(index: usize, n: usize, delta: i32) -> usize {
    (index as i32 + delta).rem_euclid(n.max(1) as i32) as usize
}
type NetTask = Receiver<(Network, Option<String>)>;
enum NetAction {
    Read,
    Profile(String, bool),
    Join(Nearby, Secret, bool),
}
impl NetAction {
    fn run(self) -> Option<String> {
        match self {
            Self::Read => None,
            Self::Profile(name, connect) => {
                let status = if connect {
                    network::connect(&name)
                } else {
                    network::disconnect(&name)
                };
                Some(match status {
                    Err(e) => e,
                    Ok(()) => {
                        std::thread::sleep(Duration::from_millis(900));
                        if connect {
                            "Запрос на подключение отправлен."
                        } else {
                            "Запрос на отключение отправлен."
                        }
                        .to_owned()
                    }
                })
            }
            Self::Join(n, password, remember) => {
                let result = network::join(&n, password.as_str(), remember);
                drop(password);
                Some(result.unwrap_or_else(|e| e))
            }
        }
    }
}
pub struct Controls {
    hwnd: isize,
    tab: Tab,
    nav: bool,
    row: usize,
    audio: Option<Sound>,
    screen: Option<Display>,
    power: Power,
    net: Network,
    task: Option<NetTask>,
    changing_network: bool,
    wifi_picker: Option<Picker>,
    pending_wifi: Option<Nearby>,
    follow_up: Option<Instant>,
    modal: Option<Modal>,
    preview: Option<Preview>,
    note: Option<(String, Instant)>,
    refreshed: Instant,
    enter: f32,
    pub refit: bool,
}
impl Controls {
    fn blank(hwnd: isize) -> Self {
        Self {
            hwnd,
            tab: Tab::Sound,
            nav: true,
            row: 0,
            audio: None,
            screen: None,
            power: Power::default(),
            net: Network::default(),
            task: None,
            changing_network: false,
            wifi_picker: None,
            pending_wifi: None,
            follow_up: None,
            modal: None,
            preview: None,
            note: None,
            refreshed: Instant::now(),
            enter: 0.,
            refit: false,
        }
    }
    pub fn open(hwnd: isize) -> Self {
        let mut s = Self::blank(hwnd);
        s.refresh();
        s
    }
    fn note(&mut self, s: impl Into<String>) {
        self.note = Some((s.into(), Instant::now() + Duration::from_secs(6)));
    }
    fn refresh(&mut self) {
        self.refreshed = Instant::now();
        match self.tab {
            Tab::Sound => self.audio = sound::read(),
            Tab::Power => self.power = power::read(),
            Tab::Network => {
                if self.task.is_none() {
                    self.net_query(NetAction::Read)
                }
            }
            Tab::Display => match display::read(self.hwnd) {
                Ok(d) => self.screen = Some(d),
                Err(e) => {
                    self.screen = None;
                    self.note(e)
                }
            },
        }
        self.row = self.row.min(self.rows().len().saturating_sub(1));
    }
    fn net_query(&mut self, request: NetAction) {
        if self.changing_network {
            self.note("Дождись завершения подключения.");
            return;
        }
        // An in-progress status read may be superseded by an explicit action.
        // A connection attempt must never be superseded by a second one.
        self.changing_network = !matches!(request, NetAction::Read);
        self.follow_up = None;
        let (send, recv) = mpsc::channel();
        self.task = Some(recv);
        if std::thread::Builder::new()
            .name("orbit-wifi".into())
            .spawn(move || {
                let message = request.run();
                let _ = send.send((network::read(), message));
            })
            .is_err()
        {
            self.task = None;
            self.changing_network = false;
            self.note("Не удалось выполнить команду Wi-Fi.");
        }
    }
    fn scan_wifi(&mut self) {
        if self.changing_network {
            self.note("Дождись завершения подключения.");
            return;
        }
        self.note = None;
        let (tx, rx) = mpsc::channel();
        self.modal = Some(Modal::Scanning(rx));
        // Scanning only happens here, never on visiting the Network page.
        if std::thread::Builder::new()
            .name("orbit-nearby".into())
            .spawn(move || {
                let _ = tx.send(network::nearby());
            })
            .is_err()
        {
            self.modal = None;
            self.note("Не удалось начать поиск Wi-Fi.");
        }
    }
    fn poll_scan(&mut self) -> bool {
        let Some(Modal::Scanning(rx)) = &self.modal else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Поиск Wi-Fi прерван. Повтори поиск.".into())
            }
        };
        self.modal = None;
        match result {
            Err(e) => self.note(e),
            Ok(list) if list.is_empty() => {
                self.note("Сетей поблизости нет. Проверь, включён ли Wi-Fi, и повтори поиск.")
            }
            Ok(list) => {
                let choices = list
                    .into_iter()
                    .map(|n| Choice {
                        title: n.name.clone(),
                        change: Change::Nearby(n),
                    })
                    .collect();
                self.pick("Доступные сети Wi-Fi", choices, None);
            }
        }
        true
    }
    fn connected_to(&self, n: &Nearby) -> bool {
        self.net.connected.as_deref() == Some(n.saved.as_deref().unwrap_or(&n.name))
    }
    fn choose_nearby(&mut self, picker: Picker, n: Nearby) {
        if self.connected_to(&n) || (n.saved.is_none() && n.protection == Security::Unsupported) {
            self.modal = Some(Modal::Pick(picker));
            return;
        }
        self.wifi_picker = Some(picker);
        if let Some(ref saved) = n.saved {
            self.selected(Change::Wifi(saved.clone(), true));
        } else if n.protection == Security::Open {
            self.modal = Some(Modal::Ask {
                change: Change::Nearby(n),
                yes: false,
            });
        } else {
            self.pending_wifi = Some(n);
        }
    }
    pub fn take_wifi(&mut self) -> Option<Nearby> {
        self.pending_wifi.take()
    }
    pub fn wifi_cancel(&mut self) {
        self.pending_wifi = None;
        if let Some(p) = self.wifi_picker.take() {
            self.modal = Some(Modal::Pick(p));
        }
    }
    pub fn wifi_input(&mut self, n: Nearby, password: Secret, remember: bool) {
        self.pending_wifi = None;
        self.wifi_picker = None;
        self.note = None;
        self.net_query(NetAction::Join(n, password, remember));
    }
    fn select(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.row = 0;
            self.enter = 0.;
            self.note = None;
            self.refresh();
        }
    }
    fn power_value(&self, i: usize) -> Option<u32> {
        match i {
            0 => self.power.screen,
            1 => self.power.sleep,
            _ => self.power.lid,
        }
    }
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        match self.tab {
            Tab::Sound => {
                if let Some(a) = &self.audio {
                    rows.push(Row::new(
                        "Громкость",
                        format!("{} %", a.volume),
                        Command::Level,
                    ));
                    rows.push(Row::new(
                        "Без звука",
                        if a.muted { "Вкл." } else { "Выкл." },
                        Command::Mute,
                    ));
                }
            }
            Tab::Display => {
                if let Some(d) = &self.screen {
                    rows.push(Row::new("Разрешение", size(d.current), Command::Resolution));
                    rows.push(Row::new(
                        "Частота обновления",
                        rate(d.current),
                        Command::Rate,
                    ));
                }
            }
            Tab::Network => {
                rows.push(Row::new("Доступные сети Wi-Fi", "Найти", Command::Nearby));
                if !self.net.profiles.is_empty() {
                    rows.push(Row::new(
                        "Сохранённые сети Wi-Fi",
                        self.net.profiles.len().to_string(),
                        Command::Connect,
                    ));
                }
                if let Some(name) = &self.net.connected {
                    rows.push(Row::new(
                        "Отключить Wi-Fi от сети",
                        name,
                        Command::Disconnect(name.clone()),
                    ));
                }
            }
            Tab::Power => {
                for (i, label) in ["Выключать экран", "Переходить в сон", "При закрытии крышки"]
                    .iter()
                    .enumerate()
                {
                    rows.push(if let Some(v) = self.power_value(i) {
                        Row::new(label, power_label(i, v), Command::Power(i))
                    } else {
                        Row::new(label, "Недоступно", Command::None)
                    });
                }
            }
        }
        rows.push(Row::new(
            if self.tab == Tab::Network && self.task.is_some() {
                "Проверяю сеть…"
            } else {
                "Обновить"
            },
            "",
            Command::Refresh,
        ));
        rows
    }
    fn volume(&mut self, n: Option<u8>) {
        if let Some(a) = &self.audio {
            match sound::change(a, n) {
                Ok(s) => {
                    self.audio = Some(s);
                    self.note = None;
                }
                Err(e) => {
                    self.refresh();
                    self.note(e);
                }
            }
        }
    }
    fn pick(&mut self, title: &str, choices: Vec<Choice>, selected: Option<Change>) {
        if choices.is_empty() {
            self.note("Нет доступных вариантов.");
            return;
        }
        let index = choices
            .iter()
            .position(|c| Some(&c.change) == selected.as_ref())
            .unwrap_or(0);
        self.modal = Some(Modal::Pick(Picker {
            title: title.to_owned(),
            choices,
            index,
        }));
    }
    fn activate(&mut self) {
        let Some(Row { title, action, .. }) = self.rows().into_iter().nth(self.row) else {
            return;
        };
        self.note = None;
        match action {
            Command::Refresh => self.refresh(),
            Command::Level => self.note("Регулируй громкость кнопками ← и →."),
            Command::Mute => self.volume(None),
            Command::Resolution | Command::Rate => {
                if let Some(d) = &self.screen {
                    let choices = mode_choices(d, matches!(action, Command::Resolution));
                    self.pick(title, choices, Some(Change::Screen(d.current)));
                }
            }
            Command::Power(i) => {
                let values = if i == 2 { &[0u32, 1][..] } else { TIMERS };
                let choices = values
                    .iter()
                    .map(|&v| Choice {
                        title: power_label(i, v),
                        change: Change::Power(i, v),
                    })
                    .collect();
                self.pick(
                    title,
                    choices,
                    self.power_value(i).map(|v| Change::Power(i, v)),
                );
            }
            Command::Nearby => self.scan_wifi(),
            Command::Connect | Command::Disconnect(_) if self.changing_network => {
                self.note("Дождись завершения подключения.")
            }
            Command::Connect => {
                let choices = self
                    .net
                    .profiles
                    .iter()
                    .map(|name| Choice {
                        title: name.clone(),
                        change: Change::Wifi(name.clone(), true),
                    })
                    .collect();
                self.pick(
                    title,
                    choices,
                    self.net.connected.clone().map(|s| Change::Wifi(s, true)),
                );
            }
            Command::Disconnect(name) => {
                self.modal = Some(Modal::Ask {
                    change: Change::Wifi(name, false),
                    yes: false,
                })
            }
            Command::None => self.note("На этом компьютере параметр недоступен."),
        }
    }
    fn selected(&mut self, change: Change) {
        match change {
            Change::Screen(mode) => {
                let Some(d) = self.screen.as_ref() else {
                    return;
                };
                if d.current == mode {
                    return;
                }
                match display::preview(d, mode) {
                    Ok(p) => {
                        self.preview = Some(p);
                        self.refit = true;
                        self.modal = Some(Modal::Trial {
                            until: Instant::now() + Duration::from_secs(TIMEOUT),
                            seconds: TIMEOUT,
                            yes: false,
                        });
                    }
                    Err(e) => {
                        self.refresh();
                        self.note(e);
                    }
                }
            }
            Change::Power(i, v) if self.power_value(i) == Some(v) => {}
            Change::Wifi(ref name, true) if self.net.connected.as_ref() == Some(name) => {
                self.note("Эта сеть уже подключена.")
            }
            other => {
                self.modal = Some(Modal::Ask {
                    change: other,
                    yes: false,
                })
            }
        }
    }
    fn accept(&mut self, change: Change) {
        match change {
            Change::Power(i, v) => {
                let r = power::set(i, v);
                self.refresh();
                self.note(match r {
                    Ok(()) if self.power_value(i) == Some(v) => "Параметр питания сохранён.".into(),
                    Ok(()) => "Система не подтвердила новое значение.".into(),
                    Err(e) => e,
                });
            }
            Change::Wifi(name, connect) => {
                self.wifi_picker = None;
                self.net_query(NetAction::Profile(name, connect))
            }
            Change::Nearby(n) if n.protection == Security::Open && n.saved.is_none() => {
                self.wifi_input(n, Secret::default(), false);
            }
            Change::Nearby(_) => self.wifi_cancel(),
            Change::Screen(_) => {}
        }
    }
    fn finish_trial(&mut self, keep: bool) {
        self.modal = None;
        if let Some(mut p) = self.preview.take() {
            let r = if keep { p.confirm() } else { p.revert() };
            drop(p);
            self.refit = true;
            self.refresh();
            self.note(match r {
                Ok(()) if keep => "Параметры экрана сохранены.".into(),
                Ok(()) => "Прежний режим восстановлен.".into(),
                Err(e) => e,
            });
        }
    }
    fn modal_input(&mut self, k: usize) {
        let Some(mut m) = self.modal.take() else {
            return;
        };
        if matches!(k, 27 | 8) {
            if matches!(m, Modal::Trial { .. }) {
                self.finish_trial(false);
            } else {
                self.wifi_cancel();
            }
            return;
        }
        let accept = matches!(k, 13 | 32);
        if let Modal::Pick(p) = m {
            if matches!(k, 116 | 122) && p.nearby() {
                return self.scan_wifi();
            }
            if accept {
                let change = p.choices[p.index].change.clone();
                return match change {
                    Change::Nearby(n) => self.choose_nearby(p, n),
                    other => self.selected(other),
                };
            }
            m = Modal::Pick(p);
        }
        match &mut m {
            Modal::Scanning(_) => {}
            Modal::Pick(p) => {
                let n = p.choices.len();
                match k {
                    38 | 40 => p.index = wrap(p.index, n, if k == 38 { -1 } else { 1 }),
                    33 => p.index = p.index.saturating_sub(VISIBLE),
                    34 => p.index = (p.index + VISIBLE).min(n - 1),
                    36 => p.index = 0,
                    35 => p.index = n - 1,
                    _ => {}
                }
            }
            Modal::Ask { change, yes } if accept => {
                if *yes {
                    self.accept(change.clone());
                } else {
                    self.wifi_cancel();
                }
                return;
            }
            Modal::Trial { yes, until, .. } if accept => {
                return self.finish_trial(*yes && Instant::now() < *until)
            }
            Modal::Ask { yes, .. } | Modal::Trial { yes, .. } => match k {
                37 | 38 => *yes = false,
                39 | 40 => *yes = true,
                9 => *yes = !*yes,
                _ => {}
            },
        }
        self.modal = Some(m);
    }
    pub fn key(&mut self, k: usize, shift: bool) -> bool {
        if self.modal.is_some() {
            self.modal_input(k);
            return false;
        }
        match k {
            27 | 8 if self.nav => return true,
            27 | 8 => self.nav = true,
            33 | 34 | 9 => {
                let d = if k == 33 || k == 9 && shift { -1 } else { 1 };
                self.select(TABS[wrap(self.tab as usize, 4, d)]);
            }
            116 => self.refresh(),
            38 | 40 if self.nav => {
                self.select(TABS[wrap(self.tab as usize, 4, if k == 38 { -1 } else { 1 })])
            }
            38 | 40 => self.row = wrap(self.row, self.rows().len(), if k == 38 { -1 } else { 1 }),
            13 | 32 | 39 if self.nav => self.nav = false,
            13 | 32 => self.activate(),
            37 | 39
                if !self.nav && self.tab == Tab::Sound && self.row == 0 && self.audio.is_some() =>
            {
                if let Some(a) = &self.audio {
                    let level = if k == 37 {
                        a.volume.saturating_sub(2)
                    } else {
                        (a.volume + 2).min(100)
                    };
                    self.volume(Some(level));
                }
            }
            37 => self.nav = true,
            39 if self.tab != Tab::Sound => self.activate(),
            _ => {}
        }
        false
    }
    pub fn tick(&mut self, dt: f32, motion: bool, active: bool) -> bool {
        let mut dirty = self.poll_scan();
        let now = Instant::now();
        if self.enter < 1. {
            self.enter = if motion {
                (self.enter + dt * 5.).min(1.)
            } else {
                1.
            };
            dirty = true;
        }
        if let Some(Modal::Trial { until, seconds, .. }) = &mut self.modal {
            if !active || now >= *until {
                self.finish_trial(false);
                return true;
            }
            let left = until.saturating_duration_since(now).as_secs() + 1;
            if *seconds != left {
                *seconds = left;
                dirty = true;
            }
        }
        if self.note.as_ref().is_some_and(|(_, t)| *t <= now) {
            self.note = None;
            dirty = true;
        }
        if let Some(rx) = self.task.as_ref() {
            match rx.try_recv() {
                Ok((n, note)) => {
                    self.task = None;
                    self.changing_network = false;
                    self.net = n;
                    if self.tab == Tab::Network {
                        if let Some(message) = note {
                            self.note(message);
                            self.follow_up = Some(now + Duration::from_secs(4));
                        }
                        self.row = self.row.min(self.rows().len() - 1);
                        dirty = true;
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.task = None;
                    self.changing_network = false;
                    if self.tab == Tab::Network {
                        self.note("Не удалось обновить сеть.");
                        dirty = true;
                    }
                }
                _ => {}
            }
        }
        if active && self.modal.is_none() && self.wifi_picker.is_none() {
            if self.tab == Tab::Network
                && self.follow_up.is_some_and(|t| t <= now)
                && self.task.is_none()
            {
                self.net_query(NetAction::Read);
                dirty = true;
            }
            if self.tab == Tab::Sound && self.refreshed.elapsed() >= Duration::from_millis(1200) {
                let previous = self.audio.clone();
                self.refresh();
                dirty |= previous != self.audio;
            }
        }
        dirty
    }
    pub fn animate(&self) -> bool {
        self.enter < 1.
    }
}
include!("controls_view.rs");
#[cfg(test)]
#[path = "controls_tests.rs"]
mod tests;
