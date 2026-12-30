//! Master volume on the current multimedia render endpoint. All COM objects
//! are created and released on Orbit's STA, including after an HDMI hotplug.
use ::windows::{
    core::Result as WinResult,
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{
            eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDevice, IMMDeviceEnumerator,
            MMDeviceEnumerator,
        },
        System::Com::{
            CoCreateInstance,
            StructuredStorage::{PropVariantClear, PropVariantToString},
            CLSCTX_ALL, STGM_READ,
        },
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: String,
    pub volume: u8,
    pub muted: bool,
}

fn current() -> WinResult<(IMMDevice, IAudioEndpointVolume)> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let volume = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
        Ok((device, volume))
    }
}
fn label(device: &IMMDevice) -> WinResult<String> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ)?;
        let mut value = store.GetValue(&PKEY_Device_FriendlyName)?;
        let mut buf = [0u16; 512];
        let result = PropVariantToString(&value, &mut buf);
        let _ = PropVariantClear(&mut value);
        result?;
        let end = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
        Ok(String::from_utf16_lossy(&buf[..end]))
    }
}
fn snapshot(device: &IMMDevice, endpoint: &IAudioEndpointVolume) -> WinResult<Sound> {
    let volume = unsafe { endpoint.GetMasterVolumeLevelScalar()? };
    Ok(Sound {
        name: label(device)
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Основное устройство".to_owned()),
        volume: (volume.clamp(0.0, 1.0) * 100.).round() as u8,
        muted: unsafe { endpoint.GetMute()?.as_bool() },
    })
}
pub fn read() -> Option<Sound> {
    let (d, v) = current().ok()?;
    snapshot(&d, &v).ok()
}
pub fn change(expected: &Sound, volume: Option<u8>) -> Result<Sound, String> {
    let (d, v) = current().map_err(|_| "Нет устройства вывода звука.")?;
    let before = snapshot(&d, &v).map_err(|_| "Устройство недоступно.")?;
    if &before != expected {
        return Err("Звук изменился. Обнови параметры и повтори.".to_owned());
    }
    unsafe {
        match volume {
            Some(n) => v.SetMasterVolumeLevelScalar(f32::from(n.min(100)) / 100., std::ptr::null()),
            None => v.SetMute(!before.muted, std::ptr::null()),
        }
        .map_err(|_| "Не удалось изменить звук.")?;
    }
    snapshot(&d, &v).map_err(|_| "Не удалось обновить параметры звука.".to_owned())
}
