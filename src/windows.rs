use crate::{
    embed::{Page, Viewer},
    gfx::Canvas,
    keyboard::{Entry, Keyboard},
    library,
    menu::{Action, Card, Menu, Panel, Target},
    system,
    updates::Center,
};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};
type H = isize;
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
#[derive(Default)]
struct Monitor {
    size: u32,
    screen: Rect,
    work: Rect,
    flags: u32,
}
#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}
#[repr(C)]
#[derive(Default)]
struct Message {
    hwnd: H,
    id: u32,
    key: usize,
    data: isize,
    time: u32,
    pt: Point,
    private: u32,
}
#[repr(C)]
struct Class {
    flags: u32,
    proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    cls_extra: i32,
    wnd_extra: i32,
    inst: H,
    icon: H,
    cursor: H,
    brush: H,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
struct Paint {
    dc: H,
    erase: i32,
    rect: Rect,
    restore: i32,
    update: i32,
    reserved: [u8; 32],
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const Class) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        instance: H,
        data: *mut u8,
    ) -> H;
    fn LoadIconW(inst: H, resource: *const u16) -> H;
    fn LoadCursorW(inst: H, resource: *const u16) -> H;
    fn GetMessageW(msg: *mut Message, hwnd: H, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Message) -> i32;
    fn DispatchMessageW(msg: *const Message) -> isize;
    fn DefWindowProcW(hwnd: H, msg: u32, wp: usize, lp: isize) -> isize;
    fn ShowWindow(hwnd: H, cmd: i32) -> i32;
    fn DestroyWindow(hwnd: H) -> i32;
    fn PostQuitMessage(code: i32);
    fn GetClientRect(hwnd: H, rect: *mut Rect) -> i32;
    fn InvalidateRect(hwnd: H, rect: *const Rect, erase: i32) -> i32;
    fn UpdateWindow(hwnd: H) -> i32;
    fn BeginPaint(hwnd: H, ps: *mut Paint) -> H;
    fn EndPaint(hwnd: H, ps: *const Paint) -> i32;
    fn SetTimer(hwnd: H, id: usize, ms: u32, callback: usize) -> usize;
    fn SetProcessDPIAware() -> i32;
    fn GetForegroundWindow() -> H;
    fn SetFocus(hwnd: H) -> H;
    fn ScreenToClient(hwnd: H, pt: *mut Point) -> i32;
    fn GetAsyncKeyState(k: i32) -> i16;
    fn GetCursorPos(pos: *mut Point) -> i32;
    fn MonitorFromPoint(pt: Point, flag: u32) -> H;
    fn MonitorFromWindow(hwnd: H, flag: u32) -> H;
    fn GetMonitorInfoW(m: H, inf: *mut Monitor) -> i32;
    fn SetWindowLongPtrW(hwnd: H, k: i32, v: isize) -> isize;
    fn SetWindowPos(hwnd: H, other: H, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn FindWindowW(name: *const u16, title: *const u16) -> H;
    fn SetForegroundWindow(hwnd: H) -> i32;
    fn IsIconic(hwnd: H) -> i32;
    fn IsWindowVisible(hwnd: H) -> i32;
    fn IsZoomed(hwnd: H) -> i32;
    fn MessageBoxW(hwnd: H, t: *const u16, title: *const u16, flags: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(module: *const u16) -> H;
}
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: usize, mode: u32) -> i32;
    fn CoUninitialize();
}
thread_local! {
 // Valid only on this GUI thread while the window and its canvas are alive.
 static SCREEN:Cell<*const Canvas>=const{Cell::new(null())};
 static FAST:Cell<bool>=const{Cell::new(false)};
}
const CLASS: &str = "OrbitTvMainWindow";
#[cfg(test)]
#[path = "display_tests.rs"]
mod display_tests;
#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn size(hwnd: H) -> (i32, i32) {
    let mut r = Rect::default();
    GetClientRect(hwnd, &mut r);
    (r.right.max(1), r.bottom.max(1))
}
unsafe extern "system" fn proc(hwnd: H, id: u32, wp: usize, lp: isize) -> isize {
    match id {
        0x0002 => {
            PostQuitMessage(0);
            0
        }
        0x0014 => 1,
        0x000f => {
            let mut paint: Paint = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut paint);
            let (width, height) = size(hwnd);
            if let Some(c) = SCREEN.get().as_ref() {
                c.show(dc, width, height, FAST.get());
            }
            EndPaint(hwnd, &paint);
            0
        }
        _ => DefWindowProcW(hwnd, id, wp, lp),
    }
}
unsafe fn bounds(m: H, full: bool) -> (i32, i32, i32, i32) {
    let mut info = Monitor {
        size: std::mem::size_of::<Monitor>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(m, &mut info) == 0 {
        return (0, 0, 1280, 720);
    }
    if full {
        let r = info.screen;
        return (r.left, r.top, r.right - r.left, r.bottom - r.top);
    }
    let r = info.work;
    let width = ((r.right - r.left) * 84 / 100)
        .min((r.bottom - r.top) * 14 / 10)
        .min(1600);
    let height = width * 9 / 16;
    (
        (r.left + r.right - width) / 2,
        (r.top + r.bottom - height) / 2,
        width,
        height,
    )
}
unsafe fn set_full(hwnd: H, full: bool) {
    let (x, y, w, h) = bounds(MonitorFromWindow(hwnd, 2), full);
    if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
        ShowWindow(hwnd, 9);
    }
    let visible = if IsWindowVisible(hwnd) != 0 {
        0x10000000
    } else {
        0
    };
    // A borderless popup in both modes. Never paint over the embedded player.
    let style = 0x82000000u32 as isize;
    SetWindowLongPtrW(hwnd, -16, style | visible);
    SetWindowPos(hwnd, 0, x, y, w, h, 0x0020 | 0x0010 | 0x0004);
}
fn pref_file() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("OrbitTV/motion.txt"))
}
fn uninstaller() -> Option<std::path::PathBuf> {
    use std::os::windows::fs::MetadataExt;
    let base = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let dir = base.join("Programs/OrbitTV");
    if !base.is_absolute() || std::env::current_exe().ok()? != dir.join("Orbit.exe") {
        return None;
    }
    let uninstaller = dir.join("Uninstall.exe");
    let file = uninstaller.symlink_metadata().ok()?;
    (file.is_file() && file.file_attributes() & 0x400 == 0).then_some(uninstaller)
}
fn uninstall(installed: bool, erase: bool) -> Result<(), String> {
    let wizard = if installed {
        Some(
            uninstaller()
                .ok_or("Не найден деинсталлятор. Установи Orbit поверх текущей версии.")?,
        )
    } else {
        None
    };
    if erase && !crate::cleanup::clear() {
        return Err("Не все данные удалось удалить. Закрой другие копии Orbit и повтори.".into());
    }
    if let Some(exe) = wizard {
        std::process::Command::new(exe)
            .arg("/S")
            .arg("/FROMORBIT")
            .spawn()
            .map_err(|_| "Не удалось запустить удаление Orbit.")?;
    } else if system::autostart() {
        system::set_autostart(false)?;
    }
    Ok(())
}
fn motion_enabled() -> bool {
    pref_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_none_or(|s| s.trim() != "off")
}
fn save_motion(enabled: bool) -> Result<(), String> {
    let p = pref_file().ok_or("Не удалось найти папку настроек.")?;
    std::fs::create_dir_all(p.parent().unwrap())
        .and_then(|_| std::fs::write(p, if enabled { "on" } else { "off" }))
        .map_err(|_| "Не удалось сохранить настройки анимации.".to_owned())
}
fn scan() -> Receiver<Vec<library::Game>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(library::games());
    });
    rx
}
struct Controller {
    app: Menu,
    keyboard: Option<Keyboard>,
    updates: Center,
    bluetooth: crate::bluetooth::Bluetooth,
    downloads: crate::downloads::Downloads,
    controls: Option<crate::controls::Controls>,
    viewer: Option<Viewer>,
    browser: Option<crate::browser::Browser>,
    imported: Option<std::path::PathBuf>,
    incoming: Option<Receiver<Vec<library::Game>>>,
    last_pad: u16,
    repeat: Instant,
    last_tick: Instant,
    clock: Instant,
}
impl Controller {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            app: Menu::new(),
            keyboard: None,
            updates: Center::default(),
            bluetooth: Default::default(),
            downloads: Default::default(),
            controls: None,
            viewer: None,
            browser: None,
            imported: None,
            incoming: None,
            last_pad: 0,
            repeat: now,
            last_tick: now,
            clock: now,
        }
    }
    fn reload(&mut self) {
        self.incoming = Some(scan());
    }
    fn keyboard_events(&mut self, hwnd: H) -> bool {
        if let Some(accepted) = self.keyboard.as_ref().and_then(|k| k.done) {
            let Some(k) = self.keyboard.take() else {
                return false;
            };
            match k.entry {
                Entry::Address(input) => {
                    if let Some(v) = &mut self.viewer {
                        v.finish_address(accepted.then_some(input.as_str()));
                    }
                }
                Entry::Search(query) => {
                    if let Some(v) = &mut self.viewer {
                        v.finish_search(accepted.then_some(query.as_str()));
                    } else if accepted {
                        self.app.close();
                        self.viewer =
                            Some(Viewer::open(hwnd, Page::Site(library::youtube_url(&query))));
                    }
                }
                Entry::Wifi {
                    target,
                    password,
                    remember,
                } => {
                    if let Some(panel) = &mut self.controls {
                        if accepted {
                            panel.wifi_input(target, password, remember)
                        } else {
                            panel.wifi_cancel()
                        }
                    }
                }
            }
            return true;
        }
        if self.keyboard.is_none() && !self.downloads.active {
            if let Some(n) = self.controls.as_mut().and_then(|p| p.take_wifi()) {
                self.keyboard = Some(Keyboard::wifi(n));
                return true;
            }
            if let Some(v) = &mut self.viewer {
                if v.take_search() {
                    v.pause_for_keyboard();
                    if hwnd != 0 {
                        unsafe {
                            SetFocus(hwnd);
                        }
                    }
                    self.keyboard = Some(if v.is_browser() {
                        Keyboard::address()
                    } else {
                        Keyboard::search()
                    });
                    return true;
                }
            }
        }
        false
    }
    fn execute(&mut self, hwnd: H, what: Action) -> bool {
        use Action::*;
        let m = &mut self.app;
        let mut refresh = false;
        let result = match what {
            OpenSearch => {
                self.keyboard = Some(Keyboard::search());
                Ok(())
            }
            Site(_) | Do(Card::Web) => {
                let url = if let Site(url) = what { url } else { "" };
                self.viewer = Some(Viewer::open(
                    hwnd,
                    Page::Internet(url.into(), self.downloads.sink()),
                ));
                Ok(())
            }
            Do(Card::Downloads) => {
                self.downloads.open();
                Ok(())
            }
            Bluetooth => {
                m.focus = Target::Choice(4);
                self.bluetooth.open(hwnd);
                Ok(())
            }
            Updates => {
                m.focus = Target::Choice(5);
                self.updates.open();
                Ok(())
            }
            System => {
                m.focus = Target::Choice(3);
                self.controls = Some(crate::controls::Controls::open(hwnd));
                Ok(())
            }
            Quit | Uninstall { .. } if self.updates.installing() => {
                m.close();
                m.notice("Дождись завершения установки обновления.");
                return false;
            }
            Quit => return true,
            Uninstall { erase } => {
                if m.panel != Panel::Uninstall {
                    return false;
                }
                m.close();
                match uninstall(m.installed, erase) {
                    Ok(()) => return true,
                    Err(e) => {
                        refresh = true;
                        Err(e)
                    }
                }
            }
            None => return false,
            Fullscreen => {
                m.fullscreen = !m.fullscreen;
                unsafe { set_full(hwnd, m.fullscreen) }
                Ok(())
            }
            Auto => system::set_autostart(!m.autorun).map(|_| {
                m.autorun = system::autostart();
                m.notice(if m.autorun {
                    "Автозапуск включён"
                } else {
                    "Автозапуск выключен"
                })
            }),
            Subscriptions | History | Do(Card::YouTube) => {
                let url = match what {
                    Subscriptions => "https://www.youtube.com/feed/subscriptions".to_owned(),
                    History => "https://www.youtube.com/feed/history".to_owned(),
                    _ => library::youtube_url(""),
                };
                self.viewer = Some(Viewer::open(hwnd, Page::Site(url)));
                Ok(())
            }
            Motion => {
                let enabled = !m.motion;
                save_motion(enabled).map(|_| {
                    m.motion = enabled;
                    m.settle();
                })
            }
            Forget => {
                let r = if let Card::Game(i) = m.current() {
                    if let library::GameKind::Local(path) = &m.games[i].kind {
                        refresh = true;
                        library::forget(path)
                    } else {
                        Ok(())
                    }
                } else {
                    Ok(())
                };
                m.close();
                if r.is_ok() {
                    m.notice("Игра убрана из списка. Файлы сохранены.")
                }
                r
            }
            Do(card) => match card {
                Card::Steam => library::steam(),
                Card::Game(i) => library::launch(&m.games[i]),
                Card::Video | Card::Music => {
                    self.browser = Some(crate::browser::Browser::open_media(card == Card::Music));
                    m.toast = Option::None;
                    Ok(())
                }
                Card::Add => {
                    self.browser = Some(crate::browser::Browser::open());
                    m.toast = Option::None;
                    Ok(())
                }
                Card::Scan => {
                    refresh = true;
                    m.notice("Обновляю библиотеку…");
                    Ok(())
                }
                _ => Ok(()),
            },
        };
        if let Err(e) = result {
            m.notice(e)
        }
        if refresh {
            self.reload()
        }
        false
    }
    fn key(&mut self, k: usize, shift: bool) -> Action {
        if let Some(board) = &mut self.keyboard {
            board.key(k);
            return Action::None;
        }
        if self.downloads.active {
            self.downloads.key(k);
            return Action::None;
        }
        if self.bluetooth.active {
            self.bluetooth.key(k);
            return Action::None;
        }
        if self.updates.active {
            self.updates.key(k);
            return Action::None;
        }
        if let Some(p) = &mut self.controls {
            if p.key(k, shift) {
                self.controls = None;
            }
            return Action::None;
        }
        if let Some(viewer) = &mut self.viewer {
            viewer.key(k);
            return Action::None;
        }
        if let Some(b) = &mut self.browser {
            if k == 122 {
                return Action::Fullscreen;
            }
            if b.key(k) {
                self.browser = None;
            }
            return Action::None;
        }
        let m = &mut self.app;
        match k {
            27 => m.back(),
            13 => return m.activate(m.focus),
            32 => return m.activate(m.focus),
            37 | 39 => m.navigate(if k == 37 { -1 } else { 1 }, 0),
            38 | 40 => m.navigate(0, if k == 38 { -1 } else { 1 }),
            9 if m.panel != Panel::Home => m.navigate(0, if shift { -1 } else { 1 }),
            9 | 33 | 34 if m.panel == Panel::Home => {
                m.goto(m.page + if k == 33 || shift { 2 } else { 1 })
            }
            122 => return Action::Fullscreen,
            89 if m.panel == Panel::Home => return Action::Do(Card::YouTube),
            70 | 191 if m.panel == Panel::Home => return Action::OpenSearch,
            46 if m.panel == Panel::Home => m.remove(),
            116 if m.panel == Panel::Home => return Action::Do(Card::Scan),
            36 if m.panel == Panel::Home => m.choose(0),
            35 if m.panel == Panel::Home => m.choose(m.cards().len() - 1),
            _ => {}
        }
        Action::None
    }
    fn text(&mut self, unit: usize) {
        if let Some(board) = &mut self.keyboard {
            board.text(unit);
        }
    }
    fn tick(&mut self, active: bool, virtual_pad: Option<u16>) -> (bool, Action) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().min(0.12);
        self.last_tick = now;
        let mut dirty = self.updates.tick();
        dirty |= self.bluetooth.tick();
        dirty |= self.downloads.tick();
        if self.app.motion && active {
            dirty |= self.updates.animate(dt);
        }
        if let Some(board) = &mut self.keyboard {
            dirty |= board.tick(dt, self.app.motion && active);
        }
        if let Some(panel) = &mut self.controls {
            dirty |= panel.tick(dt, self.app.motion, active);
        } else if let Some(v) = &mut self.viewer {
            dirty |= v.tick();
        } else if let Some(b) = &mut self.browser {
            let (redraw, added) = b.tick(dt, self.app.motion && active);
            dirty |= redraw;
            if let Some((n, path)) = added {
                self.browser = None;
                self.app.goto(1);
                self.imported = Some(path);
                self.reload();
                self.app.notice(if n == 0 {
                    "Игра уже в библиотеке".to_owned()
                } else {
                    format!("Добавлено игр — {n}")
                });
                dirty = true;
            }
        }
        // Don't replace the selected item underneath a confirmation dialog.
        if let Some(rx) = self
            .incoming
            .as_ref()
            .filter(|_| self.app.panel == Panel::Home)
        {
            match rx.try_recv() {
                Ok(items) => {
                    self.app.library(items);
                    if let Some(p) = self.imported.take() {
                        if self.app.page == 1 {
                            if let Some(i) = self.app.games.iter().position(
                                |g| matches!(&g.kind,library::GameKind::Local(q) if q==&p),
                            ) {
                                self.app.choose(i);
                            }
                        }
                    }
                    self.incoming = None;
                    dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.app.notice("Не удалось прочитать список игр");
                    self.incoming = None;
                    dirty = true;
                }
                _ => {}
            }
        }
        if self.app.toast.as_ref().is_some_and(|(_, t)| *t < now) {
            self.app.toast = None;
            dirty = true;
        }
        if !active {
            dirty |= self.app.animating();
            self.app.settle();
            self.last_pad = 0xffff;
            return (dirty, Action::None);
        }
        if now - self.clock > Duration::from_secs(1) {
            self.clock = now;
            let s = system::time();
            if self.app.time != s {
                self.app.time = s;
                dirty = true
            }
        }
        if self.app.pad != virtual_pad.is_some() {
            self.app.pad = virtual_pad.is_some();
            dirty = true;
        }
        let p = virtual_pad.unwrap_or(0);
        let mut pressed = p & !self.last_pad;
        if pressed & 15 != 0 {
            self.repeat = now + Duration::from_millis(410)
        } else if now >= self.repeat {
            pressed |= p & 15;
            self.repeat = now + Duration::from_millis(145)
        }
        self.last_pad = p;
        dirty |= self.app.tick(dt);
        if let Some(board) = &mut self.keyboard {
            if pressed != 0 {
                board.pad(pressed);
                dirty = true;
            }
            return (dirty, Action::None);
        }
        if !self.downloads.active {
            if let Some(v) = self.viewer.as_mut().filter(|v| v.is_browser()) {
                if pressed & 0x10 != 0 {
                    v.key(117);
                    return (true, Action::None);
                }
                if pressed & 0x20 != 0 {
                    v.key(118);
                    return (true, Action::None);
                }
                if pressed & 0xa300 == 0 && v.pointer(p, pressed, dt) {
                    return (dirty, Action::None);
                }
            }
        }
        let buttons = [
            (0x2000, 27),
            (0x1000, 13),
            (0x0010, 13),
            (0x8000, 89),
            (
                0x4000,
                if self.browser.is_some() && self.viewer.is_none() {
                    88
                } else {
                    122
                },
            ),
            (0x100, 33),
            (0x200, 34),
            (1, 38),
            (2, 40),
            (4, 37),
            (8, 39),
        ];
        for (mask, key) in buttons {
            if pressed & mask != 0 {
                return (true, self.key(key, false));
            }
        }
        (dirty, Action::None)
    }
}
unsafe fn create(name: &[u16], screen: &Canvas) -> H {
    let h = GetModuleHandleW(null());
    let cls = Class {
        flags: 3,
        proc,
        cls_extra: 0,
        wnd_extra: 0,
        inst: h,
        // The low word is a Windows integer resource ID (MAKEINTRESOURCEW).
        icon: LoadIconW(h, std::ptr::without_provenance(1)),
        cursor: LoadCursorW(0, 32512 as *const u16),
        brush: 0,
        menu: null(),
        name: name.as_ptr(),
    };
    if RegisterClassW(&cls) == 0 {
        return 0;
    }
    let mut pt = Point::default();
    GetCursorPos(&mut pt);
    let (x, y, width, height) = bounds(MonitorFromPoint(pt, 2), true);
    SCREEN.set(screen);
    CreateWindowExW(
        0,
        name.as_ptr(),
        w("Orbit").as_ptr(),
        0x82000000,
        x,
        y,
        width,
        height,
        0,
        0,
        h,
        null_mut(),
    )
}
pub fn run() {
    unsafe {
        let name = w(CLASS);
        let existing = FindWindowW(name.as_ptr(), null());
        if existing != 0 {
            if IsIconic(existing) != 0 {
                ShowWindow(existing, 9);
            }
            SetForegroundWindow(existing);
            return;
        }
        SetProcessDPIAware();
        let com = CoInitializeEx(0, 2);
        let engine = crate::gfx::Engine::init();
        let mut pt = Point::default();
        GetCursorPos(&mut pt);
        let (_, _, width, height) = bounds(MonitorFromPoint(pt, 2), true);
        let mut output_size = (width, height);
        let mut c = Canvas::for_size(width, height);
        let mut ctl = Controller::new();
        ctl.app.installed = uninstaller().is_some();
        ctl.app.autorun = system::autostart();
        ctl.app.motion = motion_enabled();
        ctl.app.intro();
        ctl.app.render(&c);
        let hwnd = create(&name, &c);
        if hwnd == 0 {
            MessageBoxW(
                0,
                w("Не удалось создать окно. Запусти Orbit ещё раз.").as_ptr(),
                w("Orbit").as_ptr(),
                16,
            );
            return;
        }
        ctl.reload();
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        let mut interval = 16;
        SetTimer(hwnd, 1, interval, 0);
        let mut msg = Message::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            let mut dirty = false;
            let mut act = Action::None;
            let mut dispatch = true;
            let active = GetForegroundWindow() == hwnd;
            if msg.hwnd == hwnd {
                match msg.id {
                    0x113 if msg.key == 1 => {
                        let (changed, action) =
                            ctl.tick(active, if active { system::pad() } else { None });
                        dirty = changed;
                        if active {
                            if let Some(v) = &mut ctl.viewer {
                                let mut pt = Point::default();
                                if GetCursorPos(&mut pt) != 0 && ScreenToClient(hwnd, &mut pt) != 0
                                {
                                    dirty |= v.mouse_edge(pt.x, pt.y, output_size.0);
                                }
                            }
                        }
                        act = action;
                        dispatch = false;
                    }
                    0x100 => {
                        let repeat = msg.data & (1 << 30) != 0;
                        if !repeat || matches!(msg.key, 8 | 37..=40) {
                            let typing = ctl.keyboard.is_some();
                            if typing {
                                TranslateMessage(&msg);
                            }
                            act = ctl.key(msg.key, GetAsyncKeyState(16) < 0);
                            dirty = true;
                        }
                        dispatch = false;
                    }
                    0x102 => {
                        ctl.text(msg.key);
                        dirty = true;
                        dispatch = false;
                    }
                    0x202 => {
                        let (width, height) = size(hwnd);
                        let (x, y) = c.virtual_point(
                            msg.data as i16 as f32,
                            (msg.data >> 16) as i16 as f32,
                            width,
                            height,
                        );
                        if let Some(board) = &mut ctl.keyboard {
                            board.click(x, y);
                            dirty = true;
                        } else if ctl.downloads.active {
                            ctl.downloads.click(x, y);
                            dirty = true;
                        } else if ctl.bluetooth.active {
                            ctl.bluetooth.click(x, y);
                            dirty = true;
                        } else if ctl.updates.active {
                            ctl.updates.click(x, y);
                            dirty = true;
                        } else if let Some(panel) = &mut ctl.controls {
                            if panel.click(x, y) {
                                ctl.controls = None;
                            }
                            dirty = true;
                        } else if let Some(viewer) = &mut ctl.viewer {
                            viewer.click(x, y);
                            dirty = true;
                        } else if let Some(b) = &mut ctl.browser {
                            if b.click(x, y) {
                                ctl.browser = None;
                            }
                            dirty = true;
                        } else if let Some(t) = ctl.app.hit(x, y) {
                            act = ctl.app.activate(t);
                            dirty = true
                        }
                        dispatch = false;
                    }
                    0x20a
                        if ctl.controls.is_some()
                            || ctl.keyboard.is_some()
                            || ctl.updates.active
                            || ctl.bluetooth.active
                            || ctl.downloads.active
                            || ctl.viewer.as_ref().is_some_and(|v| v.desk.home) =>
                    {
                        let up = ((msg.key >> 16) as i16) > 0;
                        ctl.key(if up { 38 } else { 40 }, false);
                        dirty = true;
                        dispatch = false;
                    }
                    0x20a if ctl.viewer.is_none() && ctl.app.panel == Panel::Home => {
                        let up = ((msg.key >> 16) as i16) > 0;
                        if ctl.browser.is_some() {
                            ctl.key(if up { 38 } else { 40 }, false);
                        } else {
                            ctl.app.step(if up { -1 } else { 1 });
                        }
                        dirty = true;
                    }
                    0x205 => {
                        ctl.key(27, false);
                        dirty = true
                    }

                    _ => {}
                }
            }
            if dispatch {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if ctl.execute(hwnd, act) {
                DestroyWindow(hwnd);
                break;
            }
            if let Some(viewer) = &mut ctl.viewer {
                if viewer.is_browser() {
                    if std::mem::take(&mut viewer.desk.show_downloads)
                        || viewer.close && ctl.downloads.busy()
                    {
                        viewer.close = false;
                        ctl.downloads.open();
                    }
                    viewer.desk.active_count = ctl.downloads.count_active();
                    if ctl.downloads.prompt() {
                        viewer.direct_download();
                    }
                    let covered = ctl.downloads.active && ctl.keyboard.is_none();
                    if covered != viewer.desk.covered {
                        viewer.cover(covered);
                        if covered && active {
                            SetFocus(hwnd);
                        }
                        dirty = true;
                    }
                }
            }
            dirty |= ctl.keyboard_events(hwnd);
            if ctl.viewer.as_ref().is_some_and(|v| v.close) {
                ctl.viewer = None;
                if active {
                    SetFocus(hwnd);
                }
                dirty = true;
            } else if ctl.viewer.is_none() {
                if let Some((p, music)) = ctl.browser.as_mut().and_then(|b| b.take_media()) {
                    ctl.viewer = Some(Viewer::open(hwnd, Page::Media(p, music)));
                    dirty = true;
                }
            }
            let refit = ctl
                .controls
                .as_mut()
                .is_some_and(|p| std::mem::take(&mut p.refit));
            if refit {
                set_full(hwnd, ctl.app.fullscreen);
            }
            if (refit || msg.hwnd == hwnd && msg.id == 0x113 && active) && IsIconic(hwnd) == 0 {
                let sz = size(hwnd);
                if sz != output_size && sz.0 > 64 && sz.1 > 64 {
                    let new_canvas = Canvas::for_size(sz.0, sz.1);
                    SCREEN.set(null());
                    c = new_canvas;
                    SCREEN.set(&c);
                    output_size = sz;
                    dirty = true;
                }
            }
            let anim = (ctl.app.motion && ctl.keyboard.as_ref().is_some_and(|p| p.animate()))
                || (ctl.app.motion && ctl.controls.as_ref().is_some_and(|p| p.animate()))
                || ctl.viewer.is_none()
                    && ((ctl.app.motion && ctl.browser.as_ref().is_some_and(|b| b.animate()))
                        || ctl.app.animating()
                        || ctl.app.motion
                            && ctl.app.toast.as_ref().is_some_and(|(_, until)| {
                                let t = until
                                    .saturating_duration_since(Instant::now())
                                    .as_secs_f32();
                                !(0.21..=3.03).contains(&t)
                            }));
            if anim && active && msg.hwnd == hwnd && msg.id == 0x113 {
                dirty = true;
            }
            let next = if !active {
                300
            } else if anim {
                16
            } else {
                40
            };
            if next != interval {
                interval = next;
                SetTimer(hwnd, 1, next, 0);
            }
            if dirty {
                FAST.set(false);
                if let Some(board) = &ctl.keyboard {
                    board.render(&c, ctl.app.pad);
                } else if ctl.downloads.active {
                    ctl.downloads.render(&c, ctl.app.pad);
                } else if ctl.bluetooth.active {
                    ctl.bluetooth.render(&c, ctl.app.pad);
                } else if ctl.updates.active {
                    ctl.updates.render(&c, ctl.app.pad);
                } else if let Some(panel) = &ctl.controls {
                    panel.render(&c, ctl.app.pad);
                } else if let Some(v) = &ctl.viewer {
                    v.render(&c, ctl.app.pad);
                    v.layout(output_size.0, output_size.1, active);
                    if v.desk.home && active {
                        SetFocus(hwnd);
                    }
                } else if let Some(b) = &ctl.browser {
                    b.render(&c, ctl.app.pad)
                } else {
                    ctl.app.render(&c);
                }
                InvalidateRect(hwnd, null(), 0);
                UpdateWindow(hwnd);
            }
        }
        SCREEN.set(null());
        drop(ctl);
        drop(c);
        drop(engine);
        if com >= 0 {
            CoUninitialize()
        }
    }
}
