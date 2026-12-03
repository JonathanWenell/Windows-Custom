use crate::model::{Battery, Media};
use std::{path::Path, sync::mpsc::Sender};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Security::Cryptography::*,
        System::{DataExchange::*, Memory::*, Power::*},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

pub fn protect(bytes: &[u8]) -> windows::core::Result<Vec<u8>> {
    crypt(bytes, true)
}
pub fn unprotect(bytes: &[u8]) -> windows::core::Result<Vec<u8>> {
    crypt(bytes, false)
}
fn crypt(bytes: &[u8], encrypt: bool) -> windows::core::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                w!("Notch local history"),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(result)
    }
}
pub fn battery() -> Battery {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return Battery::default();
    }
    Battery {
        percent: (status.BatteryFlag != 128 && status.BatteryLifePercent <= 100)
            .then_some(status.BatteryLifePercent),
        charging: status.ACLineStatus == 1,
    }
}
pub fn cursor() -> (f32, f32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x as f32, p.y as f32)
}
pub fn primary_width() -> f32 {
    unsafe { GetSystemMetrics(SM_CXSCREEN) as f32 }
}
pub fn primary_height() -> f32 {
    unsafe { GetSystemMetrics(SM_CYSCREEN) as f32 }
}
pub fn primary_scale() -> f32 {
    unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.0 }
}
pub fn other_app_fullscreen(bounds: [i32; 4]) -> bool {
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == 0
            || pid == windows::Win32::System::Threading::GetCurrentProcessId()
            || IsIconic(window).as_bool()
        {
            return false;
        }
        let mut r = RECT::default();
        GetWindowRect(window, &mut r).is_ok()
            && r.left <= bounds[0] + 1
            && r.top <= bounds[1] + 1
            && r.right >= bounds[2] - 1
            && r.bottom >= bounds[3] - 1
    }
}
pub fn open_path(path: &Path) -> bool {
    if !path.exists() || !path.is_absolute() {
        return false;
    }
    shell(&path.to_string_lossy())
}
pub fn shell(target: &str) -> bool {
    let target: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as isize
            > 32
    }
}
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
pub fn capture_monitor(bounds: [i32; 4]) -> Result<Vec<u8>, String> {
    if !crate::monitors::list().iter().any(|m| m.bounds == bounds) {
        return Err("That display changed. Choose a connected display and try again.".into());
    }
    let (width, height) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
    if width <= 0 || height <= 0 || width as u64 * height as u64 > 20_000_000 {
        return Err("The display is too large to capture safely.".into());
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return Err("Couldn't access this display.".into());
        }
        let memory = CreateCompatibleDC(Some(screen));
        if memory.0.is_null() {
            ReleaseDC(None, screen);
            return Err("Couldn't prepare a screenshot.".into());
        }
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        if bitmap.0.is_null() {
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            return Err("Couldn't allocate a screenshot.".into());
        }
        let previous = SelectObject(memory, HGDIOBJ(bitmap.0));
        let copied = BitBlt(
            memory,
            0,
            0,
            width,
            height,
            Some(screen),
            bounds[0],
            bounds[1],
            SRCCOPY | CAPTUREBLT,
        )
        .is_ok();
        SelectObject(memory, previous);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = if copied {
            GetDIBits(
                screen,
                bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if rows != height {
            return Err("This desktop couldn't be captured.".into());
        }
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let image = image::RgbaImage::from_raw(width as u32, height as u32, pixels)
        .ok_or("Couldn't prepare screenshot pixels.")?;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| "Couldn't encode screenshot.")?;
    Ok(png.into_inner())
}
pub fn clipboard_excluded() -> bool {
    use clipboard_win::Getter;
    for name in [
        "ExcludeClipboardContentFromMonitorProcessing",
        "Clipboard Viewer Ignore",
    ] {
        if let Some(format) = clipboard_win::raw::register_format(name) {
            if clipboard_win::raw::is_format_avail(format.get()) {
                return true;
            }
        }
    }
    if let Some(format) = clipboard_win::raw::register_format("CanIncludeInClipboardHistory") {
        if clipboard_win::raw::is_format_avail(format.get()) {
            let mut data = Vec::new();
            return clipboard_win::formats::RawData(format.get())
                .read_clipboard(&mut data)
                .ok()
                .and_then(|_| {
                    data.get(..4)
                        .map(|p| u32::from_ne_bytes(p.try_into().unwrap()))
                })
                .is_none_or(|v| v == 0);
        }
    }
    false
}
pub fn clipboard_text_size_ok() -> bool {
    unsafe {
        GetClipboardData(13).ok().is_some_and(|handle| {
            let n = GlobalSize(HGLOBAL(handle.0));
            n > 0 && n <= 131074
        })
    }
}
pub fn clipboard_bitmap_size_ok() -> bool {
    let Ok(handle) = (unsafe { GetClipboardData(2) }) else {
        return false;
    };
    let mut bitmap = BITMAP::default();
    let ok = unsafe {
        GetObjectW(
            HGDIOBJ(handle.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut bitmap as *mut BITMAP).cast()),
        )
    };
    ok > 0
        && bitmap.bmWidth > 0
        && bitmap.bmHeight > 0
        && bitmap.bmWidth as u64 * bitmap.bmHeight as u64 <= 20_000_000
}

/// A local auto-reset event lets a second launch restore the existing island.
pub struct Activation {
    handle: HANDLE,
    existed: bool,
}
impl Activation {
    pub fn new() -> Option<Self> {
        unsafe {
            windows::Win32::System::Threading::CreateEventW(
                None,
                false,
                false,
                w!("Local\\NotchRust.Activate"),
            )
            .ok()
            .map(|handle| Self {
                handle,
                existed: GetLastError() == ERROR_ALREADY_EXISTS,
            })
        }
    }
    pub fn restore(&self) -> bool {
        if !self.existed {
            return false;
        }
        unsafe { windows::Win32::System::Threading::SetEvent(self.handle).is_ok() }
    }
}
impl Drop for Activation {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

pub fn activation(tx: Sender<u8>, ctx: egui::Context) {
    let activation_tx = tx.clone();
    let activation_ctx = ctx.clone();
    std::thread::spawn(move || {
        if let Some(activation) = Activation::new() {
            while unsafe {
                windows::Win32::System::Threading::WaitForSingleObject(activation.handle, u32::MAX)
            } == WAIT_OBJECT_0
            {
                if activation_tx.send(1).is_err() {
                    break;
                }
                activation_ctx.request_repaint();
            }
        }
    });
}

pub use crate::app_audio::Audio;

pub struct Player {
    manager: Option<windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager>,
    art_key: String,
    artwork: Option<crate::model::Pixels>,
}
impl Player {
    pub fn new() -> Self {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(
                windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
            );
        }
        Self {
            manager: None,
            art_key: String::new(),
            artwork: None,
        }
    }
    fn session(
        &mut self,
    ) -> windows::core::Result<windows::Media::Control::GlobalSystemMediaTransportControlsSession>
    {
        if self.manager.is_none() {
            self.manager = Some(windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?);
        }
        self.manager.as_ref().unwrap().GetCurrentSession()
    }
    pub fn read(&mut self) -> Option<Media> {
        use windows::{
            Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
            Storage::Streams::DataReader,
        };
        let result = (|| {
            let s = self.session()?;
            let properties = s.TryGetMediaPropertiesAsync()?.get()?;
            let title = properties.Title()?.to_string();
            let artist = properties.Artist()?.to_string();
            let source_id = s.SourceAppUserModelId()?.to_string();
            let art_key = format!("{}|{}|{}", source_id, title, artist);
            if art_key != self.art_key {
                self.artwork = None;
                self.art_key = art_key;
                if let Ok(thumb) = properties.Thumbnail() {
                    if let Ok(stream) = thumb.OpenReadAsync().and_then(|a| a.get()) {
                        if let Ok(size) = stream.Size() {
                            if size > 0 && size < 8 * 1024 * 1024 {
                                if let Ok(input) = stream.GetInputStreamAt(0) {
                                    if let Ok(reader) = DataReader::CreateDataReader(&input) {
                                        if reader
                                            .LoadAsync(size as u32)
                                            .and_then(|a| a.get())
                                            .is_ok()
                                        {
                                            let mut bytes = vec![0; size as usize];
                                            if reader.ReadBytes(&mut bytes).is_ok() {
                                                self.artwork = crate::store::thumbnail(&bytes);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let playback = s.GetPlaybackInfo()?;
            let controls = playback.Controls()?;
            let timeline = s.GetTimelineProperties()?;
            let start = timeline.StartTime()?.Duration;
            Ok::<_, windows::core::Error>(Media {
                source_id,
                title,
                artist,
                playing: playback.PlaybackStatus()? == Status::Playing,
                position: crate::seek::snapshot_position(
                    (timeline.Position()?.Duration - start) as f64 / 10_000_000.,
                    (timeline.EndTime()?.Duration - start) as f64 / 10_000_000.,
                    playback.PlaybackStatus()? == Status::Playing,
                    timeline.LastUpdatedTime().ok().map(|t| t.UniversalTime),
                    (chrono::Utc::now().timestamp_micros() as i128 * 10
                        + 116_444_736_000_000_000i128) as i64,
                ),
                duration: ((timeline.EndTime()?.Duration - start) as f64 / 10_000_000.0).max(0.0),
                toggle: controls.IsPlayPauseToggleEnabled()?,
                previous: controls.IsPreviousEnabled()?,
                next: controls.IsNextEnabled()?,
                seek: controls.IsPlaybackPositionEnabled()?,
                artwork: self.artwork.clone(),
            })
        })();
        result.ok()
    }
    pub fn source_id(&mut self) -> Option<String> {
        self.session()
            .ok()?
            .SourceAppUserModelId()
            .ok()
            .map(|s| s.to_string())
    }
    pub fn dispatch(
        &mut self,
        source: &str,
        action: &str,
        position: f64,
    ) -> Option<crate::playback::Operation> {
        let s = self.session().ok()?;
        if s.SourceAppUserModelId().ok()?.to_string() != source {
            return None;
        }
        let op = match action {
            "resume" => s.TryPlayAsync(),
            "pause" => s.TryPauseAsync(),
            "previous" => s.TrySkipPreviousAsync(),
            "next" => s.TrySkipNextAsync(),
            "seek" => {
                let timeline = s.GetTimelineProperties().ok()?;
                let start = timeline.StartTime().ok()?.Duration;
                let end = timeline.EndTime().ok()?.Duration;
                s.TryChangePlaybackPositionAsync(
                    start
                        .saturating_add((position.max(0.) * 10_000_000.) as i64)
                        .clamp(start, end.max(start)),
                )
            }
            _ => return None,
        }
        .ok()?;
        Some(Box::new(move |cancel| {
            if cancel {
                let _ = op.Cancel();
                return Some(false);
            }
            match op.Status() {
                Ok(s) if s.0 == 0 => None,
                Ok(s) if s.0 == 1 => Some(op.GetResults().unwrap_or(false)),
                _ => Some(false),
            }
        }))
    }
    pub fn action(&mut self, action: &str, position: f64) -> bool {
        let result = (|| {
            let s = self.session()?;
            match action {
                "play" => s.TryTogglePlayPauseAsync()?.get(),
                "previous" => s.TrySkipPreviousAsync()?.get(),
                "next" => s.TrySkipNextAsync()?.get(),
                "seek" => s
                    .TryChangePlaybackPositionAsync((position.max(0.0) * 10_000_000.0) as i64)?
                    .get(),
                _ => Ok(false),
            }
        })();
        result.unwrap_or(false)
    }
}
