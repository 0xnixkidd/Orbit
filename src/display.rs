//! Single-monitor display previews. The UI owns the timeout and the Preview guard.
use ::windows::{
    core::PCWSTR,
    Win32::{Foundation::HWND, Graphics::Gdi::*, UI::WindowsAndMessaging::IsWindow},
};

const CHANGED: &str = "Экран или его настройки изменились. Открой настройки экрана заново.";
const UNAVAILABLE: &str = "Не удалось определить активный экран. Проверь подключение.";
const UNSUPPORTED: &str = "Экран не поддерживает это сочетание разрешения и частоты.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    pub hz: u32,
}

#[derive(Clone, Debug)]
pub struct Display {
    pub current: Mode,
    pub modes: Vec<Mode>,
    hwnd: isize,
    device: Device,
    original: State,
}

// A GDI name such as DISPLAY1 can be reassigned after an HDMI hotplug. Track
// all attached active targets (including cloned outputs) by interface path.
#[derive(Clone, Debug)]
struct Device {
    name: [u16; 32],
    monitors: Vec<Vec<u16>>,
    #[cfg(test)]
    simulated: Option<std::sync::Arc<std::sync::Mutex<Simulated>>>,
}

fn window_device(hwnd: isize) -> Result<[u16; 32], String> {
    let window = HWND(hwnd as *mut _);
    if hwnd == 0 || !unsafe { IsWindow(Some(window)) }.as_bool() {
        return Err(UNAVAILABLE.into());
    }
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONULL) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if monitor.is_invalid()
        || !unsafe { GetMonitorInfoW(monitor, std::ptr::addr_of_mut!(info).cast()) }.as_bool()
        || info.szDevice[0] == 0
        || !info.szDevice.contains(&0)
    {
        return Err(UNAVAILABLE.into());
    }
    Ok(info.szDevice)
}

impl Device {
    fn identify(name: [u16; 32]) -> Result<Self, String> {
        const INTERFACE_NAME: u32 = 1; // EDD_GET_DEVICE_INTERFACE_NAME
        let mut monitors = Vec::new();
        for i in 0.. {
            let mut monitor = DISPLAY_DEVICEW {
                cb: size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            if !unsafe {
                EnumDisplayDevicesW(PCWSTR(name.as_ptr()), i, &mut monitor, INTERFACE_NAME)
            }
            .as_bool()
            {
                break;
            }
            if monitor.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) {
                let id = monitor
                    .DeviceID
                    .split(|&v| v == 0)
                    .next()
                    .unwrap_or_default();
                if id.is_empty() {
                    return Err(UNAVAILABLE.into());
                }
                monitors.push(id.to_vec());
            }
        }
        if monitors.is_empty() {
            return Err(UNAVAILABLE.into());
        }
        monitors.sort_unstable();
        Ok(Self {
            name,
            monitors,
            #[cfg(test)]
            simulated: None,
        })
    }

    fn query(&self, index: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
        let mut dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // Do not request raw timings or modes for other rotations.
        unsafe {
            EnumDisplaySettingsExW(
                PCWSTR(self.name.as_ptr()),
                index,
                &mut dm,
                ENUM_DISPLAY_SETTINGS_FLAGS(0),
            )
        }
        .as_bool()
        .then_some(dm)
    }

    fn current(&self) -> Result<DEVMODEW, String> {
        #[cfg(test)]
        if let Some(sim) = &self.simulated {
            let sim = sim.lock().unwrap();
            return if sim.connected {
                Ok(fake_mode(sim.live))
            } else {
                Err(CHANGED.into())
            };
        }
        if self.monitors != Self::identify(self.name)?.monitors {
            return Err(CHANGED.into());
        }
        self.query(ENUM_CURRENT_SETTINGS)
            .ok_or_else(|| CHANGED.into())
    }

    fn available(&self) -> impl Iterator<Item = DEVMODEW> + '_ {
        (0..)
            .map_while(|i| self.query(ENUM_DISPLAY_SETTINGS_MODE(i)))
            .filter(|dm| State::from(dm).usable())
    }

    // The only call site that can change a system setting. Completely absent
    // from test binaries, including any accidental calls outside our fixtures.
    fn change(&self, mode: &DEVMODEW, flags: CDS_TYPE) -> Result<(), String> {
        #[cfg(test)]
        {
            let Some(sim) = &self.simulated else {
                return Err("Изменение экрана отключено в тестах.".into());
            };
            let mut sim = sim.lock().unwrap();
            if !sim.connected {
                return Err(CHANGED.into());
            }
            if flags.contains(CDS_UPDATEREGISTRY) {
                sim.saved = State::from(mode).mode;
            } else if flags != CDS_TEST {
                sim.live = State::from(mode).mode;
            }
            Ok(())
        }
        #[cfg(not(test))]
        {
            let mut dm = *mode;
            // Keep only display timing fields. Never reposition a monitor,
            // change the primary display, or modify the desktop topology.
            dm.dmSize = size_of::<DEVMODEW>() as u16;
            dm.dmDriverExtra = 0;
            dm.dmFields &= DM_PELSWIDTH
                | DM_PELSHEIGHT
                | DM_DISPLAYFREQUENCY
                | DM_BITSPERPEL
                | DM_DISPLAYFLAGS
                | DM_DISPLAYORIENTATION;
            let status = unsafe {
                ChangeDisplaySettingsExW(PCWSTR(self.name.as_ptr()), Some(&dm), None, flags, None)
            };
            status_result(status)
        }
    }
}

fn status_result(status: DISP_CHANGE) -> Result<(), String> {
    Err(match status {
        DISP_CHANGE_SUCCESSFUL => return Ok(()),
        DISP_CHANGE_BADMODE => UNSUPPORTED,
        DISP_CHANGE_NOTUPDATED => "Windows не удалось сохранить параметры экрана.",
        DISP_CHANGE_RESTART => "Для этого режима Windows требует перезагрузку.",
        DISP_CHANGE_BADDUALVIEW => "Этот режим недоступен при текущем подключении экранов.",
        _ => "Драйвер дисплея отклонил изменение режима.",
    }
    .to_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct State {
    mode: Mode,
    bits: u32,
    rotation: u32,
    interlaced: bool,
}
impl From<&DEVMODEW> for State {
    fn from(dm: &DEVMODEW) -> Self {
        // EnumDisplaySettingsExW fills the display arms of the DEVMODE unions.
        Self {
            mode: Mode {
                w: dm.dmPelsWidth,
                h: dm.dmPelsHeight,
                hz: dm.dmDisplayFrequency,
            },
            bits: dm.dmBitsPerPel,
            rotation: unsafe { dm.Anonymous1.Anonymous2.dmDisplayOrientation.0 },
            interlaced: unsafe { dm.Anonymous2.dmDisplayFlags } & DM_INTERLACED.0 != 0,
        }
    }
}
impl State {
    fn usable(self) -> bool {
        let Mode { w, h, hz } = self.mode;
        self.bits == 32 && !self.interlaced && w.min(h) >= 480 && w.max(h) >= 640 && hz >= 23
    }
}

pub fn read(hwnd: isize) -> Result<Display, String> {
    let device = Device::identify(window_device(hwnd)?)?;
    let original = State::from(&device.current()?);
    let current = original.mode;
    let mut modes = vec![current];
    modes.extend(device.available().map(|dm| State::from(&dm).mode));
    modes.sort_unstable_by_key(|mode| (mode.w, mode.h, mode.hz));
    modes.dedup();
    Ok(Display {
        current,
        modes,
        hwnd,
        device,
        original,
    })
}

struct Trial {
    device: Device,
    old: DEVMODEW,
    new: DEVMODEW,
}

#[must_use = "Keep the guard alive until confirmation or timeout"]
pub struct Preview {
    trial: Option<Trial>,
}

pub fn preview(display: &Display, next: Mode) -> Result<Preview, String> {
    if !display.modes.contains(&next) {
        return Err(UNSUPPORTED.into());
    }
    if next == display.current {
        return Ok(Preview { trial: None });
    }
    let device = &display.device;
    if display.hwnd != 0 && window_device(display.hwnd)? != device.name {
        return Err(CHANGED.into());
    }
    let old = device.current()?;
    if State::from(&old) != display.original {
        return Err(CHANGED.into());
    }
    let new = if display.hwnd == 0 {
        #[cfg(test)]
        {
            fake_mode(next)
        }
        #[cfg(not(test))]
        {
            return Err(UNAVAILABLE.into());
        }
    } else {
        device
            .available()
            .find(|dm| State::from(dm).mode == next)
            .ok_or_else(|| UNSUPPORTED.to_owned())?
    };
    // Verify the return route as well as the requested mode. CDS_TEST never
    // applies settings. Only the user's later confirmation can save them.
    device.change(&old, CDS_TEST)?;
    device.change(&new, CDS_TEST)?;
    if State::from(&device.current()?) != display.original {
        return Err(CHANGED.into());
    }
    device.change(&new, CDS_FULLSCREEN)?;
    let guard = Preview {
        trial: Some(Trial {
            device: device.clone(),
            old,
            new,
        }),
    };
    let actual = device.current()?;
    if State::from(&actual) != State::from(&new) {
        // Some drivers silently substitute another timing. Undo it immediately
        // while the target is still known rather than ask to confirm a mismatch.
        device.change(&old, CDS_TYPE(0))?;
        return Err(UNSUPPORTED.into());
    }
    Ok(guard)
}

impl Preview {
    pub fn confirm(&mut self) -> Result<(), String> {
        let Some(t) = &self.trial else {
            return Ok(());
        };
        if State::from(&t.device.current()?) != State::from(&t.new) {
            return Err(CHANGED.into());
        }
        // The requested timing is already live. Persist it for this user only,
        // without causing a second blank screen or restarting other outputs.
        t.device.change(&t.new, CDS_UPDATEREGISTRY | CDS_NORESET)?;
        self.trial = None;
        Ok(())
    }
    pub fn revert(&mut self) -> Result<(), String> {
        let Some(t) = &self.trial else {
            return Ok(());
        };
        let actual = State::from(&t.device.current()?);
        let original = State::from(&t.old);
        if actual != original {
            if actual != State::from(&t.new) {
                // Another application or Windows changed the mode independently.
                self.trial = None;
                return Err(CHANGED.into());
            }
            t.device.change(&t.old, CDS_TYPE(0))?;
            if State::from(&t.device.current()?) != original {
                return Err("Не удалось восстановить прежний режим экрана.".into());
            }
        }
        self.trial = None;
        Ok(())
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.revert();
    }
}

#[cfg(test)]
#[derive(Debug)]
struct Simulated {
    live: Mode,
    saved: Mode,
    connected: bool,
}

#[cfg(test)]
fn fake_mode(m: Mode) -> DEVMODEW {
    DEVMODEW {
        dmPelsWidth: m.w,
        dmPelsHeight: m.h,
        dmDisplayFrequency: m.hz,
        dmBitsPerPel: 32,
        ..Default::default()
    }
}

#[cfg(test)]
pub fn fixture() -> Display {
    let current = Mode {
        w: 1920,
        h: 1080,
        hz: 60,
    };
    Display {
        current,
        modes: vec![
            Mode {
                w: 1280,
                h: 720,
                hz: 60,
            },
            Mode { hz: 50, ..current },
            current,
        ],
        hwnd: 0,
        device: Device {
            name: [0; 32],
            monitors: vec![],
            simulated: Some(std::sync::Arc::new(std::sync::Mutex::new(Simulated {
                live: current,
                saved: current,
                connected: true,
            }))),
        },
        original: State {
            mode: current,
            bits: 32,
            rotation: 0,
            interlaced: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progressive_tv_modes_only() {
        let mut state = fixture().original;
        for hz in [23, 24, 25, 30, 50, 59, 60, 120, 144] {
            state.mode.hz = hz;
            assert!(state.usable());
        }
        state.mode.hz = 1;
        assert!(!state.usable());
        state.mode.hz = 60;
        assert!(!State {
            interlaced: true,
            ..state
        }
        .usable());
        assert!(!State { bits: 16, ..state }.usable());
    }
    #[test]
    fn preview_never_saves_until_confirmed() {
        let d = fixture();
        let sim = d.device.simulated.as_ref().unwrap();
        let mut p = preview(&d, d.modes[0]).unwrap();
        assert_eq!(sim.lock().unwrap().live, d.modes[0]);
        assert_eq!(sim.lock().unwrap().saved, d.current);
        p.revert().unwrap();
        p.revert().unwrap();
        assert_eq!(sim.lock().unwrap().live, d.current);
        drop(preview(&d, d.modes[0]).unwrap());
        assert_eq!(sim.lock().unwrap().live, d.current);
        preview(&d, d.modes[1]).unwrap().confirm().unwrap();
        assert_eq!(sim.lock().unwrap().live, d.modes[1]);
        assert_eq!(sim.lock().unwrap().saved, d.modes[1]);
        assert!(preview(&d, d.modes[0]).is_err());
    }
    #[test]
    fn leave_changed_or_disconnected_targets_alone() {
        let d = fixture();
        let sim = d.device.simulated.as_ref().unwrap();
        let mut p = preview(&d, d.modes[0]).unwrap();
        sim.lock().unwrap().connected = false;
        assert!(p.confirm().is_err());
        assert!(p.revert().is_err());
        assert_eq!(sim.lock().unwrap().saved, d.current);
        sim.lock().unwrap().connected = true;
        sim.lock().unwrap().live = d.modes[1];
        drop(p);
        assert_eq!(sim.lock().unwrap().live, d.modes[1]);
    }
    #[test]
    fn rejected_modes_are_errors() {
        let d = fixture();
        assert!(preview(
            &d,
            Mode {
                hz: 77,
                ..d.current
            }
        )
        .is_err());
        assert!(status_result(DISP_CHANGE_SUCCESSFUL).is_ok());
        for code in [
            DISP_CHANGE_RESTART,
            DISP_CHANGE_NOTUPDATED,
            DISP_CHANGE_BADMODE,
            DISP_CHANGE_FAILED,
        ] {
            assert!(status_result(code).is_err());
        }
    }
}
