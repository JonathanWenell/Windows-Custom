use windows::Win32::{
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    System::Com::*,
};

fn microphone() -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let device = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)?;
        device.Activate::<IAudioEndpointVolume>(CLSCTX_INPROC_SERVER, None)
    }
}
/// Device-state metadata only; this never opens an audio recording stream.
pub fn microphone_muted() -> Option<bool> {
    let endpoint = microphone().ok()?;
    unsafe { endpoint.GetMute().ok().map(|value| value.as_bool()) }
}
/// Explicit desired state is idempotent even when another app changed mute after a snapshot.
pub fn set_microphone_muted(muted: bool) -> Result<bool, String> {
    let endpoint =
        microphone().map_err(|_| "Windows' default microphone is unavailable.".to_string())?;
    unsafe {
        endpoint
            .SetMute(muted, std::ptr::null())
            .map_err(|_| "Windows couldn't change the default microphone.".to_string())?;
        endpoint
            .GetMute()
            .map(|value| value.as_bool())
            .map_err(|_| "Windows couldn't confirm the microphone state.".to_string())
    }
}
pub fn read_only_probe() -> serde_json::Value {
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let muted = microphone_muted();
    if initialized {
        unsafe {
            CoUninitialize();
        }
    }
    serde_json::json!({"read_only":true,"default_microphone_available":muted.is_some(),"muted":muted,
        "audio_stream_started":false,"mute_changed":false,"pc_locked":false,"pc_suspended":false})
}
