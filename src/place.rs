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

/// Whether it is on the main screen, and where, counted from the corner of that screen: the second screen shifts
/// whenever another program changes the resolution of the main one.
type Position = (bool, i32, i32);

/// Where the widget belongs with the screens that are on right now
pub fn current() -> (i32, i32) {
    let saved = fs::read_to_string(file()).ok();
    choose(saved.as_deref().and_then(parse), &screens())
}

pub fn save(x: i32, y: i32) {
    if let Some((primary, x, y)) = locate(x, y, &screens()) {
        let _ = fs::write(file(), format!("{primary} {x} {y}"));
    }
}

/// Not next to the .exe, because that may be in a folder where only administrators can write, such as C:\
fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("Windows sets it")).join("hardware-monitor-position.txt")
}

fn locate(x: i32, y: i32, screens: &[Screen]) -> Option<Position> {
    let (middle_x, middle_y) = (x + WIDTH / 2, y + HEIGHT / 2);
    let holds = |s: &&Screen| (s.full.left..s.full.right).contains(&middle_x) && (s.full.top..s.full.bottom).contains(&middle_y);
    screens.iter().find(holds).map(|s| (s.primary, x - s.full.left, y - s.full.top))
}

fn choose(saved: Option<Position>, screens: &[Screen]) -> (i32, i32) {
    let restore = |(primary, x, y): Position| {
        let screen = screens.iter().find(|s| s.primary == primary)?;
        let (x, y) = (screen.full.left + x, screen.full.top + y);
        locate(x, y, screens).map(|_| (x, y))
    };
    let corner = |screen: &Screen| {
        let scale = |length: i32| length * screen.dpi as i32 / 96;
        (screen.work.right - scale(WIDTH + MARGIN), screen.work.bottom - scale(HEIGHT + MARGIN))
    };
    let second = screens.iter().find(|s| !s.primary).or(screens.first());
    saved.and_then(restore).or(second.map(corner)).unwrap_or_default()
}

fn parse(text: &str) -> Option<Position> {
    let (primary, position) = text.trim().split_once(' ')?;
    let (x, y) = position.split_once(' ')?;
    Some((primary.parse().ok()?, x.parse().ok()?, y.parse().ok()?))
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
        assert_eq!(choose(None, &[laptop(), second()]), (4218, 646));
    }

    #[test]
    fn returns_to_the_saved_position() {
        let screens = [laptop(), second()];
        assert_eq!(choose(locate(2600, 40, &screens), &screens), (2600, 40));
        assert_eq!(choose(locate(100, 40, &screens), &screens), (100, 40));
    }

    #[test]
    fn stays_put_on_the_second_screen_while_a_game_lowers_the_resolution_of_the_laptop() {
        let saved = locate(4226, 14, &[laptop(), second()]);
        let (mut laptop, mut second) = (laptop(), second());
        laptop.full.right = 1920;
        (second.full.left, second.full.right) = (1920, 3840);
        assert_eq!(choose(saved, &[laptop, second]), (3586, 14));
    }

    #[test]
    fn moves_to_the_laptop_while_the_second_screen_is_off() {
        assert_eq!(choose(Some((false, 40, 40)), &[laptop()]), (2036, 732)); // twice the size there, at 200 %
    }

    #[test]
    fn reads_positions_including_those_over_the_edge() {
        assert_eq!(parse("false 1666 14"), Some((false, 1666, 14)));
        assert_eq!(parse("true -20 40\r\n"), Some((true, -20, 40)));
    }

    #[test]
    fn ignores_a_damaged_position() {
        assert_eq!(["", "2600 40", "false abc 1", "false 99999999999 1"].map(parse), [None; 4]);
    }

    #[test]
    fn survives_every_screen_being_off() {
        assert_eq!(choose(Some((false, 40, 40)), &[]), (0, 0));
    }
}
