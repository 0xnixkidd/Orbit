//! Windows reports Internet availability independently of WLAN. Reading
//! status never scans or retrieves keys. Discovery is explicitly requested.
use ::windows::{
    core::{GUID, HSTRING, PCWSTR},
    Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus},
    System::Profile::AnalyticsInfo,
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_BAD_PROFILE, ERROR_INVALID_STATE,
            ERROR_NDIS_DOT11_POWER_STATE_INVALID, ERROR_NOT_FOUND, ERROR_SERVICE_DISABLED,
            ERROR_SERVICE_NOT_ACTIVE, HANDLE, RPC_E_CHANGED_MODE, WIN32_ERROR,
        },
        NetworkManagement::WiFi::{
            dot11_BSS_type_infrastructure, wlan_connection_mode_profile,
            wlan_interface_state_connected, wlan_interface_state_disconnected,
            wlan_interface_state_not_ready, wlan_intf_opcode_current_connection, WlanCloseHandle,
            WlanConnect, WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetProfileList,
            WlanOpenHandle, WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES,
            WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO, WLAN_INTERFACE_STATE,
            WLAN_PROFILE_INFO,
        },
        Networking::NetworkListManager::{INetworkListManager, NetworkListManager},
        System::{
            Com::{CoCreateInstance, CLSCTX_ALL},
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED},
        },
    },
};
use std::{
    mem::size_of,
    ptr::{addr_of, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct Network {
    pub online: Option<bool>,
    pub connected: Option<String>,
    pub profiles: Vec<String>,
    pub message: String,
}

const PRIVATE: &str = "Имя сети скрыто. Проверь доступ к местоположению в Windows.";
const CHANGED: &str = "Подключение изменилось. Обнови список сетей.";
const MISSING: &str = "Сохранённый профиль Wi-Fi не найден. Обнови список.";
const BAD_DATA: &str = "Windows вернула неполные данные Wi-Fi.";
const BUSY: &str = "Wi-Fi меняет подключение. Обнови список через несколько секунд.";

fn check(code: u32) -> Result<(), String> {
    if code == 0 {
        return Ok(());
    }
    Err(match WIN32_ERROR(code) {
        ERROR_ACCESS_DENIED => "Windows ограничила доступ к Wi-Fi.".into(),
        ERROR_SERVICE_DISABLED | ERROR_SERVICE_NOT_ACTIVE => {
            "Служба автонастройки Wi-Fi не запущена.".into()
        }
        ERROR_NDIS_DOT11_POWER_STATE_INVALID => "Адаптер Wi-Fi выключен.".into(),
        ERROR_BAD_PROFILE | ERROR_NOT_FOUND => MISSING.into(),
        ERROR_INVALID_STATE => CHANGED.into(),
        _ => format!("Ошибка Wi-Fi в Windows ({code})."),
    })
}

// Preserve case, spaces and Unicode exactly. A lossy UTF-16 conversion could
// select a different stored profile. Never pass an embedded NUL to WlanConnect.
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.encode_utf16().count() < 256
        && !name.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn profile_name(raw: &[u16; 256]) -> Option<String> {
    let end = raw.iter().position(|&ch| ch == 0)?;
    String::from_utf16(&raw[..end])
        .ok()
        .filter(|s| valid_name(s))
}

struct Runtime;
impl Runtime {
    fn init() -> Result<Self, String> {
        let mut result = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        if matches!(&result, Err(e) if e.code() == RPC_E_CHANGED_MODE) {
            result = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) };
        }
        result
            .map(|()| Self)
            .map_err(|_| "Не удалось запросить состояние сети Windows.".into())
    }

    fn internet(&self) -> Option<bool> {
        // Use Windows' own connectivity assessment, including Ethernet.
        // No DNS, HTTP, pings or third-party test endpoints.
        unsafe {
            let manager: INetworkListManager =
                CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
            manager
                .IsConnectedToInternet()
                .ok()
                .map(|value| value.0 != 0)
        }
    }

    fn may_access_wifi(&self, explicit_scan: bool) -> bool {
        // From build 25976 a WLAN query can trigger a location prompt.
        // Only allow that during an explicit scan. Older Windows 10 builds
        // can lack AppCapability entirely. Treat an unknown build as new.
        let build = AnalyticsInfo::VersionInfo()
            .and_then(|info| info.DeviceFamilyVersion())
            .ok()
            .and_then(|v| v.to_string().parse::<u64>().ok())
            .map(|v| (v >> 16) & 0xffff);
        if matches!(build, Some(1..=25975)) {
            return true;
        }
        AppCapability::Create(&HSTRING::from("wiFiControl"))
            .and_then(|capability| capability.CheckAccess())
            .is_ok_and(|status| access_allowed(status, explicit_scan))
    }
}

fn access_allowed(status: AppCapabilityAccessStatus, explicit_scan: bool) -> bool {
    status == AppCapabilityAccessStatus::Allowed
        || (explicit_scan && status == AppCapabilityAccessStatus::UserPromptRequired)
}

fn connection_name(connection: &WLAN_CONNECTION_ATTRIBUTES) -> Result<String, String> {
    if connection.isState != wlan_interface_state_connected {
        return Err(CHANGED.into());
    }
    if connection.wlanConnectionMode == wlan_connection_mode_temporary_profile {
        return ssid_bytes(&connection.wlanAssociationAttributes.dot11Ssid)
            .map(ssid_title)
            .ok_or_else(|| BAD_DATA.into());
    }
    profile_name(&connection.strProfileName)
        .ok_or_else(|| "Не удалось определить имя активного профиля Wi-Fi.".into())
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

struct Session(HANDLE);
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}

// WlanAPI owns both variable-length lists and connection records.
struct Allocation<T>(*mut T);
impl<T> Drop for Allocation<T> {
    fn drop(&mut self) {
        unsafe { WlanFreeMemory(self.0.cast()) }
    }
}

#[derive(Clone, Copy)]
struct Adapter {
    id: GUID,
    state: WLAN_INTERFACE_STATE,
}

impl Session {
    fn open() -> Result<Self, String> {
        let mut handle = HANDLE::default();
        let mut version = 0;
        check(unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) })?;
        Ok(Self(handle))
    }

    fn adapters(&self) -> Result<Vec<Adapter>, String> {
        let mut list = null_mut();
        check(unsafe { WlanEnumInterfaces(self.0, None, &mut list) })?;
        if list.is_null() {
            return Err(BAD_DATA.into());
        }
        let _owner = Allocation(list);
        // Native flexible-array headers declare a single entry even for
        // empty lists. Use the reported count, never index that fixed array.
        let entries = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            if count == 0 {
                return Err("Windows не обнаружила адаптер Wi-Fi.".into());
            }
            let first = addr_of!((*list).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
            std::slice::from_raw_parts(first, count)
        };
        Ok(entries
            .iter()
            .map(|e| Adapter {
                id: e.InterfaceGuid,
                state: e.isState,
            })
            .collect())
    }

    fn saved(&self, id: &GUID) -> Result<Vec<String>, String> {
        let mut list = null_mut();
        check(unsafe { WlanGetProfileList(self.0, id, None, &mut list) })?;
        if list.is_null() {
            return Err(BAD_DATA.into());
        }
        let _owner = Allocation(list);
        let entries = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            if count == 0 {
                return Ok(Vec::new());
            }
            let first = addr_of!((*list).ProfileInfo).cast::<WLAN_PROFILE_INFO>();
            std::slice::from_raw_parts(first, count)
        };
        Ok(entries
            .iter()
            .filter_map(|e| profile_name(&e.strProfileName))
            .collect())
    }

    fn current(
        &self,
        id: &GUID,
        allowed: bool,
    ) -> Result<Option<WLAN_CONNECTION_ATTRIBUTES>, String> {
        if !allowed {
            return Err(PRIVATE.into());
        }
        let mut data = null_mut();
        let mut bytes = 0;
        let code = unsafe {
            WlanQueryInterface(
                self.0,
                id,
                wlan_intf_opcode_current_connection,
                None,
                &mut bytes,
                &mut data,
                None,
            )
        };
        if code == ERROR_ACCESS_DENIED.0 {
            return Err(PRIVATE.into());
        }
        if code == ERROR_INVALID_STATE.0 {
            return Ok(None);
        }
        check(code)?;
        if data.is_null() {
            return Err(BAD_DATA.into());
        }
        let _owner = Allocation(data);
        if (bytes as usize) < size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
            return Err(BAD_DATA.into());
        }
        let connection = unsafe { &*data.cast::<WLAN_CONNECTION_ATTRIBUTES>() };
        Ok((connection.isState == wlan_interface_state_connected).then_some(*connection))
    }

    fn active(&self, id: &GUID, allowed: bool) -> Result<String, String> {
        let connection = self.current(id, allowed)?.ok_or(CHANGED)?;
        connection_name(&connection)
    }

    fn refresh(&self, state: &mut Network, runtime: Option<&Runtime>) -> Result<(), String> {
        let adapters = self.adapters()?;
        let mut permission = None;
        let mut warning = None;
        let mut busy = false;
        let mut ready = false;
        for adapter in adapters {
            match self.saved(&adapter.id) {
                Ok(names) => {
                    for name in names {
                        if !state.profiles.contains(&name) {
                            state.profiles.push(name);
                        }
                    }
                }
                Err(e) => {
                    warning.get_or_insert(e);
                }
            }
            if adapter.state == wlan_interface_state_not_ready {
                continue;
            }
            ready = true;
            if adapter.state == wlan_interface_state_connected {
                let allowed = *permission
                    .get_or_insert_with(|| runtime.is_some_and(|r| r.may_access_wifi(false)));
                match self.active(&adapter.id, allowed) {
                    Ok(name) if state.connected.is_none() => state.connected = Some(name),
                    Ok(_) => {
                        warning.get_or_insert_with(|| "Показано первое подключение Wi-Fi.".into());
                    }
                    Err(e) => {
                        warning = Some(e);
                    }
                }
            } else if adapter.state != wlan_interface_state_disconnected {
                busy = true;
            }
        }
        state.message = warning.unwrap_or_else(|| {
            if !ready {
                "Адаптер Wi-Fi выключен или не готов."
            } else if busy {
                BUSY
            } else if state.profiles.is_empty() && state.connected.is_none() {
                "Нет сохранённых профилей Wi-Fi."
            } else if state.connected.is_none() {
                "Wi-Fi не подключён."
            } else {
                ""
            }
            .into()
        });
        Ok(())
    }
}

fn snapshot() -> Network {
    let runtime = Runtime::init().ok();
    let mut state = Network {
        online: runtime.as_ref().and_then(Runtime::internet),
        ..Network::default()
    };
    if let Err(e) = Session::open().and_then(|api| api.refresh(&mut state, runtime.as_ref())) {
        state.message = e;
    }
    state
}

/// Bound slow system RPCs without accumulating workers on repeated refreshes.
/// The worker is strictly read-only, including after a timeout.
pub fn read() -> Network {
    static IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    let unavailable = |message: &str| Network {
        message: message.into(),
        ..Network::default()
    };
    if IN_FLIGHT.swap(true, Ordering::AcqRel) {
        return unavailable("Windows ещё проверяет состояние сети.");
    }
    let (tx, rx) = mpsc::sync_channel(1);
    if thread::Builder::new()
        .name("orbit-network".into())
        .spawn(move || {
            let state = snapshot();
            IN_FLIGHT.store(false, Ordering::Release);
            let _ = tx.send(state);
        })
        .is_err()
    {
        IN_FLIGHT.store(false, Ordering::Release);
        return unavailable("Не удалось начать проверку сети.");
    }
    rx.recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| unavailable("Windows не ответила вовремя. Обнови список сетей."))
}

fn unique_adapter(ids: &[GUID], missing: &str) -> Result<GUID, String> {
    match ids {
        [id] => Ok(*id),
        [] => Err(missing.into()),
        _ => Err("Профиль найден на нескольких адаптерах. Выбери сеть в Windows.".into()),
    }
}

// The user may leave and reopen Settings while an earlier network worker
// is still verifying a connection. Never race a second change against it.
static CHANGING: Mutex<()> = Mutex::new(());

/// Call only after confirmation. Success means Windows accepted an asynchronous
/// request. A subsequent read supplies the actual connection status.
pub fn connect(name: &str) -> Result<(), String> {
    let _guard = CHANGING.try_lock().map_err(|_| BUSY)?;
    if !valid_name(name) {
        return Err(MISSING.into());
    }
    let api = Session::open()?;
    let mut matches = Vec::new();
    for adapter in api.adapters()? {
        if adapter.state == wlan_interface_state_not_ready {
            continue;
        }
        if api.saved(&adapter.id)?.iter().any(|saved| saved == name) {
            if adapter.state != wlan_interface_state_connected
                && adapter.state != wlan_interface_state_disconnected
            {
                return Err(BUSY.into());
            }
            matches.push(adapter.id);
        }
    }
    let id = unique_adapter(&matches, MISSING)?;
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    let params = WLAN_CONNECTION_PARAMETERS {
        wlanConnectionMode: wlan_connection_mode_profile,
        strProfile: PCWSTR(wide.as_ptr()),
        dot11BssType: dot11_BSS_type_infrastructure,
        ..WLAN_CONNECTION_PARAMETERS::default()
    };
    check(unsafe { WlanConnect(api.0, &id, &params, None) })
}

/// WlanDisconnect takes an adapter, not a profile. Resolve the exact name
/// again and recheck immediately before submitting the confirmed action.
pub fn disconnect(name: &str) -> Result<(), String> {
    let _guard = CHANGING.try_lock().map_err(|_| BUSY)?;
    if !valid_name(name) {
        return Err(CHANGED.into());
    }
    let runtime = Runtime::init()?;
    let api = Session::open()?;
    let allowed = runtime.may_access_wifi(false);
    let mut matches = Vec::new();
    for adapter in api.adapters()? {
        if adapter.state == wlan_interface_state_connected
            && api.active(&adapter.id, allowed)? == name
        {
            matches.push(adapter.id);
        }
    }
    let id = unique_adapter(&matches, CHANGED)?;
    if api.active(&id, allowed)? != name {
        return Err(CHANGED.into());
    }
    check(unsafe { WlanDisconnect(api.0, &id, None) })
}

include!("network_join.rs");

#[cfg(test)]
#[path = "network_tests.rs"]
mod join_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_names_and_terminators() {
        let mut buf = [0u16; 256];
        let name = "  Дом + Studio  ";
        for (dst, src) in buf.iter_mut().zip(name.encode_utf16()) {
            *dst = src;
        }
        assert_eq!(profile_name(&buf).as_deref(), Some(name));
        assert!(profile_name(&[65; 256]).is_none());
        assert!(profile_name(&[0; 256]).is_none());
        buf[0] = 0xd800;
        assert!(profile_name(&buf).is_none());
    }

    #[test]
    fn rejects_ambiguous_names_without_touching_wifi() {
        for name in ["", "  ", "Дом\0Другой", "A\nB", "A\u{202e}B"] {
            assert!(!valid_name(name));
        }
        assert!(valid_name(&"Я".repeat(255)));
        assert!(!valid_name(&"🌐".repeat(128)));
    }

    #[test]
    fn stale_and_duplicate_selections_fail_closed() {
        let a = GUID::from_u128(1);
        let b = GUID::from_u128(2);
        assert_eq!(unique_adapter(&[a], CHANGED), Ok(a));
        assert_eq!(unique_adapter(&[], CHANGED).unwrap_err(), CHANGED);
        assert!(unique_adapter(&[a, b], MISSING).is_err());
        assert!(check(ERROR_ACCESS_DENIED.0).is_err());
        assert!(check(0).is_ok());
    }
}
