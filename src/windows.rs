use crate::{
    gfx::Canvas,
    library,
    menu::{Action, Card, Menu, Panel, Target},
    system,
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
    let height = width * 9 / 16 + 36;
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
    let style = if full {
        0x80000000u32 as isize
    } else {
        0x00cf0000
    };
    SetWindowLongPtrW(hwnd, -16, style | visible);
    SetWindowPos(hwnd, 0, x, y, w, h, 0x0020 | 0x0010 | 0x0004);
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
    fn execute(&mut self, hwnd: H, what: Action) -> bool {
        use Action::*;
        let m = &mut self.app;
        let mut refresh = false;
        let result = match what {
            Quit => return true,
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
            Submit => {
                let r = library::youtube(&m.query);
                m.close();
                r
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
                Card::YouTube => library::youtube(""),
                Card::Steam => library::steam(),
                Card::Game(i) => library::launch(&m.games[i]),
                Card::Video | Card::Music => {
                    if let Some(p) = system::pick_media(hwnd, card == Card::Music) {
                        system::open_media(&p)
                    } else {
                        Ok(())
                    }
                }
                Card::Add => {
                    if let Some(p) = system::pick_game(hwnd) {
                        refresh = true;
                        library::add(&p).map(|_| m.notice("Игра добавлена"))
                    } else {
                        Ok(())
                    }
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
        let m = &mut self.app;
        if m.playing {
            match k {
                27 => m.close(),
                13 | 32 | 80 => m.flight.action(),
                122 => return Action::Fullscreen,
                _ => {}
            }
            return Action::None;
        }
        match k {
            27 => m.back(),
            13 => return m.activate(m.focus),
            32 if m.panel != Panel::SearchBox => return m.activate(m.focus),
            8 if m.panel == Panel::SearchBox => {
                m.query.pop();
            }
            37 | 39 if m.panel != Panel::SearchBox => m.navigate(if k == 37 { -1 } else { 1 }, 0),
            38 | 40 => m.navigate(0, if k == 38 { -1 } else { 1 }),
            9 if m.panel != Panel::Home => m.navigate(0, if shift { -1 } else { 1 }),
            9 | 33 | 34 if m.panel == Panel::Home => {
                m.goto(m.page + if k == 33 || shift { 2 } else { 1 })
            }
            122 => return Action::Fullscreen,
            89 if m.panel == Panel::Home => return Action::Do(Card::YouTube),
            70 | 191 if m.panel == Panel::Home => m.open(Panel::SearchBox),
            46 if m.panel == Panel::Home => m.remove(),
            116 if m.panel == Panel::Home => return Action::Do(Card::Scan),
            36 if m.panel == Panel::Home => m.choose(0),
            35 if m.panel == Panel::Home => m.choose(m.cards().len() - 1),
            _ => {}
        }
        Action::None
    }
    fn text(&mut self, unit: usize) {
        if self.app.panel == Panel::SearchBox && self.app.query.chars().count() < 150 {
            if let Some(ch) = char::from_u32(unit as u32).filter(|c| !c.is_control()) {
                self.app.query.push(ch);
                self.app.focus = Target::Choice(0);
            }
        }
    }
    fn tick(&mut self, active: bool, virtual_pad: Option<u16>) -> (bool, Action) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().min(0.12);
        self.last_tick = now;
        let mut dirty = false;
        // Don't replace the selected item underneath a confirmation dialog.
        if let Some(rx) = self
            .incoming
            .as_ref()
            .filter(|_| self.app.panel == Panel::Home)
        {
            match rx.try_recv() {
                Ok(items) => {
                    self.app.library(items);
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
            if self.app.playing {
                self.app.flight.pause();
            }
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
        if self.app.playing {
            let held = |a: i32, b: i32, mask: u16| {
                if p & mask != 0 || unsafe { GetAsyncKeyState(a) < 0 || GetAsyncKeyState(b) < 0 } {
                    1.
                } else {
                    0.
                }
            };
            self.app.flight.tick(
                dt,
                held(39, 68, 8) - held(37, 65, 4),
                held(40, 83, 2) - held(38, 87, 1),
            );
            dirty = true;
        }
        let buttons = [
            (0x2000, 27),
            (0x1000, 13),
            (0x0010, 13),
            (0x8000, 89),
            (0x4000, 122),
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
        0x80000000,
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
        let c = Canvas::new();
        let mut ctl = Controller::new();
        ctl.app.autorun = system::autostart();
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
        let mut interval = 40;
        SetTimer(hwnd, 1, interval, 0);
        let mut msg = Message::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            let mut dirty = false;
            let mut act = Action::None;
            let mut dispatch = true;
            let active = GetForegroundWindow() == hwnd;
            if msg.hwnd == hwnd {
                match msg.id {
                    0x113 => {
                        let (changed, action) =
                            ctl.tick(active, if active { system::pad() } else { None });
                        dirty = changed;
                        act = action;
                        dispatch = false;
                    }
                    0x100 => {
                        let repeat = msg.data & (1 << 30) != 0;
                        if !repeat || matches!(msg.key, 8 | 37..=40) {
                            let typing = ctl.app.panel == Panel::SearchBox;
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
                        let x = (msg.data as i16) as f32 * 1600. / width as f32;
                        let y = ((msg.data >> 16) as i16) as f32 * 900. / height as f32;
                        if ctl.app.playing {
                            ctl.app.flight.action();
                            dirty = true
                        } else if let Some(t) = ctl.app.hit(x, y) {
                            act = ctl.app.activate(t);
                            dirty = true
                        }
                        dispatch = false;
                    }
                    0x20a if ctl.app.panel == Panel::Home => {
                        ctl.app
                            .step(if ((msg.key >> 16) as i16) > 0 { -1 } else { 1 });
                        dirty = true;
                    }
                    0x205 => {
                        ctl.app.back();
                        dirty = true
                    }
                    0x0008 if ctl.app.playing => {
                        ctl.app.flight.pause();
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
            let next = if !active {
                300
            } else if ctl.app.playing {
                20
            } else {
                40
            };
            if next != interval {
                interval = next;
                SetTimer(hwnd, 1, next, 0);
            }
            if dirty {
                FAST.set(ctl.app.playing);
                ctl.app.render(&c);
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
