//! The watcher owns all discovery subscriptions. A paired-only query is local.
//! An active scan is requested only by the "Поиск устройств" command.
use super::{Device, Event, Message};
use ::windows::{
    core::{w, IInspectable, Interface, Result as WinResult, GUID, HSTRING, PCWSTR},
    Devices::{
        Bluetooth::{
            BluetoothAdapter, BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
        },
        Enumeration::{
            DeviceInformation as Info, DeviceInformationKind, DeviceInformationUpdate as Update,
            DevicePairingResultStatus as Pair, DeviceWatcher,
        },
        Radios::RadioState,
    },
    Foundation::{IPropertyValue, TypedEventHandler},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_ContainerId,
        Foundation::HWND,
        Media::{
            Audio::{
                eRender, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
                DEVICE_STATE_UNPLUGGED,
            },
            KernelStreaming::{
                IKsControl, KSPROPSETID_BtAudio, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0,
                KSPROPERTY_ONESHOT_RECONNECT, KSPROPERTY_TYPE_GET,
            },
        },
        System::{
            Com::{
                CoCreateInstance, CoTaskMemFree,
                StructuredStorage::{PropVariantClear, PropVariantToGUID},
                CLSCTX_ALL, STGM_READ,
            },
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows_collections::IIterable;

pub const ERROR: &str = "Не удаётся обратиться к Bluetooth. Проверь адаптер и параметры Windows.";
const STALE: &str = "Устройство изменилось или недоступно. Повтори поиск.";
const RETRY: &str =
    "Включи устройство рядом с ноутбуком. Если связи нет, открой параметры Windows.";
const CLASSIC: &str = "{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}";
const LE: &str = "{bb7bb05e-5972-42b5-94fc-76eaa7084d49}";
const LE_ID: GUID = GUID::from_u128(0xbb7bb05e_5972_42b5_94fc_76eaa7084d49);
const CLASSIC_ID: GUID = GUID::from_u128(0xe0cbf06c_cd8b_4647_bb8a_263b43f0f974);
const KIND: DeviceInformationKind = DeviceInformationKind::AssociationEndpoint;

struct Apartment;
impl Apartment {
    fn init() -> Result<Self, &'static str> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
            .map(|()| Self)
            .map_err(|_| ERROR)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn filter(discover: bool) -> HSTRING {
    let mode = if discover {
        ""
    } else {
        " AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True"
    };
    HSTRING::from(format!(
        r#"(System.Devices.Aep.ProtocolId:="{CLASSIC}" OR System.Devices.Aep.ProtocolId:="{LE}"){mode}"#
    ))
}
fn keys() -> IIterable<HSTRING> {
    [
        "System.Devices.Aep.IsConnected",
        "System.Devices.Aep.DeviceAddress",
        "System.Devices.Aep.ProtocolId",
        "System.Devices.Aep.ContainerId",
        "System.Devices.Aep.IsPaired",
        "System.Devices.Aep.CanPair",
    ]
    .into_iter()
    .map(HSTRING::from)
    .collect::<Vec<_>>()
    .into()
}
fn readable(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(120)
        .collect::<String>()
        .trim()
        .to_owned()
}
fn describe(info: &Info) -> Option<Device> {
    let props = info.Properties().ok()?;
    let value = |key: &str| {
        props
            .Lookup(&HSTRING::from(key))
            .ok()?
            .cast::<IPropertyValue>()
            .ok()
    };
    let id = info.Id().ok()?;
    if id.is_empty() || info.Kind().ok()? != KIND {
        return None;
    }
    let protocol = value("System.Devices.Aep.ProtocolId")?.GetGuid().ok()?;
    if protocol != CLASSIC_ID && protocol != LE_ID {
        return None;
    }
    let le = protocol == LE_ID;
    let connected = value("System.Devices.Aep.IsConnected")
        .and_then(|p| p.GetBoolean().ok())
        .unwrap_or(false);
    let container = value("System.Devices.Aep.ContainerId")
        .and_then(|p| p.GetGuid().ok())
        .filter(|g| *g != GUID::zeroed());
    let address = value("System.Devices.Aep.DeviceAddress")
        .and_then(|p| p.GetString().ok())
        .map(|s| readable(&s.to_string()))
        .unwrap_or_default();
    let name = readable(&info.Name().ok()?.to_string());
    let pairing = info.Pairing().ok()?;
    let paired = pairing.IsPaired().ok()?;
    let pairable = pairing.CanPair().unwrap_or(false);
    if name.is_empty() && address.is_empty() {
        return None;
    }
    let name = if name.is_empty() {
        "Устройство Bluetooth".to_owned()
    } else {
        name
    };
    Some(Device {
        id,
        name,
        address,
        paired,
        connected,
        pairable,
        le,
        container,
    })
}
enum Change {
    Add(Info),
    Update(Update),
    Remove(HSTRING),
    Complete,
    Stopped,
}
fn watcher(discover: bool, sender: mpsc::Sender<Change>) -> WinResult<DeviceWatcher> {
    let watcher = Info::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        &filter(discover),
        &keys(),
        KIND,
    )?;
    let tx = sender.clone();
    watcher.Added(&TypedEventHandler::<DeviceWatcher, Info>::new(
        move |_, device| {
            if let Some(d) = device.cloned() {
                let _ = tx.send(Change::Add(d));
            }
            Ok(())
        },
    ))?;
    let tx = sender.clone();
    watcher.Updated(&TypedEventHandler::<DeviceWatcher, Update>::new(
        move |_, update| {
            if let Some(u) = update.cloned() {
                let _ = tx.send(Change::Update(u));
            }
            Ok(())
        },
    ))?;
    let tx = sender.clone();
    watcher.Removed(&TypedEventHandler::<DeviceWatcher, Update>::new(
        move |_, update| {
            if let Some(id) = update.as_ref().and_then(|u| u.Id().ok()) {
                let _ = tx.send(Change::Remove(id));
            }
            Ok(())
        },
    ))?;
    let tx = sender.clone();
    watcher.EnumerationCompleted(&TypedEventHandler::<DeviceWatcher, IInspectable>::new(
        move |_, _| {
            let _ = tx.send(Change::Complete);
            Ok(())
        },
    ))?;
    watcher.Stopped(&TypedEventHandler::<DeviceWatcher, IInspectable>::new(
        move |_, _| {
            let _ = sender.send(Change::Stopped);
            Ok(())
        },
    ))?;
    watcher.Start()?;
    Ok(watcher)
}
fn devices(rows: &HashMap<HSTRING, Info>, discover: bool) -> Vec<Device> {
    let mut results: Vec<_> = rows
        .values()
        .filter_map(describe)
        .filter(|d| d.paired || discover && (d.pairable || d.connected))
        .collect();
    results.sort_by_cached_key(|d| {
        (
            !d.connected,
            d.paired,
            d.name.to_lowercase(),
            d.address.clone(),
            d.le,
            d.id.to_string(),
        )
    });
    results
}
fn radio() -> Option<RadioState> {
    let adapter = BluetoothAdapter::GetDefaultAsync().ok()?.join().ok()?;
    adapter.GetRadioAsync().ok()?.join().ok()?.State().ok()
}
pub fn scan(
    discover: bool,
    ui: &mpsc::Sender<Event>,
    cancel: &AtomicBool,
) -> Result<Vec<Device>, &'static str> {
    let _apt = Apartment::init()?;
    let state = radio();
    if matches!(state, Some(RadioState::Disabled | RadioState::Off)) && discover {
        return Err("Bluetooth выключен. Включи его в параметрах Windows.");
    }
    if cancel.load(Ordering::Acquire) {
        return Ok(Vec::new());
    }
    let (tx, rx) = mpsc::channel();
    let watcher = watcher(discover, tx).map_err(|_| ERROR)?;
    let mut rows: HashMap<HSTRING, Info> = HashMap::new();
    let mut changed = false;
    let mut last = Instant::now();
    let until = last + Duration::from_secs(if discover { 16 } else { 5 });
    let mut failed = false;
    while Instant::now() < until && !cancel.load(Ordering::Acquire) {
        match rx.recv_timeout(Duration::from_millis(140)) {
            Ok(Change::Add(d)) => {
                if let Ok(id) = d.Id() {
                    rows.insert(id, d);
                    changed = true;
                }
            }
            Ok(Change::Update(u)) => {
                if let Some(d) = u.Id().ok().and_then(|id| rows.get(&id)) {
                    changed |= d.Update(&u).is_ok();
                }
            }
            Ok(Change::Remove(id)) => {
                changed |= rows.remove(&id).is_some();
            }
            Ok(Change::Complete) if !discover => break,
            Ok(Change::Stopped) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                failed = true;
                break;
            }
            _ => {}
        }
        if changed && last.elapsed() >= Duration::from_millis(400) {
            if ui.send(Event::Progress(devices(&rows, discover))).is_err() {
                break;
            }
            changed = false;
            last = Instant::now();
        }
    }
    let _ = watcher.Stop();
    let items = devices(&rows, discover);
    if items.is_empty() {
        if failed || state.is_none() {
            return Err(ERROR);
        }
        if matches!(state, Some(RadioState::Disabled | RadioState::Off)) {
            return Err("Bluetooth выключен. Включи его в параметрах Windows.");
        }
    }
    Ok(items)
}
fn current(id: &HSTRING) -> Option<Info> {
    Info::CreateFromIdAsyncWithKindAndAdditionalProperties(id, &keys(), KIND)
        .ok()?
        .join()
        .ok()
}
fn same(expected: &Device, found: &Device) -> bool {
    expected.id == found.id
        && expected.le == found.le
        && expected.name == found.name
        && expected.address == found.address
        && expected.paired == found.paired
        && expected
            .container
            .is_none_or(|c| Some(c) == found.container)
}
fn pairing_status(status: Pair) -> Result<(), &'static str> {
    match status {
        Pair::Paired | Pair::AlreadyPaired => Ok(()),
        Pair::PairingCanceled | Pair::ConnectionRejected | Pair::RejectedByHandler => {
            Err("Сопряжение отменено или отклонено.")
        }
        Pair::AuthenticationTimeout | Pair::NotReadyToPair => {
            Err("Включи режим сопряжения на устройстве и повтори поиск.")
        }
        Pair::AuthenticationFailure => Err("Не удалось подтвердить код. Повтори сопряжение."),
        Pair::NoSupportedProfiles => Err("Windows не поддерживает профиль этого устройства."),
        Pair::TooManyConnections => {
            Err("Слишком много подключений. Проверь, не занято ли устройство.")
        }
        Pair::OperationAlreadyInProgress => Err("Сопряжение уже выполняется. Немного подожди."),
        Pair::AccessDenied
        | Pair::RequiredHandlerNotRegistered
        | Pair::ProtectionLevelCouldNotBeMet => {
            Err("Для этого устройства выполни сопряжение в параметрах Windows.")
        }
        _ => Err("Нет подтверждения сопряжения. Повтори поиск или открой параметры Windows."),
    }
}
fn container(device: &IMMDevice) -> WinResult<GUID> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ)?;
        let mut v = store.GetValue(&PKEY_Device_ContainerId)?;
        let result = PropVariantToGUID(&v);
        let _ = PropVariantClear(&mut v);
        result
    }
}
fn reconnect_audio(id: GUID) -> WinResult<bool> {
    // Ask only the audio driver for the selected physical device to reconnect.
    // Never toggle Bluetooth services, unpair, or change the default audio device.
    unsafe {
        let mm: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = mm.EnumAudioEndpoints(eRender, DEVICE_STATE_UNPLUGGED)?;
        for i in 0..list.GetCount()? {
            let Ok(endpoint) = list.Item(i) else { continue };
            if container(&endpoint).ok() != Some(id) {
                continue;
            }
            let Ok(topology) = endpoint.Activate::<IDeviceTopology>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(port) = topology.GetConnector(0) else {
                continue;
            };
            let Ok(device_id) = port.GetDeviceIdConnectedTo() else {
                continue;
            };
            let adapter = mm.GetDevice(PCWSTR(device_id.0));
            CoTaskMemFree(Some(device_id.0.cast()));
            let Ok(control) = adapter.and_then(|d| d.Activate::<IKsControl>(CLSCTX_ALL, None))
            else {
                continue;
            };
            let property = KSIDENTIFIER {
                Anonymous: KSIDENTIFIER_0 {
                    Anonymous: KSIDENTIFIER_0_0 {
                        Set: KSPROPSETID_BtAudio,
                        Id: KSPROPERTY_ONESHOT_RECONNECT.0 as u32,
                        Flags: KSPROPERTY_TYPE_GET,
                    },
                },
            };
            let mut count = 0;
            if control
                .KsProperty(
                    &property,
                    std::mem::size_of::<KSIDENTIFIER>() as u32,
                    std::ptr::null_mut(),
                    0,
                    &mut count,
                )
                .is_ok()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub fn connect(
    chosen: Device,
    low_energy: impl FnOnce() -> Option<BluetoothLEDevice>,
) -> Result<Message, &'static str> {
    let _apt = Apartment::init()?;
    let info = current(&chosen.id).ok_or(STALE)?;
    let mut live = describe(&info).ok_or(STALE)?;
    if !same(&chosen, &live) {
        return Err(STALE);
    }
    let mut hold = None;
    if !live.connected {
        if !live.paired {
            if !live.pairable {
                return Err(STALE);
            }
            // Use the Windows ceremony for confirmation and PIN entry.
            let result = info
                .Pairing()
                .and_then(|p| p.PairAsync())
                .and_then(|job| job.join())
                .and_then(|r| r.Status())
                .map_err(|_| "Windows не смогла начать сопряжение. Открой параметры Bluetooth.")?;
            pairing_status(result)?;
            live.paired = true;
            live.pairable = false;
        } else if !live
            .container
            .is_some_and(|id| reconnect_audio(id).unwrap_or(false))
            && live.le
        {
            if let Some(device) = low_energy() {
                if device.DeviceId().ok().as_ref() != Some(&live.id) {
                    return Err(STALE);
                }
                // Uncached service discovery initiates the link. Do not read or write characteristics.
                let _ = device
                    .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)
                    .and_then(|op| op.join());
                hold = Some(device);
            }
        }
    }
    let until = Instant::now() + Duration::from_secs(7);
    while !live.connected && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(650));
        if let Some(now) = current(&live.id).as_ref().and_then(describe) {
            if now.id == live.id && now.paired && now.connected {
                live = now;
            }
        }
        if hold.as_ref().is_some_and(|d| {
            d.ConnectionStatus().ok() == Some(BluetoothConnectionStatus::Connected)
        }) {
            live.connected = true;
        }
    }
    if !live.connected && chosen.paired {
        return Err(RETRY);
    }
    Ok(Message { device: live, hold })
}

pub fn settings(hwnd: isize) -> bool {
    unsafe {
        ShellExecuteW(
            Some(HWND(hwnd as *mut _)),
            w!("open"),
            w!("ms-settings:bluetooth"),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
        .0 as isize
            > 32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Validates WinRT Bluetooth selectors without starting discovery or accessing devices"]
    fn real_bluetooth_selectors() {
        let _apt = Apartment::init().unwrap();
        for discover in [false, true] {
            let w = Info::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
                &filter(discover),
                &keys(),
                KIND,
            )
            .unwrap();
            assert_eq!(
                w.Status().unwrap(),
                ::windows::Devices::Enumeration::DeviceWatcherStatus::Created
            );
        }
    }

    #[test]
    fn discovery_requires_the_explicit_query() {
        let local = filter(false).to_string();
        let both = filter(true).to_string();
        assert!(local.contains("IsPaired") && local.ends_with("#True"));
        assert!(both.contains(CLASSIC) && both.contains(LE) && !both.contains("IsPaired"));
    }

    #[test]
    fn pairing_cancel_or_failed_authentication_are_never_success() {
        assert!(pairing_status(Pair::Paired).is_ok());
        for status in [
            Pair::PairingCanceled,
            Pair::AuthenticationFailure,
            Pair::ConnectionRejected,
            Pair::NoSupportedProfiles,
        ] {
            assert!(pairing_status(status).is_err());
        }
        assert_eq!(readable("  A\u{202e}\tB\r\n "), "AB");
    }

    #[test]
    fn stale_device_or_changed_pair_state_rejected() {
        let d = Device {
            id: HSTRING::from("a"),
            name: "Controller".to_owned(),
            address: "02:00:00:00:00:01".into(),
            le: false,
            paired: false,
            pairable: true,
            connected: false,
            container: Some(GUID::from_u128(1)),
        };
        assert!(same(&d, &d));
        for other in [
            Device {
                id: HSTRING::from("b"),
                ..d.clone()
            },
            Device {
                container: None,
                ..d.clone()
            },
            Device {
                paired: true,
                ..d.clone()
            },
            Device {
                address: String::new(),
                ..d.clone()
            },
            Device {
                le: true,
                ..d.clone()
            },
        ] {
            assert!(!same(&d, &other));
        }
    }
}
