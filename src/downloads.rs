//! Native WebView2 download destinations and explicit save / open decisions.
//! COM objects never leave the GUI apartment. Disk checks use a worker.
use crate::gfx::Canvas;
use ::windows::core::{Interface, Result as WinResult, HSTRING, PWSTR};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
use webview2_com::{
    CoTaskMemPWSTR, DownloadStartingEventHandler, Microsoft::Web::WebView2::Win32::*,
};
#[path = "download_files.rs"]
mod files;
use files::{Identity, Target};
include!("downloads_view.rs");

type Outcome<T> = Result<T, &'static str>;
const UNAVAILABLE: &str = "Браузер прервал загрузку. Повтори её на сайте.";
const SOURCE: &str = "Разрешены только прямые загрузки с сайтов HTTPS.";
const UNSUPPORTED: &str = "Выбери EXE, MSI, ZIP, 7Z или RAR с обычным именем файла.";
const MAX_ACTIVE: usize = 3;
const INTERVAL: Duration = Duration::from_millis(250);

/// Uri is the browser's parsed URL. Reject credentials and ambiguous authority
/// forms. Only the origin, never cookies, signed URL or query, goes to history.
fn origin(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    if host.len() > 100
        || url
            .chars()
            .any(|c| c == '\\' || c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let domain = if let Some((domain, port)) = host.split_once(':') {
        if port.is_empty()
            || !port.bytes().all(|b| b.is_ascii_digit())
            || port.parse::<u16>().ok()? == 0
        {
            return None;
        }
        domain
    } else {
        host
    };
    let valid = domain.contains('.')
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        });
    valid.then_some(host)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Exe,
    Msi,
    Archive,
}
fn kind(name: &str) -> Option<Kind> {
    if name.encode_utf16().count() > 112
        || name.starts_with(['.', ' '])
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-()[]+!,#'".contains(c))
    {
        return None;
    }
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || stem.ends_with([' ', '.']) {
        return None;
    }
    let device = stem.split('.').next()?.trim_end().to_ascii_lowercase();
    if matches!(device.as_str(), "con" | "prn" | "aux" | "nul")
        || ((device.starts_with("com") || device.starts_with("lpt"))
            && device.chars().count() == 4
            && device.ends_with([
                '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
            ]))
    {
        return None;
    }
    let result = match ext.to_ascii_lowercase().as_str() {
        "exe" => Kind::Exe,
        "msi" => Kind::Msi,
        "zip" | "rar" | "7z" => Kind::Archive,
        _ => return None,
    };
    if result != Kind::Archive
        && stem.rsplit_once('.').is_some_and(|(_, e)| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "zip"
                    | "rar"
                    | "7z"
                    | "doc"
                    | "docx"
                    | "jpg"
                    | "jpeg"
                    | "png"
                    | "txt"
                    | "pdf"
                    | "mp4"
                    | "lnk"
            )
        })
    {
        return None;
    }
    Some(result)
}

struct Pending {
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: Option<ICoreWebView2Deferral>,
    operation: ICoreWebView2DownloadOperation,
    name: String,
    host: String,
    total: u64,
}
impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(d) = self.deferral.take() {
            unsafe {
                let _ = self.args.SetCancel(true);
                let _ = d.Complete();
            }
        }
    }
}
unsafe fn get_string(read: impl FnOnce(*mut PWSTR) -> WinResult<()>) -> Outcome<String> {
    let mut ptr = PWSTR::null();
    read(&mut ptr).map_err(|_| UNAVAILABLE)?;
    if ptr.is_null() {
        return Err(UNAVAILABLE);
    }
    Ok(CoTaskMemPWSTR::from(ptr).to_string())
}
fn size(op: &ICoreWebView2DownloadOperation) -> u64 {
    let mut total = -1;
    unsafe {
        let _ = op.TotalBytesToReceive(&mut total);
    }
    total.max(0) as u64
}
impl Pending {
    unsafe fn new(args: ICoreWebView2DownloadStartingEventArgs) -> Outcome<Self> {
        let operation = args.DownloadOperation().map_err(|_| UNAVAILABLE)?;
        let url = get_string(|p| operation.Uri(p))?;
        let host = origin(&url).ok_or(SOURCE)?.to_owned();
        // Ignore the proposed directory. WebView2 supplies a full local path.
        let proposed = get_string(|p| args.ResultFilePath(p))?;
        let name = Path::new(&proposed)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(UNSUPPORTED)?
            .to_owned();
        kind(&name).ok_or(UNSUPPORTED)?;
        let total = size(&operation);
        let deferral = Some(args.GetDeferral().map_err(|_| UNAVAILABLE)?);
        Ok(Self {
            args,
            deferral,
            operation,
            name,
            host,
            total,
        })
    }
    fn save(mut self) -> Outcome<Entry> {
        let (target, path, guard) = Target::reserve(&self.name, &self.host)?;
        unsafe {
            self.args
                .SetResultFilePath(&HSTRING::from(path.as_os_str()))
                .map_err(|_| UNAVAILABLE)?;
            self.args.SetCancel(false).map_err(|_| UNAVAILABLE)?;
            self.deferral
                .take()
                .ok_or(UNAVAILABLE)?
                .Complete()
                .map_err(|_| UNAVAILABLE)?;
        }
        Ok(Entry {
            target,
            total: self.total,
            received: 0,
            state: State::Running(Transfer {
                op: self.operation.clone(),
                path,
                _guard: guard,
            }),
        })
    }
}

#[derive(Default)]
struct Inbox {
    incoming: RefCell<Option<Outcome<Pending>>>,
    blocked: Cell<bool>,
    full: Cell<bool>,
}
#[derive(Clone)]
pub struct DownloadSink(Weak<Inbox>);
impl DownloadSink {
    pub unsafe fn register(&self, web: &ICoreWebView2) -> WinResult<()> {
        let weak = self.0.clone();
        let mut token = 0;
        web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    // Fail closed for a late callback, rejection or lost UI.
                    args.SetCancel(true)?;
                    args.SetHandled(true)?;
                    if let Some(inbox) = weak.upgrade() {
                        if !inbox.blocked.replace(true) {
                            let event = if inbox.full.get() {
                                Err("Дождись завершения одной из трёх загрузок.")
                            } else {
                                Pending::new(args)
                            };
                            *inbox.incoming.borrow_mut() = Some(event);
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )
    }
}
struct Transfer {
    op: ICoreWebView2DownloadOperation,
    path: PathBuf,
    _guard: files::Guard,
}
enum State {
    Running(Transfer),
    Checking(Receiver<Outcome<Identity>>),
    Ready(Identity),
    Failed(&'static str),
}
struct Entry {
    target: Target,
    total: u64,
    received: u64,
    state: State,
}
impl Entry {
    fn active(&self) -> bool {
        matches!(self.state, State::Running(_) | State::Checking(_))
    }
    fn poll(&mut self) -> Outcome<bool> {
        match &self.state {
            State::Running(t) => unsafe {
                let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                t.op.State(&mut state).map_err(|_| UNAVAILABLE)?;
                let mut received = 0;
                t.op.BytesReceived(&mut received).map_err(|_| UNAVAILABLE)?;
                let total = size(&t.op);
                let changed = received.max(0) as u64 != self.received || total != self.total;
                self.received = received.max(0) as u64;
                self.total = total;
                if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                    return Ok(changed);
                }
                if state != COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                    let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
                    let _ = t.op.InterruptReason(&mut why);
                    return Err(match why {
                        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => {
                            "Загрузка отменена."
                        }
                        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => {
                            "Недостаточно места на диске."
                        }
                        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
                        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED
                        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS => {
                            "Загрузка заблокирована средствами защиты."
                        }
                        _ => UNAVAILABLE,
                    });
                }
                let actual = get_string(|p| t.op.ResultFilePath(p))?;
                let source = get_string(|p| t.op.Uri(p))?;
                if Path::new(&actual) != t.path
                    || self.target.path()? != t.path
                    || origin(&source) != Some(self.target.host.as_str())
                {
                    return Err("Источник или путь файла изменился. Запуск запрещён.");
                }
                let target = self.target.clone();
                let bytes = self.received;
                let path = t.path.clone();
                let (tx, rx) = mpsc::channel();
                std::thread::Builder::new()
                    .name("orbit-check-download".into())
                    .spawn(move || {
                        let _ = tx.send(target.verify(&path, bytes));
                    })
                    .map_err(|_| files::CHECK_FAILED)?;
                self.state = State::Checking(rx);
                Ok(true)
            },
            State::Checking(rx) => {
                match rx.try_recv() {
                    Err(TryRecvError::Empty) => return Ok(false),
                    Err(TryRecvError::Disconnected) => return Err(files::CHECK_FAILED),
                    Ok(result) => {
                        let id = result?;
                        self.received = id.size;
                        self.total = id.size;
                        self.state = State::Ready(id);
                    }
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Save,
    Cancel,
    Open,
}
#[derive(Default)]
pub struct Downloads {
    pub active: bool,
    inbox: Rc<Inbox>,
    pending: Option<Pending>,
    rows: Vec<Entry>,
    loaded: bool,
    row: usize,
    first: usize,
    last: Option<Instant>,
    dialog: Option<Dialog>,
    yes: bool,
    notice: Option<&'static str>,
}

impl Downloads {
    pub(crate) fn prompt(&self) -> bool {
        self.dialog == Some(Dialog::Save) && self.pending.is_some()
    }
    #[cfg(test)]
    pub(crate) fn complete(&self) -> bool {
        self.rows
            .first()
            .is_some_and(|r| matches!(r.state, State::Ready(_)))
    }
    #[cfg(test)]
    pub(crate) fn diagnostic(&self) -> String {
        if let Some(msg) = self.notice {
            return msg.into();
        }
        if self.prompt() {
            return "save prompt".into();
        }
        match self.rows.first() {
            None => "no request".into(),
            Some(e) => match &e.state {
                State::Ready(_) => "complete".into(),
                State::Running(_) => format!("running {} / {}", e.received, e.total),
                State::Checking(_) => "checking".into(),
                State::Failed(msg) => msg.to_string(),
            },
        }
    }
    pub fn sink(&self) -> DownloadSink {
        DownloadSink(Rc::downgrade(&self.inbox))
    }
    pub fn count_active(&self) -> usize {
        self.rows.iter().filter(|e| e.active()).count()
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.inbox.incoming.borrow().is_some() || self.count_active() > 0
    }
    pub fn open(&mut self) {
        self.active = true;
        self.inbox.blocked.set(true);
        if !self.loaded {
            self.loaded = true;
            self.rows = files::history();
        }
    }
    fn close(&mut self) {
        self.active = false;
        self.inbox.blocked.set(false);
        self.notice = None;
    }
    pub fn tick(&mut self) -> bool {
        let next = self.inbox.incoming.borrow_mut().take();
        let mut dirty = next.is_some();
        if let Some(event) = next {
            self.open();
            match event {
                Ok(p) => {
                    self.pending = Some(p);
                    self.dialog = Some(Dialog::Save);
                    self.yes = false;
                    self.notice = None;
                }
                Err(reason) => self.notice = Some(reason),
            }
        }
        if self.last.is_none_or(|t| t.elapsed() >= INTERVAL) {
            self.last = Some(Instant::now());
            let mut save = false;
            for (i, e) in self.rows.iter_mut().enumerate().filter(|(_, e)| e.active()) {
                let changed = e.poll().unwrap_or_else(|error| {
                    e.state = State::Failed(error);
                    true
                });
                if changed {
                    dirty |= self.active || !e.active();
                    save |= matches!(e.state, State::Ready(_));
                    if i == self.row
                        && self.dialog == Some(Dialog::Cancel)
                        && !matches!(e.state, State::Running(_))
                    {
                        // A completing transfer never changes a cancellation into a launch.
                        self.dialog = None;
                        self.yes = false;
                    }
                }
            }
            if save && files::remember(&self.rows).is_err() {
                self.notice = Some("История не сохранена. Файлы останутся в папке загрузок.");
            }
            self.inbox.full.set(self.count_active() >= MAX_ACTIVE);
        }
        dirty
    }
    fn decide(&mut self, yes: bool) {
        match self.dialog.take() {
            Some(Dialog::Save) => {
                if let Some(p) = self.pending.take() {
                    if yes {
                        match p.save() {
                            Ok(row) => {
                                self.rows.insert(0, row);
                                self.row = 0;
                                self.first = 0;
                                self.inbox.full.set(self.count_active() >= MAX_ACTIVE);
                            }
                            Err(reason) => self.notice = Some(reason),
                        }
                    } else {
                        drop(p);
                        self.close();
                    }
                }
            }
            Some(Dialog::Cancel) if yes => {
                if let Some(Entry {
                    state: State::Running(t),
                    ..
                }) = self.rows.get(self.row)
                {
                    if unsafe { t.op.Cancel() }.is_err() {
                        self.notice = Some("Не удалось отменить загрузку.");
                    }
                }
            }
            Some(Dialog::Open) if yes => {
                if let Some(Entry {
                    target,
                    state: State::Ready(id),
                    ..
                }) = self.rows.get(self.row)
                {
                    self.notice=Some(match target.launch(*id){
                        Ok(()) if kind(&target.name)==Some(Kind::Archive)=>"Распакуй архив и выбери папку игры в «Добавить игры».",
                        Ok(())=>"Запрос передан Windows. Установленную игру можно добавить в библиотеку.",
                        Err(e)=>e
                    });
                }
            }
            _ => {}
        }
        self.yes = false;
    }
    pub fn key(&mut self, k: usize) {
        if self.dialog.is_some() {
            match k {
                27 => self.decide(false),
                37 => self.yes = false,
                39 => self.yes = true,
                13 | 32 => self.decide(self.yes),
                _ => {}
            }
            return;
        }
        if matches!(k, 27 | 37) {
            self.close();
            return;
        }
        self.notice = None;
        let end = self.rows.len().saturating_sub(1);
        self.row = match k {
            13 | 32 | 39 => {
                if let Some(e) = self.rows.get(self.row) {
                    self.dialog = match e.state {
                        State::Ready(_) => Some(Dialog::Open),
                        State::Running(_) => Some(Dialog::Cancel),
                        State::Failed(msg) => {
                            self.notice = Some(msg);
                            None
                        }
                        State::Checking(_) => None,
                    };
                    self.yes = false;
                }
                return;
            }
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
        if self.dialog.is_some() {
            if (588. ..662.).contains(&y) {
                if (420. ..780.).contains(&x) {
                    self.decide(false);
                } else if (820. ..1180.).contains(&x) {
                    self.decide(true);
                }
            }
            return;
        }
        if y < 127. && (x < 154. || x > 1420.) {
            self.close();
            return;
        }
        if (86. ..1492.).contains(&x)
            && (TOP..TOP + STEP * PAGE as f32).contains(&y)
            && (y - TOP) % STEP < STEP - 14.
        {
            let i = self.first + ((y - TOP) / STEP) as usize;
            if i < self.rows.len() {
                self.row = i;
                self.key(13);
            }
        }
    }
}
#[cfg(test)]
#[path = "downloads_tests.rs"]
mod tests;
