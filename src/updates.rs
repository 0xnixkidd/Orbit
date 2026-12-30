//! Windows Update stays off the UI thread. Opening the page only reads local state.
use crate::{
    gfx::Canvas,
    update_api::{self, Info, Item},
};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const WHITE: u32 = 0xffffffff;
const LIGHT: u32 = 0xffdedfe3;
const DIM: u32 = 0xffbfc3cb;
const SKY: u32 = 0xffa3dfff;
const AMBER: u32 = 0xffffcd91;
const PAGE: usize = 6;
const LIST_TOP: f32 = 210.;
const LIST_STEP: f32 = 94.;
const MAIN_TOP: f32 = 374.;
const MAIN_STEP: f32 = 104.;

#[derive(Default, PartialEq, Eq, Copy, Clone)]
enum Page {
    #[default]
    Home,
    Available,
    History,
}
#[derive(Copy, Clone, PartialEq, Eq)]
enum Job {
    Status,
    Check,
    Install,
}
enum ResultMsg {
    Snapshot(Result<Info, String>),
    Installation(Result<String, String>, Option<Info>),
}
struct Request {
    kind: Job,
    rx: Receiver<ResultMsg>,
}
#[derive(Default)]
pub struct Center {
    pub active: bool,
    page: Page,
    row: usize,
    first: usize,
    detail: bool,
    confirm: bool,
    info: Info,
    checked: Option<String>,
    notice: String,
    warning: bool,
    task: Option<Request>,
    unread: bool,
    elapsed: f32,
}
impl Center {
    pub fn open(&mut self) {
        self.active = true;
        self.set_page(Page::Home);
        if std::mem::take(&mut self.unread) {
            self.row = usize::from(!self.info.available.is_empty());
        } else if self.task.is_none() {
            self.launch(Job::Status, || ResultMsg::Snapshot(update_api::status()));
        }
    }
    pub fn installing(&self) -> bool {
        self.busy() == Some(Job::Install)
    }
    fn busy(&self) -> Option<Job> {
        self.task.as_ref().map(|t| t.kind)
    }
    fn launch(&mut self, kind: Job, work: impl FnOnce() -> ResultMsg + Send + 'static) {
        if self.task.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("orbit-update".into())
            .spawn(move || {
                let _ = tx.send(work());
            })
            .is_ok()
        {
            self.elapsed = 0.;
            self.task = Some(Request { kind, rx });
        } else {
            self.warn("Не удалось запустить службу обновлений Orbit.".into());
        }
    }
    fn warn(&mut self, msg: String) {
        self.notice = msg;
        self.warning = true;
    }
    pub fn animate(&mut self, dt: f32) -> bool {
        if !self.active || self.task.is_none() {
            return false;
        }
        // Discrete progress dots need only a few repaints per second on the TV.
        let old = self.elapsed as u32;
        self.elapsed = (self.elapsed + dt * 5.) % 8.;
        old != self.elapsed as u32
    }
    pub fn tick(&mut self) -> bool {
        let Some(req) = self.task.as_ref() else {
            return false;
        };
        let kind = req.kind;
        let result = match req.rx.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => ResultMsg::Snapshot(Err(
                "Нет ответа от службы обновлений. Повтори попытку.".into(),
            )),
            Ok(r) => r,
        };
        self.task = None;
        self.unread = !self.active && kind != Job::Status;
        match result {
            ResultMsg::Snapshot(Ok(mut info)) if kind == Job::Status => {
                // A local refresh must not pretend a previous online scan is current.
                if info.reboot == self.info.reboot && info.history == self.info.history {
                    info.available = std::mem::take(&mut self.info.available);
                } else {
                    self.checked = None;
                }
                self.info = info;
                if self.warning {
                    self.warning = false;
                    self.notice.clear();
                }
            }
            ResultMsg::Snapshot(Ok(info)) => {
                self.checked = Some(crate::system::time());
                self.notice.clear();
                self.warning = false;
                self.info = info;
                self.row = usize::from(!self.info.available.is_empty());
            }
            ResultMsg::Snapshot(Err(message)) => {
                self.checked = None;
                self.info.available.clear();
                self.warn(message);
            }
            ResultMsg::Installation(result, info) => {
                self.info = info.unwrap_or_default();
                self.checked = None;
                match result {
                    Ok(msg) => {
                        self.warning = false;
                        self.notice = msg;
                    }
                    Err(msg) => self.warn(msg),
                }
            }
        }
        self.active
    }
    fn set_page(&mut self, page: Page) {
        self.row = match (self.page, page) {
            (Page::Available, Page::Home) => 1,
            (Page::History, Page::Home) => 2,
            _ => 0,
        };
        self.page = page;
        self.detail = false;
        self.confirm = false;
        self.first = 0;
    }
    fn count(&self) -> usize {
        match self.page {
            Page::Home => 3,
            Page::Available => self.info.available.len(),
            Page::History => self.info.history.len(),
        }
    }
    fn selected(&self) -> Option<&Item> {
        if self.page == Page::Available {
            self.info.available.get(self.row)
        } else {
            None
        }
    }
    fn installable(&self) -> bool {
        !self.info.reboot && self.selected().is_some_and(|i| i.allowed)
    }
    fn back(&mut self) {
        if self.detail {
            self.detail = false;
            self.confirm = false;
        } else if self.page != Page::Home {
            self.set_page(Page::Home);
        } else {
            self.active = false;
        }
    }
    fn activate(&mut self) {
        if self.task.is_some() {
            return;
        }
        if self.detail {
            if self.confirm && self.installable() {
                if let Some(item) = self.selected().cloned() {
                    self.set_page(Page::Home);
                    self.launch(Job::Install, move || {
                        let result = update_api::install_confirmed(&item);
                        ResultMsg::Installation(result, update_api::status().ok())
                    });
                }
            } else {
                self.back();
            }
        } else if self.page == Page::Home {
            match self.row {
                0 => self.launch(Job::Check, || ResultMsg::Snapshot(update_api::check())),
                1 => self.set_page(Page::Available),
                _ => self.set_page(Page::History),
            }
        } else if self.row < self.count() {
            self.detail = true;
            self.confirm = false;
        }
    }
    pub fn key(&mut self, k: usize) {
        if k == 27 {
            self.back();
            return;
        }
        if self.task.is_some() {
            return;
        }
        if matches!(k, 13 | 32) {
            self.activate();
            return;
        }
        if self.detail {
            if matches!(k, 37 | 39) && self.installable() {
                self.confirm = k == 39;
            }
            return;
        }
        if k == 37 {
            self.back();
            return;
        }
        if k == 39 && (self.page != Page::Home || self.row != 0) {
            self.activate();
            return;
        }
        let end = self.count().saturating_sub(1);
        self.row = match k {
            38 => self.row.saturating_sub(1),
            40 => (self.row + 1).min(end),
            36 => 0,
            35 => end,
            33 => self.row.saturating_sub(PAGE),
            34 => (self.row + PAGE).min(end),
            _ => return,
        };
        self.first = self
            .first
            .min(self.row)
            .max((self.row + 1).saturating_sub(PAGE));
    }
    pub fn click(&mut self, x: f32, y: f32) {
        if self.detail {
            if (593. ..665.).contains(&y) {
                if self.installable() {
                    if (424. ..782.).contains(&x) {
                        self.back();
                    } else if (818. ..1176.).contains(&x) {
                        self.confirm = true;
                        self.activate();
                    }
                } else if (621. ..979.).contains(&x) {
                    self.back();
                }
            }
            return;
        }
        if y < 125. && x < 148. {
            self.back();
            return;
        }
        if y < 125. && x > 1420. {
            self.active = false;
            return;
        }
        if self.task.is_some() {
            return;
        }
        let (top, step, left, right) = if self.page == Page::Home {
            (MAIN_TOP, MAIN_STEP, 234., 1366.)
        } else {
            (LIST_TOP, LIST_STEP, 90., 1490.)
        };
        if (left..right).contains(&x)
            && (top..top + step * PAGE as f32).contains(&y)
            && (y - top) % step < step - 14.
        {
            let row = self.first + ((y - top) / step) as usize;
            if row < self.count() {
                self.row = row;
                self.activate();
            }
        }
    }
}
include!("updates_view.rs");
#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
