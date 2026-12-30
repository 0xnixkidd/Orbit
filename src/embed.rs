//! A single child WebView2 in the existing Orbit window. The STA message loop owns
//! its lifetime. Callbacks queue work, including close, instead of re-entering it.
use crate::gfx::Canvas;
use ::windows::{
    core::{Interface, Result as WinResult, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::Foundation::{HWND, RECT},
};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};

const RUNTIME: &str = "Для просмотра установи или обнови Microsoft Edge WebView2 Runtime.";
const MEDIA: &str = "Не удалось открыть файл. Проверь диск и выбери файл ещё раз.";
const NETWORK: &str = "Не удалось загрузить YouTube. Проверь соединение и попробуй ещё раз.";
const BAR: f32 = 76.;
const WHITE: u32 = 0xffffffff;
const SKY: u32 = 0xffa3dfff;

#[derive(Clone)]
pub enum Page {
    Site(String),
    Media(PathBuf, bool),
}
impl Page {
    fn title(&self) -> &'static str {
        match self {
            Self::Site(_) => "YouTube",
            Self::Media(_, true) => "Музыка",
            Self::Media(_, false) => "Видео",
        }
    }
    fn online(&self) -> bool {
        matches!(self, Self::Site(_))
    }
    fn url(&self, dir: &Path) -> Option<String> {
        match self {
            Self::Site(url) => allowed_site(url).then(|| url.clone()),
            Self::Media(p, music) => {
                if !crate::discovery::media_allowed(p, *music) {
                    return None;
                }
                let player = dir.join("player.html");
                std::fs::write(&player, include_bytes!("player.html")).ok()?;
                let kind = if *music { "audio" } else { "video" };
                Some(format!(
                    "{}#{kind}={}",
                    file_url(&player)?,
                    escape(&file_url(p)?, false)
                ))
            }
        }
    }
}
fn escape(text: &str, path: bool) -> String {
    let mut s = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) || (path && b"/:".contains(&b)) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"))
        }
    }
    s
}
fn file_url(p: &Path) -> Option<String> {
    let p = p.to_str()?.replace('\\', "/");
    if !p.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) || p.get(1..3) != Some(":/") {
        return None;
    }
    Some(format!("file:///{}", escape(&p, true)))
}
fn allowed_site(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '#', '?']).next().unwrap_or("");
    matches!(
        host,
        "youtube.com"
            | "www.youtube.com"
            | "m.youtube.com"
            | "music.youtube.com"
            | "accounts.google.com"
            | "consent.youtube.com"
            | "consent.google.com"
            | "accounts.youtube.com"
            | "youtu.be"
    )
}
enum Event {
    Ready(Child),
    Failed(&'static str),
    ConnectionLost,
    Loaded,
    Full(bool),
    Key(usize),
    Navigate(String),
}
struct Child(ICoreWebView2Controller);
impl Drop for Child {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}
struct View {
    child: Child,
    web: ICoreWebView2,
}
pub struct Viewer {
    hwnd: isize,
    retry_at: Option<Instant>,
    retried: bool,
    page: Page,
    url: String,
    tx: Rc<Sender<Event>>,
    rx: Receiver<Event>,
    view: Option<View>,
    error: Option<&'static str>,
    opened: Instant,
    loaded: bool,
    wide: bool,
    video_full: bool,
    at_edge: Option<Instant>,
    pub close: bool,
}
impl Viewer {
    #[cfg(test)]
    pub fn probe(&self, script: &str) -> Option<Receiver<String>> {
        let v = self.view.as_ref().filter(|_| self.loaded)?;
        let (tx, rx) = channel();
        let cb = ExecuteScriptCompletedHandler::create(Box::new(move |status, value| {
            status?;
            let _ = tx.send(value);
            Ok(())
        }));
        unsafe {
            v.web.ExecuteScript(&HSTRING::from(script), &cb).ok()?;
        }
        Some(rx)
    }
    #[cfg(test)]
    pub fn failure(&self) -> Option<&str> {
        self.error
    }
    pub fn open(hwnd: isize, page: Page) -> Self {
        #[cfg(not(test))]
        let dir = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("OrbitTV"));
        #[cfg(test)]
        let dir = Some(
            std::env::current_dir()
                .unwrap()
                .join(format!("target/test-webview-{}", std::process::id())),
        );
        let (tx, rx) = channel();
        let mut this = Self {
            hwnd,
            retry_at: None,
            retried: false,
            page,
            tx: Rc::new(tx),
            rx,
            view: None,
            error: None,
            opened: Instant::now(),
            loaded: false,
            wide: false,
            video_full: false,
            at_edge: None,
            close: false,
            url: String::new(),
        };
        let Some(dir) = dir.filter(|d| std::fs::create_dir_all(d).is_ok()) else {
            this.error = Some("Не удалось открыть папку настроек Orbit.");
            return this;
        };
        let Some(url) = this.page.url(&dir) else {
            this.error = Some(MEDIA);
            return this;
        };
        this.url = url;
        let profile = dir.join(if this.page.online() { "Web" } else { "Player" });
        if unsafe { this.start(hwnd, &profile) }.is_err() {
            this.error = Some(RUNTIME);
        }
        this
    }
    unsafe fn start(&self, hwnd: isize, profile: &Path) -> WinResult<()> {
        let weak = Rc::downgrade(&self.tx);
        let handler =
            CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
                let Some(queue) = weak.upgrade() else {
                    return Ok(());
                };
                let Some(env) = env.filter(|_| status.is_ok()) else {
                    let _ = queue.send(Event::Failed(RUNTIME));
                    return Ok(());
                };
                let created = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                    move |status, control| {
                        let child = control.map(Child);
                        if let Some(tx) = weak.upgrade() {
                            let ev = match child {
                                Some(c) if status.is_ok() => Event::Ready(c),
                                _ => Event::Failed(RUNTIME),
                            };
                            let _ = tx.send(ev);
                        }
                        Ok(())
                    },
                ));
                if env
                    .CreateCoreWebView2Controller(HWND(hwnd as *mut _), &created)
                    .is_err()
                {
                    let _ = queue.send(Event::Failed(RUNTIME));
                }
                Ok(())
            }));
        let opts = CoreWebView2EnvironmentOptions::default();
        if self.page.online() {
            // HTTPS with HTTP/1.1 consistently loaded the YouTube front page on
            // the target connection where HTTP/2 repeatedly aborted (status 9).
            opts.set_additional_browser_arguments("--disable-quic --disable-http2".into());
        } else {
            opts.set_additional_browser_arguments(
                "--autoplay-policy=no-user-gesture-required".into(),
            );
        }
        let opts: ICoreWebView2EnvironmentOptions = opts.into();
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(profile.as_os_str()),
            &opts,
            &handler,
        )
    }
    unsafe fn connect(&mut self, child: Child) -> WinResult<()> {
        let ctl = &child.0;
        ctl.SetIsVisible(false)?;
        if let Ok(c) = ctl.cast::<ICoreWebView2Controller2>() {
            c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: 55,
                G: 56,
                B: 59,
            })?;
        }
        if let Ok(c) = ctl.cast::<ICoreWebView2Controller4>() {
            c.SetAllowExternalDrop(false)?;
        }
        let web = ctl.CoreWebView2()?;
        let prefs = web.Settings()?;
        prefs.SetAreDevToolsEnabled(false)?;
        prefs.SetAreDefaultContextMenusEnabled(false)?;
        prefs.SetAreDefaultScriptDialogsEnabled(false)?;
        prefs.SetIsStatusBarEnabled(false)?;
        prefs.SetIsZoomControlEnabled(false)?;
        prefs.SetIsBuiltInErrorPageEnabled(false)?;
        prefs.SetIsWebMessageEnabled(false)?;
        prefs.SetAreHostObjectsAllowed(false)?;
        prefs
            .cast::<ICoreWebView2Settings3>()?
            .SetAreBrowserAcceleratorKeysEnabled(false)?;
        let p = prefs.cast::<ICoreWebView2Settings4>()?;
        p.SetIsPasswordAutosaveEnabled(false)?;
        p.SetIsGeneralAutofillEnabled(false)?;
        if let Ok(v) = web.cast::<ICoreWebView2_13>() {
            let _ = v
                .Profile()?
                .SetPreferredColorScheme(COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK);
        }
        let mut token = 0;
        let site = self.page.online();
        let local = self.url.clone();
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut ptr = PWSTR::null();
                    a.Uri(&mut ptr)?;
                    let url = CoTaskMemPWSTR::from(ptr).to_string();
                    if !(if site {
                        allowed_site(&url)
                    } else {
                        url == local
                    }) {
                        a.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let tx = self.tx.as_ref().clone();
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    a.SetHandled(true)?;
                    if site {
                        let mut ptr = PWSTR::null();
                        a.Uri(&mut ptr)?;
                        let url = CoTaskMemPWSTR::from(ptr).to_string();
                        if allowed_site(&url) {
                            let _ = tx.send(Event::Navigate(url));
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    a.SetCancel(true)?;
                    a.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        if let Ok(v) = web.cast::<ICoreWebView2_18>() {
            v.add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                    if let Some(a) = args {
                        a.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        let tx = self.tx.as_ref().clone();
        web.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |web, _| {
                if let Some(web) = web {
                    let mut full = BOOL::default();
                    web.ContainsFullScreenElement(&mut full)?;
                    let _ = tx.send(Event::Full(full.as_bool()));
                }
                Ok(())
            })),
            &mut token,
        )?;
        let tx = self.tx.as_ref().clone();
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut success = BOOL::default();
                    a.IsSuccess(&mut success)?;
                    if success.as_bool() {
                        let _ = tx.send(Event::Loaded);
                    } else {
                        let mut code = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                        a.WebErrorStatus(&mut code)?;
                        #[cfg(test)]
                        eprintln!("WebView2 navigation status = {}", code.0);
                        if site && (6..=13).contains(&code.0) {
                            let _ = tx.send(Event::ConnectionLost);
                        } else if code != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                            let _ = tx.send(Event::Failed(if site { NETWORK } else { MEDIA }));
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let tx = self.tx.as_ref().clone();
        ctl.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut key = 0;
                    a.VirtualKey(&mut key)?;
                    if matches!(key, 27 | 122 | 166 | 167 | 116) {
                        let mut state = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                        a.PhysicalKeyStatus(&mut state)?;
                        a.SetHandled(true)?;
                        if !state.WasKeyDown.as_bool() && !state.IsKeyReleased.as_bool() {
                            let _ = tx.send(Event::Key(key as usize));
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.Navigate(&HSTRING::from(&self.url))?;
        self.view = Some(View { child, web });
        Ok(())
    }
    pub fn tick(&mut self) -> bool {
        if self.error.is_some() {
            return false;
        }
        let mut changed = false;
        while let Ok(e) = self.rx.try_recv() {
            changed = true;
            match e {
                Event::Ready(child) => {
                    if unsafe { self.connect(child) }.is_err() {
                        self.error = Some(RUNTIME)
                    }
                }
                Event::Failed(e) => self.error = Some(e),
                Event::ConnectionLost if !self.loaded && !self.retried => {
                    // Retry only an initial GET, never a later form submission.
                    self.retried = true;
                    self.retry_at = Some(Instant::now() + Duration::from_millis(950));
                }
                Event::ConnectionLost => self.error = Some(NETWORK),
                Event::Loaded => {
                    self.loaded = true;
                    self.retry_at = None;
                }
                Event::Full(full) => {
                    self.video_full = full;
                    self.wide = false;
                }
                Event::Key(k) => self.key(k),
                Event::Navigate(url) => {
                    if let Some(v) = &self.view {
                        unsafe {
                            let _ = v.web.Navigate(&HSTRING::from(url));
                        }
                    }
                }
            }
            if self.error.is_some() || self.close {
                break;
            }
        }
        if self.retry_at.is_some_and(|t| Instant::now() >= t) {
            self.retry_at = None;
            if let Some(view) = &self.view {
                if unsafe { view.web.Navigate(&HSTRING::from(&self.url)) }.is_err() {
                    self.error = Some(NETWORK);
                }
            }
            changed = true;
        }
        if !self.loaded && self.opened.elapsed() > Duration::from_secs(35) {
            self.error = Some(if self.view.is_none() {
                RUNTIME
            } else if self.page.online() {
                NETWORK
            } else {
                MEDIA
            });
            changed = true;
        }
        if self.error.is_some() {
            self.view = None;
            self.loaded = false;
            self.video_full = false;
            self.wide = false;
        }
        changed
    }
    pub fn layout(&self, w: i32, h: i32, active: bool) {
        if let Some(v) = &self.view {
            let scale = (w as f32 / 1600.).min(h as f32 / 900.);
            let top = if self.wide || self.video_full {
                0
            } else {
                (h as f32 * 0.5 + (BAR - 450.) * scale).round() as i32
            };
            unsafe {
                let _ = v.child.0.SetBounds(RECT {
                    left: 0,
                    top,
                    right: w,
                    bottom: h,
                });
                let _ = v.child.0.SetIsVisible(self.loaded);
                if active && self.loaded {
                    let _ = v
                        .child
                        .0
                        .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
        }
    }
    fn js(&self, s: &str) {
        if let Some(v) = &self.view {
            unsafe {
                let _ = v.web.ExecuteScript(&HSTRING::from(s), None);
            }
        }
    }
    pub fn key(&mut self, k: usize) {
        match k {
            13 | 32 | 116 if self.error.is_some() => {
                *self = Self::open(self.hwnd, self.page.clone());
            }
            27 | 122 if self.video_full => {
                self.js("if(document.fullscreenElement)document.exitFullscreen()");
                self.video_full = false;
                self.wide = false;
            }
            27 if self.wide => self.wide = false,
            27 => self.close = true,
            122 if self.loaded => self.wide = !self.wide,
            33 | 34 | 166 | 167 | 116 if self.page.online() => {
                if let Some(v) = &self.view {
                    unsafe {
                        let _ = match k {
                            33 | 166 => v.web.GoBack(),
                            34 | 167 => v.web.GoForward(),
                            _ => v.web.Reload(),
                        };
                    }
                }
            }
            13 | 32 | 37..=40 => {
                let action = match k {
                    37 => "left",
                    38 => "up",
                    39 => "right",
                    40 => "down",
                    _ => "play",
                };
                if self.page.online() {
                    let script = include_str!("youtube-pad.js");
                    self.js(&format!("{script}('{action}')"));
                } else {
                    self.js(&format!("window.orbitKey?.('{action}')"));
                }
            }
            _ => {}
        }
    }
    pub fn mouse_edge(&mut self, x: i32, y: i32, width: i32) -> bool {
        if self.wide && (0..width).contains(&x) && (0..4).contains(&y) {
            if self.at_edge.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(350)
            {
                self.wide = false;
                self.at_edge = None;
                return true;
            }
        } else {
            self.at_edge = None;
        }
        false
    }
    pub fn click(&mut self, x: f32, y: f32) {
        if self.error.is_some() && (625. ..975.).contains(&x) && (580. ..650.).contains(&y) {
            self.key(116);
            return;
        }
        if self.wide || self.video_full || y > BAR {
            return;
        }
        if x <= 235. {
            self.close = true;
        } else if x >= 1330. {
            self.key(122);
        } else if self.page.online() {
            if (255. ..330.).contains(&x) {
                self.key(166);
            } else if (330. ..405.).contains(&x) {
                self.key(167);
            } else if (405. ..480.).contains(&x) {
                self.key(116);
            }
        }
    }
    pub fn render(&self, c: &Canvas, pad: bool) {
        c.fill(0., 0., 1600., 900., 0xff37383b);
        if self.wide || self.video_full {
            return;
        }
        c.fill(0., 0., 1600., BAR, 0xff303135);
        c.icon('\u{e72b}', 52., 38., 28., SKY);
        c.text("Orbit", 80., 0., 91., BAR, 28., true, WHITE, 0);
        c.text(
            if pad { "B" } else { "Esc" },
            169.,
            0.,
            64.,
            BAR,
            21.,
            false,
            SKY,
            0,
        );
        c.line(241., 16., 241., 60., 1., 0x50ffffff);
        if self.page.online() {
            for (i, ic) in ['\u{e76b}', '\u{e76c}', '\u{e72c}'].iter().enumerate() {
                c.icon(*ic, 292. + 75. * i as f32, 38., 24., WHITE);
            }
        }
        c.label(self.page.title(), 525., 0., 550., BAR, 30., 6, WHITE, 1);
        if self.loaded && self.error.is_none() {
            c.icon('\u{e740}', 1360., 38., 24., WHITE);
            c.text("Во весь экран", 1382., 0., 165., BAR, 21., false, WHITE, 0);
            c.text(
                if pad { "X" } else { "F11" },
                1541.,
                0.,
                56.,
                BAR,
                19.,
                false,
                SKY,
                0,
            );
        } else {
            c.icon(
                if self.error.is_some() {
                    '\u{e946}'
                } else {
                    '\u{e895}'
                },
                800.,
                376.,
                63.,
                SKY,
            );
            c.label(
                self.error.unwrap_or("Загрузка…"),
                90.,
                429.,
                1420.,
                74.,
                33.,
                6,
                WHITE,
                1,
            );
            if self.error.is_some() {
                c.fill(625., 580., 350., 70., 0xfff0f2f6);
                c.text(
                    if pad {
                        "A    Повторить"
                    } else {
                        "Enter    Повторить"
                    },
                    625.,
                    580.,
                    350.,
                    70.,
                    26.,
                    false,
                    0xff25262a,
                    1,
                );
            }
            c.text(
                if pad {
                    "B   Вернуться"
                } else {
                    "Esc   Вернуться"
                },
                400.,
                518.,
                800.,
                47.,
                23.,
                false,
                SKY,
                1,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_expected_pages() {
        assert!(allowed_site("https://www.youtube.com/watch?v=video"));
        for url in [
            "http://www.youtube.com",
            "https://youtube.com.fake.invalid/",
            "https://youtube.com@offsite.test",
            "file:///C:/secret",
            "ms-settings:display",
            "javascript:1",
            "https://youtube.com\\@offsite.test/",
        ] {
            assert!(!allowed_site(url));
        }
    }
    #[test]
    fn local_names_are_escaped_twice() {
        let url = file_url(Path::new(r"D:\Фильмы\A + B#100%.mp4")).unwrap();
        assert!(url.starts_with("file:///D:/%D0%A4"));
        assert!(escape(&url, false).ends_with("A%2520%252B%2520B%2523100%2525.mp4"));
        assert!(file_url(Path::new(r"\\server\file.wav")).is_none());
    }
}
