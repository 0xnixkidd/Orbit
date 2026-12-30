//! AC values of the active Windows power plan. No DC writes or plan creation.
use std::{ffi::c_void, ptr::null_mut};

#[derive(Clone, Debug, Default)]
pub struct Power {
    pub screen: Option<u32>,
    pub sleep: Option<u32>,
    pub lid: Option<u32>,
    pub plugged: Option<bool>,
    pub battery: Option<u8>,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Guid(u32, u16, u16, [u8; 8]);

const fn guid(n: u128) -> Guid {
    Guid(
        (n >> 96) as u32,
        (n >> 80) as u16,
        (n >> 64) as u16,
        (n as u64).to_be_bytes(),
    )
}

// winnt.h: (subgroup, setting). Both timeouts are in seconds, 0 means never.
const AC: [(Guid, Guid); 3] = [
    (
        guid(0x7516b95f_f776_4464_8c53_06167f40cc99),
        guid(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e),
    ),
    (
        guid(0x238c9fa8_0aad_41ed_83f4_97be242c8f20),
        guid(0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da),
    ),
    (
        guid(0x4f971e89_eebd_4455_a8de_9e59040e7347),
        guid(0x5ca83367_6e45_459f_a27b_476b1d01c936),
    ),
];

#[repr(C)]
#[derive(Default)]
struct Status {
    ac: u8,
    battery_flags: u8,
    percent: u8,
    saver: u8,
    seconds: u32,
    full_seconds: u32,
}

// SYSTEM_POWER_CAPABILITIES has 32 one-byte fields, 3 BATTERY_REPORTING_SCALE
// pairs and 5 SYSTEM_POWER_STATE values. Preserve all fields for GetPwrCapabilities.
#[repr(C)]
#[derive(Default)]
struct Capabilities {
    buttons: [u8; 2],
    lid: u8,
    sleep_states: [u8; 3],
    other_flags: [u8; 14],
    modern_standby: u8,
    remaining_flags: [u8; 11],
    scales: [[u32; 2]; 3],
    wake_states: [u32; 5],
}
const _: () = assert!(std::mem::size_of::<Capabilities>() == 76);

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemPowerStatus(status: *mut Status) -> i32;
    fn LocalFree(ptr: *mut c_void) -> *mut c_void;
}

#[link(name = "powrprof")]
extern "system" {
    fn GetPwrCapabilities(caps: *mut Capabilities) -> u8;
    fn PowerGetActiveScheme(root: isize, plan: *mut *mut Guid) -> u32;
    fn PowerReadACValueIndex(
        root: isize,
        plan: *const Guid,
        group: *const Guid,
        key: *const Guid,
        value: *mut u32,
    ) -> u32;
    fn PowerSettingAccessCheck(access: i32, key: *const Guid) -> u32;
    fn PowerWriteACValueIndex(
        root: isize,
        plan: *const Guid,
        group: *const Guid,
        key: *const Guid,
        value: u32,
    ) -> u32;
    fn PowerSetActiveScheme(root: isize, plan: *const Guid) -> u32;
}

const CHANGED: &str = "Схема питания изменилась. Обновите настройки и повторите выбор.";
const UNAVAILABLE: &str = "Этот параметр питания недоступен на устройстве.";

fn check(code: u32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        2 | 50 | 1168 => Err(UNAVAILABLE.into()),
        5 | 1260 | 1640 => Err("Windows запрещает изменение этих настроек питания.".into()),
        87 => Err("Схема питания не поддерживает это значение.".into()),
        _ => Err(format!(
            "Не удалось обратиться к схеме питания. Код Windows {code}."
        )),
    }
}

fn status_data(s: Status) -> Power {
    Power {
        plugged: match s.ac {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        battery: (s.battery_flags & 128 == 0 && s.percent <= 100).then_some(s.percent),
        ..Power::default()
    }
}

impl Capabilities {
    fn read() -> Self {
        let mut caps = Self::default();
        if unsafe { GetPwrCapabilities(&mut caps) } == 0 {
            return Self::default();
        }
        caps
    }
    fn sleep(&self) -> bool {
        self.modern_standby != 0 || self.sleep_states.iter().any(|&s| s != 0)
    }
    fn supports(&self, item: usize, value: u32) -> bool {
        match item {
            0 => true,
            1 => self.sleep(),
            // Hibernate and shut down are displayed but never chosen by Orbit.
            2 => self.lid != 0 && (value == 0 || (value == 1 && self.sleep())),
            _ => false,
        }
    }
}

trait Plans {
    fn active(&self) -> Result<Guid, String>;
    fn value(&self, plan: Guid, item: usize) -> Result<u32, String>;
    fn write(&self, plan: Guid, item: usize, value: u32) -> Result<(), String>;
    fn apply(&self, plan: Guid) -> Result<(), String>;
}

struct Windows;
impl Plans for Windows {
    fn active(&self) -> Result<Guid, String> {
        let mut p = null_mut();
        unsafe {
            check(PowerGetActiveScheme(0, &mut p))?;
            if p.is_null() {
                return Err("Не найдена активная схема питания.".into());
            }
            let plan = *p;
            LocalFree(p.cast());
            Ok(plan)
        }
    }
    fn value(&self, plan: Guid, item: usize) -> Result<u32, String> {
        let (group, key) = &AC[item];
        let mut value = 0;
        check(unsafe { PowerReadACValueIndex(0, &plan, group, key, &mut value) })?;
        Ok(value)
    }
    fn write(&self, plan: Guid, item: usize, value: u32) -> Result<(), String> {
        let (group, key) = &AC[item];
        check(unsafe { PowerSettingAccessCheck(0, key) })?; // ACCESS_AC_POWER_SETTING_INDEX
        check(unsafe { PowerWriteACValueIndex(0, &plan, group, key, value) })
    }
    fn apply(&self, plan: Guid) -> Result<(), String> {
        check(unsafe { PowerSetActiveScheme(0, &plan) })
    }
}

fn snapshot(api: &impl Plans, caps: &Capabilities, mut result: Power) -> Power {
    // Don't mix values from different plans if Windows switches during the read.
    for _ in 0..2 {
        let Ok(plan) = api.active() else { break };
        let screen = api.value(plan, 0).ok();
        let sleep = if caps.sleep() {
            api.value(plan, 1).ok()
        } else {
            None
        };
        let lid = if caps.lid != 0 {
            api.value(plan, 2).ok().filter(|&n| n <= 3)
        } else {
            None
        };
        if api.active().ok() == Some(plan) {
            result.screen = screen;
            result.sleep = sleep;
            result.lid = lid;
            break;
        }
    }
    result
}

pub fn read() -> Power {
    let mut status = Status::default();
    let result = if unsafe { GetSystemPowerStatus(&mut status) } != 0 {
        status_data(status)
    } else {
        Power::default()
    };
    snapshot(&Windows, &Capabilities::read(), result)
}

fn update(api: &impl Plans, caps: &Capabilities, item: usize, value: u32) -> Result<(), String> {
    if !caps.supports(item, value) {
        return Err(UNAVAILABLE.into());
    }
    let plan = api.active()?;
    let old = api.value(plan, item)?;
    if api.active()? != plan {
        return Err(CHANGED.into());
    }
    if value == old {
        return Ok(());
    }
    api.write(plan, item, value)?;
    // PowerWriteACValueIndex persists one value. PowerSetActiveScheme is needed
    // to apply it, but must not reactivate a plan Windows has switched away from.
    let applied = match api.active() {
        Ok(current) if current == plan => api.apply(plan),
        Ok(_) => Err(CHANGED.into()),
        Err(error) => Err(error),
    };
    if let Err(error) = applied {
        // Restore only our own pending edit, never a concurrent external edit.
        if api.value(plan, item).ok() == Some(value) && api.write(plan, item, old).is_err() {
            return Err(format!("{error} Не удалось вернуть прежнее значение."));
        }
        return Err(error);
    }
    if api.active()? != plan {
        return Err(CHANGED.into());
    }
    if api.value(plan, item)? != value {
        return Err("Windows не сохранила выбранное значение.".into());
    }
    Ok(())
}

pub fn set(item: usize, value: u32) -> Result<(), String> {
    update(&Windows, &Capabilities::read(), item, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[derive(Default)]
    struct Fake {
        values: Cell<[u32; 3]>,
        switched: Cell<bool>,
        switch_on_write: bool,
        applies: Cell<u32>,
        denied: bool,
    }
    impl Plans for Fake {
        fn active(&self) -> Result<Guid, String> {
            Ok(guid(if self.switched.get() { 2 } else { 1 }))
        }
        fn value(&self, plan: Guid, item: usize) -> Result<u32, String> {
            assert_eq!(plan, guid(1));
            Ok(self.values.get()[item])
        }
        fn write(&self, plan: Guid, item: usize, value: u32) -> Result<(), String> {
            assert_eq!(plan, guid(1));
            let mut v = self.values.get();
            v[item] = value;
            self.values.set(v);
            self.switched.set(self.switch_on_write);
            Ok(())
        }
        fn apply(&self, plan: Guid) -> Result<(), String> {
            assert_eq!(self.active()?, plan);
            self.applies.set(self.applies.get() + 1);
            check(if self.denied { 5 } else { 0 })
        }
    }
    #[test]
    fn ac_only_and_capabilities() {
        let caps = Capabilities {
            lid: 1,
            modern_standby: 1,
            ..Default::default()
        };
        let fake = Fake {
            values: Cell::new([600, 1200, 3]),
            ..Default::default()
        };
        let status = status_data(Status {
            ac: 1,
            percent: 56,
            ..Default::default()
        });
        let p = snapshot(&fake, &caps, status);
        assert_eq!(
            (p.plugged, p.battery, p.lid),
            (Some(true), Some(56), Some(3))
        );
        update(&fake, &caps, 1, 0).unwrap();
        assert_eq!(fake.values.get(), [600, 0, 3]);
        assert!(update(&fake, &caps, 2, 3).is_err());
        assert!(update(&fake, &caps, 9, 0).is_err());
        assert!(update(&fake, &Capabilities::default(), 2, 0).is_err());
        update(&fake, &caps, 2, 1).unwrap();
        assert_eq!(fake.values.get(), [600, 0, 1]);
        assert_eq!(fake.applies.get(), 2);
        let p = status_data(Status {
            ac: 255,
            percent: 255,
            battery_flags: 128,
            ..Default::default()
        });
        assert_eq!((p.plugged, p.battery), (None, None));
    }
    #[test]
    fn no_reactivation_or_pending_edit_after_error() {
        for switch in [true, false] {
            let fake = Fake {
                switch_on_write: switch,
                denied: !switch,
                ..Default::default()
            };
            assert!(update(&fake, &Capabilities::default(), 0, 600).is_err());
            assert_eq!(fake.values.get(), [0; 3]);
            assert_eq!(fake.applies.get(), u32::from(!switch));
        }
    }
}
