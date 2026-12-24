use std::{f32::consts::FRAC_1_SQRT_2, ops::Range, ptr::null_mut, slice::from_raw_parts_mut};

use windows::{
    Win32::{
        Foundation::{COLORREF, SIZE},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{CreateIcon, HICON, HTCAPTION, HTCLOSE, HTMINBUTTON, HTNOWHERE},
    },
    core::{PCWSTR, Result, w},
};

use crate::sensors::{Memory, Part, Reading};

/// Size at 96 dpi. All coordinates below are in the same unit.
pub const WIDTH: i32 = 556;
pub const HEIGHT: i32 = 212;

const CENTER_Y: f32 = 106.0;
const CPU_X: f32 = 106.0;
const GPU_X: f32 = 450.0;
const COLUMN_LEFT: f32 = 215.0;
const COLUMN_RIGHT: f32 = 341.0;
const TICKS: usize = 51; // one per 2 %, plus the one at zero

const PANEL: u32 = 0x14181b;
const INK: u32 = 0xf4f7f8;
const MUTED: u32 = 0xa9b4bb;
const UNLIT: u32 = 0x3a4349;
const REDLINE: u32 = 0x6b2f28;
const RED: u32 = 0xe93a2e;
const MISSING: &str = "–";

/// The buttons by their Windows names, each with its left, top, right and bottom: from the edge of the panel to the text
const BUTTONS: [(u32, [f32; 4]); 2] = [(HTMINBUTTON, [297.0, 22.0, 322.0, 41.0]), (HTCLOSE, [322.0, 22.0, 347.0, 41.0])];

type Font = (f32, PCWSTR);
const LABEL: Font = (15.0, w!("Bahnschrift"));
const VALUE: Font = (16.0, w!("Bahnschrift"));
const WATTS: Font = (20.0, w!("Bahnschrift"));
const USAGE: Font = (21.0, w!("Bahnschrift SemiBold"));
const TEMP: Font = (52.0, w!("Bahnschrift SemiBold"));

/// What is at a point of the widget, as Windows calls it: a button, or a caption to drag the widget by.
pub fn hit(x: f32, y: f32) -> u32 {
    let here = |&(_, [left, top, right, bottom]): &(u32, [f32; 4])| (left..right).contains(&x) && (top..bottom).contains(&y);
    BUTTONS.into_iter().find(here).map_or(HTCAPTION, |(button, _)| button)
}

/// The icon in the taskbar: a small dial
pub fn icon() -> Result<HICON> {
    let mut pixels = [PANEL; 64 * 64];
    let mut canvas = Canvas { dc: HDC::default(), bits: pixels.as_mut_ptr(), size: SIZE { cx: 64, cy: 64 }, scale: 2.0 };
    let area = [0.0, 0.0, 32.0, 32.0];
    // a ring that is open at the bottom
    let ring = |x: f32, y: f32| ((length(x - 16.0, y - 16.0) - 10.5).abs() - 2.0).max((y - 16.0 - (x - 16.0).abs()) * FRAC_1_SQRT_2);
    canvas.fill(area, |_| UNLIT, ring);
    canvas.fill(area, |_| heat(72.0), |x, y| ring(x, y).max(x - 18.0));
    canvas.cut_out(|x, y| length(x - 16.0, y - 16.0) - 15.5);
    unsafe { CreateIcon(None, 64, 64, 1, 32, [0; 64 * 64 / 8].as_ptr(), pixels.as_ptr().cast()) }
}

/// Draws the widget into a bitmap with transparency and passes it to `show`. `mouse` is what the mouse is on, see `hit`.
pub fn paint(dpi: u32, reading: &Reading, mouse: u32, show: impl FnOnce(HDC, SIZE) -> Result<()>) -> Result<()> {
    let size = SIZE { cx: WIDTH * dpi as i32 / 96, cy: HEIGHT * dpi as i32 / 96 };
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy, // top-down
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dc = CreateCompatibleDC(None);
        let previous = SelectObject(dc, bitmap.into());
        Canvas { dc, bits: bits.cast(), size, scale: dpi as f32 / 96.0 }.draw(reading, mouse);
        let result = show(dc, size);
        SelectObject(dc, previous);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        result
    }
}

/// A 0xAARRGGBB bitmap that GDI writes the text into. Everything else is drawn here, pixel by pixel, because Direct2D
/// would cost 5 MB and a dozen threads.
struct Canvas {
    dc: HDC,
    bits: *mut u32,
    size: SIZE,
    scale: f32,
}

impl Canvas {
    fn draw(&mut self, reading: &Reading, mouse: u32) {
        let Reading { cpu, gpu, igpu, vram, ram } = reading;
        self.pixels().fill(PANEL);
        unsafe { SetBkMode(self.dc, TRANSPARENT) };

        self.dial(CPU_X, "CPU", cpu);
        self.dial(GPU_X, "RTX 5060", gpu);

        for (y, label, memory) in [(54.0, "VRAM", vram), (98.0, "RAM", ram)] {
            let value = memory.map_or(MISSING.into(), gigabytes);
            self.gauge(y, label, &value, memory.map_or(0.0, |m| 100.0 * m.used / m.total), INK);
        }
        self.gauge(142.0, "iGPU", &whole(igpu.usage, "%"), igpu.usage.unwrap_or(0.0), igpu.temp.map_or(INK, heat));
        self.text(&whole(igpu.temp, "°"), COLUMN_LEFT, 175.0, VALUE, TA_LEFT, INK);
        let watts = igpu.watts.map_or(MISSING.into(), |w| format!("~{w:.0} W")); // an estimate, see `split_watts`
        self.text(&watts, COLUMN_RIGHT, 175.0, VALUE, TA_RIGHT, INK);

        if mouse != HTNOWHERE {
            self.buttons(mouse);
        }

        // the dials and the panel between them
        self.cut_out(|x, y| {
            let y = (y - CENTER_Y).abs();
            let dials = length((x - CPU_X).abs().min((x - GPU_X).abs()), y) - 105.0;
            dials.min((CPU_X - x).max(x - GPU_X).max(y - 84.0))
        });
    }

    fn dial(&mut self, x: f32, name: &str, part: &Part) {
        let color = part.temp.map_or(INK, heat);
        self.fill([x - 101.0, 5.0, x + 101.0, 207.0], rim, |px, py| (length(px - x, py - CENTER_Y) - 99.0).abs() - 1.25);

        let lit = lit(part.usage.unwrap_or(0.0));
        for i in 0..TICKS {
            let (sin, cos) = (135.0 + 270.0 * i as f32 / (TICKS - 1) as f32).to_radians().sin_cos();
            let inner = if i % 5 == 0 { 72.0 } else { 77.0 };
            let (middle, half) = ((inner + 89.0) / 2.0, (89.0 - inner) / 2.0);
            let (cx, cy) = (x + middle * cos, CENTER_Y + middle * sin);
            let color = if i < lit { color } else if i > 45 { REDLINE } else { UNLIT };
            let distance = |px: f32, py: f32| {
                let (dx, dy) = (px - cx, py - cy);
                ((dx * cos + dy * sin).abs() - half).max((dy * cos - dx * sin).abs() - 1.8)
            };
            let (wide, high) = (half * cos.abs() + 2.8, half * sin.abs() + 2.8); // with half the width, and 1 for the soft edge
            self.fill([cx - wide, cy - high, cx + wide, cy + high], |_| color, distance);
        }

        self.text(name, x, CENTER_Y - 32.0, LABEL, TA_CENTER, MUTED);
        self.text(&whole(part.temp, "°"), x + 7.0, CENTER_Y + 17.0, TEMP, TA_CENTER, INK); // shifted so the digits look centred
        self.text(&whole(part.watts, " W"), x, CENTER_Y + 44.0, WATTS, TA_CENTER, INK);
        self.text(&whole(part.usage, "%"), x, CENTER_Y + 84.0, USAGE, TA_CENTER, color);
    }

    /// A line of the middle column, with a bar under it
    fn gauge(&mut self, y: f32, label: &str, value: &str, percent: f32, color: u32) {
        self.text(label, COLUMN_LEFT, y, LABEL, TA_LEFT, MUTED);
        self.text(value, COLUMN_RIGHT, y, VALUE, TA_RIGHT, INK);
        let width = COLUMN_RIGHT - COLUMN_LEFT;
        for (width, color) in [(width, UNLIT), (width * percent / 100.0, color)] {
            // a bar with round ends: everything within 2.5 of its middle line
            let (left, right) = (COLUMN_LEFT + 2.5, COLUMN_LEFT + (width - 2.5).max(2.5));
            let distance = |px: f32, py: f32| length(px - px.clamp(left, right), py - y - 10.5) - 2.5;
            if width > 0.0 {
                self.fill([COLUMN_LEFT, y + 8.0, right + 2.5, y + 13.0], |_| color, distance);
            }
        }
    }

    fn buttons(&mut self, mouse: u32) {
        for (button, area) in BUTTONS {
            let [left, top, right, bottom] = area;
            let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
            let mut color = MUTED;
            if button == mouse {
                color = INK;
                let back = if button == HTCLOSE { RED } else { UNLIT };
                // a box with round corners
                let distance = |px: f32, py: f32| length(((px - x).abs() - 8.5).max(0.0), ((py - y).abs() - 5.5).max(0.0)) - 4.0;
                self.fill(area, |_| back, distance);
            }
            let line = |along: f32, across: f32, half: f32| (along.abs() - half).max(across.abs() - 0.8);
            if button == HTMINBUTTON {
                self.fill(area, |_| color, |px, py| line(px - x, py - y, 4.0));
            } else {
                let cross = |px: f32, py: f32| {
                    let (down, up) = ((px - x + py - y) * FRAC_1_SQRT_2, (px - x - py + y) * FRAC_1_SQRT_2);
                    line(down, up, 5.4).min(line(up, down, 5.4))
                };
                self.fill(area, |_| color, cross);
            }
        }
    }

    /// `align` says where `x` is on the text: at its left, its centre or its right.
    fn text(&self, text: &str, x: f32, baseline: f32, (size, face): Font, align: TEXT_ALIGN_OPTIONS, color: u32) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let pixels = |length: f32| (length * self.scale).round() as i32;
        unsafe {
            let font = CreateFontW(
                -pixels(size), 0, 0, 0, 0, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, face,
            );
            let previous = SelectObject(self.dc, font.into());
            SetTextColor(self.dc, COLORREF(color.swap_bytes() >> 8)); // GDI wants BGR
            SetTextAlign(self.dc, align | TA_BASELINE);
            let _ = TextOutW(self.dc, pixels(x), pixels(baseline), &text);
            SelectObject(self.dc, previous);
            let _ = DeleteObject(font.into());
        }
    }

    /// Fills a shape with smooth edges. `area` is a box around it, `distance` how far a point is outside of it.
    fn fill(&mut self, area: [f32; 4], color: impl Fn(f32) -> u32, distance: impl Fn(f32, f32) -> f32) {
        let [left, top, right, bottom] = area.map(|edge| edge * self.scale);
        for row in top as usize..bottom.ceil() as usize {
            let color = color((row as f32 + 0.5) / self.scale);
            self.cover(row, left as usize..right.ceil() as usize, &distance, |pixels, coverage| {
                if coverage > 0.0 {
                    pixels.iter_mut().for_each(|pixel| *pixel = mix(*pixel, color, coverage));
                }
            });
        }
    }

    /// Makes everything outside of a shape transparent. For `distance` see `fill`.
    fn cut_out(&mut self, distance: impl Fn(f32, f32) -> f32) {
        let _ = unsafe { GdiFlush() };
        for row in 0..self.size.cy as usize {
            self.cover(row, 0..self.size.cx as usize, &distance, |pixels, coverage| {
                if coverage == 0.0 {
                    pixels.fill(0);
                } else if coverage == 1.0 {
                    pixels.iter_mut().for_each(|pixel| *pixel |= 0xff << 24);
                } else {
                    let alpha = ((coverage * 255.0) as u32) << 24;
                    pixels.iter_mut().for_each(|pixel| *pixel = mix(0, *pixel, coverage) | alpha); // UpdateLayeredWindow wants it premultiplied
                }
            });
        }
    }

    /// Tells `draw` how much of the pixels in a row a shape covers, from 0 to 1. They come in runs, which saves most of
    /// the work: 10 pixels away from the edge of the shape, the next 9 cannot be on it either.
    fn cover(&mut self, row: usize, columns: Range<usize>, distance: impl Fn(f32, f32) -> f32, draw: impl Fn(&mut [u32], f32)) {
        let (scale, start) = (self.scale, row * self.size.cx as usize);
        let y = (row as f32 + 0.5) / scale;
        let mut column = columns.start;
        while column < columns.end {
            let outside = distance((column as f32 + 0.5) / scale, y) * scale;
            let run = ((outside.abs() + 0.5) as usize).clamp(1, columns.end - column);
            draw(&mut self.pixels()[start + column..][..run], (0.5 - outside).clamp(0.0, 1.0));
            column += run;
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { from_raw_parts_mut(self.bits, (self.size.cx * self.size.cy) as usize) }
    }
}

fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Blends two colours, `share` being the part of the second one.
fn mix(from: u32, to: u32, share: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |rgb, shift| {
        let (a, b) = ((from >> shift & 0xff) as f32, (to >> shift & 0xff) as f32);
        rgb << 8 | (a + (b - a) * share + 0.5) as u32
    })
}

fn gradient(stops: &[(f32, u32)], at: f32) -> u32 {
    let next = stops.iter().position(|stop| stop.0 >= at).unwrap_or(stops.len() - 1).max(1);
    let ((start, from), (end, to)) = (stops[next - 1], stops[next]);
    mix(from, to, ((at - start) / (end - start)).clamp(0.0, 1.0))
}

/// Pale when cool, then amber, orange and red
fn heat(celsius: f32) -> u32 {
    gradient(&[(45.0, 0xd7e8ee), (60.0, 0xf4dda8), (72.0, 0xf7b15a), (82.0, 0xf47a3a), (92.0, RED)], celsius)
}

/// The rim of a dial at height `y`, lit from above
fn rim(y: f32) -> u32 {
    gradient(&[(7.0, 0x6d7b84), (116.0, 0x2a3237), (205.0, 0x1c2226)], y)
}

/// How many ticks light up for a usage in percent
fn lit(usage: f32) -> usize {
    match usage.round() as usize {
        0 => 0,
        percent => percent / 2 + 1,
    }
}

fn whole(value: Option<f32>, unit: &str) -> String {
    value.map_or(MISSING.into(), |v| format!("{v:.0}{unit}"))
}

fn gigabytes(memory: Memory) -> String {
    format!("{:.1}/{:.0} GB", memory.used, memory.total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::Part;
    use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx};

    fn rgb(dc: HDC, x: i32, y: i32) -> u32 {
        unsafe { GetPixel(dc, x, y) }.0.swap_bytes() >> 8
    }

    #[test]
    fn heat_goes_from_pale_to_red() {
        assert_eq!(heat(20.0), 0xd7e8ee);
        assert_eq!(heat(60.0), 0xf4dda8);
        assert_eq!(heat(66.0), 0xf6c781); // halfway between the stops at 60 and 72
        assert_eq!(heat(99.0), 0xe93a2e);
    }

    #[test]
    fn each_lit_tick_is_two_percent() {
        assert_eq!([0.0, 0.4, 1.0, 50.0, 100.0].map(lit), [0, 0, 1, 26, 51]);
    }

    #[test]
    fn values_are_rounded_and_missing_ones_show_a_dash() {
        assert_eq!(whole(Some(80.6), "°"), "81°");
        assert_eq!(whole(None, " W"), "–");
    }

    #[test]
    fn memory_shows_one_decimal_and_a_whole_total() {
        assert_eq!(gigabytes(Memory { used: 6.94, total: 7.96 }), "6.9/8 GB");
    }

    #[test]
    fn paints_the_dials_at_every_scale() {
        let hot = Part { usage: Some(100.0), temp: Some(95.0), watts: Some(40.0) };
        let reading = Reading { cpu: hot, ..Default::default() };
        for dpi in [96, 192] {
            let scale = dpi as i32 / 96;
            let mut shown = false;
            let show = |dc, size: SIZE| {
                shown = true;
                let rgb = |x, y| rgb(dc, x * scale, y * scale);
                assert_eq!((size.cx, size.cy), (WIDTH * scale, HEIGHT * scale));
                assert_eq!(rgb(2, 2), 0, "outside the dials is transparent");
                assert_eq!(rgb(278, 26), 0x14181b, "panel between the dials");
                assert_eq!(rgb(106, 25), 0xe93a2e, "top tick of a hot, fully used CPU");
                assert_eq!(rgb(450, 25), 0x3a4349, "the RTX dial has no data, so its ticks stay dark");
                Ok(())
            };
            paint(dpi, &reading, HTNOWHERE, show).unwrap();
            assert!(shown);
        }
    }

    #[test]
    fn the_mouse_finds_the_buttons_and_drags_by_the_rest() {
        assert_eq!([hit(309.0, 31.0), hit(334.0, 31.0)], [HTMINBUTTON, HTCLOSE]);
        assert_eq!([hit(296.0, 31.0), hit(348.0, 31.0), hit(334.0, 42.0)], [HTCAPTION; 3]);
    }

    #[test]
    fn the_buttons_show_only_while_the_mouse_is_on_the_widget() {
        let looks = |mouse| {
            let mut colors = [0; 4];
            let show = |dc, _| {
                colors = [(309, 31), (300, 25), (334, 31), (325, 25)].map(|(x, y)| rgb(dc, x, y)); // middle and corner of each
                Ok(())
            };
            paint(96, &Reading::default(), mouse, show).unwrap();
            colors
        };
        assert_eq!(looks(HTNOWHERE), [PANEL; 4]);
        assert_eq!(looks(HTCAPTION), [MUTED, PANEL, MUTED, PANEL]);
        assert_eq!(looks(HTMINBUTTON), [INK, UNLIT, MUTED, PANEL]);
        assert_eq!(looks(HTCLOSE), [MUTED, PANEL, INK, RED]);
    }

    #[test]
    fn the_buttons_leave_the_text_below_them_alone() {
        let reading = Reading { vram: Some(Memory { used: 6.9, total: 8.0 }), ..Default::default() };
        let text = |mouse| {
            let mut pixels = Vec::new();
            let show = |dc, _| {
                pixels = (41..56).flat_map(|y| (215..341).map(move |x| rgb(dc, x, y))).collect();
                Ok(())
            };
            paint(96, &reading, mouse, show).unwrap();
            pixels
        };
        assert!(text(HTMINBUTTON) == text(HTNOWHERE) && text(HTCLOSE) == text(HTNOWHERE));
    }

    #[test]
    fn the_icon_is_a_dial_on_a_transparent_background() {
        let show = |dc, _| {
            unsafe { DrawIconEx(dc, 0, 0, icon().unwrap(), 64, 64, 0, None, DI_NORMAL) }.unwrap();
            // over the transparent corner of the widget, which stays black
            assert_eq!([rgb(dc, 1, 1), rgb(dc, 32, 32), rgb(dc, 11, 32), rgb(dc, 53, 32)], [0, PANEL, heat(72.0), UNLIT]);
            Ok(())
        };
        paint(192, &Reading::default(), HTNOWHERE, show).unwrap();
    }
}
