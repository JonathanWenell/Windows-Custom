use crate::layout::NotchLayout;
use windows::{
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN},
    },
    core::BOOL,
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Monitor {
    pub id: String,
    pub bounds: [i32; 4],
    pub primary: bool,
}
impl Monitor {
    pub fn size(&self) -> [f32; 2] {
        [
            (self.bounds[2] - self.bounds[0]).max(1) as f32,
            (self.bounds[3] - self.bounds[1]).max(1) as f32,
        ]
    }
    pub fn contains(&self, point: [f32; 2]) -> bool {
        point[0] >= self.bounds[0] as f32
            && point[0] < (self.bounds[2] as f32)
            && point[1] >= self.bounds[1] as f32
            && point[1] < (self.bounds[3] as f32)
    }
    pub fn label(&self) -> String {
        format!(
            "{} · {} × {}{}",
            self.id.trim_start_matches("\\\\.\\"),
            self.bounds[2] - self.bounds[0],
            self.bounds[3] - self.bounds[1],
            if self.primary { " · main" } else { "" }
        )
    }
    pub fn geometry(&self, scale: f32) -> ([f32; 2], [f32; 2], [f32; 2]) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let size = self.size();
        let screen = [size[0] / scale, size[1] / scale];
        let canvas = NotchLayout::viewport(screen);
        let position = [
            (self.bounds[0] as f32 + (size[0] - canvas[0] * scale) * 0.5) / scale,
            self.bounds[1] as f32 / scale,
        ];
        (screen, canvas, position)
    }
}
fn fallback() -> Monitor {
    Monitor {
        id: "Primary display".into(),
        bounds: [
            0,
            0,
            unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1),
            unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1),
        ],
        primary: true,
    }
}
pub fn list() -> Vec<Monitor> {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            let r = info.monitorInfo.rcMonitor;
            if r.right > r.left && r.bottom > r.top {
                let id = String::from_utf16_lossy(
                    &info.szDevice[..info
                        .szDevice
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(info.szDevice.len())],
                );
                unsafe { &mut *(data.0 as *mut Vec<Monitor>) }.push(Monitor {
                    id,
                    bounds: [r.left, r.top, r.right, r.bottom],
                    primary: info.monitorInfo.dwFlags & 1 != 0,
                });
            }
        }
        BOOL(1)
    }
    let mut monitors = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut monitors as *mut Vec<Monitor> as isize),
        );
    }
    if monitors.is_empty() {
        monitors.push(fallback());
    }
    monitors.sort_by_key(|m| (!m.primary, m.bounds[0], m.bounds[1]));
    monitors
}
pub fn choose(monitors: &[Monitor], saved: &str, follow: bool, cursor: [f32; 2]) -> Monitor {
    if follow {
        if let Some(monitor) = monitors.iter().find(|m| m.contains(cursor)) {
            return monitor.clone();
        }
    }
    if !saved.is_empty() {
        if let Some(monitor) = monitors.iter().find(|m| m.id == saved) {
            return monitor.clone();
        }
    }
    monitors
        .iter()
        .find(|m| m.primary)
        .or_else(|| monitors.first())
        .cloned()
        .unwrap_or_else(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn displays() -> Vec<Monitor> {
        vec![
            Monitor {
                id: "main".into(),
                bounds: [0, 0, 1920, 1080],
                primary: true,
            },
            Monitor {
                id: "left".into(),
                bounds: [-2560, -200, 0, 1240],
                primary: false,
            },
            Monitor {
                id: "above".into(),
                bounds: [0, -1440, 2560, 0],
                primary: false,
            },
        ]
    }
    #[test]
    fn choosing_disconnected_screens_and_cursor_boundaries_is_predictable() {
        let m = displays();
        assert_eq!(choose(&m, "left", false, [50.0, 50.0]).id, "left");
        assert_eq!(choose(&m, "unplugged", false, [50.0, 50.0]).id, "main");
        assert_eq!(choose(&m, "", true, [-1.0, 100.0]).id, "left");
        assert_eq!(choose(&m, "", true, [0.0, 100.0]).id, "main");
        assert_eq!(choose(&m, "", true, [100.0, -1.0]).id, "above");
    }
    #[test]
    fn negative_origins_and_mixed_dpi_keep_the_shell_physically_centred() {
        for monitor in displays() {
            for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
                let (screen, canvas, p) = monitor.geometry(scale);
                assert!(
                    (p[0] * scale + canvas[0] * scale * 0.5
                        - (monitor.bounds[0] + monitor.bounds[2]) as f32 * 0.5)
                        .abs()
                        < 0.01
                );
                assert!((p[1] * scale - monitor.bounds[1] as f32).abs() < 0.01);
                assert!(canvas[0] <= screen[0] + 0.01 && canvas[1] <= screen[1] + 0.01);
            }
        }
    }
}
