//! TV keyboard. Search text and network credentials never share a buffer.
use crate::{
    gfx::Canvas,
    network::{self, Nearby, Security},
};
const LEFT: f32 = 130.;
const WIDTH: f32 = 1340.;
const TOP: f32 = 305.;
const STEP: f32 = 93.;
const HEIGHT: f32 = 81.;
pub struct Secret {
    // Never resize or copy the allocation. Only ASCII is accepted for personal WLAN keys.
    bytes: Box<[u8; 64]>,
    len: usize,
}
impl Default for Secret {
    fn default() -> Self {
        Self {
            bytes: Box::new([0; 64]),
            len: 0,
        }
    }
}
impl Secret {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
    fn erase(&mut self) {
        for byte in self.bytes.iter_mut() {
            unsafe {
                std::ptr::write_volatile(byte, 0);
            }
        }
        self.len = 0;
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.erase();
    }
}
pub enum Entry {
    Search(String),
    Address(String),
    Wifi {
        target: Nearby,
        password: Secret,
        remember: bool,
    },
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Char(char),
    Back,
    Shift,
    Language,
    Symbols,
    Space,
    Left,
    Right,
    Clear,
    Done,
    Save,
}
struct Cap {
    kind: Key,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Cap {
    fn center(&self) -> f32 {
        self.x + self.w / 2.
    }
    fn hit(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}
pub struct Keyboard {
    pub entry: Entry,
    pub done: Option<bool>,
    cursor: usize,
    row: usize,
    col: usize,
    ru: bool,
    symbols: bool,
    upper: bool,
    moved: bool,
    error: String,
    high: Option<u16>,
    intro: f32,
}
impl Keyboard {
    pub fn search() -> Self {
        Self::new(Entry::Search(String::new()))
    }
    pub fn address() -> Self {
        Self::new(Entry::Address(String::new()))
    }
    pub fn wifi(target: Nearby) -> Self {
        Self::new(Entry::Wifi {
            target,
            password: Secret::default(),
            remember: false,
        })
    }
    fn new(entry: Entry) -> Self {
        let ru = matches!(entry, Entry::Search(_));
        Self {
            entry,
            ru,
            done: None,
            cursor: 0,
            row: 1,
            col: 0,
            symbols: false,
            upper: false,
            moved: false,
            error: String::new(),
            high: None,
            intro: 0.,
        }
    }
    pub fn tick(&mut self, dt: f32, motion: bool) -> bool {
        if self.intro >= 1. {
            return false;
        }
        self.intro = if motion {
            (self.intro + dt * 6.).min(1.)
        } else {
            1.
        };
        true
    }
    pub fn animate(&self) -> bool {
        self.intro < 1.
    }
    fn private(&self) -> bool {
        matches!(self.entry, Entry::Wifi { .. })
    }
    fn length(&self) -> usize {
        match &self.entry {
            Entry::Search(s) | Entry::Address(s) => s.chars().count(),
            Entry::Wifi { password, .. } => password.len,
        }
    }
    fn cap(&self) -> usize {
        match &self.entry {
            Entry::Search(_) => 150,
            Entry::Address(_) => 2048,
            Entry::Wifi { target, .. } => {
                if target.protection == Security::Wpa2 {
                    64
                } else {
                    63
                }
            }
        }
    }
    fn insert(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        if self.length() >= self.cap() {
            self.error = "Достигнут предел длины.".into();
            return;
        }
        self.error.clear();
        match &mut self.entry {
            Entry::Search(s) | Entry::Address(s) => {
                let at = s
                    .char_indices()
                    .nth(self.cursor)
                    .map_or(s.len(), |(i, _)| i);
                s.insert(at, ch);
            }
            Entry::Wifi { password: p, .. } => {
                if !ch.is_ascii_graphic() && ch != ' ' {
                    self.error = "Для пароля используй латиницу, цифры и знаки.".to_owned();
                    return;
                }
                p.bytes.copy_within(self.cursor..p.len, self.cursor + 1);
                p.bytes[self.cursor] = ch as u8;
                p.len += 1;
            }
        }
        self.cursor += 1;
    }
    fn delete(&mut self, back: bool) {
        if back && self.cursor == 0 || !back && self.cursor == self.length() {
            return;
        }
        self.cursor -= usize::from(back);
        match &mut self.entry {
            Entry::Search(s) | Entry::Address(s) => {
                if let Some((at, _)) = s.char_indices().nth(self.cursor) {
                    s.remove(at);
                }
            }
            Entry::Wifi { password: p, .. } => {
                p.bytes.copy_within(self.cursor + 1..p.len, self.cursor);
                p.len -= 1;
                unsafe {
                    std::ptr::write_volatile(&mut p.bytes[p.len], 0);
                }
            }
        }
        self.error.clear();
    }
    pub fn text(&mut self, unit: usize) {
        let u = unit as u16;
        if (0xd800..=0xdbff).contains(&u) {
            self.high = Some(u);
            return;
        }
        let ch = if let Some(high) = self.high.take() {
            if (0xdc00..=0xdfff).contains(&u) {
                char::decode_utf16([high, u]).next().and_then(Result::ok)
            } else {
                char::from_u32(unit as u32)
            }
        } else {
            char::from_u32(unit as u32)
        };
        if let Some(ch) = ch.filter(|c| !c.is_control()) {
            self.moved = false;
            self.insert(ch);
        }
    }
    fn line(&self, r: usize) -> Vec<Cap> {
        use Key::*;
        if r == 5 {
            return vec![Cap {
                kind: Save,
                x: LEFT,
                y: 230.,
                w: 440.,
                h: 54.,
            }];
        }
        let letters = if self.symbols {
            ["!@#$%^&*()_+", "[]{}<>\\|~`:;", "=:;,.?/\"'-"]
        } else if self.ru {
            ["йцукенгшщзхъ", "фывапролджэё", "ячсмитьбю."]
        } else {
            ["qwertyuiop-=", "asdfghjkl;'@", "zxcvbnm,./"]
        };
        let mut items = Vec::with_capacity(13);
        if r == 4 {
            if !self.private() {
                items.push((Language, 1.35));
            }
            items.push((Symbols, 1.35));
            items.push((Space, if self.private() { 4.0 } else { 3.25 }));
            items.extend([
                (Left, 1.),
                (Right, 1.),
                (Clear, 1.8),
                (Done, if self.private() { 2.85 } else { 2.25 }),
            ]);
        } else {
            if r == 3 {
                items.push((Shift, 2.));
            }
            let raw = if r == 0 { "1234567890" } else { letters[r - 1] };
            for ch in raw.chars() {
                items.push((
                    Char(if self.upper && !self.symbols {
                        ch.to_uppercase().next().unwrap_or(ch)
                    } else {
                        ch
                    }),
                    1.,
                ));
            }
            if r == 0 {
                items.push((Back, 2.));
            }
        }
        let span = (WIDTH + 11.) / items.iter().map(|item| item.1).sum::<f32>();
        let mut x = LEFT;
        items
            .into_iter()
            .map(|(kind, weight)| {
                let w = span * weight;
                let out = Cap {
                    kind,
                    x,
                    y: TOP + r as f32 * STEP,
                    w: w - 11.,
                    h: HEIGHT,
                };
                x += w;
                out
            })
            .collect()
    }
    fn move_focus(&mut self, k: usize) {
        let row = self.line(self.row);
        let n = row.len();
        self.moved = true;
        if matches!(k, 37 | 39) {
            self.col = (self.col + if k == 37 { n - 1 } else { 1 }) % n;
        } else {
            let pos = row[self.col].center();
            let count = if self.private() { 6 } else { 5 };
            self.row = (self.row + if k == 38 { count - 1 } else { 1 }) % count;
            let next = self.line(self.row);
            self.col = next
                .iter()
                .enumerate()
                .min_by_key(|(_, c)| (c.center() - pos).abs() as u32)
                .map_or(0, |(i, _)| i);
        }
    }
    fn press(&mut self, key: Key) {
        use Key::*;
        // Do not submit a truncated or rejected password until the user edits it.
        if self.private() && key == Done && !self.error.is_empty() {
            return;
        }
        if key == Clear || !self.private() {
            self.error.clear();
        }
        match key {
            Char(ch) => {
                self.insert(ch);
                self.upper = false;
            }
            Space => self.insert(' '),
            Back => self.delete(true),
            Left => self.cursor = self.cursor.saturating_sub(1),
            Right => self.cursor = (self.cursor + 1).min(self.length()),
            Clear => {
                match &mut self.entry {
                    Entry::Search(s) | Entry::Address(s) => s.clear(),
                    Entry::Wifi { password, .. } => password.erase(),
                }
                self.cursor = 0;
            }
            Save => {
                if let Entry::Wifi { remember, .. } = &mut self.entry {
                    *remember = !*remember;
                }
            }
            Shift if self.symbols => self.symbols = false,
            Shift => self.upper = !self.upper,
            Language => {
                if !self.private() {
                    self.ru = !self.ru;
                }
                self.symbols = false;
                self.upper = false;
            }
            Symbols => {
                self.symbols = !self.symbols;
                self.upper = false;
            }
            Done => {
                if let Entry::Address(s) = &self.entry {
                    if let Err(message) = crate::web::destination(s) {
                        self.error = message.into();
                        return;
                    }
                }
                if let Entry::Wifi {
                    target, password, ..
                } = &self.entry
                {
                    if let Err(message) = network::validate(target.protection, password.as_str()) {
                        self.error = message;
                        return;
                    }
                }
                self.done = Some(true);
            }
        }
        self.col = self.col.min(self.line(self.row).len() - 1);
    }
    fn choose(&mut self) {
        let key = self.line(self.row)[self.col].kind;
        self.press(key);
    }
    pub fn key(&mut self, k: usize) {
        match k {
            27 => self.done = Some(false),
            37..=40 => self.move_focus(k),
            13 if self.moved => self.choose(),
            13 => self.press(Key::Done),
            8 => self.delete(true),
            46 => self.delete(false),
            36 => self.cursor = 0,
            35 => self.cursor = self.length(),
            9 if self.private() => self.press(Key::Symbols),
            9 => self.press(Key::Language),
            113 => self.press(Key::Symbols),
            115 if self.private() => self.press(Key::Save),
            _ => {}
        }
    }
    pub fn pad(&mut self, pressed: u16) {
        for (mask, k) in [(0x2000, 27), (1, 38), (2, 40), (4, 37), (8, 39)] {
            if pressed & mask != 0 {
                self.key(k);
                return;
            }
        }
        for (mask, key) in [
            (0x0010, Key::Done),
            (0x4000, Key::Back),
            (0x8000, Key::Space),
            (
                0x100,
                if self.private() {
                    Key::Symbols
                } else {
                    Key::Language
                },
            ),
            (0x200, Key::Shift),
            (0x20, Key::Save),
        ] {
            if pressed & mask != 0 {
                self.press(key);
                return;
            }
        }
        if pressed & 0x1000 != 0 {
            self.choose();
        }
    }
    pub fn click(&mut self, x: f32, y: f32) {
        if y < 125. && (x < 149. || x > 1420.) {
            self.done = Some(false);
            return;
        }
        let y = y - self.offset();
        for r in 0..if self.private() { 6 } else { 5 } {
            if let Some((i, cap)) = self.line(r).iter().enumerate().find(|(_, c)| c.hit(x, y)) {
                self.row = r;
                self.col = i;
                self.moved = false;
                self.press(cap.kind);
                return;
            }
        }
    }
    fn offset(&self) -> f32 {
        20. * (1. - self.intro).powi(3)
    }
}
include!("keyboard_view.rs");
#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod tests;
