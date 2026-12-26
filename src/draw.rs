use std::{cell::Cell, f32::consts::FRAC_1_SQRT_2, ops::Range, ptr::null_mut, slice::from_raw_parts_mut};

use windows::{
    Win32::{
        Foundation::{COLORREF, SIZE},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{HTCAPTION, HTCLOSE, HTMINBUTTON, HTNOWHERE},
    },
    core::{PCWSTR, Result, w},
};

use crate::sensors::{Memory, Part, Reading};

/// Size at 96 dpi (222×346 card + soft drop-shadow margin). All coordinates below are in the same unit.
pub const WIDTH: i32 = 238;
pub const HEIGHT: i32 = 362;

const OX: f32 = 8.0;
const OY: f32 = 6.0;
const CW: f32 = 222.0;
const CH: f32 = 346.0;
const CR: f32 = 20.0;

const CARD_ALPHA: f32 = 0.96;

/// Left and top of the two lower cards, and the rows of text in the first
const MEMORY_CARD: (f32, f32) = (OX + 12.0, OY + 220.0);
const VRAM_ROW: f32 = 18.5;
const RAM_ROW: f32 = 46.0;
const IGPU_CARD: (f32, f32) = (OX + 12.0, OY + 292.0);

const BG_TOP: u32 = 0x121821;
const BG_BOTTOM: u32 = 0x0b0f15;
const TILE_HERO: u32 = 0x151c25;
const TILE_SUB: u32 = 0x131922;
const TILE_BORDER: u32 = 0x262e39;
const TRACK: u32 = 0x262e38;

const INK: u32 = 0xf4f7fa;
const WHITE: u32 = 0xffffff;
const SILVER: u32 = 0xd4e0ea;
const MUTED: u32 = 0x8d9eae;
const DIM: u32 = 0x6e8092;
const BTN_HOVER: u32 = 0x2e3b49;
const RED: u32 = 0xe53945;
const MISSING: &str = "–";

/// The buttons by their Windows names, each with its left, top, right and bottom in the header bar.
/// Odd dimensions (23×19) center the `–` and `×` glyphs cleanly on pixel centers at 96 dpi.
const BUTTONS: [(u32, [f32; 4]); 2] = [
    (HTMINBUTTON, [OX + 158.0, OY + 8.0, OX + 181.0, OY + 27.0]),
    (HTCLOSE, [OX + 184.0, OY + 8.0, OX + 207.0, OY + 27.0]),
];

type Font = (f32, PCWSTR);
const HEADER_FONT: Font = (11.5, w!("Bahnschrift SemiBold"));
const LABEL_FONT: Font = (12.0, w!("Bahnschrift SemiBold"));
const SUB_FONT: Font = (13.0, w!("Bahnschrift"));
const VALUE_FONT: Font = (13.5, w!("Bahnschrift SemiBold"));
const WATTS_FONT: Font = (14.5, w!("Bahnschrift"));
const USAGE_FONT: Font = (23.0, w!("Bahnschrift SemiBold"));
const USAGE_UNIT_FONT: Font = (14.0, w!("Bahnschrift SemiBold"));
const TEMP_FONT: Font = (40.0, w!("Bahnschrift SemiBold"));
const TEMP_DEG_FONT: Font = (22.0, w!("Bahnschrift"));

/// What is at a point of the widget, as Windows calls it: a button, or a caption to drag the widget by.
pub fn hit(x: f32, y: f32) -> u32 {
    let here = |&(_, [left, top, right, bottom]): &(u32, [f32; 4])| (left..right).contains(&x) && (top..bottom).contains(&y);
    BUTTONS.into_iter().find(here).map_or(HTCAPTION, |(button, _)| button)
}

/// Draws the widget into a bitmap with transparency and passes it to `show`. `mouse` is what the mouse is on, see `hit`.
pub fn paint(dpi: u32, reading: &Reading, mouse: u32, show: impl FnOnce(HDC, SIZE) -> Result<()>) -> Result<()> {
    // Taken out while in use, because `show` may make Windows ask for another size, which paints again.
    thread_local!(static KEPT: Cell<Option<Canvas>> = const { Cell::new(None) });
    let mut canvas = match KEPT.take() {
        Some(canvas) if canvas.dpi == dpi => canvas,
        _ => Canvas::new(dpi)?,
    };
    canvas.draw(reading, mouse);
    let result = show(canvas.dc, canvas.size);
    KEPT.set(Some(canvas));
    result
}

/// A 0xAARRGGBB bitmap that GDI writes the text into. Everything else is drawn here, pixel by pixel, because Direct2D
/// would cost 5 MB and a dozen threads.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    size: SIZE,
    dpi: u32,
    scale: f32,
    /// What never changes: everything behind the numbers
    still: Vec<u32>,
    /// Kept from one second to the next, because making a font takes longer than writing with it
    fonts: Vec<(Font, HFONT)>,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
            for (_, font) in &self.fonts {
                let _ = DeleteObject((*font).into());
            }
        }
    }
}

impl Canvas {
    fn new(dpi: u32) -> Result<Self> {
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
            SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            let mut canvas = Self { dc, bitmap, bits: bits.cast(), size, dpi, scale: dpi as f32 / 96.0, still: Vec::new(), fonts: Vec::new() };
            canvas.draw_still();
            let _ = GdiFlush();
            canvas.still = canvas.pixels().to_vec();
            Ok(canvas)
        }
    }

    fn draw_still(&mut self) {
        // Base vertical obsidian gradient across the bitmap
        self.fill_background();

        // Outer specular border (top-lit rim)
        self.fill(
            [OX - 1.0, OY - 1.0, OX + CW + 1.0, OY + CH + 1.0],
            outer_rim,
            |px, py| (rounded_rect(px - OX, py - OY, CW, CH, CR) + 0.6).abs() - 0.65,
        );

        // Header bar: chip icon + HARDWARE label
        self.header();

        // Memory card: VRAM + RAM
        let (x, y) = MEMORY_CARD;
        self.tile_box(x, y, 198.0, 64.0, 12.0, TILE_SUB);
        for (offset_y, label) in [(VRAM_ROW, "VRAM"), (RAM_ROW, "RAM")] {
            self.text(label, x + 12.0, y + offset_y, LABEL_FONT, TA_LEFT, MUTED);
            self.track(x + 12.0, y + offset_y + 6.0, 174.0, 4.5);
        }

        // Compact iGPU card
        let (x, y) = IGPU_CARD;
        self.tile_box(x, y, 198.0, 42.0, 11.0, TILE_SUB);
        self.text("iGPU", x + 21.0, y + 19.5, LABEL_FONT, TA_LEFT, MUTED);
        self.track(x + 12.0, y + 29.0, 174.0, 4.0);
    }

    fn draw(&mut self, reading: &Reading, mouse: u32) {
        let Reading { cpu, gpu, igpu, vram, ram } = reading;
        unsafe { self.bits.copy_from_nonoverlapping(self.still.as_ptr(), self.still.len()) };

        if mouse != HTNOWHERE {
            self.buttons(mouse);
        }

        // Hero cards: CPU & RTX 5060
        self.hero_card(36.0, "CPU", cpu);
        self.hero_card(128.0, "RTX 5060", gpu);

        self.memory_row(VRAM_ROW, *vram, true);
        self.memory_row(RAM_ROW, *ram, false);
        self.igpu_values(igpu);

        // Cut out outer silhouette with smooth anti-aliased drop shadow & smoked-glass alpha
        self.cut_out_with_shadow();
    }

    fn fill_background(&mut self) {
        let (w, h, scale) = (self.size.cx as usize, self.size.cy as usize, self.scale);
        let pixels = self.pixels();
        for row in 0..h {
            let ly = (row as f32 + 0.5) / scale - OY;
            let color = mix(BG_TOP, BG_BOTTOM, (ly / CH).clamp(0.0, 1.0));
            pixels[row * w..(row + 1) * w].fill(color);
        }
    }

    fn header(&mut self) {
        // Minimal chip icon at local (16..26, 13..23)
        let (ix, iy) = (OX + 16.0, OY + 13.0);
        self.fill(
            [ix - 1.5, iy - 1.5, ix + 11.5, iy + 11.5],
            |_| DIM,
            |px, py| rounded_rect(px - ix, py - iy, 10.0, 10.0, 2.5).abs() - 0.7,
        );
        self.fill(
            [ix + 2.0, iy + 2.0, ix + 8.0, iy + 8.0],
            |_| DIM,
            |px, py| rounded_rect(px - (ix + 3.0), py - (iy + 3.0), 4.0, 4.0, 1.0),
        );

        self.text("HARDWARE", OX + 33.0, OY + 22.0, HEADER_FONT, TA_LEFT, DIM);
    }

    fn hero_card(&mut self, ly: f32, name: &str, part: &Part) {
        let (x, y, w, h, r) = (OX + 12.0, OY + ly, 198.0, 84.0, 12.0);
        let temp = finite(part.temp);
        let usage = finite(part.usage);
        let watts = finite(part.watts);
        let color = temp.map_or(INK, heat);

        // Recessed tile fill with soft radial thermal wash clipped cleanly to the rounded tile
        let scale = self.scale;
        let has_temp = temp.is_some();
        self.fill_xy([x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0], |px, py| {
            let cov = if (px >= x + r && px <= x + w - r && py >= y + 1.0 && py <= y + h - 1.0)
                || (py >= y + r && py <= y + h - r && px >= x + 1.0 && px <= x + w - 1.0)
            {
                1.0
            } else {
                let d = rounded_rect(px - x, py - y, w, h, r);
                let c = (0.5 - d * scale).clamp(0.0, 1.0);
                if c == 0.0 {
                    return None;
                }
                c
            };
            let fill_color = if has_temp {
                let (dx, dy) = ((px - (x + 34.0)) / 88.0, (py - (y + 42.0)) / 54.0);
                let dist_sq = dx * dx + dy * dy;
                if dist_sq < 1.0 {
                    let t = 1.0 - dist_sq.sqrt();
                    mix(TILE_HERO, color, 0.17 * t * t)
                } else {
                    TILE_HERO
                }
            } else {
                TILE_HERO
            };
            Some((fill_color, cov))
        });

        // Subtle 1px tile border (drawn before spine so the glowing left accent sits cleanly on top)
        self.fill(
            [x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0],
            |_| TILE_BORDER,
            |px, py| (rounded_rect(px - x, py - y, w, h, r) + 0.5).abs() - 0.5,
        );

        // Glowing left vertical thermal accent spine (3.5 × 60, rx = 1.75)
        self.fill(
            [x - 0.5, y + 11.0, x + 4.5, y + 73.0],
            |_| color,
            |px, py| rounded_rect(px - x, py - (y + 12.0), 3.5, 60.0, 1.75),
        );

        // Header row: component name + watts
        self.text(name, x + 14.0, y + 21.0, LABEL_FONT, TA_LEFT, MUTED);
        self.text(&whole(watts, " W"), x + 185.0, y + 21.0, WATTS_FONT, TA_RIGHT, SILVER);

        // Main row: hero temperature (with crisp superscript °) + usage %
        if let Some(temp) = temp {
            let num = format!("{temp:.0}");
            let num_w = self.measure(&num, TEMP_FONT);
            self.text(&num, x + 14.0, y + 60.0, TEMP_FONT, TA_LEFT, WHITE);
            self.text("°", x + 14.0 + num_w + 1.0, y + 45.5, TEMP_DEG_FONT, TA_LEFT, MUTED);
        } else {
            self.text(MISSING, x + 14.0, y + 60.0, TEMP_FONT, TA_LEFT, WHITE);
        }

        if let Some(usage) = usage {
            let num = format!("{usage:.0}");
            let pct_w = self.measure("%", USAGE_UNIT_FONT);
            self.text("%", x + 185.0, y + 58.0, USAGE_UNIT_FONT, TA_RIGHT, color);
            self.text(&num, x + 185.0 - pct_w - 0.5, y + 58.0, USAGE_FONT, TA_RIGHT, color);
        } else {
            self.text(MISSING, x + 185.0, y + 58.0, USAGE_FONT, TA_RIGHT, color);
        }

        // Sleek horizontal gradient usage bar (171 × 5)
        let start = mix(TILE_HERO, color, 0.55);
        self.track(x + 14.0, y + 69.0, 171.0, 5.0);
        self.gradient_bar(x + 14.0, y + 69.0, 171.0, 5.0, usage.unwrap_or(0.0), start, color);
    }

    fn memory_row(&mut self, offset_y: f32, memory: Option<Memory>, is_vram: bool) {
        let (x, y) = MEMORY_CARD;
        let valid = memory.filter(|m| m.used.is_finite() && m.total.is_finite() && m.total > 0.0);
        let pct = valid.map_or(0.0, |m| (100.0 * m.used / m.total).clamp(0.0, 100.0));
        let (from, to) = mem_gradient(pct, is_vram);
        self.text(&valid.map_or(MISSING.into(), gigabytes), x + 186.0, y + offset_y, VALUE_FONT, TA_RIGHT, INK);
        self.gradient_bar(x + 12.0, y + offset_y + 6.0, 174.0, 4.5, pct, from, to);
    }

    fn igpu_values(&mut self, igpu: &Part) {
        let (x, y) = IGPU_CARD;
        let temp = finite(igpu.temp);
        let usage = finite(igpu.usage);
        let watts = finite(igpu.watts);
        let color = temp.map_or(INK, heat);

        // Thermal live dot
        let (dx, dy) = (x + 13.0, y + 15.5);
        self.fill([dx - 4.0, dy - 4.0, dx + 4.0, dy + 4.0], |_| color, |px, py| length(px - dx, py - dy) - 2.8);

        // Left: %, after the label
        self.text(&whole(usage, "%"), x + 53.0, y + 19.5, VALUE_FONT, TA_LEFT, color);

        // Right: temp° ~wattsW
        let temp_str = whole(temp, "°");
        let watts_str = watts.map_or(MISSING.into(), |w| format!("~{w:.0}W"));
        let right_text = format!("{temp_str}  {watts_str}");
        self.text(&right_text, x + 186.0, y + 19.5, SUB_FONT, TA_RIGHT, SILVER);

        // Sleek bottom bar
        let start = mix(TILE_SUB, color, 0.55);
        self.gradient_bar(x + 12.0, y + 29.0, 174.0, 4.0, usage.unwrap_or(0.0), start, color);
    }

    fn tile_box(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill_color: u32) {
        self.fill(
            [x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0],
            |_| fill_color,
            |px, py| rounded_rect(px - x, py - y, w, h, r),
        );
        self.fill(
            [x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0],
            |_| TILE_BORDER,
            |px, py| (rounded_rect(px - x, py - y, w, h, r) + 0.5).abs() - 0.5,
        );
    }

    /// The dark background of a bar
    fn track(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.fill([x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0], |_| TRACK, |px, py| rounded_rect(px - x, py - y, w, h, h / 2.0));
    }

    /// The lit part of a bar, with a horizontal gradient
    fn gradient_bar(&mut self, x: f32, y: f32, w: f32, h: f32, percent: f32, from: u32, to: u32) {
        let r = h / 2.0;
        let pct = if percent.is_finite() { percent.clamp(0.0, 100.0) } else { 0.0 };
        let fill_w = (w * pct / 100.0).max(if pct > 0.0 { h } else { 0.0 });
        if fill_w > 0.0 {
            let scale = self.scale;
            self.fill_xy([x - 1.0, y - 1.0, x + fill_w + 1.0, y + h + 1.0], |px, py| {
                let d = rounded_rect(px - x, py - y, fill_w, h, r);
                let cov = (0.5 - d * scale).clamp(0.0, 1.0);
                if cov == 0.0 {
                    return None;
                }
                let t = ((px - x) / fill_w.max(1.0)).clamp(0.0, 1.0);
                Some((mix(from, to, t), cov))
            });
        }
    }

    fn buttons(&mut self, mouse: u32) {
        for (button, area) in BUTTONS {
            let [left, top, right, bottom] = area;
            let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
            let mut color = MUTED;
            if button == mouse {
                color = WHITE;
                let back = if button == HTCLOSE { RED } else { BTN_HOVER };
                self.fill(area, |_| back, |px, py| rounded_rect(px - left, py - top, right - left, bottom - top, 6.0));
            }
            let line = |along: f32, across: f32, half: f32| (along.abs() - half).max(across.abs() - 0.8);
            if button == HTMINBUTTON {
                self.fill(area, |_| color, |px, py| line(px - x, py - y, 4.0));
            } else {
                let cross = |px: f32, py: f32| {
                    let (down, up) = ((px - x + py - y) * FRAC_1_SQRT_2, (px - x - py + y) * FRAC_1_SQRT_2);
                    line(down, up, 4.6).min(line(up, down, 4.6))
                };
                self.fill(area, |_| color, cross);
            }
        }
    }

    fn font(&mut self, spec: Font) -> HFONT {
        if let Some(&(_, font)) = self.fonts.iter().find(|(kept, _)| *kept == spec) {
            return font;
        }
        let height = -(spec.0 * self.scale).round() as i32;
        let font = unsafe {
            CreateFontW(
                height, 0, 0, 0, 0, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, spec.1,
            )
        };
        self.fonts.push((spec, font));
        font
    }

    fn measure(&mut self, text: &str, font_spec: Font) -> f32 {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut sz = SIZE::default();
        unsafe {
            SelectObject(self.dc, self.font(font_spec).into());
            let _ = GetTextExtentPoint32W(self.dc, &utf16, &mut sz);
        }
        sz.cx as f32 / self.scale
    }

    /// `align` says where `x` is on the text: at its left, its centre or its right.
    fn text(&mut self, text: &str, x: f32, baseline: f32, font_spec: Font, align: TEXT_ALIGN_OPTIONS, color: u32) {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let scale = self.scale;
        let px = |length: f32| (length * scale).round() as i32;
        unsafe {
            SelectObject(self.dc, self.font(font_spec).into());
            SetTextColor(self.dc, COLORREF(color.swap_bytes() >> 8)); // GDI wants BGR
            SetTextAlign(self.dc, align | TA_BASELINE);
            let _ = TextOutW(self.dc, px(x), px(baseline), &utf16);
        }
    }

    /// Fills a shape with smooth edges using fast horizontal run-skipping.
    fn fill(&mut self, area: [f32; 4], color: impl Fn(f32) -> u32, distance: impl Fn(f32, f32) -> f32) {
        let [left, top, right, bottom] = area.map(|edge| edge * self.scale);
        let y0 = (top.floor().max(0.0) as usize).min(self.size.cy as usize);
        let y1 = (bottom.ceil().max(0.0) as usize).min(self.size.cy as usize);
        let x0 = (left.floor().max(0.0) as usize).min(self.size.cx as usize);
        let x1 = (right.ceil().max(0.0) as usize).min(self.size.cx as usize);
        for row in y0..y1 {
            let color = color((row as f32 + 0.5) / self.scale);
            self.cover(row, x0..x1, &distance, |pixels, coverage| {
                if coverage == 1.0 {
                    pixels.fill(color);
                } else if coverage > 0.0 {
                    pixels.iter_mut().for_each(|pixel| *pixel = mix(*pixel, color, coverage));
                }
            });
        }
    }

    /// Fills a bounded region where each pixel can compute its own `(color, coverage)` (for radial glows & horizontal gradients).
    fn fill_xy(&mut self, area: [f32; 4], sample: impl Fn(f32, f32) -> Option<(u32, f32)>) {
        let [left, top, right, bottom] = area.map(|edge| edge * self.scale);
        let (w, h, scale) = (self.size.cx as usize, self.size.cy as usize, self.scale);
        let y0 = (top.floor().max(0.0) as usize).min(h);
        let y1 = (bottom.ceil().max(0.0) as usize).min(h);
        let x0 = (left.floor().max(0.0) as usize).min(w);
        let x1 = (right.ceil().max(0.0) as usize).min(w);
        let pixels = self.pixels();
        for row in y0..y1 {
            let py = (row as f32 + 0.5) / scale;
            let base = row * w;
            for col in x0..x1 {
                let px = (col as f32 + 0.5) / scale;
                if let Some((color, cov)) = sample(px, py) {
                    pixels[base + col] = mix(pixels[base + col], color, cov);
                }
            }
        }
    }

    /// Cuts out the rounded card silhouette with smoked-glass alpha inside and a smooth Porter-Duff drop shadow outside.
    fn cut_out_with_shadow(&mut self) {
        let _ = unsafe { GdiFlush() };
        let (w, h, scale) = (self.size.cx as usize, self.size.cy as usize, self.scale);
        let pixels = self.pixels();
        let card_alpha_u32 = (CARD_ALPHA * 255.0 + 0.5) as u32;

        for row in 0..h {
            let py = (row as f32 + 0.5) / scale;
            let base = row * w;
            let in_mid_y = py >= OY + CR && py <= OY + CH - CR;
            let in_inner_y = py >= OY + 1.0 && py <= OY + CH - 1.0;
            // Fast path: pixels strictly inside the rounded rect's two inner axis-aligned rectangles need no SDF sqrt.
            let inside = |col: &usize| {
                let px = (*col as f32 + 0.5) / scale;
                (in_mid_y && px >= OX + 1.0 && px <= OX + CW - 1.0) || (in_inner_y && px >= OX + CR && px <= OX + CW - CR)
            };
            let start = (0..w).find(inside).unwrap_or(w);
            let end = (start..w).rfind(inside).map_or(start, |last| last + 1);
            for pixel in &mut pixels[base + start..base + end] {
                *pixel = premul(*pixel, card_alpha_u32) | (card_alpha_u32 << 24);
            }
            for col in (0..start).chain(end..w) {
                let px = (col as f32 + 0.5) / scale;
                let d = rounded_rect(px - OX, py - OY, CW, CH, CR);
                let cov = (0.5 - d * scale).clamp(0.0, 1.0);
                if cov == 1.0 {
                    pixels[base + col] = premul(pixels[base + col], card_alpha_u32) | (card_alpha_u32 << 24);
                } else {
                    // Soft downward-offset ambient drop shadow outside the card (fades to 0 before bitmap edges at all DPIs)
                    let ds = rounded_rect(px - OX, py - (OY + 3.0), CW, CH, CR).max(0.0);
                    let shadow = if ds < 6.0 {
                        let t = 1.0 - ds / 6.0;
                        0.46 * t * t * t
                    } else {
                        0.0
                    };
                    if cov == 0.0 {
                        let a = (shadow * 255.0 + 0.5) as u32;
                        pixels[base + col] = a << 24; // premultiplied black shadow (0 when a == 0)
                    } else {
                        // Smooth anti-aliased edge of card composited OVER black drop shadow
                        let src_a = cov * CARD_ALPHA;
                        let out_a = ((src_a + (1.0 - src_a) * shadow) * 255.0 + 0.5) as u32;
                        let src_a_u32 = (src_a * 255.0 + 0.5) as u32;
                        pixels[base + col] = premul(pixels[base + col], src_a_u32) | (out_a << 24);
                    }
                }
            }
        }
    }

    /// Tells `draw` how much of the pixels in a row a shape covers, from 0 to 1, skipping uniform interior/exterior runs.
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

/// Signed distance to a rounded rectangle with top-left `(0, 0)`, size `(w, h)`, and corner radius `r`.
fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (hx, hy) = (w * 0.5 - r, h * 0.5 - r);
    let (qx, qy) = ((x - w * 0.5).abs() - hx, (y - h * 0.5).abs() - hy);
    length(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Exact integer premultiplication of `0x00RRGGBB` by `alpha` (`0..=255`), matching `(c * alpha + 127) / 255`.
#[inline(always)]
fn premul(rgb: u32, alpha: u32) -> u32 {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    let scale = |c: u32| {
        let t = c * alpha + 128;
        (t + (t >> 8)) >> 8
    };
    (scale(r) << 16) | (scale(g) << 8) | scale(b)
}

/// Blends two colours, `share` being the part of the second one.
#[inline(always)]
fn mix(from: u32, to: u32, share: f32) -> u32 {
    let w = if share.is_finite() { (share.clamp(0.0, 1.0) * 256.0 + 0.5) as u32 } else { 0 };
    if w == 0 {
        return from;
    }
    if w >= 256 {
        return to;
    }
    let inv = 256 - w;
    let blend = |shift: u32| {
        let a = (from >> shift) & 0xff;
        let b = (to >> shift) & 0xff;
        (a * inv + b * w + 128) >> 8
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

fn finite(value: Option<f32>) -> Option<f32> {
    value.filter(|v| v.is_finite())
}

fn gradient(stops: &[(f32, u32)], at: f32) -> u32 {
    if !at.is_finite() {
        return stops[0].1;
    }
    let next = stops.iter().position(|stop| stop.0 >= at).unwrap_or(stops.len() - 1).max(1);
    let ((start, from), (end, to)) = (stops[next - 1], stops[next]);
    mix(from, to, ((at - start) / (end - start)).clamp(0.0, 1.0))
}

/// Modern Cyan → Sky → Gold → Amber → Orange → Crimson thermal ramp.
fn heat(celsius: f32) -> u32 {
    gradient(
        &[
            (42.0, 0x67e8f9),
            (56.0, 0x93d9fc),
            (66.0, 0xfcd376),
            (76.0, 0xf99d3f),
            (84.0, 0xf7663a),
            (92.0, 0xf03848),
        ],
        celsius,
    )
}

/// Horizontal bar gradient for VRAM and RAM, shifting to amber/crimson when nearly full.
fn mem_gradient(percent: f32, is_vram: bool) -> (u32, u32) {
    if percent >= 90.0 {
        (0xfb923c, 0xf43f5e)
    } else if percent >= 80.0 {
        (0xfbbf24, 0xf97316)
    } else if is_vram {
        (0x38bdf8, 0x818cf8)
    } else {
        (0x5eead4, 0x93c5fd)
    }
}

/// Specular outer rim of the Side Dock card, lit subtly from above.
fn outer_rim(y: f32) -> u32 {
    gradient(&[(OY, 0x454f5b), (OY + CH * 0.4, 0x252d37), (OY + CH, 0x191f28)], y)
}

fn whole(value: Option<f32>, unit: &str) -> String {
    finite(value).map_or(MISSING.into(), |v| format!("{v:.0}{unit}"))
}

fn gigabytes(memory: Memory) -> String {
    format!("{:.1}/{:.0} GB", memory.used, memory.total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::Part;
    use windows::Win32::{
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW},
    };

    fn rgb(dc: HDC, x: i32, y: i32) -> u32 {
        unsafe { GetPixel(dc, x, y) }.0.swap_bytes() >> 8
    }

    #[test]
    fn heat_goes_from_cyan_to_crimson() {
        assert_eq!(heat(30.0), 0x67e8f9);
        assert_eq!(heat(66.0), 0xfcd376);
        assert_eq!(heat(71.0), 0xfbb85b); // halfway between 66 and 76
        assert_eq!(heat(98.0), 0xf03848);
    }

    #[test]
    fn memory_bar_shifts_warm_above_80_and_red_above_90() {
        assert_eq!(mem_gradient(40.0, true), (0x38bdf8, 0x818cf8));
        assert_eq!(mem_gradient(40.0, false), (0x5eead4, 0x93c5fd));
        assert_eq!(mem_gradient(85.0, true), (0xfbbf24, 0xf97316));
        assert_eq!(mem_gradient(95.0, false), (0xfb923c, 0xf43f5e));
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
    fn paints_side_dock_at_every_scale() {
        let hot = Part { usage: Some(100.0), temp: Some(95.0), watts: Some(43.0) };
        let reading = Reading { cpu: hot, ..Default::default() };
        for dpi in [96, 192] {
            let scale = dpi as i32 / 96;
            let mut shown = false;
            let show = |dc, size: SIZE| {
                shown = true;
                let rgb = |x, y| rgb(dc, x * scale, y * scale);
                assert_eq!((size.cx, size.cy), (WIDTH * scale, HEIGHT * scale));
                assert_eq!(rgb(0, 0), 0, "outer corner outside shadow is transparent");
                let expected_hot = mix(0, 0xf03848, CARD_ALPHA);
                assert_eq!(rgb(21, 78), expected_hot, "CPU thermal accent spine lights up crimson when hot");
                let expected_track = mix(0, TRACK, CARD_ALPHA);
                assert_eq!(rgb(120, 205), expected_track, "idle RTX usage bar stays dark");
                Ok(())
            };
            paint(dpi, &reading, HTNOWHERE, show).unwrap();
            assert!(shown);
        }
    }

    #[test]
    fn the_mouse_finds_the_buttons_and_drags_by_the_rest() {
        assert_eq!([hit(OX + 170.0, OY + 18.0), hit(OX + 196.0, OY + 18.0)], [HTMINBUTTON, HTCLOSE]);
        assert_eq!([hit(OX + 150.0, OY + 18.0), hit(OX + 215.0, OY + 18.0), hit(OX + 196.0, OY + 35.0)], [HTCAPTION; 3]);
    }

    #[test]
    fn the_buttons_show_only_while_the_mouse_is_on_the_widget() {
        let looks = |mouse| {
            let mut colors = [0; 4];
            let show = |dc, _| {
                colors = [(177, 23), (170, 18), (203, 23), (196, 18)].map(|(x, y)| rgb(dc, x, y));
                Ok(())
            };
            paint(96, &Reading::default(), mouse, show).unwrap();
            colors
        };
        let idle = looks(HTNOWHERE);
        let hover_card = looks(HTCAPTION);
        let hover_min = looks(HTMINBUTTON);
        let hover_close = looks(HTCLOSE);
        assert_ne!(hover_card[0], idle[0], "minimize glyph appears on hover");
        assert_eq!(hover_min[0], mix(0, WHITE, CARD_ALPHA));
        assert_eq!(hover_min[1], mix(0, BTN_HOVER, CARD_ALPHA));
        assert_eq!(hover_close[2], mix(0, WHITE, CARD_ALPHA));
        assert_eq!(hover_close[3], mix(0, RED, CARD_ALPHA));
    }

    #[test]
    fn the_buttons_leave_the_cpu_card_below_them_alone() {
        let reading = Reading {
            cpu: Part { usage: Some(50.0), temp: Some(81.0), watts: Some(43.0) },
            ..Default::default()
        };
        let card_top = |mouse| {
            let mut pixels = Vec::new();
            let show = |dc, _| {
                pixels = (42..68).flat_map(|y| (20..218).map(move |x| rgb(dc, x, y))).collect();
                Ok(())
            };
            paint(96, &reading, mouse, show).unwrap();
            pixels
        };
        assert!(card_top(HTMINBUTTON) == card_top(HTNOWHERE) && card_top(HTCLOSE) == card_top(HTNOWHERE));
    }

    #[test]
    fn the_exe_holds_the_logo_in_every_size() {
        let show = |dc, _| {
            for size in [16, 24, 32, 48, 64, 256] {
                let logo = unsafe { LoadImageW(Some(GetModuleHandleW(None)?.into()), crate::LOGO, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) }?;
                unsafe { DrawIconEx(dc, 0, 0, HICON(logo.0), size, size, 0, None, DI_NORMAL) }?;
                let _ = unsafe { DestroyIcon(HICON(logo.0)) };
                assert_eq!([rgb(dc, 0, 0), rgb(dc, size / 2, size / 2), rgb(dc, size * 13 / 32, size / 2)], [0, 0x14181b, 0xf4f7f8], "{size}");
            }
            Ok(())
        };
        paint(192, &Reading::default(), HTNOWHERE, show).unwrap();
    }

    #[test]
    fn premultiplied_alpha_and_transparent_outer_edges_hold_across_all_dpis() {
        let reading = Reading {
            cpu: Part { usage: Some(94.0), temp: Some(93.0), watts: Some(68.0) },
            gpu: Part { usage: Some(99.0), temp: Some(86.0), watts: Some(115.0) },
            igpu: Part { usage: Some(42.0), temp: Some(76.0), watts: Some(15.0) },
            vram: Some(Memory { used: 7.7, total: 8.0 }),
            ram: Some(Memory { used: 28.4, total: 31.0 }),
        };
        for dpi in [96u32, 120, 144, 168, 192, 240] {
            for mouse in [HTNOWHERE, HTCAPTION, HTMINBUTTON, HTCLOSE] {
                let mut canvas = Canvas::new(dpi).unwrap();
                canvas.draw(&reading, mouse);
                let (w, h) = (canvas.size.cx as usize, canvas.size.cy as usize);
                let slice = canvas.pixels();
                for y in 0..h {
                    for x in 0..w {
                        let px = slice[y * w + x];
                        let (a, r, g, b) = (px >> 24, px >> 16 & 0xff, px >> 8 & 0xff, px & 0xff);
                        assert!(r <= a && g <= a && b <= a, "premultiplied invariant violated at dpi={dpi} ({x},{y}): {px:#010x}");
                        if x == 0 || x == w - 1 || y == 0 || y == h - 1 {
                            assert_eq!(a, 0, "outer edge shadow clipped at dpi={dpi} ({x},{y}): alpha={a}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn survives_nan_infinity_zero_total_and_extreme_readings() {
        let nasty = [
            Reading {
                cpu: Part { usage: Some(f32::NAN), temp: Some(f32::NAN), watts: Some(f32::INFINITY) },
                gpu: Part { usage: Some(-12.0), temp: Some(-5.0), watts: Some(-1.0) },
                igpu: Part { usage: Some(250.0), temp: Some(f32::NEG_INFINITY), watts: Some(f32::NAN) },
                vram: Some(Memory { used: 0.0, total: 0.0 }),
                ram: Some(Memory { used: f32::NAN, total: 31.0 }),
            },
            Reading {
                cpu: Part { usage: Some(100.0), temp: Some(105.0), watts: Some(250.0) },
                gpu: Part { usage: Some(100.0), temp: Some(102.0), watts: Some(450.0) },
                igpu: Part { usage: Some(100.0), temp: Some(99.0), watts: Some(35.0) },
                vram: Some(Memory { used: 24.0, total: 24.0 }),
                ram: Some(Memory { used: 127.9, total: 128.0 }),
            },
        ];
        for r in &nasty {
            paint(96, r, HTCLOSE, |_, size| {
                assert_eq!((size.cx, size.cy), (WIDTH, HEIGHT));
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(heat(f32::NAN), 0x67e8f9);
    }

    #[test]
    fn repeated_paints_leak_zero_gdi_objects() {
        use windows::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};
        let reading = Reading {
            cpu: Part { usage: Some(50.0), temp: Some(81.0), watts: Some(43.0) },
            gpu: Part { usage: Some(96.0), temp: Some(75.0), watts: Some(101.0) },
            igpu: Part { usage: Some(12.0), temp: Some(58.0), watts: Some(7.0) },
            vram: Some(Memory { used: 6.9, total: 8.0 }),
            ram: Some(Memory { used: 19.4, total: 31.0 }),
        };
        // Warm up once so GDI lazy caches initialize before taking baseline
        paint(192, &reading, HTCLOSE, |_, _| Ok(())).unwrap();
        let before = unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        for i in 0..300 {
            let dpi = if i % 2 == 0 { 96 } else { 192 };
            let mouse = [HTNOWHERE, HTCAPTION, HTMINBUTTON, HTCLOSE][i % 4];
            paint(dpi, &reading, mouse, |_, _| Ok(())).unwrap();
        }
        let after = unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        println!("GDI objects: before={before}, after={after} (300 frames)");
        // Each change of dpi makes 11 GDI objects (3,300 total); other tests running now may hold as many each.
        assert!(after.saturating_sub(before) < 100, "GDI handle count grew from {before} to {after}");
    }
}
