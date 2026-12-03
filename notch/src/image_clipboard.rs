use std::borrow::Cow;

/// Publish actual image pixels, replacing stale text/file/image formats in one operation.
/// Arboard provides PNG first, then CF_DIBV5 for native Windows paste targets.
pub fn copy(encoded: &[u8]) -> Result<(), String> {
    let image = crate::store::decode_image(encoded)?.into_rgba8();
    let (width, height) = image.dimensions();
    arboard::Clipboard::new()
        .and_then(|mut clipboard| {
            clipboard.set_image(arboard::ImageData {
                width: width as usize,
                height: height as usize,
                bytes: Cow::Owned(image.into_raw()),
            })
        })
        .map_err(|error| match error {
            arboard::Error::ClipboardOccupied => "Clipboard is busy. Try Copy again.".into(),
            _ => "Windows couldn't copy that image. Try again.".into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipboard_win::{Clipboard, Getter, formats};
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;
    use windows::{
        Win32::System::{
            DataExchange::GetClipboardSequenceNumber, StationsAndDesktops::*,
            Threading::GetCurrentThreadId,
        },
        core::{PCWSTR, w},
    };

    // This test must run alone in a fresh test process. Window stations have independent
    // clipboards. Never fall back to writing the user's interactive clipboard.
    struct PrivateClipboard {
        original_station: HWINSTA,
        original_desktop: HDESK,
        station: HWINSTA,
        desktop: Option<HDESK>,
        empty_clipboard_owned: bool,
    }
    unsafe fn station_name(station: HWINSTA) -> windows::core::Result<String> {
        let mut name = [0_u16; 256];
        unsafe {
            GetUserObjectInformationW(
                windows::Win32::Foundation::HANDLE(station.0),
                UOI_NAME,
                Some(name.as_mut_ptr().cast()),
                std::mem::size_of_val(&name) as u32,
                None,
            )?;
        }
        Ok(String::from_utf16_lossy(
            &name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())],
        ))
    }
    impl PrivateClipboard {
        fn create() -> windows::core::Result<Self> {
            unsafe {
                let original_station = GetProcessWindowStation()?;
                let original_desktop = GetThreadDesktop(GetCurrentThreadId())?;
                // Standard users can open their noninteractive logon station. We require
                // a different station from the caller, reject WinSta0, and require an empty
                // clipboard before taking temporary ownership. No desktop is made visible.
                let station = CreateWindowStationW(PCWSTR::null(), 0, 0x37f, None)
                    .inspect_err(|e| eprintln!("Create private station: {e}"))?;
                let mut guard = Self {
                    original_station,
                    original_desktop,
                    station,
                    desktop: None,
                    empty_clipboard_owned: false,
                };
                let original_name = station_name(original_station)?;
                let private_name = station_name(station)?;
                println!("Original station: {original_name}; test station: {private_name}");
                assert_ne!(
                    original_name.to_lowercase(),
                    private_name.to_lowercase(),
                    "Refusing the caller's clipboard"
                );
                assert_ne!(
                    private_name.to_lowercase(),
                    "winsta0",
                    "Refusing the interactive clipboard"
                );
                SetProcessWindowStation(station)
                    .inspect_err(|e| eprintln!("Assign private station: {e}"))?;
                let desktop = CreateDesktopW(
                    w!("ImageClipboardTest"),
                    PCWSTR::null(),
                    None,
                    DESKTOP_CONTROL_FLAGS(0),
                    0x01ff,
                    None,
                )
                .inspect_err(|e| eprintln!("Create private desktop: {e}"))?;
                guard.desktop = Some(desktop);
                SetThreadDesktop(desktop)
                    .inspect_err(|e| eprintln!("Assign private desktop: {e}"))?;
                assert_ne!(GetProcessWindowStation()?, original_station);
                let clip = Clipboard::new_attempts(10).expect("Open isolated clipboard");
                assert_eq!(
                    clipboard_win::count_formats(),
                    None,
                    "Refusing a nonempty test clipboard"
                );
                drop(clip);
                guard.empty_clipboard_owned = true;
                Ok(guard)
            }
        }
    }
    impl Drop for PrivateClipboard {
        fn drop(&mut self) {
            unsafe {
                if self.empty_clipboard_owned {
                    if let Ok(_clip) = Clipboard::new_attempts(10) {
                        let _ = clipboard_win::empty();
                    }
                }
                let _ = SetProcessWindowStation(self.original_station);
                let _ = SetThreadDesktop(self.original_desktop);
                if let Some(desktop) = self.desktop {
                    let _ = CloseDesktop(desktop);
                }
                let _ = CloseWindowStation(self.station);
            }
        }
    }

    #[test]
    #[ignore = "Run alone in a fresh process on the interactive desktop; uses a separate empty clipboard"]
    fn native_image_paste_roundtrip() {
        let original_sequence = unsafe { GetClipboardSequenceNumber() };
        let isolated =
            PrivateClipboard::create().expect("Private clipboard required; refusing fallback");
        let png_format = clipboard_win::register_format("PNG").unwrap().get();
        for (width, height, transparent) in [(3, 2, false), (2, 3, true)] {
            let source = RgbaImage::from_fn(width, height, |x, y| {
                Rgba([
                    (19 + x * 71) as u8,
                    (43 + y * 79) as u8,
                    (211 - x * 29 - y * 17) as u8,
                    if transparent {
                        ((x + y) * 51) as u8
                    } else {
                        255
                    },
                ])
            });
            let mut encoded = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(source.clone())
                .write_to(&mut encoded, ImageFormat::Png)
                .unwrap();
            clipboard_win::set_clipboard(formats::Unicode, "stale text").unwrap();
            copy(encoded.get_ref()).unwrap();
            assert!(!clipboard_win::is_format_avail(formats::CF_UNICODETEXT));
            assert!(!clipboard_win::is_format_avail(formats::CF_HDROP));
            assert!(clipboard_win::is_format_avail(formats::CF_DIBV5));
            let clip = Clipboard::new_attempts(10).unwrap();
            let mut png = Vec::new();
            formats::RawData(png_format)
                .read_clipboard(&mut png)
                .unwrap();
            // Decode the native PNG format independently of arboard's reader.
            assert_eq!(image::load_from_memory(&png).unwrap().into_rgba8(), source);
            let mut dib = Vec::new();
            formats::RawData(formats::CF_DIBV5)
                .read_clipboard(&mut dib)
                .unwrap();
            assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 124);
            assert_eq!(
                i32::from_le_bytes(dib[4..8].try_into().unwrap()),
                width as i32
            );
            assert_eq!(
                i32::from_le_bytes(dib[8..12].try_into().unwrap()),
                height as i32
            );
            assert_eq!(&dib[14..16], &32_u16.to_le_bytes());
            // DIB rows are bottom-up BGRA; check orientation, channels, and alpha.
            for y in 0..height {
                for x in 0..width {
                    let offset = 124 + (((height - 1 - y) * width + x) * 4) as usize;
                    let p = source.get_pixel(x, y).0;
                    assert_eq!(&dib[offset..offset + 4], &[p[2], p[1], p[0], p[3]]);
                }
            }
            // Windows must also synthesize a legacy bitmap for older native apps.
            let mut bitmap = Vec::new();
            formats::Bitmap.read_clipboard(&mut bitmap).unwrap();
            assert_eq!(image::load_from_memory(&bitmap).unwrap().width(), width);
            drop(clip);
            let pasted = arboard::Clipboard::new().unwrap().get_image().unwrap();
            assert_eq!(
                (pasted.width, pasted.height),
                (width as usize, height as usize)
            );
            assert_eq!(pasted.bytes.as_ref(), source.as_raw());
        }
        drop(isolated);
        assert_eq!(unsafe { GetClipboardSequenceNumber() }, original_sequence);
        println!(
            "PNG, DIBV5, legacy bitmap, opaque/transparent pixels and stale-format replacement passed; interactive clipboard sequence unchanged."
        );
    }
}
