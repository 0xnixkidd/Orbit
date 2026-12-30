//! Native Windows services used by Orbit TV. All strings sent to Windows are UTF-16.
use std::cell::Cell;
use std::ffi::{c_void, OsStr, OsString};
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Default)]
struct ControllerState {
    packet: u32,
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}

#[repr(C)]
#[derive(Default)]
struct LocalTime {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        key: isize,
        subkey: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        bytes: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        key: isize,
        subkey: *const u16,
        name: *const u16,
        kind: u32,
        data: *const c_void,
        bytes: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(key: isize, subkey: *const u16, name: *const u16) -> i32;
}

#[link(name = "xinput9_1_0")]
extern "system" {
    fn XInputGetState(index: u32, state: *mut ControllerState) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(now: *mut LocalTime);
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

const HKCU: isize = 0x8000_0001u32 as i32 as isize;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "OrbitTV";

fn startup_command() -> Result<Vec<u16>, String> {
    let exe = std::env::current_exe().map_err(|_| "Не удалось найти файл Orbit TV.")?;
    let mut command = OsString::from("\"");
    command.push(exe);
    command.push("\" --autostart");
    let data = wide(&command);
    if data.len() > 261 {
        return Err(
            "Путь для автозапуска слишком длинный. Переместите Orbit TV ближе к корню диска."
                .into(),
        );
    }
    Ok(data)
}

pub fn autostart() -> bool {
    let Ok(expected) = startup_command() else {
        return false;
    };
    let key = wide(OsStr::new(RUN));
    let name = wide(OsStr::new(VALUE));
    let mut data = vec![0u16; expected.len()];
    let mut bytes = (data.len() * size_of::<u16>()) as u32;
    const RRF_RT_REG_SZ: u32 = 2;
    let status = unsafe {
        RegGetValueW(
            HKCU,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    status == 0 && data == expected && bytes as usize == data.len() * size_of::<u16>()
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let key = wide(OsStr::new(RUN));
    let name = wide(OsStr::new(VALUE));
    let status = if enabled {
        let data = startup_command()?;
        const REG_SZ: u32 = 1;
        unsafe {
            RegSetKeyValueW(
                HKCU,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * size_of::<u16>()) as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKCU, key.as_ptr(), name.as_ptr()) }
    };
    match status {
        0 => Ok(()),
        2 | 3 if !enabled => Ok(()), // Already absent.
        5 => Err("Windows запретила изменение автозапуска.".into()),
        code => Err(format!(
            "Не удалось изменить автозапуск. Код Windows {code}."
        )),
    }
}

thread_local! { static SCROLL:Cell<i32>=const{Cell::new(0)}; }
pub fn browser_scroll() -> i32 {
    SCROLL.get()
}
pub fn pad() -> Option<u16> {
    SCROLL.set(0);
    // Empty XInput slots can be expensive to poll. Look for new controllers twice a second.
    thread_local! {
        static SLOT: Cell<(u32, Option<Instant>)> = const { Cell::new((0, None)) };
    }
    SLOT.with(|slot| {
        let (first, retry) = slot.get();
        if retry.is_some_and(|when| when > Instant::now()) {
            return None;
        }
        for offset in 0..4 {
            let index = (first + offset) % 4;
            let mut state = ControllerState::default();
            if unsafe { XInputGetState(index, &mut state) } != 0 {
                continue;
            }
            slot.set((index, None));
            let mut mask = state.buttons;
            const LIMIT: i16 = 16_000;
            SCROLL.set(i32::from(state.ry < -LIMIT) - i32::from(state.ry > LIMIT));
            if state.ly > LIMIT {
                mask |= 0x0001;
            }
            if state.ly < -LIMIT {
                mask |= 0x0002;
            }
            if state.lx < -LIMIT {
                mask |= 0x0004;
            }
            if state.lx > LIMIT {
                mask |= 0x0008;
            }
            return Some(mask);
        }
        slot.set((0, Some(Instant::now() + Duration::from_millis(500))));
        None
    })
}

pub fn time() -> String {
    let mut now = LocalTime::default();
    unsafe { GetLocalTime(&mut now) };
    format!("{:02}:{:02}", now.hour, now.minute)
}
