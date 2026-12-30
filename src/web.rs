//! A local start screen. Opening the tile makes no request to a remote site.
use crate::gfx::Canvas;

pub const ERROR: &str = "Не удалось открыть сайт. Проверь адрес и подключение.";
const INVALID: &str = "Введи адрес сайта с HTTPS или текст для поиска.";
const WHITE: u32 = 0xfff6f7fb;
const SKY: u32 = 0xfface2ff;
const LIGHT: u32 = 0xffc8cbd1;
const LINKS: [(&str, &str, &str, u32, char); 3] = [
    (
        "Steam",
        "Магазин игр",
        "https://store.steampowered.com/",
        0xff164970,
        '\u{e7fc}',
    ),
    (
        "itch.io",
        "Игры для Windows",
        "https://itch.io/games/platform-windows",
        0xff974253,
        '\u{e719}',
    ),
    (
        "GOG",
        "Каталог игр",
        "https://www.gog.com/",
        0xff60468b,
        '\u{e8f1}',
    ),
];

// Restrict the address box, browser navigations and new windows to HTTPS.
// Never hand a website-supplied protocol or local path to ShellExecute.
pub fn allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if rest.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c,'\\'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    }) {
        return false;
    }
    let hostport = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = if let Some((host, port)) = hostport.split_once(':') {
        if !matches!(port.parse::<u16>(), Ok(1..)) || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        host
    } else {
        hostport
    };
    host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}
pub fn destination(s: &str) -> Result<String, &'static str> {
    let q = s.trim();
    if q.is_empty() || q.len() > 8192 || q.chars().any(char::is_control) {
        return Err(INVALID);
    }
    let host = q.split(['/', '?', '#']).next().unwrap_or_default();
    let explicit = q
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    let address = if explicit {
        format!("https://{}", &q[8..])
    } else if !q.contains(char::is_whitespace) && host.contains('.') && !host.starts_with('.') {
        format!("https://{q}")
    } else {
        if host.contains(':')
            || q.starts_with(['/', '\\'])
            || q.contains('\\')
            || host.contains('@')
        {
            return Err(INVALID);
        }
        let mut out = String::from("https://duckduckgo.com/?q=");
        use std::fmt::Write;
        for byte in q.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                out.push(byte as char);
            } else {
                let _ = write!(&mut out, "%{byte:02X}");
            }
        }
        out
    };
    allowed(&address).then_some(address).ok_or(INVALID)
}
#[derive(Default)]
pub struct Desk {
    pub home: bool,
    pub address: String,
    pub show_downloads: bool,
    pub covered: bool,
    pub active_count: usize,
    selected: usize,
}
#[derive(Debug, PartialEq)]
pub enum Task {
    Address,
    Visit(&'static str),
    Downloads,
    Back,
    None,
}
impl Desk {
    fn choose(&self) -> Task {
        match self.selected {
            0 => Task::Address,
            4 => Task::Downloads,
            i => Task::Visit(LINKS[i - 1].2),
        }
    }
    pub fn key(&mut self, k: usize) -> Task {
        match k {
            27 => return Task::Back,
            89 | 114 => return Task::Address,
            117 => return Task::Downloads,
            13 | 32 => return self.choose(),
            37 if (2..=3).contains(&self.selected) => self.selected -= 1,
            39 if (1..=2).contains(&self.selected) => self.selected += 1,
            38 => self.selected = if self.selected == 4 { 1 } else { 0 },
            40 => self.selected = if self.selected == 0 { 1 } else { 4 },
            9 => self.selected = (self.selected + 1) % 5,
            _ => {}
        }
        Task::None
    }
    pub fn click(&mut self, x: f32, y: f32) -> Task {
        if y < 125. && (x < 148. || x > 1435.) {
            return Task::Back;
        }
        if (158. ..1442.).contains(&x) {
            if (197. ..296.).contains(&y) {
                self.selected = 0;
                return self.choose();
            }
            if (651. ..741.).contains(&y) {
                self.selected = 4;
                return self.choose();
            }
            if (397. ..622.).contains(&y) && (x - 158.) % 436. < 412. {
                self.selected = 1 + ((x - 158.) / 436.) as usize;
                return self.choose();
            }
        }
        Task::None
    }
    pub fn render(&self, c: &Canvas, pad: bool) {
        c.fill(0., 0., 1600., 900., 0xff37383b);
        c.icon('\u{e72b}', 96., 74., 32., WHITE);
        c.label("Браузер", 143., 20., 1230., 97., 51., 5, WHITE, 0);
        c.icon('\u{e711}', 1488., 74., 25., LIGHT);
        c.line(84., 134., 1516., 134., 1., 0x42ffffff);
        let panel = |i, x, y, w, h, color| {
            c.fill(x, y, w, h, color);
            if self.selected == i {
                c.outline(x - 4., y - 4., w + 8., h + 8., 0., 3., WHITE);
            }
        };
        panel(
            0,
            158.,
            197.,
            1284.,
            99.,
            if self.selected == 0 {
                0xff415b76
            } else {
                0xff26272b
            },
        );
        c.icon('\u{e721}', 214., 246., 32., WHITE);
        c.label(
            "Адрес сайта или поисковый запрос",
            269.,
            197.,
            819.,
            99.,
            33.,
            6,
            WHITE,
            0,
        );
        c.label(
            if pad {
                "DuckDuckGo     ·     Y"
            } else {
                "DuckDuckGo     ·     F3"
            },
            1075.,
            197.,
            322.,
            99.,
            24.,
            6,
            SKY,
            2,
        );
        c.label("Магазины игр", 153., 319., 952., 62., 29., 6, WHITE, 0);
        for (i, &(name, caption, _, color, icon)) in LINKS.iter().enumerate() {
            let x = 158. + i as f32 * 436.;
            panel(i + 1, x, 397., 412., 225., color);
            c.icon(icon, x + 63., 458., 49., WHITE);
            c.icon('\u{e72a}', x + 364., 451., 25., 0xaaffffff);
            c.label(name, x + 33., 495., 345., 62., 39., 4, WHITE, 0);
            c.label(caption, x + 36., 554., 345., 47., 24., 6, 0xf5ffffff, 0);
        }
        panel(
            4,
            158.,
            651.,
            1284.,
            90.,
            if self.selected == 4 {
                0xff415b76
            } else {
                0x14ffffff
            },
        );
        c.icon('\u{e896}', 216., 696., 33., SKY);
        c.label("Загрузки", 269., 651., 495., 90., 30., 6, WHITE, 0);
        c.label(
            if pad { "Start" } else { "F6" },
            1140.,
            651.,
            195.,
            90.,
            23.,
            4,
            SKY,
            2,
        );
        c.icon('\u{e76c}', 1391., 696., 23., WHITE);
        c.line(84., 810., 1516., 810., 1., 0x35ffffff);
        c.label(if pad{"A   Выбрать       B   Назад       Левый стик   Курсор       Правый стик   Прокрутка       LB  /  RB   История"}else{"Enter   Выбрать       Esc   Назад       F3   Адрес       F6   Загрузки       F11   Во весь экран"},80.,813.,1440.,70.,23.,6,LIGHT,0);
    }
    pub fn toolbar(&self, c: &Canvas, pad: bool) {
        c.fill(0., 0., 1600., 76., 0xff303135);
        c.icon('\u{e72b}', 52., 38., 27., SKY);
        c.label("Orbit", 80., 0., 90., 76., 27., 4, WHITE, 0);
        c.label(
            if pad { "B" } else { "Esc" },
            164.,
            0.,
            60.,
            76.,
            21.,
            6,
            SKY,
            0,
        );
        c.line(232., 16., 232., 60., 1., 0x50ffffff);
        for (i, ic) in ['\u{e76b}', '\u{e76c}', '\u{e72c}', '\u{e80f}']
            .into_iter()
            .enumerate()
        {
            c.icon(ic, 273. + 68. * i as f32, 38., 24., WHITE);
        }
        c.fill(517., 11., 647., 54., 0xff222428);
        c.icon('\u{e721}', 546., 38., 21., SKY);
        let host = self
            .address
            .strip_prefix("https://")
            .unwrap_or("")
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("");
        c.label(
            if host.is_empty() {
                "Адрес или поиск"
            } else {
                host
            },
            573.,
            9.,
            505.,
            56.,
            24.,
            6,
            WHITE,
            0,
        );
        c.label(
            if pad { "Y" } else { "F3" },
            1090.,
            10.,
            54.,
            55.,
            20.,
            4,
            SKY,
            1,
        );
        c.icon(
            '\u{e896}',
            1214.,
            38.,
            26.,
            if self.active_count > 0 { SKY } else { WHITE },
        );
        c.label("Загрузки", 1242., 0., 117., 76., 23., 6, WHITE, 0);
        c.label(
            if pad { "Start" } else { "F6" },
            1356.,
            0.,
            68.,
            76.,
            20.,
            4,
            SKY,
            1,
        );
        c.line(1440., 16., 1440., 60., 1., 0x50ffffff);
        c.icon('\u{e740}', 1489., 38., 25., WHITE);
        c.label(
            if pad { "X" } else { "F11" },
            1514.,
            0.,
            68.,
            76.,
            20.,
            4,
            SKY,
            1,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_https_or_search() {
        assert_eq!(
            destination(" Itch.io/games ").unwrap(),
            "https://Itch.io/games"
        );
        assert!(destination("игры для ПК & A+B")
            .unwrap()
            .ends_with("%26%20A%2BB"));
        for entry in [
            "",
            "file:///c:/x",
            "data:text/html,hi",
            "javascript:alert(1)",
            "steam://run/42",
            "http://test.example",
            "https://user:p@example.net",
            "https://foo.bar:65536",
            "https://foo.bar\\x",
            "https://foo.bar/%a\nx",
            r"C:\Games\game.exe",
        ] {
            assert!(destination(entry).is_err(), "{entry}");
        }
        for link in LINKS {
            assert!(allowed(link.2));
        }
    }
    #[test]
    fn home_inputs_and_tv_frames() {
        let mut d = Desk::default();
        assert_eq!(d.key(13), Task::Address);
        d.key(40);
        d.key(39);
        assert_eq!(d.key(13), Task::Visit(LINKS[1].2));
        assert_eq!(d.click(700., 550.), Task::Visit(LINKS[1].2));
        assert_eq!(d.click(1140., 673.), Task::Downloads);
        assert_eq!(d.click(591., 509.), Task::None);
        d.key(38);
        let _e = crate::gfx::Engine::init();
        for (w, h) in [(1920, 1080), (1280, 720)] {
            let c = Canvas::for_size(w, h);
            d.render(&c, true);
            if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
                c.save(
                    std::path::PathBuf::from(dir)
                        .join(format!("browser-{w}.png"))
                        .to_str()
                        .unwrap(),
                );
            }
        }
    }
}
