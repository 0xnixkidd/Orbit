//! Pure tests only. No adapter, location API, or Windows profile store access.
use super::*;
use ::windows::Win32::NetworkManagement::WiFi::{
    DOT11_AUTH_ALGO_RSNA, DOT11_CIPHER_ALGO_TKIP, WLAN_ASSOCIATION_ATTRIBUTES,
    WLAN_SECURITY_ATTRIBUTES,
};

fn ssid(bytes: &[u8]) -> DOT11_SSID {
    let mut uc = [0; 32];
    uc[..bytes.len()].copy_from_slice(bytes);
    DOT11_SSID {
        uSSIDLength: bytes.len() as u32,
        ucSSID: uc,
    }
}

fn xml(n: &Nearby, key: &str) -> String {
    let profile = profile_xml(n, key).unwrap();
    let (zero, text) = profile.0.split_last().unwrap();
    assert_eq!(*zero, 0);
    assert!(!text.contains(&0));
    String::from_utf16(text).unwrap()
}

#[test]
fn only_explicit_scan_can_prompt_for_location() {
    use AppCapabilityAccessStatus as Access;
    assert!(access_allowed(Access::UserPromptRequired, true));
    assert!(!access_allowed(Access::UserPromptRequired, false));
    for explicit in [false, true] {
        assert!(access_allowed(Access::Allowed, explicit));
        for denied in [
            Access::DeniedBySystem,
            Access::DeniedByUser,
            Access::NotDeclaredByApp,
        ] {
            assert!(!access_allowed(denied, explicit));
        }
    }
}

#[test]
fn personal_keys_and_open_networks_have_distinct_limits() {
    for mode in [Security::Wpa2, Security::Wpa3] {
        for key in ["", "1234567", "abcde\r12", "abcdefg\u{7f}", "Ключизбукв"] {
            assert!(validate(mode, key).is_err());
        }
        assert!(validate(mode, "  ~abc! ").is_ok());
        assert!(validate(mode, &"x".repeat(63)).is_ok());
        assert!(validate(mode, &"g".repeat(64)).is_err());
        assert!(validate(mode, &"0".repeat(65)).is_err());
    }
    let raw = "aF09".repeat(16);
    assert!(validate(Security::Wpa2, &raw).is_ok());
    assert!(validate(Security::Wpa3, &raw).is_err());
    assert!(validate(Security::Open, "").is_ok());
    assert!(validate(Security::Open, "12345678").is_err());
    assert!(validate(Security::Unsupported, "12345678").is_err());
}

#[test]
fn temporary_profile_preserves_ssid_and_escapes_xml_text() {
    let n = fixture("Дом<&>\"'", Security::Wpa2);
    let doc = xml(&n, "  a<&>\"' ");
    assert!(doc.contains("<name>Дом&lt;&amp;&gt;&quot;&apos;</name>"));
    assert!(doc.contains("<SSID><hex>D094D0BED0BC3C263E2227</hex></SSID>"));
    assert!(doc.contains("<connectionMode>manual</connectionMode>"));
    assert!(doc.contains("<authentication>WPA2PSK</authentication><encryption>AES</encryption>"));
    assert!(doc.contains("<keyType>passPhrase</keyType>"));
    assert!(doc.contains("<keyMaterial>  a&lt;&amp;&gt;&quot;&apos; </keyMaterial>"));
    assert!(xml(&n, &"b0".repeat(32)).contains("<keyType>networkKey</keyType>"));
    let sae = xml(&fixture("Orbit", Security::Wpa3), "12345678");
    assert!(sae.contains("<authentication>WPA3SAE</authentication>"));
    assert!(sae.contains(">false</transitionMode>"));
    let open = xml(&fixture("Guest", Security::Open), "");
    assert!(open.contains("<authentication>open</authentication><encryption>none</encryption>"));
    assert!(!open.contains("sharedKey"));
    assert!(!open.contains("keyMaterial"));
}

#[test]
fn only_visible_valid_networks_can_be_selected() {
    let id = GUID::from_u128(1);
    let mut row = WLAN_AVAILABLE_NETWORK {
        dot11Ssid: ssid(&[0x80, 0, 0x20, 0xff]),
        dot11BssType: dot11_BSS_type_infrastructure,
        uNumberOfBssids: 1,
        bNetworkConnectable: true.into(),
        wlanSignalQuality: 115,
        dot11DefaultAuthAlgorithm: DOT11_AUTH_ALGO_80211_OPEN,
        dot11DefaultCipherAlgorithm: DOT11_CIPHER_ALGO_NONE,
        ..Default::default()
    };
    let mut n = decode_network(id, &row).unwrap();
    assert_eq!(n.signal, 100);
    assert_eq!(n.protection, Security::Open);
    assert_eq!(n.name, "SSID 800020FF");
    assert!(xml(&n, "").contains("<hex>800020FF</hex>"));
    n.name = "other".into();
    assert!(profile_xml(&n, "").is_err());
    row.dwFlags = WLAN_AVAILABLE_NETWORK_HAS_PROFILE;
    row.strProfileName[0] = b'P' as u16;
    assert_eq!(
        decode_network(id, &row).unwrap().saved.as_deref(),
        Some("P")
    );
    row.bNetworkConnectable = false.into();
    let blocked = decode_network(id, &row).unwrap();
    assert_eq!(blocked.protection, Security::Unsupported);
    assert!(blocked.saved.is_none());
    row.dot11Ssid.uSSIDLength = 33;
    assert!(decode_network(id, &row).is_none());
    row.dot11Ssid = ssid(&[0; 4]);
    assert!(decode_network(id, &row).is_none());
    row.dot11Ssid = ssid(b"");
    assert!(decode_network(id, &row).is_none());
    row.dot11Ssid = ssid(b"Home");
    row.uNumberOfBssids = 0;
    assert!(decode_network(id, &row).is_none());
}

#[test]
fn incompatible_security_never_falls_back_to_open() {
    for (secured, auth, cipher) in [
        (true, DOT11_AUTH_ALGO_RSNA, DOT11_CIPHER_ALGO_CCMP),
        (true, DOT11_AUTH_ALGO_RSNA_PSK, DOT11_CIPHER_ALGO_TKIP),
        (false, DOT11_AUTH_ALGO_RSNA_PSK, DOT11_CIPHER_ALGO_CCMP),
        (true, DOT11_AUTH_ALGO_80211_OPEN, DOT11_CIPHER_ALGO_NONE),
    ] {
        assert_eq!(
            Security::detect(secured, auth, cipher),
            Security::Unsupported
        );
    }
    assert_eq!(
        Security::detect(true, DOT11_AUTH_ALGO_WPA3_SAE, DOT11_CIPHER_ALGO_CCMP),
        Security::Wpa3
    );
}

#[test]
fn stronger_signal_cannot_replace_a_protected_network() {
    let mut open = fixture("Home", Security::Open);
    open.signal = 100;
    let mut secured = fixture("Home", Security::Wpa2);
    secured.signal = 37;
    secured.adapter = GUID::from_u128(2);
    let mut saved = secured.clone();
    saved.saved = Some("Stored".into());
    saved.signal = 14;
    let distinct = fixture("home", Security::Wpa2);
    let mut rows = vec![open, secured, saved.clone(), distinct.clone()];
    let expected = vec![distinct, saved];
    assert_eq!(consolidate(rows.clone()), expected);
    rows.reverse();
    assert_eq!(consolidate(rows), expected);
}

#[test]
fn only_matching_temporary_association_counts_as_new_connection() {
    let target = fixture("Дом", Security::Wpa2);
    let mut current = WLAN_CONNECTION_ATTRIBUTES {
        isState: wlan_interface_state_connected,
        wlanConnectionMode: wlan_connection_mode_temporary_profile,
        wlanAssociationAttributes: WLAN_ASSOCIATION_ATTRIBUTES {
            dot11Ssid: ssid(&target.ssid),
            dot11BssType: dot11_BSS_type_infrastructure,
            ..Default::default()
        },
        wlanSecurityAttributes: WLAN_SECURITY_ATTRIBUTES {
            bSecurityEnabled: true.into(),
            bOneXEnabled: false.into(),
            dot11AuthAlgorithm: DOT11_AUTH_ALGO_RSNA_PSK,
            dot11CipherAlgorithm: DOT11_CIPHER_ALGO_CCMP,
        },
        ..Default::default()
    };
    assert!(verified(&target, &current));
    assert_eq!(connection_name(&current).unwrap(), target.name);
    assert!(!verified(&fixture("дом", Security::Wpa2), &current));
    assert!(!verified(&fixture("Дом", Security::Wpa3), &current));
    current.wlanSecurityAttributes.bOneXEnabled = true.into();
    assert!(!verified(&target, &current));
    current.wlanSecurityAttributes.bOneXEnabled = false.into();
    current.wlanConnectionMode = wlan_connection_mode_profile;
    current.strProfileName[0] = b'P' as u16;
    assert_eq!(connection_name(&current).unwrap(), "P");
    assert!(!verified(&target, &current));
    current.wlanConnectionMode = wlan_connection_mode_temporary_profile;
    current.isState = wlan_interface_state_disconnected;
    assert!(connection_name(&current).is_err());
    assert!(!verified(&target, &current));
}
