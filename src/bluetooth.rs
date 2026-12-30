//! Bluetooth settings for keyboards, controllers and audio accessories.
use crate::gfx::Canvas;
use ::windows::{
    core::{GUID, HSTRING},
    Devices::Bluetooth::BluetoothLEDevice,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Instant,
};
#[path = "bluetooth_api.rs"]
mod api;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Device {
    id: HSTRING,
    name: String,
    address: String,
    le: bool,
    paired: bool,
    connected: bool,
    pairable: bool,
    container: Option<GUID>,
}
impl Device {
    fn subtitle(&self) -> String {
        let protocol = if self.le { "Bluetooth LE" } else { "Bluetooth" };
        if self.address.is_empty() {
            protocol.into()
        } else {
            format!("{protocol}   ·   {}", self.address)
        }
    }
    fn status(&self) -> &'static str {
        if self.connected {
            "Подключено"
        } else if self.paired {
            "Сопряжено"
        } else {
            "Доступно"
        }
    }
}
struct Message {
    device: Device,
    hold: Option<BluetoothLEDevice>,
}
enum Event {
    Progress(Vec<Device>),
    Finished(Result<Vec<Device>, &'static str>),
    Result(Result<Message, &'static str>),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Known,
    Scan,
    Pair,
    Connect,
}
struct Task {
    job: Job,
    rx: mpsc::Receiver<Event>,
    cancel: Arc<AtomicBool>,
    start: Instant,
}
impl Drop for Task {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Dialog {
    Choose(Device),
    Settings,
}
#[derive(Default)]
pub struct Bluetooth {
    pub active: bool,
    hwnd: isize,
    devices: Vec<Device>,
    links: Vec<(HSTRING, BluetoothLEDevice)>,
    task: Option<Task>,
    dialog: Option<Dialog>,
    confirm: bool,
    nav: usize,
    list: bool,
    row: usize,
    first: usize,
    near: bool,
    note: &'static str,
    warning: bool,
    seconds: u64,
}
const PAGE: usize = 5;
const TOP: f32 = 258.;
const STEP: f32 = 88.;
const NAV: f32 = 197.;
const NAV_STEP: f32 = 88.;
const THR: &str = "Не удалось запустить задачу Bluetooth.";
impl Bluetooth {
    pub fn open(&mut self, hwnd: isize) {
        self.hwnd = hwnd;
        self.active = true;
        self.dialog = None;
        self.list = false;
        self.nav = 0;
        if self.task.is_none() {
            self.scan(false);
        }
    }
    fn job(&self) -> Option<Job> {
        self.task.as_ref().map(|t| t.job)
    }
    fn working(&self) -> bool {
        matches!(self.job(), Some(Job::Pair | Job::Connect))
    }
    fn spawn(
        &mut self,
        job: Job,
        worker: impl FnOnce(&mpsc::Sender<Event>, &AtomicBool) -> Event + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        self.seconds = 0;
        self.warning = false;
        self.note = "";
        if std::thread::Builder::new()
            .name("orbit-bluetooth".into())
            .spawn(move || {
                let result = worker(&tx, &stop);
                let _ = tx.send(result);
            })
            .is_err()
        {
            self.warn(THR);
            return;
        }
        self.task = Some(Task {
            job,
            rx,
            cancel,
            start: Instant::now(),
        });
    }
    fn scan(&mut self, near: bool) {
        if self.working() {
            return;
        }
        self.task = None;
        self.near = near;
        self.list = false;
        self.devices.clear();
        self.row = 0;
        self.first = 0;
        self.spawn(
            if near { Job::Scan } else { Job::Known },
            move |tx, stop| Event::Finished(api::scan(near, tx, stop)),
        );
    }
    fn connect(&mut self, d: Device) {
        if self.task.is_some()
            || !self.devices.contains(&d)
            || d.connected
            || !(d.pairable || d.paired)
        {
            return;
        }
        // FromIdAsync may request consent, so start it on the UI thread.
        // Only a previously paired LE device can enter this path.
        let le = if d.le && d.paired {
            BluetoothLEDevice::FromIdAsync(&d.id).ok()
        } else {
            None
        };
        self.spawn(
            if d.paired { Job::Connect } else { Job::Pair },
            move |_, _| Event::Result(api::connect(d, || le.and_then(|op| op.join().ok()))),
        );
    }
    fn replace(&mut self, devices: Vec<Device>) {
        let id = self.devices.get(self.row).map(|d| &d.id);
        let index = devices.iter().position(|d| Some(&d.id) == id);
        if index.is_none() && self.list {
            self.list = false;
        }
        self.row = index.unwrap_or(0);
        self.devices = devices;
        self.adjust();
    }
    fn adjust(&mut self) {
        self.first = self
            .first
            .min(self.row)
            .max((self.row + 1).saturating_sub(PAGE))
            .min(self.devices.len().saturating_sub(PAGE));
    }
    fn warn(&mut self, note: &'static str) {
        self.warning = true;
        self.note = note;
    }
    pub fn tick(&mut self) -> bool {
        let Some(task) = self.task.as_ref() else {
            return false;
        };
        let age = task.start.elapsed().as_secs();
        let event = match task.rx.try_recv() {
            Ok(e) => e,
            Err(mpsc::TryRecvError::Disconnected) => Event::Finished(Err(api::ERROR)),
            Err(mpsc::TryRecvError::Empty) => {
                let changed = self.seconds != age;
                self.seconds = age;
                return changed && self.active;
            }
        };
        if let Event::Progress(devices) = event {
            self.replace(devices);
            return self.active;
        }
        let job = task.job;
        self.task = None;
        match event {
            Event::Finished(Ok(devices)) => {
                self.replace(devices);
                if self.devices.is_empty() {
                    self.note = if self.near {
                        "Устройств поблизости не найдено. Включи режим сопряжения и повтори поиск."
                    } else {
                        "Чтобы добавить устройство, включи на нём режим сопряжения и выбери «Поиск устройств»."
                    };
                } else if self.near && self.nav == 0 {
                    self.list = true;
                }
            }
            Event::Result(Ok(result)) => {
                let d = result.device;
                if let Some(link) = result.hold {
                    self.links.retain(|(id, _)| id != &d.id);
                    self.links.push((d.id.clone(), link));
                }
                self.note = if d.connected {
                    "Подключение подтверждено."
                } else {
                    "Сопряжение выполнено. Включи устройство и обнови список."
                };
                if let Some(old) = self.devices.iter_mut().find(|old| old.id == d.id) {
                    *old = d;
                }
            }
            Event::Finished(Err(e)) | Event::Result(Err(e)) => self.warn(e),
            Event::Progress(_) => unreachable!(),
        }
        if job == Job::Known && self.warning {
            self.nav = 0;
        }
        self.active
    }
    fn dismiss(&mut self) {
        self.dialog = None;
        self.confirm = false;
    }
    fn close(&mut self) {
        if !self.working() {
            self.task = None;
        }
        self.active = false;
    }
    fn activate(&mut self) {
        if self.working() {
            return;
        }
        if let Some(d) = self.dialog.take() {
            if std::mem::take(&mut self.confirm) {
                match d {
                    Dialog::Choose(device) => self.connect(device),
                    Dialog::Settings => {
                        if api::settings(self.hwnd) {
                            self.note = "После изменений обнови список устройств.";
                            self.warning = false;
                        } else {
                            self.warn("Не удалось открыть параметры Bluetooth в Windows.");
                        }
                    }
                }
            }
            return;
        }
        self.confirm = false;
        if self.list {
            let Some(d) = self.devices.get(self.row).cloned() else {
                return;
            };
            if d.connected {
                self.warning = false;
                self.note = "Устройство уже подключено. Для проверки статуса обнови список.";
                return;
            }
            self.task = None;
            self.dialog = Some(Dialog::Choose(d));
        } else {
            match self.nav {
                0 if self.job() == Some(Job::Scan) => {
                    self.task = None;
                    self.note = "Поиск остановлен.";
                    self.list = !self.devices.is_empty();
                }
                0 => self.scan(true),
                1 => self.scan(false),
                _ => {
                    self.task = None;
                    self.dialog = Some(Dialog::Settings);
                }
            }
        }
    }
    pub fn key(&mut self, k: usize) {
        if k == 27 {
            if self.dialog.is_some() {
                self.dismiss();
            } else if self.list {
                self.list = false;
            } else {
                self.close();
            }
            return;
        }
        if self.working() {
            return;
        }
        if matches!(k, 13 | 32) {
            self.activate();
            return;
        }
        if self.dialog.is_some() {
            if matches!(k, 37 | 39) {
                self.confirm = k == 39;
            }
            return;
        }
        if matches!(k, 116 | 122) {
            self.scan(self.near);
            return;
        }
        if !self.list {
            match k {
                38 => self.nav = (self.nav + 2) % 3,
                40 => self.nav = (self.nav + 1) % 3,
                9 | 39 if !self.devices.is_empty() => self.list = true,
                37 => self.close(),
                _ => {}
            }
        } else {
            let end = self.devices.len().saturating_sub(1);
            match k {
                9 | 37 => self.list = false,
                38 => self.row = self.row.saturating_sub(1),
                40 => self.row = (self.row + 1).min(end),
                33 => self.row = self.row.saturating_sub(PAGE),
                34 => self.row = (self.row + PAGE).min(end),
                36 => self.row = 0,
                35 => self.row = end,
                _ => {}
            }
            self.adjust();
        }
    }
    pub fn click(&mut self, x: f32, y: f32) {
        if self.dialog.is_some() {
            if (550. ..622.).contains(&y) {
                if (424. ..782.).contains(&x) {
                    self.dismiss();
                } else if (818. ..1176.).contains(&x) {
                    self.confirm = true;
                    self.activate();
                }
            }
            return;
        }
        if y < 128. && (x < 148. || x > 1420.) {
            self.close();
            return;
        }
        if self.working() {
            return;
        }
        if (85. ..503.).contains(&x)
            && (NAV..NAV + 3. * NAV_STEP).contains(&y)
            && (y - NAV) % NAV_STEP < 72.
        {
            self.nav = ((y - NAV) / NAV_STEP) as usize;
            self.list = false;
            self.activate();
        }
        if (566. ..1513.).contains(&x)
            && (TOP..TOP + STEP * PAGE as f32).contains(&y)
            && (y - TOP) % STEP < 76.
        {
            let i = self.first + ((y - TOP) / STEP) as usize;
            if i < self.devices.len() {
                self.list = true;
                self.row = i;
                self.activate();
            }
        }
    }
}
include!("bluetooth_view.rs");
#[cfg(test)]
#[path = "bluetooth_tests.rs"]
mod tests;
