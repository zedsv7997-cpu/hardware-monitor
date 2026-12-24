#![windows_subsystem = "windows"]

mod draw;
mod place;
mod sensors;

use std::{cell::RefCell, mem::replace};

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, ScreenToClient},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::*,
        },
    },
    core::{Result, w},
};

use sensors::{Reading, Sensors};

#[derive(Default)]
struct App {
    sensors: Sensors,
    reading: Reading,
    /// What the mouse is on, see `draw::hit`
    mouse: u32,
}

/// How the window behaves: transparent, above the others, not in the taskbar, and never taking the keyboard
const WIDGET: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0);
/// The same while it is minimized, with a button in the taskbar
const MINIMIZED: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_APPWINDOW.0);

thread_local!(static APP: RefCell<App> = RefCell::default());

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;

        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hIcon: draw::icon()?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("HardwareMonitor"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WIDGET,
            class.lpszClassName,
            w!("Theo dõi phần cứng"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        start(window);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER => {
                APP.with_borrow_mut(|app| app.reading = app.sensors.read());
                redraw(window);
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE); // stays hidden until the first reading
                SetTimer(Some(window), 1, 1000, None);
            }
            WM_NCHITTEST => {
                let (x, y) = point(lparam);
                let mut point = POINT { x, y };
                let _ = ScreenToClient(window, &mut point);
                let scale = GetDpiForWindow(window) as f32 / 96.0;
                return LRESULT(draw::hit(point.x as f32 / scale, point.y as f32 / scale) as isize);
            }
            WM_NCMOUSEMOVE => hover(window, wparam.0 as u32),
            WM_NCMOUSELEAVE => hover(window, HTNOWHERE),
            WM_NCLBUTTONDOWN if wparam.0 as u32 != HTCAPTION => {} // Windows would look for buttons of its own
            WM_NCLBUTTONUP if wparam.0 as u32 == HTMINBUTTON => minimize(window),
            WM_NCLBUTTONUP if wparam.0 as u32 == HTCLOSE => {
                let _ = DestroyWindow(window);
            }
            // back from the taskbar
            WM_SIZE if wparam.0 as u32 == SIZE_RESTORED && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW.0 != 0 => start(window),
            WM_EXITSIZEMOVE => {
                let mut rect = RECT::default();
                if GetWindowRect(window, &mut rect).is_ok() {
                    place::save(rect.left, rect.top);
                }
            }
            WM_NCRBUTTONUP => {
                let (x, y) = point(lparam);
                if menu(window, x, y) {
                    let _ = DestroyWindow(window);
                }
            }
            WM_DISPLAYCHANGE if !IsIconic(window).as_bool() => move_to(window, place::current()),
            WM_DPICHANGED => {
                let rect = *(lparam.0 as *const RECT);
                move_to(window, (rect.left, rect.top));
                redraw(window);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

/// Shows the widget as soon as it has numbers: at the start, and when it comes back from the taskbar.
fn start(window: HWND) {
    set_style(window, WIDGET);
    move_to(window, place::current());
    APP.with_borrow_mut(|app| app.sensors.read()); // the averages count from here
    unsafe { SetTimer(Some(window), 1, 200, None) };
}

/// Leaves only a button in the taskbar, and reads nothing until that is clicked.
fn minimize(window: HWND) {
    hover(window, HTNOWHERE);
    unsafe {
        let _ = KillTimer(Some(window), 1);
        set_style(window, MINIMIZED);
        let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
    }
}

/// Hides the window as well, because the taskbar looks at the style only when a window appears or goes.
fn set_style(window: HWND, style: WINDOW_EX_STYLE) {
    unsafe {
        let _ = ShowWindow(window, SW_HIDE);
        SetWindowLongPtrW(window, GWL_EXSTYLE, style.0 as isize);
    }
}

/// Shows the buttons while the mouse is on the widget.
fn hover(window: HWND, mouse: u32) {
    if mouse != HTNOWHERE {
        let mut leaving = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: window, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut leaving) }; // sends WM_NCMOUSELEAVE
    }
    if APP.with_borrow_mut(|app| replace(&mut app.mouse, mouse)) != mouse {
        redraw(window);
    }
}

fn redraw(window: HWND) {
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
    APP.with_borrow(|app| {
        // If it fails, the next second draws it again.
        let _ = draw::paint(unsafe { GetDpiForWindow(window) }, &app.reading, app.mouse, |dc, size| unsafe {
            UpdateLayeredWindow(window, None, None, Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA)
        });
    });
}

/// The point on the screen that a mouse message is about
fn point(lparam: LPARAM) -> (i32, i32) {
    (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32)
}

fn move_to(window: HWND, (x, y): (i32, i32)) {
    let _ = unsafe { SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

/// Shows the right-click menu and tells whether its only entry was chosen.
fn menu(window: HWND, x: i32, y: i32) -> bool {
    unsafe {
        let menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(menu, MF_STRING, 1, w!("Thoát"));
        let _ = SetForegroundWindow(window); // without this the menu ignores clicks elsewhere
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD, x, y, None, window, None);
        let _ = DestroyMenu(menu);
        chosen.as_bool()
    }
}
