use std::{fs, path::PathBuf};

use windows::{
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::MONITORINFOF_PRIMARY,
        },
    },
    core::BOOL,
};

use crate::draw::{HEIGHT, WIDTH};

const MARGIN: i32 = 24;

struct Screen {
    full: RECT,
    /// without the taskbar
    work: RECT,
    primary: bool,
    dpi: u32,
}

/// Where the widget belongs with the screens that are on right now
pub fn current() -> (i32, i32) {
    let saved = fs::read_to_string(file()).ok();
    choose(saved.as_deref().and_then(parse), &screens())
}

pub fn save(x: i32, y: i32) {
    let _ = fs::write(file(), format!("{x} {y}"));
}

fn file() -> PathBuf {
    std::env::current_exe().expect("path of the exe").with_file_name("position.txt")
}

fn choose(saved: Option<(i32, i32)>, screens: &[Screen]) -> (i32, i32) {
    let on_a_screen = |&(x, y): &(i32, i32)| {
        let (x, y) = (x + WIDTH / 2, y + HEIGHT / 2);
        screens.iter().any(|s| (s.full.left..s.full.right).contains(&x) && (s.full.top..s.full.bottom).contains(&y))
    };
    let corner = |screen: &Screen| {
        let scale = |length: i32| length * screen.dpi as i32 / 96;
        (screen.work.right - scale(WIDTH + MARGIN), screen.work.bottom - scale(HEIGHT + MARGIN))
    };
    let second = screens.iter().find(|s| !s.primary).or(screens.first());
    saved.filter(on_a_screen).or(second.map(corner)).unwrap_or_default()
}

fn parse(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.trim().split_once(' ')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dpi, mut dpi_y) = (96, 96);
        unsafe {
            let _ = GetMonitorInfoW(monitor, &mut info);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            (*(list.0 as *mut Vec<Screen>)).push(Screen {
                full: info.rcMonitor,
                work: info.rcWork,
                primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
                dpi,
            });
        }
        true.into()
    }
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize));
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop() -> Screen {
        Screen {
            full: RECT { left: 0, top: 0, right: 2560, bottom: 1600 },
            work: RECT { left: 0, top: 0, right: 2560, bottom: 1504 },
            primary: true,
            dpi: 192,
        }
    }

    fn second() -> Screen {
        Screen {
            full: RECT { left: 2560, top: 0, right: 4480, bottom: 1080 },
            work: RECT { left: 2560, top: 0, right: 4480, bottom: 1032 },
            primary: false,
            dpi: 96,
        }
    }

    #[test]
    fn starts_in_the_bottom_right_corner_of_the_second_screen() {
        assert_eq!(choose(None, &[laptop(), second()]), (3900, 796));
    }

    #[test]
    fn returns_to_the_saved_position() {
        assert_eq!(choose(Some((2600, 40)), &[laptop(), second()]), (2600, 40));
    }

    #[test]
    fn moves_to_the_laptop_while_the_second_screen_is_off() {
        assert_eq!(choose(Some((2600, 40)), &[laptop()]), (1400, 1032)); // twice the size there, at 200 %
    }

    #[test]
    fn reads_positions_including_screens_on_the_left() {
        assert_eq!(parse("2600 40"), Some((2600, 40)));
        assert_eq!(parse("-1900 40\r\n"), Some((-1900, 40)));
    }

    #[test]
    fn ignores_a_damaged_position() {
        assert_eq!(["", "2600", "abc 1", "99999999999 1"].map(parse), [None; 4]);
    }

    #[test]
    fn survives_every_screen_being_off() {
        assert_eq!(choose(Some((2600, 40)), &[]), (0, 0));
    }
}
