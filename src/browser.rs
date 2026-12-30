//! Console-style game and media picker. Directory listing and scans run in workers.
use crate::{
    discovery::{self, Report},
    gfx::Canvas,
    library,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, TryRecvError},
        Arc,
    },
    thread,
};
#[derive(PartialEq, Debug, Clone, Copy)]
enum Mode {
    List,
    Reading,
    Scanning,
    Found,
    Saving,
}
struct Entry {
    path: PathBuf,
    is_folder: bool,
}
type Listing = (Option<PathBuf>, Vec<Entry>, Option<PathBuf>);
enum Notice {
    List(Result<Listing, String>),
    Progress(usize, usize),
    Done(Result<Report, String>),
    Added(Result<(usize, PathBuf), String>),
}
const VISIBLE: usize = 8;
const FIRST: f32 = 225.;
const ROW: f32 = 70.;
const L: f32 = 525.;
const W: f32 = 986.;
const WHITE: u32 = 0xffffffff;
const DIM: u32 = 0xffc8cbd1;
const BLUE: u32 = 0xffafe3ff;
pub struct Browser {
    // None means game import, Some(true) music and Some(false) video.
    music: Option<bool>,
    pending_media: Option<(PathBuf, bool)>,
    dir: Option<PathBuf>,
    items: Vec<Entry>,
    mode: Mode,
    selected: usize,
    offset: usize,
    found: Option<Report>,
    checks: Vec<bool>,
    before: usize,
    progress: (usize, usize),
    task: Option<Receiver<Notice>>,
    stop: Arc<AtomicBool>,
    error: String,
    enter: f32,
    spinner: f32,
}
impl Drop for Browser {
    fn drop(&mut self) {
        self.cancel()
    }
}
impl Browser {
    fn blank() -> Self {
        Self {
            music: None,
            pending_media: None,
            dir: None,
            items: vec![],
            mode: Mode::List,
            selected: 0,
            offset: 0,
            found: None,
            checks: vec![],
            before: 0,
            progress: (0, 0),
            task: None,
            stop: Arc::new(AtomicBool::new(false)),
            error: String::new(),
            enter: 1.,
            spinner: 0.,
        }
    }
    pub fn open() -> Self {
        let mut b = Self::blank();
        b.read(None, None);
        b
    }
    pub fn open_media(music: bool) -> Self {
        let mut b = Self::blank();
        b.music = Some(music);
        b.read(None, None);
        b
    }
    pub fn take_media(&mut self) -> Option<(PathBuf, bool)> {
        self.pending_media.take()
    }
    fn search_row(&self) -> bool {
        self.dir.is_some() && self.music.is_none()
    }
    fn entry_at(&self, row: usize) -> Option<&Entry> {
        self.items
            .get(row.checked_sub(usize::from(self.search_row()))?)
    }
    fn cancel(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.task = None;
    }
    fn begin(&mut self, mode: Mode) -> std::sync::mpsc::Sender<Notice> {
        self.cancel();
        self.stop = Arc::new(AtomicBool::new(false));
        self.error.clear();
        self.mode = mode;
        self.progress = (0, 0);
        let (tx, rx) = channel();
        self.task = Some(rx);
        tx
    }
    fn read(&mut self, dir: Option<PathBuf>, highlight: Option<PathBuf>) {
        let tx = self.begin(Mode::Reading);
        let music = self.music;
        thread::spawn(move || {
            let result = match (&dir, music) {
                (None, _) => Ok(discovery::drives()),
                (Some(p), None) => discovery::list(p),
                (Some(p), Some(music)) => discovery::media_list(p, music),
            };
            let result = result.map(|paths| {
                let entries = paths
                    .into_iter()
                    .map(|path| Entry {
                        is_folder: dir.is_none() || path.is_dir(),
                        path,
                    })
                    .collect();
                (dir, entries, highlight)
            });
            let _ = tx.send(Notice::List(result));
        });
    }
    fn search(&mut self) {
        let Some(root) = self.dir.clone() else { return };
        self.before = self.selected;
        let tx = self.begin(Mode::Scanning);
        let cancel = Arc::clone(&self.stop);
        thread::spawn(move || {
            let result =
                discovery::search(&root, &library::registered(), &cancel, |folders, hits| {
                    let _ = tx.send(Notice::Progress(folders, hits));
                });
            let _ = tx.send(Notice::Done(result));
        });
    }
    fn save(&mut self) {
        let Some(report) = &self.found else { return };
        let paths = report
            .matches
            .iter()
            .zip(&self.checks)
            .filter(|(_, v)| **v)
            .map(|(m, _)| m.path.clone())
            .collect::<Vec<_>>();
        let Some(first) = paths.first().cloned() else {
            self.error = "Сначала отметь нужные игры.".into();
            return;
        };
        let tx = self.begin(Mode::Saving);
        thread::spawn(move || {
            let _ = tx.send(Notice::Added(library::add_many(&paths).map(|n| (n, first))));
        });
    }
    fn show_results(&mut self, r: Report) {
        self.mode = Mode::Found;
        self.enter = 0.;
        self.checks = r.matches.iter().map(|m| m.recommended).collect();
        self.selected = if self.checks.iter().any(|v| *v) || self.checks.is_empty() {
            0
        } else {
            1
        };
        self.offset = 0;
        self.found = Some(r);
    }
    fn count(&self) -> usize {
        match self.mode {
            Mode::List => self.items.len() + usize::from(self.search_row()),
            Mode::Found => 1 + self.checks.len(),
            _ => 1,
        }
    }
    fn mark_count(&self) -> usize {
        self.checks.iter().filter(|v| **v).count()
    }
    fn choose(&mut self, n: usize) {
        self.selected = n.min(self.count().saturating_sub(1));
        self.offset = self
            .offset
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(VISIBLE))
            .min(self.count().saturating_sub(VISIBLE));
    }
    fn back(&mut self) -> bool {
        self.error.clear();
        match self.mode {
            Mode::Saving => {}
            Mode::Reading | Mode::Scanning => {
                self.cancel();
                self.mode = Mode::List;
                if self.dir.is_none() && self.items.is_empty() {
                    return true;
                }
            }
            Mode::Found => {
                self.mode = Mode::List;
                self.found = None;
                self.checks.clear();
                self.choose(self.before);
                self.enter = 0.;
            }
            Mode::List => {
                if let Some(dir) = &self.dir {
                    self.read(dir.parent().map(|p| p.to_owned()), Some(dir.clone()));
                } else {
                    return true;
                }
            }
        }
        false
    }
    fn enter_row(&mut self) -> bool {
        match self.mode {
            Mode::List => {
                if self.search_row() && self.selected == 0 {
                    self.search();
                } else if let Some(it) = self.entry_at(self.selected) {
                    let p = it.path.clone();
                    if it.is_folder {
                        self.read(Some(p), None)
                    } else if let Some(music) = self.music {
                        // A drive may have disappeared since the folder was read.
                        if discovery::media_allowed(&p, music) {
                            self.pending_media = Some((p, music));
                        } else {
                            self.pending_media = None;
                            self.error = "Файл недоступен. Проверь диск и обнови список.".into();
                        }
                    } else {
                        self.before = self.selected;
                        self.show_results(Report {
                            folders: 0,
                            skipped: 0,
                            matches: vec![discovery::Candidate {
                                path: p,
                                recommended: true,
                            }],
                        });
                    }
                }
            }
            Mode::Found => {
                if self.checks.is_empty() {
                    return self.back();
                }
                if self.selected == 0 {
                    self.save()
                } else {
                    let i = self.selected - 1;
                    self.checks[i] = !self.checks[i];
                }
            }
            Mode::Scanning | Mode::Reading => return self.back(),
            Mode::Saving => {}
        }
        false
    }
    pub fn key(&mut self, key: usize) -> bool {
        if self.mode == Mode::Saving {
            return false;
        }
        if matches!(key, 27 | 8 | 37) {
            return self.back();
        }
        if self.mode == Mode::List && (key == 116 || key == 88 && self.music.is_some()) {
            let highlight = self.entry_at(self.selected).map(|it| it.path.clone());
            self.read(self.dir.clone(), highlight);
            return false;
        }
        if !matches!(self.mode, Mode::List | Mode::Found) {
            return false;
        }
        self.error.clear();
        let n = self.count();
        match key {
            13 | 32 | 39 => return self.enter_row(),
            38 | 40 if n > 0 => {
                self.choose((self.selected + if key == 38 { n - 1 } else { 1 }) % n)
            }
            36 => self.choose(0),
            35 => self.choose(n.saturating_sub(1)),
            33 => self.choose(self.selected.saturating_sub(VISIBLE)),
            34 => self.choose(self.selected + VISIBLE),
            88 if self.mode == Mode::Found => {
                if self.checks.is_empty() {
                    return self.back();
                }
                self.save()
            }
            88 if self.search_row() => self.search(),
            89 if self.mode == Mode::Found => {
                let on = !self.checks.iter().all(|v| *v);
                self.checks.fill(on);
            }
            _ => {}
        }
        false
    }
    pub fn click(&mut self, x: f32, y: f32) -> bool {
        if (54.0..148.).contains(&x) && (25.0..123.).contains(&y) {
            return self.back();
        }
        if (1436.0..1540.).contains(&x) && (25.0..123.).contains(&y) && self.mode != Mode::Saving {
            self.cancel();
            return true;
        }
        if (L..L + W).contains(&x)
            && (FIRST..FIRST + VISIBLE as f32 * ROW).contains(&y)
            && matches!(self.mode, Mode::List | Mode::Found)
        {
            let n = self.offset + ((y - FIRST) / ROW) as usize;
            if n < self.count() {
                self.choose(n);
                return self.key(13);
            }
        }
        if (82.0..460.).contains(&x) && (684.0..764.).contains(&y) {
            return match self.mode {
                Mode::Found => self.key(88),
                Mode::List if self.search_row() => self.key(88),
                Mode::List => self.key(116),
                _ => self.back(),
            };
        }
        if self.mode == Mode::Found && (82.0..460.).contains(&x) && (595.0..666.).contains(&y) {
            return self.key(89);
        }
        false
    }
    pub fn animate(&self) -> bool {
        self.enter < 1. || matches!(self.mode, Mode::Scanning | Mode::Reading | Mode::Saving)
    }
    pub fn tick(&mut self, dt: f32, motion: bool) -> (bool, Option<(usize, PathBuf)>) {
        let mut changed = false;
        if self.enter < 1. {
            self.enter = if motion {
                (self.enter + dt * 5.).min(1.)
            } else {
                1.
            };
            changed = true
        }
        if self.task.is_some() && motion {
            self.spinner = (self.spinner + dt * 1.2) % 1.;
            changed = true
        }
        while let Some(rx) = &self.task {
            let event = match rx.try_recv() {
                Ok(v) => v,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.mode = if self.found.is_some() {
                        Mode::Found
                    } else {
                        Mode::List
                    };
                    self.task = None;
                    self.error = "Не удалось прочитать данные. Повтори попытку.".into();
                    changed = true;
                    break;
                }
            };
            changed = true;
            match event {
                Notice::Progress(a, b) => {
                    self.progress = (a, b);
                    continue;
                }
                Notice::List(r) => {
                    self.mode = Mode::List;
                    match r {
                        Ok((path, entries, highlight)) => {
                            self.dir = path;
                            self.items = entries;
                            self.offset = 0;
                            self.enter = 0.;
                            let pos = highlight
                                .and_then(|p| self.items.iter().position(|e| e.path == p))
                                .map(|k| k + usize::from(self.search_row()))
                                .unwrap_or(0);
                            self.choose(pos);
                        }
                        Err(e) => self.error = e,
                    }
                }
                Notice::Done(Ok(r)) => self.show_results(r),
                Notice::Done(Err(e)) => {
                    self.mode = Mode::List;
                    self.error = e;
                }
                Notice::Added(Ok(data)) => {
                    self.task = None;
                    return (true, Some(data));
                }
                Notice::Added(Err(e)) => {
                    self.mode = Mode::Found;
                    self.error = e;
                }
            }
            self.task = None;
        }
        (changed, None)
    }
}
include!("browser_view.rs");
#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
