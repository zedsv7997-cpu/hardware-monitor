//! The window to turn the overlay on and off in, and to change its look

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW},
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};

use crate::{
    APP, LOGO, TIDY, TOGGLE,
    draw::{
        overlay::{ITEMS, Look, SIZES},
        settings::{Control, HEIGHT, Target, WIDTH, color_of, forget, hit, paint, size_at},
    },
    save_look, set_look,
};

const CLASS: PCWSTR = w!("HardwareMonitorSettings");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0);
thread_local!(static CHOSEN: Cell<Target> = const { Cell::new(Target::Group(0)) });

const TITLE_BAR: u32 = 0x121821; // like the top of the background

/// Shows the window in the middle of the screen that the mouse is on.
pub fn open() -> Result<()> {
    unsafe {
        if let Ok(window) = FindWindowW(CLASS, None) {
            let _ = SetForegroundWindow(window);
            return Ok(());
        }
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, hIcon: LoadIconW(Some(instance), LOGO)?, lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class); // stays from the first time on

        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("Cài đặt"), STYLE, mouse.x, mouse.y, 0, 0, None, None, Some(instance), None)?;
        for (attribute, value) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, 1), (DWMWA_CAPTION_COLOR, swap(TITLE_BAR))] {
            let _ = DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), size_of_val(&value) as u32);
        }
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen);
        let ((width, height), work) = (size(window), screen.rcWork);
        let _ = SetWindowPos(window, None, (work.left + work.right - width) / 2, (work.top + work.bottom - height) / 2, width, height, SWP_NOZORDER | SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(window);
    }
    Ok(())
}

/// Shows what has changed, if the window is open.
pub fn refresh() {
    if let Ok(window) = unsafe { FindWindowW(CLASS, None) } {
        let _ = unsafe { InvalidateRect(Some(window), None, false) };
    }
}

/// With the title bar
fn size(window: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        let dpi = GetDpiForWindow(window);
        (rect.right, rect.bottom) = (WIDTH * dpi as i32 / 96, HEIGHT * dpi as i32 / 96);
        let _ = AdjustWindowRectExForDpi(&mut rect, STYLE, false, WINDOW_EX_STYLE(0), dpi);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let dpi = GetDpiForWindow(window);
        let scale = dpi as f32 / 96.0;
        let (x, y) = (lparam.0 as i16 as f32 / scale, (lparam.0 >> 16) as i16 as f32 / scale);
        let look = APP.with_borrow(|app| app.look);
        match message {
            WM_PAINT => {
                let mut area = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut area);
                let on = APP.with_borrow(|app| app.overlay.is_some());
                let _ = paint(dpi, on, &look, CHOSEN.get(), |from, size| BitBlt(dc, 0, 0, size.cx, size.cy, Some(from), 0, 0, SRCCOPY));
                let _ = EndPaint(window, &area);
            }
            WM_LBUTTONDOWN if hit(x, y) == Some(Control::Slider) => {
                SetCapture(window);
                set_look(Look { pixels: size_at(x), ..look });
            }
            WM_MOUSEMOVE if GetCapture() == window => set_look(Look { pixels: size_at(x), ..look }),
            WM_MOUSEMOVE => {
                let shape = if hit(x, y).is_some() { IDC_HAND } else { IDC_ARROW };
                SetCursor(LoadCursorW(None, shape).ok());
            }
            WM_LBUTTONUP if GetCapture() == window => {
                let _ = ReleaseCapture();
            }
            WM_LBUTTONUP => {
                press(window, hit(x, y), look);
                save_look();
            }
            WM_CAPTURECHANGED => save_look(), // the slider has been let go
            WM_DPICHANGED => {
                let (rect, (width, height)) = (*(lparam.0 as *const RECT), size(window));
                let _ = SetWindowPos(window, None, rect.left, rect.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            WM_DESTROY => {
                forget();
                send(TIDY);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn press(window: HWND, control: Option<Control>, mut look: Look) {
    match control {
        Some(Control::Switch) => send(TOGGLE),
        Some(Control::Smaller) => set_look(Look { pixels: (look.pixels - 1).max(*SIZES.start()), ..look }),
        Some(Control::Larger) => set_look(Look { pixels: (look.pixels + 1).min(*SIZES.end()), ..look }),
        Some(Control::Show(at)) => {
            look.items[at].shown ^= true;
            set_look(look);
        }
        Some(Control::Select(target)) => {
            CHOSEN.set(target);
            refresh();
        }
        Some(Control::Color(color)) => set_color(look, color),
        Some(Control::Palette) => {
            let now = color_of(&look, CHOSEN.get()).unwrap_or(0xffffff);
            if let Some(color) = choose_color(window, now) {
                set_color(APP.with_borrow(|app| app.look), Some(color));
            }
        }
        Some(Control::Slider) | None => {}
    }
}

/// Gives a colour to what is chosen in the list, or lets it have its own again.
fn set_color(mut look: Look, color: Option<u32>) {
    match CHOSEN.get() {
        Target::Item(at) => look.items[at].color = color,
        Target::Group(group) => {
            look.names[group] = color;
            look.items.iter_mut().zip(ITEMS).filter(|(_, item)| item.group == group).for_each(|(style, _)| style.color = color);
        }
    }
    set_look(look);
}

/// Tells something to the window of the widget.
fn send(message: u32) {
    if let Ok(widget) = unsafe { FindWindowW(crate::CLASS, None) } {
        let _ = unsafe { PostMessageW(Some(widget), message, WPARAM(0), LPARAM(0)) };
    }
}

/// Asks for a colour with Windows' own dialog.
fn choose_color(window: HWND, now: u32) -> Option<u32> {
    let mut custom = [COLORREF(0xffffff); 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: window,
        rgbResult: COLORREF(swap(now)),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    unsafe { ChooseColorW(&mut dialog) }.as_bool().then(|| swap(dialog.rgbResult.0))
}

/// Between 0xRRGGBB and Windows' own order, which has blue first
fn swap(color: u32) -> u32 {
    color.swap_bytes() >> 8
}
