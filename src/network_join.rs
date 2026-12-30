// Included by network.rs. Only explicit "search" and "join" actions use these APIs.
use ::windows::Win32::NetworkManagement::WiFi::{
    wlan_connection_mode_temporary_profile, wlan_notification_acm_scan_complete,
    wlan_notification_acm_scan_fail, WlanGetAvailableNetworkList, WlanRegisterNotification,
    WlanSaveTemporaryProfile, WlanScan, DOT11_AUTH_ALGORITHM, DOT11_AUTH_ALGO_80211_OPEN,
    DOT11_AUTH_ALGO_RSNA_PSK, DOT11_AUTH_ALGO_WPA3_SAE, DOT11_CIPHER_ALGORITHM,
    DOT11_CIPHER_ALGO_CCMP, DOT11_CIPHER_ALGO_NONE, DOT11_SSID, L2_NOTIFICATION_DATA,
    WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_NOTIFICATION_SOURCE_ACM,
    WLAN_PROFILE_USER,
};
use std::{sync::Mutex, time::Instant};

const LOCATION: &str = "Поиск Wi-Fi недоступен. Проверь доступ к местоположению в Windows.";
const NEW_SCAN: &str = "Сеть изменилась или недоступна. Повтори поиск.";
const INCOMPATIBLE: &str = "Этот тип защиты не поддерживается в Orbit.";
const SCAN_FAILED: &str = "Не удалось обновить список. Проверь, включён ли Wi-Fi.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Open,
    Wpa2,
    Wpa3,
    Unsupported,
}

impl Security {
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Открытая",
            Self::Wpa2 => "WPA2",
            Self::Wpa3 => "WPA3",
            Self::Unsupported => "Не поддерживается",
        }
    }

    fn detect(secure: bool, auth: DOT11_AUTH_ALGORITHM, cipher: DOT11_CIPHER_ALGORITHM) -> Self {
        match (secure, auth, cipher) {
            (false, DOT11_AUTH_ALGO_80211_OPEN, DOT11_CIPHER_ALGO_NONE) => Self::Open,
            (true, DOT11_AUTH_ALGO_RSNA_PSK, DOT11_CIPHER_ALGO_CCMP) => Self::Wpa2,
            (true, DOT11_AUTH_ALGO_WPA3_SAE, DOT11_CIPHER_ALGO_CCMP) => Self::Wpa3,
            _ => Self::Unsupported,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nearby {
    pub name: String,
    pub signal: u32,
    pub protection: Security,
    pub saved: Option<String>,
    adapter: GUID,
    ssid: Vec<u8>,
}

#[cfg(test)]
pub fn fixture(name: &str, protection: Security) -> Nearby {
    Nearby {
        name: name.into(),
        signal: 85,
        protection,
        saved: None,
        adapter: GUID::from_u128(1),
        ssid: name.as_bytes().to_vec(),
    }
}

fn ssid_bytes(ssid: &DOT11_SSID) -> Option<&[u8]> {
    // Some drivers report a zero-filled SSID for a hidden network.
    ssid.ucSSID
        .get(..ssid.uSSIDLength as usize)
        .filter(|s| s.iter().any(|&b| b != 0))
}

fn ssid_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        const DIGITS: &[u8] = b"0123456789ABCDEF";
        text.push(DIGITS[(b >> 4) as usize] as char);
        text.push(DIGITS[(b & 15) as usize] as char);
    }
    text
}

fn ssid_title(bytes: &[u8]) -> String {
    // SSIDs are bytes, not necessarily UTF-8. Never connect by a lossy label.
    match std::str::from_utf8(bytes) {
        Ok(s) if valid_name(s) && !s.contains(['\u{fffe}', '\u{ffff}']) => s.to_owned(),
        _ => format!("SSID {}", ssid_hex(bytes)),
    }
}

fn decode_network(adapter: GUID, row: &WLAN_AVAILABLE_NETWORK) -> Option<Nearby> {
    if row.dot11BssType != dot11_BSS_type_infrastructure || row.uNumberOfBssids == 0 {
        return None;
    }
    let ssid = ssid_bytes(&row.dot11Ssid)?;
    let connectable = row.bNetworkConnectable.as_bool();
    let saved = if connectable && row.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0 {
        Some(profile_name(&row.strProfileName)?)
    } else {
        None
    };
    let protection = if connectable {
        Security::detect(
            row.bSecurityEnabled.as_bool(),
            row.dot11DefaultAuthAlgorithm,
            row.dot11DefaultCipherAlgorithm,
        )
    } else {
        Security::Unsupported
    };
    Some(Nearby {
        name: ssid_title(ssid),
        signal: row.wlanSignalQuality.min(100),
        protection,
        saved,
        adapter,
        ssid: ssid.to_vec(),
    })
}

// If several adapters see the same name, never let a louder open signal win
// over an authenticated network. Do not enable WPA3 transition fallback.
fn consolidate(rows: Vec<Nearby>) -> Vec<Nearby> {
    let rank = |n: &Nearby| {
        let security = match n.protection {
            Security::Open => 0,
            Security::Unsupported => 1,
            Security::Wpa2 => 2,
            Security::Wpa3 => 3,
        };
        (security, n.saved.is_some(), n.signal)
    };
    let mut networks: Vec<Nearby> = Vec::new();
    for n in rows {
        match networks.iter_mut().find(|cur| cur.ssid == n.ssid) {
            None => networks.push(n),
            Some(old) if rank(&n) > rank(old) => *old = n,
            _ => {}
        }
    }
    networks.sort_by(|a, b| b.signal.cmp(&a.signal).then_with(|| a.name.cmp(&b.name)));
    networks
}

impl Session {
    fn available(&self, adapter: GUID) -> Result<Vec<Nearby>, String> {
        let mut list = null_mut();
        let code = unsafe { WlanGetAvailableNetworkList(self.0, &adapter, 0, None, &mut list) };
        if code == ERROR_ACCESS_DENIED.0 {
            return Err(LOCATION.into());
        }
        check(code)?;
        if list.is_null() {
            return Err(BAD_DATA.into());
        }
        let _owner = Allocation(list);
        let rows = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            if count == 0 {
                return Ok(Vec::new());
            }
            let ptr = addr_of!((*list).Network).cast::<WLAN_AVAILABLE_NETWORK>();
            std::slice::from_raw_parts(ptr, count)
        };
        Ok(rows
            .iter()
            .filter_map(|row| decode_network(adapter, row))
            .collect())
    }
}

// One short-lived session, no raw callback context, no notification payloads
// retained. In particular no connection XML ever goes into this channel.
type ScanSender = mpsc::SyncSender<(GUID, bool)>;
static SCAN_EVENTS: Mutex<Option<ScanSender>> = Mutex::new(None);

unsafe extern "system" fn scan_event(ptr: *mut L2_NOTIFICATION_DATA, _: *mut std::ffi::c_void) {
    let Some(event) = (unsafe { ptr.as_ref() }) else {
        return;
    };
    if event.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM {
        return;
    }
    let success = event.NotificationCode == wlan_notification_acm_scan_complete.0 as u32;
    if !success && event.NotificationCode != wlan_notification_acm_scan_fail.0 as u32 {
        return;
    }
    if let Ok(slot) = SCAN_EVENTS.lock() {
        if let Some(tx) = slot.as_ref() {
            let _ = tx.try_send((event.InterfaceGuid, success));
        }
    }
}

fn scan() -> Result<Vec<Nearby>, String> {
    let runtime = Runtime::init()?;
    if !runtime.may_access_wifi(true) {
        return Err(LOCATION.into());
    }
    let api = Session::open()?;
    let adapters = api.adapters()?;
    let (tx, rx) = mpsc::sync_channel(64);
    *SCAN_EVENTS.lock().map_err(|_| SCAN_FAILED)? = Some(tx);
    check(unsafe {
        WlanRegisterNotification(
            api.0,
            WLAN_NOTIFICATION_SOURCE_ACM,
            true,
            Some(scan_event),
            None,
            None,
            None,
        )
    })?;
    let mut pending = Vec::new();
    let mut error = SCAN_FAILED.to_string();
    for adapter in adapters {
        if adapter.state == wlan_interface_state_not_ready {
            continue;
        }
        let status = unsafe { WlanScan(api.0, &adapter.id, None, None, None) };
        if status == ERROR_ACCESS_DENIED.0 {
            return Err(LOCATION.into());
        }
        match check(status) {
            Ok(()) => pending.push(adapter.id),
            Err(message) => error = message,
        }
    }
    // Allow the driver's four-second scan deadline plus callback delivery.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut found = Vec::new();
    let mut completed = false;
    while !pending.is_empty() {
        let Ok((id, ok)) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        else {
            break;
        };
        if let Some(i) = pending.iter().position(|v| *v == id) {
            pending.swap_remove(i);
            if ok {
                found.extend(api.available(id)?);
                completed = true;
            }
        }
    }
    if !completed {
        return Err(error);
    }
    Ok(consolidate(found))
}

/// Explicit refresh only. Never return a stale cache after a failed scan.
pub fn nearby() -> Result<Vec<Nearby>, String> {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::AcqRel) {
        return Err("Поиск Wi-Fi уже идёт.".into());
    }
    let (tx, rx) = mpsc::sync_channel(1);
    if thread::Builder::new()
        .name("orbit-scan".into())
        .spawn(move || {
            let result = scan();
            if let Ok(mut slot) = SCAN_EVENTS.lock() {
                *slot = None;
            }
            RUNNING.store(false, Ordering::Release);
            let _ = tx.send(result);
        })
        .is_err()
    {
        RUNNING.store(false, Ordering::Release);
        return Err(SCAN_FAILED.into());
    }
    // Windows can wait for a one-time privacy prompt on the first scan.
    rx.recv_timeout(Duration::from_secs(30))
        .map_err(|_| "Windows не завершила поиск вовремя. Повтори поиск.")?
}

pub fn validate(protection: Security, password: &str) -> Result<(), String> {
    match protection {
        Security::Open if password.is_empty() => Ok(()),
        Security::Open => Err("Для открытой сети пароль не нужен.".into()),
        Security::Unsupported => Err(INCOMPATIBLE.into()),
        Security::Wpa2
            if password.len() == 64 && password.bytes().all(|c| c.is_ascii_hexdigit()) =>
        {
            Ok(())
        }
        Security::Wpa2 if password.len() == 64 => {
            Err("Ключ из 64 знаков может содержать только цифры и буквы A–F.".into())
        }
        _ if (8..=63).contains(&password.len())
            && password.bytes().all(|c| (32..=126).contains(&c)) =>
        {
            Ok(())
        }
        _ => Err("Нужно 8–63 символа. Используй латиницу, цифры, пробелы и знаки ASCII.".into()),
    }
}

// Build directly in one preallocated UTF-16 buffer. No Debug, no clone,
// no formatted string containing a password. The caller owns its input.
struct ProfileXml(Vec<u16>);
impl Drop for ProfileXml {
    fn drop(&mut self) {
        for unit in &mut self.0 {
            unsafe { std::ptr::write_volatile(unit, 0) }
        }
    }
}
impl ProfileXml {
    fn push(&mut self, text: &str) {
        self.0.extend(text.encode_utf16());
    }
    fn escaped(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '&' => self.push("&amp;"),
                '<' => self.push("&lt;"),
                '>' => self.push("&gt;"),
                '"' => self.push("&quot;"),
                '\'' => self.push("&apos;"),
                _ => self.0.extend_from_slice(c.encode_utf16(&mut [0; 2])),
            }
        }
    }
}

fn profile_xml(n: &Nearby, password: &str) -> Result<ProfileXml, String> {
    validate(n.protection, password)?;
    if n.ssid.len() > 32 || !n.ssid.iter().any(|&b| b != 0) || n.name != ssid_title(&n.ssid) {
        return Err(NEW_SCAN.into());
    }
    let mut xml = ProfileXml(Vec::with_capacity(2048));
    xml.push(r#"<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>"#);
    xml.escaped(&n.name);
    xml.push("</name><SSIDConfig><SSID><hex>");
    xml.push(&ssid_hex(&n.ssid));
    xml.push("</hex></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>manual</connectionMode><MSM><security><authEncryption>");
    xml.push(match n.protection {
        Security::Open => "<authentication>open</authentication><encryption>none</encryption>",
        Security::Wpa2 => "<authentication>WPA2PSK</authentication><encryption>AES</encryption>",
        Security::Wpa3 => "<authentication>WPA3SAE</authentication><encryption>AES</encryption>",
        Security::Unsupported => return Err(INCOMPATIBLE.into()),
    });
    xml.push("<useOneX>false</useOneX>");
    if n.protection == Security::Wpa3 {
        xml.push(r#"<transitionMode xmlns="http://www.microsoft.com/networking/WLAN/profile/v4">false</transitionMode>"#);
    }
    xml.push("</authEncryption>");
    if n.protection != Security::Open {
        xml.push("<sharedKey><keyType>");
        xml.push(if password.len() == 64 {
            "networkKey"
        } else {
            "passPhrase"
        });
        xml.push("</keyType><protected>false</protected><keyMaterial>");
        xml.escaped(password);
        xml.push("</keyMaterial></sharedKey>");
    }
    xml.push("</security></MSM></WLANProfile>\0");
    Ok(xml)
}

fn verified(n: &Nearby, current: &WLAN_CONNECTION_ATTRIBUTES) -> bool {
    let assoc = &current.wlanAssociationAttributes;
    let sec = &current.wlanSecurityAttributes;
    current.isState == wlan_interface_state_connected
        && current.wlanConnectionMode == wlan_connection_mode_temporary_profile
        && assoc.dot11BssType == dot11_BSS_type_infrastructure
        && ssid_bytes(&assoc.dot11Ssid) == Some(n.ssid.as_slice())
        && !sec.bOneXEnabled.as_bool()
        && n.protection != Security::Unsupported
        && Security::detect(
            sec.bSecurityEnabled.as_bool(),
            sec.dot11AuthAlgorithm,
            sec.dot11CipherAlgorithm,
        ) == n.protection
}

/// Called on the UI's worker after confirmation. Never retry with a weaker
/// protocol or save a profile before Windows reports a matching association.
pub fn join(n: &Nearby, password: &str, remember: bool) -> Result<String, String> {
    let _guard = CHANGING.try_lock().map_err(|_| BUSY)?;
    validate(n.protection, password)?;
    if n.saved.is_some() {
        return Err("Выбери эту сеть в сохранённых профилях.".into());
    }
    let runtime = Runtime::init()?;
    if !runtime.may_access_wifi(false) {
        return Err(LOCATION.into());
    }
    let api = Session::open()?;
    let adapter = api
        .adapters()?
        .into_iter()
        .find(|a| a.id == n.adapter)
        .ok_or(NEW_SCAN)?;
    if adapter.state != wlan_interface_state_connected
        && adapter.state != wlan_interface_state_disconnected
    {
        return Err(BUSY.into());
    }
    let live = consolidate(api.available(n.adapter)?);
    if !live.iter().any(|row| {
        row.ssid == n.ssid
            && row.name == n.name
            && row.protection == n.protection
            && row.saved.is_none()
    }) {
        return Err(NEW_SCAN.into());
    }
    if adapter.state == wlan_interface_state_connected
        && api.current(&n.adapter, true)?.is_some_and(|c| {
            ssid_bytes(&c.wlanAssociationAttributes.dot11Ssid) == Some(n.ssid.as_slice())
        })
    {
        return Err("Этот адаптер уже подключён к сети с таким именем.".into());
    }
    let code = {
        let xml = profile_xml(n, password)?;
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_temporary_profile,
            strProfile: PCWSTR(xml.0.as_ptr()),
            dot11BssType: dot11_BSS_type_infrastructure,
            ..WLAN_CONNECTION_PARAMETERS::default()
        };
        unsafe { WlanConnect(api.0, &n.adapter, &params, None) }
    };
    if code == ERROR_BAD_PROFILE.0 {
        return Err("Windows не приняла параметры защиты Wi-Fi.".into());
    }
    check(code)?;
    let deadline = Instant::now() + Duration::from_secs(18);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(350));
        let Some(current) = api.current(&n.adapter, true)? else {
            continue;
        };
        if !verified(n, &current) {
            continue;
        }
        if !remember {
            return Ok("Wi-Fi подключён без сохранения.".into());
        }
        let wide: Vec<_> = n.name.encode_utf16().chain([0]).collect();
        let status = unsafe {
            WlanSaveTemporaryProfile(
                api.0,
                &n.adapter,
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                WLAN_PROFILE_USER,
                false,
                None,
            )
        };
        return Ok(if status == 0 {
            "Wi-Fi подключён. Профиль сохранён."
        } else {
            "Wi-Fi подключён. Windows не сохранила профиль."
        }
        .into());
    }
    Err("Windows не подтвердила подключение. Проверь сигнал и пароль.".into())
}
