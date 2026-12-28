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
            Controls::{
                Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW},
                EM_LIMITTEXT,
            },
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, SetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

use crate::{
    APP, LOGO, TIDY, TOGGLE,
    draw::{
        overlay::{ITEMS, LETTERS, Look, SIZES, letters},
        settings::{Control, HEIGHT, NAME_BOX, Target, View, WIDTH, color_of, forget, has_color, hit, paint, size_at},
    },
    save_look, set_look,
};

const CLASS: PCWSTR = w!("HardwareMonitorSettings");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0);
thread_local!(static VIEW: Cell<View> = const { Cell::new(View { group: 0, open: None }) });

const TITLE_BAR: u32 = 0x121821; // like the top of the background
const BOX: u32 = 0x151c25; // the same colour as around it
const TEXT: u32 = 0xf4f7fa;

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
        let name = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Edit"), None, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 0, 0, 0, 0, Some(window), None, Some(instance), None)?;
        SendMessageW(name, EM_LIMITTEXT, Some(WPARAM(LETTERS)), None);
        place_name(window);
        show_name(window);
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

/// The box in which the name of a group is typed, the only window inside of this one
fn name_box(window: HWND) -> HWND {
    unsafe { GetWindow(window, GW_CHILD) }.unwrap_or_default()
}

/// Puts the box where it belongs, with letters as large as the others.
fn place_name(window: HWND) {
    unsafe {
        let (name, scale) = (name_box(window), GetDpiForWindow(window) as f32 / 96.0);
        let [left, top, right, bottom] = NAME_BOX.map(|edge| (edge * scale).round() as i32);
        let edge = |width: f32| (width * scale).round() as i32;
        let font = CreateFontW(
            -edge(13.0), 0, 0, 0, 0, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Bahnschrift"),
        );
        forget_font(name);
        SendMessageW(name, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
        let _ = SetWindowPos(name, None, left + edge(8.0), top + edge(4.0), right - left - edge(16.0), bottom - top - edge(8.0), SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn forget_font(name: HWND) {
    let _ = unsafe { DeleteObject(HGDIOBJ(SendMessageW(name, WM_GETFONT, None, None).0 as _)) };
}

/// Writes the name of the chosen group into the box.
fn show_name(window: HWND) {
    let name = APP.with_borrow(|app| app.look.name(VIEW.get().group));
    let _ = unsafe { SetWindowTextW(name_box(window), &HSTRING::from(name)) };
}

/// Takes over what has been typed. An empty box brings the usual name back.
fn rename(window: HWND, mut look: Look) {
    let group = VIEW.get().group;
    let mut text = [0; LETTERS + 1];
    let length = unsafe { GetWindowTextW(name_box(window), &mut text) } as usize;
    let text = String::from_utf16_lossy(&text[..length]);
    if text != look.name(group) {
        look.names[group].letters = letters(&text);
        set_look(look);
        save_look();
    }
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
                let _ = paint(dpi, on, &look, VIEW.get(), |from, size| BitBlt(dc, 0, 0, size.cx, size.cy, Some(from), 0, 0, SRCCOPY));
                let _ = EndPaint(window, &area);
            }
            WM_LBUTTONDOWN => {
                let _ = SetFocus(Some(window)); // away from the box
                if hit(x, y, &look, VIEW.get()) == Some(Control::Slider) {
                    SetCapture(window);
                    set_look(Look { pixels: size_at(x), ..look });
                }
            }
            WM_MOUSEMOVE if GetCapture() == window => set_look(Look { pixels: size_at(x), ..look }),
            WM_MOUSEMOVE => {
                let shape = if hit(x, y, &look, VIEW.get()).is_some() { IDC_HAND } else { IDC_ARROW };
                SetCursor(LoadCursorW(None, shape).ok());
            }
            WM_LBUTTONUP if GetCapture() == window => {
                let _ = ReleaseCapture();
            }
            WM_LBUTTONUP => {
                press(window, hit(x, y, &look, VIEW.get()), look);
                save_look();
            }
            WM_COMMAND if (wparam.0 >> 16) as u32 == EN_CHANGE => rename(window, look),
            WM_COMMAND if (wparam.0 >> 16) as u32 == EN_KILLFOCUS => show_name(window),
            WM_CTLCOLOREDIT => {
                let dc = HDC(wparam.0 as _);
                SetTextColor(dc, COLORREF(swap(TEXT)));
                SetBkColor(dc, COLORREF(swap(BOX)));
                SetDCBrushColor(dc, COLORREF(swap(BOX)));
                return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
            WM_CAPTURECHANGED => save_look(), // the slider has been let go
            WM_DPICHANGED => {
                let (rect, (width, height)) = (*(lparam.0 as *const RECT), size(window));
                let _ = SetWindowPos(window, None, rect.left, rect.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
                place_name(window);
            }
            WM_DESTROY => {
                forget_font(name_box(window));
                VIEW.set(View { open: None, ..VIEW.get() });
                forget();
                send(TIDY);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn press(window: HWND, control: Option<Control>, mut look: Look) {
    let view = VIEW.get();
    match control {
        Some(Control::Switch) => send(TOGGLE),
        Some(Control::Smaller) => set_look(Look { pixels: (look.pixels - 1).max(*SIZES.start()), ..look }),
        Some(Control::Larger) => set_look(Look { pixels: (look.pixels + 1).min(*SIZES.end()), ..look }),
        Some(Control::Show(target)) => {
            match target {
                Target::Item(at) => look.items[at].shown ^= true,
                Target::Name(group) | Target::Group(group) => look.names[group].hidden ^= true,
            }
            VIEW.set(View { open: view.open.filter(|&open| has_color(&look, open)), ..view });
            set_look(look);
        }
        Some(Control::Group(group)) => {
            VIEW.set(View { group, open: None });
            show_name(window);
            refresh();
        }
        Some(Control::Colors(target)) => open_colors(Some(target).filter(|_| view.open.map(Target::line) != Some(target))),
        Some(Control::Whole) => open_colors(match view.open {
            Some(Target::Name(group)) => Some(Target::Group(group)),
            _ => Some(Target::Name(view.group)),
        }),
        Some(Control::Color(color)) => set_color(look, color),
        Some(Control::Palette) => {
            let now = view.open.and_then(|open| color_of(&look, open)).unwrap_or(0xffffff);
            if let Some(color) = choose_color(window, now) {
                set_color(APP.with_borrow(|app| app.look), Some(color));
            }
        }
        Some(Control::Slider) | None => {}
    }
}

fn open_colors(open: Option<Target>) {
    VIEW.set(View { open, ..VIEW.get() });
    refresh();
}

/// Gives a colour to what the colours are open for, or lets it have its own again.
fn set_color(mut look: Look, color: Option<u32>) {
    match VIEW.get().open {
        None => return,
        Some(Target::Item(at)) => look.items[at].color = color,
        Some(Target::Name(group)) => look.names[group].color = color,
        Some(Target::Group(group)) => {
            look.names[group].color = color;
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
