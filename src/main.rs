#![windows_subsystem = "windows"]

mod draw;
mod place;
mod reader;
mod sensors;

use std::{cell::RefCell, mem::replace, sync::LazyLock, thread::sleep, time::Duration};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, ScreenToClient},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent},
            Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW, Shell_NotifyIconW},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};

use reader::Reader;
use sensors::Reading;

#[derive(Default)]
struct App {
    reader: Option<Reader>,
    reading: Reading,
    /// What the mouse is on, see `draw::hit`
    mouse: u32,
    /// Whether the widget belongs on the screen now, and not only in the taskbar or next to the clock
    widget: bool,
}

const CLASS: PCWSTR = w!("HardwareMonitor");
const NAME: PCWSTR = w!("Theo dõi phần cứng");
/// The logo, which build.rs puts into the .exe under this number
const LOGO: PCWSTR = PCWSTR(1 as _);

/// How the window behaves: transparent, above the others, not in the taskbar, and never taking the keyboard
const WIDGET: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0);
/// The same while it is minimized, with a button in the taskbar
const MINIMIZED: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_APPWINDOW.0);

/// What the icon next to the clock sends, with the mouse message as `lparam`
const TRAY: u32 = WM_APP;
/// What the reader sends when it has new numbers
const READING: u32 = WM_APP + 1;
/// The timer of the second `give_back`. Timer 1 asks for the readings.
const SETTLED: usize = 2;
/// What the taskbar sends when it has restarted and forgotten that icon
static TASKBAR_CREATED: LazyLock<u32> = LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });

thread_local!(static APP: RefCell<App> = RefCell::default());

fn main() -> Result<()> {
    unsafe {
        // Started again: takes over from the one that is running, which may be hidden or an older version.
        if let Ok(running) = FindWindowW(CLASS, None) {
            PostMessageW(Some(running), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            while IsWindow(Some(running)).as_bool() {
                sleep(Duration::from_millis(20));
            }
        }

        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;

        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hIcon: LoadIconW(Some(instance), LOGO)?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WIDGET,
            CLASS,
            NAME,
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
        APP.with_borrow_mut(|app| app.reader = Some(Reader::new(window, READING)));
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
            WM_TIMER if wparam.0 == SETTLED => {
                let _ = KillTimer(Some(window), SETTLED);
                give_back();
            }
            WM_TIMER => {
                APP.with_borrow(|app| app.reader.iter().for_each(Reader::request));
                SetTimer(Some(window), 1, 1000, None);
            }
            READING => {
                let widget = APP.with_borrow_mut(|app| {
                    app.reading = app.reader.as_ref().and_then(Reader::take).unwrap_or(app.reading);
                    app.widget
                });
                if widget {
                    redraw(window);
                    if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                        let _ = ShowWindow(window, SW_SHOWNOACTIVATE); // stays hidden until the first reading
                        tidy(window); // starting needs a lot
                    }
                }
            }
            WM_NCHITTEST => {
                let mut point = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(window, &mut point);
                let scale = GetDpiForWindow(window) as f32 / 96.0;
                return LRESULT(draw::hit(point.x as f32 / scale, point.y as f32 / scale) as isize);
            }
            WM_NCMOUSEMOVE => hover(window, wparam.0 as u32),
            WM_NCMOUSELEAVE => hover(window, HTNOWHERE),
            WM_NCLBUTTONDOWN if wparam.0 as u32 != HTCAPTION => {} // Windows would look for buttons of its own
            WM_NCLBUTTONUP if wparam.0 as u32 == HTMINBUTTON => minimize(window),
            WM_NCLBUTTONUP if wparam.0 as u32 == HTCLOSE => tuck_away(window),
            // back from the taskbar
            WM_SIZE if wparam.0 as u32 == SIZE_RESTORED && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW.0 != 0 => start(window),
            WM_EXITSIZEMOVE => {
                let mut rect = RECT::default();
                if GetWindowRect(window, &mut rect).is_ok() {
                    place::save(rect.left, rect.top);
                }
            }
            WM_NCRBUTTONUP => menu(window),
            TRAY if lparam.0 as u32 == WM_LBUTTONUP => start(window),
            TRAY if lparam.0 as u32 == WM_RBUTTONUP => menu(window),
            WM_DISPLAYCHANGE if !IsIconic(window).as_bool() => move_to(window, place::current()),
            WM_DPICHANGED => {
                let rect = *(lparam.0 as *const RECT);
                move_to(window, (rect.left, rect.top));
                redraw(window);
            }
            WM_DESTROY => {
                tray(window, NIM_DELETE);
                PostQuitMessage(0);
            }
            _ if message == *TASKBAR_CREATED && !IsWindowVisible(window).as_bool() => tray(window, NIM_ADD),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

/// Shows the widget as soon as it has numbers: at the start, and when it comes back.
fn start(window: HWND) {
    draw::forget();
    tray(window, NIM_DELETE);
    set_style(window, WIDGET);
    move_to(window, place::current());
    APP.with_borrow_mut(|app| app.widget = true);
    APP.with_borrow(|app| app.reader.iter().for_each(Reader::begin));
    unsafe { SetTimer(Some(window), 1, 200, None) };
}

/// Hides the widget and stops reading, until `start`.
fn stop(window: HWND) {
    hover(window, HTNOWHERE);
    APP.with_borrow_mut(|app| app.widget = false);
    unsafe {
        let _ = KillTimer(Some(window), 1);
        let _ = ShowWindow(window, SW_HIDE);
    }
    draw::forget();
}

/// Leaves only a button in the taskbar.
fn minimize(window: HWND) {
    stop(window);
    set_style(window, MINIMIZED);
    let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
}

/// Leaves only an icon next to the clock.
fn tuck_away(window: HWND) {
    stop(window);
    tray(window, NIM_ADD);
}

/// Hides the window as well, because the taskbar looks at the style only when a window appears or goes.
fn set_style(window: HWND, style: WINDOW_EX_STYLE) {
    unsafe {
        let _ = ShowWindow(window, SW_HIDE);
        SetWindowLongPtrW(window, GWL_EXSTYLE, style.0 as isize);
    }
}

/// Adds the icon next to the clock, or removes it.
fn tray(window: HWND, action: NOTIFY_ICON_MESSAGE) {
    let mut icon = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: HICON(unsafe { GetClassLongPtrW(window, GCLP_HICONSM) } as _),
        ..Default::default()
    };
    let name = unsafe { NAME.as_wide() };
    icon.szTip[..name.len()].copy_from_slice(name);
    let _ = unsafe { Shell_NotifyIconW(action, &icon) };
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
    let origin = POINT::default();
    APP.with_borrow(|app| {
        // If it fails, the next second draws it again.
        let _ = draw::paint(unsafe { GetDpiForWindow(window) }, &app.reading, app.mouse, |dc, size, changed| {
            let update = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                psize: &size,
                hdcSrc: dc,
                pptSrc: &origin,
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: &changed,
                ..Default::default()
            };
            unsafe { UpdateLayeredWindowIndirect(window, &update) }.ok()
        });
    });
}

fn move_to(window: HWND, (x, y): (i32, i32)) {
    let _ = unsafe { SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

/// Gives back what is not needed any more, and once again later: Windows ends its helper threads after 30 idle seconds,
/// which loads 1 MB again.
fn tidy(window: HWND) {
    give_back();
    unsafe { SetTimer(Some(window), SETTLED, 40_000, None) };
}

/// Hands the memory that is not needed any more back to Windows.
fn give_back() {
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

/// Shows the right-click menu. Its only entry ends the program.
fn menu(window: HWND) {
    unsafe {
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        let menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(menu, MF_STRING, 1, w!("Thoát"));
        let _ = SetForegroundWindow(window); // without this the menu ignores clicks elsewhere
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD, mouse.x, mouse.y, None, window, None);
        let _ = DestroyMenu(menu);
        if chosen.as_bool() {
            let _ = DestroyWindow(window);
        }
    }
}
