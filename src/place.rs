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

use crate::draw::{
    HEIGHT, WIDTH,
    overlay::{GROUPS, ITEMS, Look, SIZES, Style, letters},
};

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
    let saved = fs::read_to_string(file("position")).ok();
    choose(saved.as_deref().and_then(parse), &screens())
}

pub fn save(x: i32, y: i32) {
    if let Some((primary, x, y)) = locate(x, y, &screens()) {
        let _ = fs::write(file("position"), format!("{primary} {x} {y}"));
    }
}

/// Whether the overlay was on the last time, and how it looked
pub fn overlay() -> (bool, Look) {
    let saved = fs::read_to_string(file("overlay")).ok();
    saved.as_deref().and_then(parse_overlay).unwrap_or_default()
}

pub fn save_overlay(on: bool, look: &Look) {
    let _ = fs::write(file("overlay"), overlay_text(on, look));
}

/// A line with the size, one for each group and each item, and one for each name that the user has given
fn overlay_text(on: bool, look: &Look) -> String {
    let groups = GROUPS.into_iter().zip(look.names).map(|(key, name)| (key, Style { shown: !name.hidden, color: name.color }));
    let items = ITEMS.into_iter().map(|item| item.key).zip(look.items);
    let mut text = format!("{on} {}\n", look.pixels);
    for (key, Style { shown, color }) in groups.chain(items) {
        let color = color.map_or("default".into(), |color| format!("{color:06x}"));
        text += &format!("{key} {shown} {color}\n");
    }
    for (group, key) in GROUPS.into_iter().enumerate().filter(|&(group, key)| look.name(group) != key) {
        text += &format!("name {key} {}\n", look.name(group));
    }
    text
}

/// What it does not know stays as usual.
fn parse_overlay(text: &str) -> Option<(bool, Look)> {
    let mut lines = text.lines();
    let mut first = lines.next()?.split_whitespace();
    let on = first.next()?.parse().ok()?;
    let mut look = Look::default();
    look.pixels = first.next()?.parse().ok().filter(|pixels| SIZES.contains(pixels))?;
    for line in lines {
        if let Some((key, name)) = line.strip_prefix("name ").and_then(|rest| rest.split_once(' ')) {
            GROUPS.iter().position(|&group| group == key).inspect(|&group| look.names[group].letters = letters(name));
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let [key, shown, color] = words[..] else { continue };
        let color = u32::from_str_radix(color, 16).ok().filter(|&color| color <= 0xffffff);
        if let Some(group) = GROUPS.iter().position(|&name| name == key) {
            (look.names[group].hidden, look.names[group].color) = (shown == "false", color);
        } else if let Some(at) = ITEMS.iter().position(|item| item.key == key) {
            look.items[at] = Style { shown: shown == "true", color };
        }
    }
    Some((on, look))
}

/// Not next to the .exe, because that may be in a folder where only administrators can write, such as C:\
fn file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("Windows sets it")).join(format!("hardware-monitor-{name}.txt"))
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
    fn remembers_the_overlay() {
        let mut look = Look { pixels: 18, ..Look::default() };
        (look.names[1].letters, look.names[2].hidden) = (letters("RTX 5060 Laptop"), true);
        (look.names[2].color, look.items[0], look.items[20]) = (Some(0x00ff88), Style { shown: false, color: Some(0xff) }, Style { shown: true, color: None });
        for saved in [(true, look), (false, Look::default())] {
            assert_eq!(parse_overlay(&overlay_text(saved.0, &saved.1)), Some(saved));
        }
    }

    #[test]
    fn a_damaged_overlay_file_changes_nothing_else() {
        assert_eq!(["", "true", "true 7000", "maybe 27"].map(parse_overlay), [None; 4]);
        let usual = Some((true, Look::default()));
        assert_eq!(["true 27", "true 27 default", "true 27\nfan-speed true ffffff\ncpu-temp\nVRAM true ff0000\nname\nname VRAM x\nname GPU  "].map(parse_overlay), [usual; 3]);
    }

    #[test]
    fn survives_every_screen_being_off() {
        assert_eq!(choose(Some((false, 40, 40)), &[]), (0, 0));
    }
}
