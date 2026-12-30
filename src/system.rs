//! Native Windows services used by Orbit TV. All strings sent to Windows are UTF-16.
use std::cell::Cell;
use std::ffi::{c_void, OsStr, OsString};
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

#[repr(C)]
struct OpenFileName {
    size: u32,
    owner: isize,
    instance: isize,
    filter: *const u16,
    custom_filter: *mut u16,
    custom_limit: u32,
    filter_index: u32,
    file: *mut u16,
    file_limit: u32,
    file_title: *mut u16,
    title_limit: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    extension_offset: u16,
    default_extension: *const u16,
    custom_data: isize,
    hook: usize,
    template_name: *const u16,
    reserved: *mut c_void,
    reserved_flags: u32,
    flags_ex: u32,
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<OpenFileName>() == 152);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<OpenFileName>() == 88);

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

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(dialog: *mut OpenFileName) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        owner: isize,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        directory: *const u16,
        show: i32,
    ) -> isize;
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

const VIDEO: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "m4v", "webm", "wmv", "mpg", "mpeg", "ogv", "m2ts", "flv",
];
const AUDIO: &[&str] = &[
    "mp3", "flac", "wav", "m4a", "aac", "ogg", "opus", "wma", "aiff", "aif", "alac",
];

// Reject relative names, alternate data streams, embedded NULs and shell shortcuts.
// The dialog's filter is only a convenience; text entered by hand still needs checking.
fn accepted(path: &Path, extensions: &[&str]) -> bool {
    path.is_absolute()
        && path
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|ext| extensions.iter().any(|item| item.eq_ignore_ascii_case(ext)))
        && !path.as_os_str().encode_wide().any(|unit| unit == 0)
        && !path.components().any(|part| match part {
            Component::Normal(name) => name.encode_wide().any(|c| c == b':' as u16),
            _ => false,
        })
}

fn pick(owner: isize, title: &str, label: &str, extensions: &[&str]) -> Option<PathBuf> {
    let title = wide(OsStr::new(title));
    let filter: Vec<u16> = format!("{}\0*.{}\0\0", label, extensions.join(";*."))
        .encode_utf16()
        .collect();
    let mut buffer = vec![0u16; 32_768];
    // OPENFILENAMEW has only integer fields and nullable raw pointers.
    let mut dialog: OpenFileName = unsafe { std::mem::zeroed() };
    dialog.size = size_of::<OpenFileName>() as u32;
    dialog.owner = owner;
    dialog.filter = filter.as_ptr();
    dialog.filter_index = 1;
    dialog.title = title.as_ptr();
    dialog.file = buffer.as_mut_ptr();
    dialog.file_limit = buffer.len() as u32;
    dialog.flags = 0x0000_0004 // OFN_HIDEREADONLY
        | 0x0000_0008 // OFN_NOCHANGEDIR
        | 0x0000_0800 // OFN_PATHMUSTEXIST
        | 0x0000_1000 // OFN_FILEMUSTEXIST
        | 0x0008_0000 // OFN_EXPLORER
        | 0x0010_0000 // OFN_NODEREFERENCELINKS
        | 0x0080_0000 // OFN_ENABLESIZING
        | 0x0200_0000; // OFN_DONTADDTORECENT
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let len = buffer.iter().position(|&unit| unit == 0)?;
    let path = PathBuf::from(OsString::from_wide(&buffer[..len]));
    (accepted(&path, extensions) && path.is_file()).then_some(path)
}

pub fn pick_game(owner: isize) -> Option<PathBuf> {
    pick(owner, "Выберите файл игры", "Программы (*.exe)", &["exe"])
}

pub fn pick_media(owner: isize, music: bool) -> Option<PathBuf> {
    if music {
        pick(owner, "Выберите музыку", "Аудиофайлы", AUDIO)
    } else {
        pick(owner, "Выберите видео", "Видеофайлы", VIDEO)
    }
}

pub fn open_media(path: &Path) -> Result<(), String> {
    if !accepted(path, AUDIO) && !accepted(path, VIDEO) {
        return Err("Выберите аудио- или видеофайл поддерживаемого формата.".into());
    }
    if !path.is_file() {
        return Err("Файл не найден. Проверьте путь и подключение диска.".into());
    }
    let target = path
        .canonicalize()
        .map_err(|_| "Нет доступа к медиафайлу.")?;
    if !accepted(&target, AUDIO) && !accepted(&target, VIDEO) {
        return Err("Ссылка ведёт к файлу неподдерживаемого формата.".into());
    }
    let verb = wide(OsStr::new("open"));
    let file = wide(path.as_os_str());
    // Pass the filename directly. No command interpreter, arguments or URI scheme.
    let result = unsafe { ShellExecuteW(0, verb.as_ptr(), file.as_ptr(), null(), null(), 1) };
    match result {
        33.. => Ok(()),
        2 | 3 => Err("Файл или папка не найдены.".into()),
        5 => Err("Нет доступа к медиафайлу.".into()),
        27 | 31 => Err("Назначьте проигрыватель для этого формата в параметрах Windows.".into()),
        code => Err(format!("Не удалось открыть файл. Код Windows {code}.")),
    }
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

pub fn pad() -> Option<u16> {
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
